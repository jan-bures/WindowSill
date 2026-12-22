use super::*;

unsafe extern "C" {
    fn tb_native_flyout_state(kind: i32, current: u64, rect: *mut Rect, foreground: bool) -> u64;
    fn tb_clip_native_notifications(
        hwnd: u64,
        monitor_right: i32,
        bar_top: i32,
        work_top: i32,
        dpi: i32,
        visible_rect: *mut Rect,
    ) -> bool;
    fn tb_restore_native_notifications();
    fn tb_tray_lease(token: u64, keep: bool) -> bool;
    pub(super) fn tb_input_focus() -> u64;
    fn tb_input_state(before: u64, current: u64, rect: *mut Rect) -> u64;
    fn tb_flyout_buttons() -> i32;
    fn tb_dismiss_native_flyout(kind: i32, hwnd: u64, retry: bool);
}

fn native_kind(kind: Surface) -> i32 {
    match kind {
        Surface::QuickSettings => 1,
        Surface::Notifications => 2,
        _ => 0,
    }
}

const POLL: Duration = Duration::from_millis(25);
const DEBOUNCE: Duration = Duration::from_millis(180);
fn fallback_due(opening: bool, cancelled: bool, elapsed: Duration) -> bool {
    opening && !cancelled && elapsed >= Duration::from_millis(1500)
}

#[test]
fn native_discovery_falls_back_only_for_an_unfulfilled_request() {
    let timeout = Duration::from_millis(1500);
    assert!(!fallback_due(
        true,
        false,
        timeout - Duration::from_millis(1)
    ));
    assert!(fallback_due(true, false, timeout));
    assert!(!fallback_due(true, true, timeout));
    assert!(!fallback_due(false, false, timeout));
}

pub(super) struct Lease(pub u64);
impl Drop for Lease {
    fn drop(&mut self) {
        if self.0 > 1 && !cfg!(test) {
            unsafe {
                tb_tray_lease(self.0, false);
            }
        }
    }
}
#[test]
fn reveal_expires_and_stale_release_cannot_touch_a_new_session() {
    unsafe extern "C" {
        fn tb_lease_valid(token: u64, current: u64, now: u64, until: u64) -> bool;
    }
    unsafe {
        assert!(!tb_lease_valid(1, 1, 0, 1500));
        assert!(tb_lease_valid(2, 2, 1499, 1500));
        assert!(!tb_lease_valid(2, 2, 1500, 1500));
        assert!(!tb_lease_valid(2, 3, 200, 1500));
    }
}
pub(super) struct Watch {
    lease: Lease,
    before: u64,
    kind: Surface,
    pub(super) monitor: u64,
    button: Rect,
    hwnd: u64,
    since: Instant,
    next: Instant,
    buttons: i32,
    cancel_on_visible: bool,
    x: f32,
    serial: u64,
}

fn point_outside_flyout(pt: [i32; 2], rect: Rect, button: Rect) -> bool {
    !rect.contains(pt) && !button.contains(pt)
}
fn outside_press(
    previous: i32,
    buttons: i32,
    elapsed: Duration,
    pt: [i32; 2],
    rect: Rect,
    button: Rect,
) -> bool {
    let pressed = buttons & !previous;
    elapsed >= DEBOUNCE
        && pressed != 0
        && point_outside_flyout(
            pt,
            rect,
            if pressed & 2 != 0 {
                Rect::default()
            } else {
                button
            },
        )
}

impl Shell {
    fn native_highlight(&mut self, kind: Surface, open: bool) {
        self.right.native_quick_open = open && kind == Surface::QuickSettings;
        self.right.native_overflow_open = open && kind == Surface::Overflow;
        self.right.native_notifications_open = open && kind == Surface::Notifications;
    }
    fn close_native(&mut self, kind: Surface, hwnd: u64) {
        self.native_highlight(kind, false);
        if kind == Surface::Notifications && !cfg!(test) {
            self.right.refresh_on_open(Surface::Notifications);
        }
        if kind == Surface::Keyboard || hwnd == 0 || cfg!(test) {
            if kind == Surface::Notifications && !cfg!(test) {
                unsafe { tb_restore_native_notifications() };
            }
            return;
        }
        let native = native_kind(kind);
        unsafe {
            tb_dismiss_native_flyout(native, hwnd, false);
        }
        // Give Escape and Windows light-dismiss time to finish. Revalidate
        // this exact HWND before a fallback toggle. UIA stays off the UI thread.
        let token = self.dismiss_generation.clone();
        let generation = token.load(std::sync::atomic::Ordering::Relaxed);
        std::thread::spawn(move || {
            std::thread::sleep(DEBOUNCE);
            if token.load(std::sync::atomic::Ordering::Relaxed) == generation {
                unsafe {
                    tb_dismiss_native_flyout(native, hwnd, true);
                }
            }
        });
    }
    pub(super) fn toggle_native(&mut self, id: u64, kind: Surface) -> bool {
        if cfg!(test) {
            return false;
        }
        if let Some(mut w) = self.native_watch.take() {
            if w.kind == kind && w.hwnd == 0 && kind != Surface::Keyboard {
                w.cancel_on_visible = !w.cancel_on_visible;
                self.native_watch = Some(w);
                return true;
            }
            self.close_native(w.kind, w.hwnd);
            self.sync_active_monitors();
            if w.kind == kind {
                return true;
            }
        }
        // The shell can light-dismiss on button down before Rune gets release.
        if self.native_blur.take().is_some_and(|(k, m, at)| {
            k == kind && m == id && at.elapsed() < Duration::from_millis(400)
        }) {
            return true;
        }
        if kind == Surface::Keyboard {
            return false;
        }
        let mut r = Rect::default();
        let hwnd = unsafe { tb_native_flyout_state(native_kind(kind), 0, &mut r, false) };
        if hwnd != 0 {
            self.close_native(kind, hwnd);
            return true;
        }
        self.dismiss_generation
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        false
    }
    pub(super) fn watch_native(
        &mut self,
        kind: Surface,
        id: u64,
        x: f32,
        width: f32,
        lease: Lease,
        before: u64,
        tx: &mut Tx,
    ) {
        if cfg!(test) {
            return;
        }
        let button = desktop::placement(id).map_or_else(Rect::default, |(m, bar)| Rect {
            x: bar.x + m.px(x - width / 2.),
            right: bar.x + m.px(x + width / 2.),
            y: bar.y + m.px(7.),
            bottom: bar.y + m.px(45.),
        });
        if kind == Surface::Notifications {
            self.right.refresh_on_open(Surface::Notifications);
        }
        let now = Instant::now();
        self.native_watch = Some(Watch {
            lease,
            before,
            kind,
            monitor: id,
            button,
            hwnd: 0,
            since: now,
            next: now,
            buttons: 0,
            cancel_on_visible: false,
            x,
            serial: self.serial,
        });
        self.sync_active_monitors();
        self.poll_native(tx);
        tx.instant();
    }
    pub(super) fn poll_native(&mut self, tx: &mut Tx) -> bool {
        let Some(mut w) = self.native_watch.take() else {
            return false;
        };
        if cfg!(test) {
            return false;
        }
        let now = Instant::now();
        if now < w.next {
            tx.wake_after(w.next - now);
            self.native_watch = Some(w);
            return false;
        }
        let mut rect = Rect::default();
        let opening = w.hwnd == 0;
        let keyboard = w.kind == Surface::Keyboard;
        let hwnd = unsafe {
            if keyboard {
                tb_input_state(w.before, w.hwnd, &mut rect)
            } else {
                tb_native_flyout_state(
                    native_kind(w.kind),
                    w.hwnd,
                    &mut rect,
                    opening && !w.cancel_on_visible,
                )
            }
        };
        if hwnd == 0 {
            // A non-activating keyboard picker can light-dismiss before discovery.
            if !opening
                || (keyboard && now - w.since >= DEBOUNCE && unsafe { tb_flyout_buttons() != 0 })
                || w.since.elapsed() >= Duration::from_millis(1500)
            {
                if w.kind == Surface::Notifications {
                    unsafe { tb_restore_native_notifications() };
                    self.right.refresh_on_open(Surface::Notifications);
                }
                if !opening && desktop::cursor().is_some_and(|pt| w.button.contains(pt)) {
                    self.native_blur = Some((w.kind, w.monitor, now));
                }
                self.native_highlight(w.kind, false);
                // An invoked input switcher may never take foreground.
                // Do not open a second picker over a light-dismissed one.
                if !keyboard && fallback_due(opening, w.cancel_on_visible, now - w.since) {
                    self.native_fallback = Some((w.kind, w.monitor, w.x, w.serial));
                }
                self.sync_active_monitors();
                return !opening;
            }
        } else {
            if w.kind == Surface::Notifications
                && let Some((m, bar)) = desktop::placement(w.monitor)
            {
                let mut clipped = rect;
                if unsafe {
                    tb_clip_native_notifications(
                        hwnd,
                        m.bounds.right,
                        bar.y,
                        m.work.y,
                        m.dpi as i32,
                        &mut clipped,
                    )
                } {
                    rect = clipped;
                }
            }
            if w.lease.0 > 1 && !unsafe { tb_tray_lease(w.lease.0, true) } {
                self.native_highlight(w.kind, false);
                self.sync_active_monitors();
                return true;
            }
            if w.cancel_on_visible {
                self.close_native(w.kind, hwnd);
                self.sync_active_monitors();
                return true;
            }
            let buttons = unsafe { tb_flyout_buttons() };
            if opening {
                w.since = now;
                w.hwnd = hwnd;
                self.native_highlight(w.kind, true);
            } else if buttons & !w.buttons != 0
                && desktop::cursor().is_some_and(|pt| {
                    outside_press(w.buttons, buttons, now - w.since, pt, rect, w.button)
                })
            {
                self.close_native(w.kind, hwnd);
                self.sync_active_monitors();
                return true;
            }
            w.buttons = buttons;
        }
        w.next = now + POLL;
        self.native_watch = Some(w);
        tx.wake_after(POLL);
        opening && hwnd != 0
    }
}

#[test]
fn outside_clicks_respect_monitor_coordinates_button_and_debounce() {
    let rect = Rect {
        x: -400,
        right: -20,
        y: 80,
        bottom: 500,
    };
    let button = Rect {
        x: -180,
        right: -120,
        y: 510,
        bottom: 548,
    };
    assert!(!point_outside_flyout([-400, 80], rect, button));
    assert!(!point_outside_flyout([-121, 547], rect, button));
    assert!(point_outside_flyout([-20, 500], rect, button));
    assert!(outside_press(0, 1, DEBOUNCE, [0, 0], rect, button));
    assert!(outside_press(1, 3, DEBOUNCE, [30, 700], rect, button));
    assert!(!outside_press(1, 1, DEBOUNCE, [30, 700], rect, button));
    assert!(!outside_press(
        0,
        1,
        Duration::from_millis(179),
        [30, 700],
        rect,
        button
    ));
    assert!(!outside_press(0, 1, DEBOUNCE, [-150, 520], rect, button));
    assert!(outside_press(0, 2, DEBOUNCE, [-150, 520], rect, button));
}
