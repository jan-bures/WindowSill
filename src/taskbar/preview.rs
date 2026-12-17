use super::*;

pub const CARD_WIDTH: f32 = 216.;
const PAD: f32 = 8.;

pub struct Card {
    pub index: usize,
    pub left: f32,
    pub thumb: Rect,
}

pub struct Layout {
    pub cards: Vec<Card>,
    pub clip: Rect,
    pub offset: f32,
    pub max: f32,
    pub radius: i32,
}

// Round both edges in popup coordinates, including partially visible cards.
// The host clips after fitting so scrolling never stretches a thumbnail.
pub fn preview_slot_rects(width: f32, dpi: u32, count: usize, scroll: f32) -> Layout {
    let scale = dpi.max(1) as f32 / 96.;
    let px = |x: f32| (x * scale).round() as i32;
    let viewport = (width - 2. * PAD).max(0.);
    let max = (count as f32 * CARD_WIDTH - viewport).max(0.);
    let offset = scroll.clamp(0., max);
    let clip = Rect {
        x: px(PAD),
        y: px(36.),
        right: px(width - PAD),
        bottom: px(156.),
    };
    let first = (offset / CARD_WIDTH).floor() as usize;
    let end = (((offset + viewport) / CARD_WIDTH).ceil() as usize).min(count);
    let cards = (first..end)
        .map(|index| {
            let left = index as f32 * CARD_WIDTH - offset;
            let thumb = Rect {
                x: px(left + 2. * PAD),
                right: px(left + CARD_WIDTH),
                ..clip
            };
            Card { index, left, thumb }
        })
        .collect();
    Layout {
        cards,
        clip,
        offset,
        max,
        radius: px(6.),
    }
}

pub enum Preview<'a> {
    Live,
    Synthetic(&'a Pixels),
    Fallback(&'static str),
}

#[repr(C)]
struct Slot {
    src: u64,
    pid: u32,
    rect: Rect,
    clip: Rect,
    radius: i32,
}

unsafe extern "C" {
    fn tb_dwm_preview_sync(
        owner: u64,
        bounds: Rect,
        slots: *const Slot,
        count: usize,
        live: *mut u8,
    ) -> bool;
    fn tb_dwm_preview_clear();
}

pub(super) fn clear() {
    unsafe { tb_dwm_preview_clear() }
}

impl Popup {
    pub fn preview(&self, w: &Window, synthetic: bool) -> Preview<'_> {
        let id = (w.hwnd, w.pid);
        if self.live_dwm.contains(&id) {
            Preview::Live
        } else if synthetic && let Some(im) = self.synthetic.get(&id) {
            Preview::Synthetic(im)
        } else if w.is_minimized {
            Preview::Fallback("Minimized")
        } else {
            Preview::Fallback("Preview unavailable")
        }
    }

    pub(super) fn set_sources(&mut self, group: Option<&Group>, dpi: u32) -> bool {
        self.dpi = dpi;
        self.sources.clear();
        if let Some(g) = group {
            self.sources
                .extend(g.windows.iter().map(|w| (w.hwnd, w.pid)));
        }
        !self.sources.is_empty()
    }

    fn sync(&mut self) -> HashSet<WindowId> {
        let width = self.bounds.width() as f32 * 96. / self.dpi as f32;
        let layout = preview_slot_rects(width, self.dpi, self.sources.len(), self.scroll_x);
        self.scroll_x = layout.offset;
        self.refresh = Some(Instant::now());
        let slots: Vec<_> = layout
            .cards
            .iter()
            .filter_map(|card| {
                let (src, pid) = self.sources[card.index];
                let rect = card.thumb;
                (rect.right > layout.clip.x && rect.x < layout.clip.right).then_some(Slot {
                    src,
                    pid,
                    rect,
                    clip: layout.clip,
                    radius: layout.radius,
                })
            })
            .collect();
        let mut live = vec![0; slots.len()];
        // Always borrow the current Rune window's HWND inside its lifetime.
        let ok = self.handle.as_ref().is_some_and(|handle| {
            handle
                .with_raw_handle(|raw| {
                    let rune::raw_window_handle::RawWindowHandle::Win32(win) = raw.as_raw() else {
                        return false;
                    };
                    unsafe {
                        tb_dwm_preview_sync(
                            win.hwnd.get() as u64,
                            self.bounds,
                            slots.as_ptr(),
                            slots.len(),
                            live.as_mut_ptr(),
                        )
                    }
                })
                .unwrap_or(false)
        });
        if !ok {
            clear();
            return HashSet::new();
        }
        slots
            .into_iter()
            .zip(live)
            .filter_map(|(slot, flag)| (flag != 0).then_some((slot.src, slot.pid)))
            .collect()
    }
}

impl State {
    pub(super) fn sync_dwm_preview(&mut self) -> bool {
        if !self.interactive_bar() || self.shell.motion.entrance().0 > 0. {
            return false;
        }
        let Some(p) = self
            .shell
            .popup
            .as_mut()
            .filter(|p| p.kind == Surface::Preview)
        else {
            return false;
        };
        let live = p.sync();
        let changed = p.live_dwm != live;
        p.live_dwm = live;
        changed
    }

    pub fn scroll_preview(&mut self, delta: f32, max: f32, tx: &mut Tx) {
        if let Some(p) = self
            .shell
            .popup
            .as_mut()
            .filter(|p| p.kind == Surface::Preview)
        {
            p.scroll_x = (p.scroll_x + delta).clamp(0., max);
            self.sync_dwm_preview();
            tx.instant();
        }
    }
}

#[test]
fn disabled_native_host_ignores_requests() {
    unsafe extern "C" {
        fn tb_interactive() -> bool;
    }
    let slot = Slot {
        src: 1,
        pid: 1,
        rect: Rect::default(),
        clip: Rect::default(),
        radius: 6,
    };
    let mut sentinel = 99;
    unsafe {
        assert!(!tb_interactive());
        assert!(!tb_dwm_preview_sync(
            1,
            Rect::default(),
            &slot,
            1,
            &mut sentinel
        ));
        tb_dwm_preview_clear();
    }
    assert_eq!(sentinel, 99);
}
