use super::*;
use std::cell::RefCell;
use std::sync::{OnceLock, mpsc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShellHotkey {
    ToggleStart,
    ToggleSearch,
    ToggleNotifications,
    ActivateSlot(usize),
}

#[derive(Default, Debug, PartialEq)]
struct Decision {
    action: Option<ShellHotkey>,
    swallow: bool,
    mask: bool,
}

#[derive(Default)]
struct Keys {
    win: u8,
    chord_used: bool,
    // Preserve ownership of a key through repeats and key-up, even after Win-up.
    consumed: u16,
    modifiers: u16,
}
impl Keys {
    fn event(&mut self, vk: u32, down: bool, injected: bool, modified: bool) -> Decision {
        use ShellHotkey::*;
        let pass = Decision::default();
        if injected {
            return pass;
        }
        let bit = match vk {
            0x5b => 1,
            0x5c => 2,
            _ => 0,
        };
        if bit != 0 {
            if down {
                if self.win == 0 {
                    self.chord_used = modified || self.modifiers != 0;
                } else if self.win & bit == 0 {
                    self.chord_used = true;
                }
                self.win |= bit;
            } else if self.win & bit != 0 {
                self.win &= !bit;
                if self.win == 0 && !self.chord_used {
                    return Decision {
                        action: Some(ToggleStart),
                        mask: true,
                        swallow: false,
                    };
                }
            }
            return pass;
        }
        let modifier = match vk {
            0x10..=0x12 => 1 << (vk - 0x10),
            0xa0..=0xa5 => 8 << (vk - 0xa0),
            _ => 0,
        };
        if down {
            self.modifiers |= modifier
        } else {
            self.modifiers &= !modifier
        }
        if self.win != 0 {
            self.chord_used = true;
        }
        let (slot, action) = match vk {
            0x53 => (9, ToggleSearch),
            0x4e => (10, ToggleNotifications),
            0x31..=0x39 => (vk - 0x31, ActivateSlot((vk - 0x31) as usize)),
            _ => return pass,
        };
        let flag = 1 << slot;
        if self.consumed & flag != 0 {
            if !down {
                self.consumed &= !flag;
            }
            return Decision {
                swallow: true,
                ..pass
            };
        }
        if !down || !matches!(self.win, 1 | 2) || modified || self.modifiers != 0 {
            return pass;
        }
        self.consumed |= flag;
        Decision {
            action: Some(action),
            swallow: true,
            mask: true,
        }
    }
}

thread_local! {
    static KEYS: RefCell<Keys> = RefCell::default();
}
static OUTPUT: OnceLock<(mpsc::SyncSender<ShellHotkey>, rune::Waker)> = OnceLock::new();

// The native hook invokes the exact transition exercised by the fixtures.
#[unsafe(no_mangle)]
extern "C" fn tb_key(vk: u32, down: bool, injected: bool, modified: bool) -> u32 {
    let d = KEYS.with_borrow_mut(|k| k.event(vk, down, injected, modified));
    if let Some(action) = d.action
        && let Some((tx, wake)) = OUTPUT.get()
        && tx.try_send(action).is_ok()
    {
        wake();
    }
    u32::from(d.swallow) | (u32::from(d.mask) << 1)
}

unsafe extern "C" {
    fn tb_replace(on: bool) -> bool;
    fn tb_replacing() -> bool;
}

impl Shell {
    pub(super) fn connect_keys(&mut self, wake: rune::Waker) {
        if self.no_replace {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(64);
        if OUTPUT.set((tx, wake)).is_ok() {
            self.hotkeys = Some(rx);
        }
    }
}

impl State {
    pub fn toggle_replacement(&mut self) {
        if self.shell.no_replace {
            return;
        }
        let on = self.shell.replace_failed || !self.prefs.taskbar.replace_shell;
        if self.interactive_bar() {
            if self.shell.hotkeys.is_none() || !unsafe { tb_replace(on) } {
                self.shell.replace_failed = true;
                return;
            }
            self.shell.replace_failed = false;
            self.shell.replace_started = on;
            if let Some(rx) = &self.shell.hotkeys {
                while rx.try_recv().is_ok() {}
            }
        }
        self.prefs.taskbar.replace_shell = on;
        self.save();
    }

    pub fn poll_hotkeys(&mut self, tx: &mut Tx) -> bool {
        if self.shell.hotkeys.is_none()
            || self.shell.no_replace
            || !self.shell.enabled
            || !self.interactive
            || self.private_test
            || cfg!(test)
        {
            return false;
        }
        let mut dirty = false;
        if self.prefs.taskbar.replace_shell
            && !self.shell.replace_started
            && !self.shell.replace_failed
            && !self.live.locked
            && !self.shell.bars.is_empty()
            && self
                .shell
                .bars
                .keys()
                .all(|id| desktop::placement(*id).is_some())
        {
            self.shell.replace_started = unsafe { tb_replace(true) };
            self.shell.replace_failed = !self.shell.replace_started;
            dirty = true;
        }
        if self.shell.replace_started && !unsafe { tb_replacing() } {
            self.shell.replace_started = false;
            self.shell.replace_failed = true;
            dirty = true;
        }
        while let Some(action) = self
            .shell
            .hotkeys
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            if !self.shell.replace_started || self.live.locked {
                continue;
            }
            let monitors = self.shell.monitors();
            let m = desktop::cursor()
                .and_then(|pt| monitors.iter().find(|m| m.bounds.contains(pt)))
                .unwrap_or(&monitors[0]);
            self.shell_action(action, *m, tx);
            dirty = true;
        }
        dirty
    }

    pub(super) fn shell_action(&mut self, action: ShellHotkey, m: Monitor, tx: &mut Tx) {
        use ShellHotkey::*;
        if self.live.locked {
            return;
        }
        self.shell.edit_mode = false;
        self.shell.drag = None;
        self.shell.drop_target = None;
        match action {
            ToggleStart | ToggleSearch => {
                let search = action == ToggleSearch;
                let close = if search {
                    self.shell.open.is_some()
                        && tx.focused() == Some("search")
                        && (self.searching() || self.shell.search_requested)
                } else {
                    self.shell.open == Some(m.id)
                };
                self.shell.dismiss();
                if close {
                    self.shell.hide_start();
                    if self.shell.reset_search_pending && self.shell.start_closed() {
                        self.reset_search(tx);
                    }
                } else {
                    if self.shell.reset_search_pending {
                        self.reset_search(tx);
                    }
                    let id = if search {
                        self.shell.open.unwrap_or(m.id)
                    } else {
                        m.id
                    };
                    self.shell
                        .position_start(id, self.prefs.window_size(), self.prefs.show_phone);
                    self.shell.search_requested = search;
                    tx.focus("search", false);
                }
            }
            ToggleNotifications => {
                let x = m.bounds.width() as f32 * 96. / m.dpi.max(1) as f32 - 24.;
                self.show_surface(m.id, String::new(), x, Surface::Notifications, tx);
            }
            ActivateSlot(index) => {
                if let Some(g) = self.groups(m.id).get(index) {
                    self.shell.hide_start();
                    if let Some(w) = g
                        .windows
                        .iter()
                        .find(|w| w.is_foreground)
                        .or(g.windows.first())
                    {
                        self.window_action(w, i32::from(w.is_foreground && !w.is_minimized));
                    } else {
                        self.new_instance(g)
                    }
                }
            }
        }
        tx.instant();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ShellHotkey::*;
    impl Keys {
        fn key(&mut self, vk: u32, down: bool) -> Decision {
            self.event(vk, down, false, false)
        }
    }
    #[test]
    fn solo_win_masks_once_on_release() {
        for win in [0x5b, 0x5c] {
            let mut k = Keys::default();
            assert_eq!(k.key(win, true), Decision::default());
            assert_eq!(k.key(win, true), Decision::default());
            assert_eq!(
                k.key(win, false),
                Decision {
                    action: Some(ToggleStart),
                    mask: true,
                    swallow: false
                }
            );
            assert_eq!(k.key(win, false), Decision::default());
        }
    }
    #[test]
    fn reserved_chords_swallow_repeats_and_release_even_after_win() {
        for (vk, action) in [(0x53, ToggleSearch), (0x4e, ToggleNotifications)]
            .into_iter()
            .chain((0..9).map(|i| (0x31 + i, ActivateSlot(i as usize))))
        {
            let mut k = Keys::default();
            k.key(0x5b, true);
            assert_eq!(
                k.key(vk, true),
                Decision {
                    action: Some(action),
                    mask: true,
                    swallow: true
                }
            );
            assert_eq!(
                k.key(vk, true),
                Decision {
                    swallow: true,
                    ..Default::default()
                }
            );
            assert_eq!(k.key(0x5b, false), Decision::default());
            assert!(k.key(vk, false).swallow);
            assert_eq!(k.key(vk, true), Decision::default());
        }
    }
    #[test]
    fn unrelated_keys_and_modifiers_pass() {
        for vk in [
            0x45, 0x44, 0x4c, 0x52, 9, 0x41, 0x56, 0x58, 0x20, 0x25, 0x26, 0x27, 0x28, 0x1b, 0x10,
            0x11, 0x12, 0x5c, 0x30,
        ] {
            let mut k = Keys::default();
            for (key, down) in [(0x5b, true), (vk, true), (vk, false), (0x5b, false)] {
                assert_eq!(k.key(key, down), Decision::default());
            }
        }
    }
    #[test]
    fn modified_search_notifications_and_digits_stay_native() {
        for modifier in [0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5] {
            for vk in [0x53, 0x4e, 0x31, 0x25] {
                for (a, b) in [(0x5b, modifier), (modifier, 0x5b)] {
                    let mut k = Keys::default();
                    for (key, down) in [
                        (a, true),
                        (b, true),
                        (vk, true),
                        (vk, false),
                        (b, false),
                        (a, false),
                    ] {
                        assert_eq!(k.key(key, down), Decision::default());
                    }
                }
            }
        }
    }
    #[test]
    fn injected_input_and_overlapping_win_are_safe() {
        let mut k = Keys::default();
        k.key(0x5c, true);
        for vk in [0x53, 0x5c, 0xff] {
            assert_eq!(k.event(vk, false, true, false), Decision::default());
        }
        assert_eq!(k.key(0x5c, false).action, Some(ToggleStart));
        k.key(0x5b, true);
        k.key(0x5c, true);
        assert_eq!(k.key(0x5b, false), Decision::default());
        assert_eq!(k.key(0x5c, false), Decision::default());
    }
}
