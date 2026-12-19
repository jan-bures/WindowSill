use super::*;

pub const CARD_WIDTH: f32 = 216.;
const PAD: f32 = 8.;
const CARDS_HEIGHT: f32 = 164.;
pub const PEEK_DELAY: Duration = Duration::from_millis(300);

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

#[derive(Clone)]
pub struct SnapGroup {
    pub monitor_bounds: Rect,
    pub work: Rect,
    pub windows: Vec<Window>,
}

#[derive(Clone)]
pub enum PreviewCard {
    Window(Window),
    Group(SnapGroup),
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

pub fn hovered_preview_card(
    bounds: Rect,
    dpi: u32,
    count: usize,
    scroll: f32,
    cursor: [i32; 2],
) -> Option<usize> {
    if count == 0 || !bounds.contains(cursor) {
        return None;
    }
    let scale = dpi.max(1) as f32 / 96.;
    let width = bounds.width() as f32 / scale;
    let layout = preview_slot_rects(width, dpi, count, scroll);
    let lx = cursor[0] - bounds.x;
    let ly = cursor[1] - bounds.y;
    let cards_h = (CARDS_HEIGHT * scale).round() as i32;
    if ly < 0 || ly >= cards_h || lx < layout.clip.x || lx >= layout.clip.right {
        return None;
    }
    let pad_px = (PAD * scale).round() as i32;
    let card_w_px = (CARD_WIDTH * scale).round() as i32;
    layout.cards.iter().find_map(|card| {
        let left = pad_px + (card.left * scale).round() as i32;
        (lx >= left && lx < left + card_w_px).then_some(card.index)
    })
}

fn rect_intersection(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = a.right.min(b.right);
    let bottom = a.bottom.min(b.bottom);
    if right > x && bottom > y {
        Rect {
            x,
            y,
            right,
            bottom,
        }
    } else {
        Rect::default()
    }
}

fn rect_area(r: Rect) -> i64 {
    i64::from(r.width().max(0)) * i64::from(r.height().max(0))
}

fn overlap_ratio(a: Rect, b: Rect) -> f32 {
    let min_area = rect_area(a).min(rect_area(b));
    if min_area <= 0 {
        return 0.;
    }
    rect_area(rect_intersection(a, b)) as f32 / min_area as f32
}

fn is_snapped_tile(w: &Window, m: &Monitor) -> bool {
    if w.monitor_id != m.id || w.is_maximized {
        return false;
    }
    let work = m.work;
    let work_w = work.width();
    let work_h = work.height();
    let work_area = rect_area(work);
    if work_w <= 0 || work_h <= 0 || work_area <= 0 {
        return false;
    }
    let f = w.frame;
    let area = rect_area(f);
    if area <= 0 {
        return false;
    }
    let inside = rect_intersection(f, work);
    if (rect_area(inside) as f32 / area as f32) < 0.90 {
        return false;
    }
    if (f.width() as f32) < work_w as f32 * 0.18 || (f.height() as f32) < work_h as f32 * 0.30 {
        return false;
    }
    if (area as f32) >= work_area as f32 * 0.92 {
        return false;
    }
    let tol = (20. * m.dpi.max(96) as f32 / 96.).round() as i32;
    let edges = [
        (f.x - work.x).abs() <= tol,
        (f.right - work.right).abs() <= tol,
        (f.y - work.y).abs() <= tol,
        (f.bottom - work.bottom).abs() <= tol,
    ]
    .into_iter()
    .filter(|&hit| hit)
    .count();
    edges >= 2
}

fn tiles_adjacent(a: Rect, b: Rect, tol: i32) -> bool {
    let v_overlap = (a.bottom.min(b.bottom) - a.y.max(b.y)).max(0);
    let h_overlap = (a.right.min(b.right) - a.x.max(b.x)).max(0);
    let min_h = a.height().min(b.height()).max(1);
    let min_w = a.width().min(b.width()).max(1);
    let touch_x = ((a.right - b.x).abs() <= tol || (b.right - a.x).abs() <= tol)
        && (v_overlap as f32 >= min_h as f32 * 0.4);
    let touch_y = ((a.bottom - b.y).abs() <= tol || (b.bottom - a.y).abs() <= tol)
        && (h_overlap as f32 >= min_w as f32 * 0.4);
    touch_x || touch_y
}

pub fn snap_groups_for(
    group: &Group,
    all_windows: &[Window],
    monitors: &[Monitor],
) -> Vec<SnapGroup> {
    let mut out = Vec::new();
    let mut seen_sets: Vec<Vec<u64>> = Vec::new();
    for seed in &group.windows {
        let Some(m) = monitors
            .iter()
            .find(|m| m.id == seed.monitor_id && m.work.width() > 0 && m.work.height() > 0)
        else {
            continue;
        };
        if !is_snapped_tile(seed, m) {
            continue;
        }
        let tol = (24. * m.dpi.max(96) as f32 / 96.).round() as i32;
        let seed_z = all_windows
            .iter()
            .position(|w| w.hwnd == seed.hwnd && w.pid == seed.pid)
            .unwrap_or(0);
        let mut candidates: Vec<(usize, &Window)> = all_windows
            .iter()
            .enumerate()
            .filter(|(_, w)| !(w.hwnd == seed.hwnd && w.pid == seed.pid) && is_snapped_tile(w, m))
            .collect();
        candidates.sort_by_key(|(z, w)| (w.is_minimized != seed.is_minimized, z.abs_diff(seed_z)));

        let mut members = vec![seed.clone()];
        for (_, cand) in candidates {
            if members.len() >= 4 {
                break;
            }
            if members
                .iter()
                .any(|e| overlap_ratio(e.frame, cand.frame) > 0.06)
            {
                continue;
            }
            members.push(cand.clone());
        }
        if members.len() < 2 {
            continue;
        }
        let work_area = rect_area(m.work) as f32;
        let covered: i64 = members
            .iter()
            .map(|w| rect_area(rect_intersection(w.frame, m.work)))
            .sum();
        if (covered as f32) < work_area * 0.85 {
            continue;
        }
        let all_adjacent = members.iter().enumerate().all(|(i, a)| {
            members
                .iter()
                .enumerate()
                .any(|(j, b)| i != j && tiles_adjacent(a.frame, b.frame, tol))
        });
        if !all_adjacent {
            continue;
        }
        let mut key: Vec<u64> = members.iter().map(|w| w.hwnd).collect();
        key.sort_unstable();
        if seen_sets.contains(&key) {
            continue;
        }
        seen_sets.push(key);
        members.sort_by_key(|w| (w.frame.x / 32, w.frame.y / 32, w.hwnd));
        out.push(SnapGroup {
            monitor_bounds: if m.bounds.width() > 0 && m.bounds.height() > 0 {
                m.bounds
            } else {
                m.work
            },
            work: m.work,
            windows: members,
        });
    }
    out
}

pub fn preview_cards(
    group: &Group,
    all_windows: &[Window],
    monitors: &[Monitor],
) -> Vec<PreviewCard> {
    let mut cards: Vec<PreviewCard> = group
        .windows
        .iter()
        .cloned()
        .map(PreviewCard::Window)
        .collect();
    for sg in snap_groups_for(group, all_windows, monitors) {
        cards.push(PreviewCard::Group(sg));
    }
    cards
}

pub fn map_snap_tile(frame: Rect, work: Rect, thumb: Rect, inset: i32, gap: i32) -> Rect {
    let ww = work.width().max(1) as f32;
    let wh = work.height().max(1) as f32;
    let inner = Rect {
        x: thumb.x + inset,
        y: thumb.y + inset,
        right: (thumb.right - inset).max(thumb.x + inset + 1),
        bottom: (thumb.bottom - inset).max(thumb.y + inset + 1),
    };
    let iw = inner.width() as f32;
    let ih = inner.height() as f32;
    let fx0 = ((frame.x - work.x) as f32 / ww).clamp(0., 1.);
    let fx1 = ((frame.right - work.x) as f32 / ww).clamp(0., 1.);
    let fy0 = ((frame.y - work.y) as f32 / wh).clamp(0., 1.);
    let fy1 = ((frame.bottom - work.y) as f32 / wh).clamp(0., 1.);
    let half_gap = (gap / 2).max(0);
    let mut x = inner.x + (fx0 * iw).round() as i32;
    let mut right = inner.x + (fx1 * iw).round() as i32;
    let mut y = inner.y + (fy0 * ih).round() as i32;
    let mut bottom = inner.y + (fy1 * ih).round() as i32;
    if fx0 > 0.02 {
        x += half_gap;
    }
    if fx1 < 0.98 {
        right -= half_gap;
    }
    if fy0 > 0.02 {
        y += half_gap;
    }
    if fy1 < 0.98 {
        bottom -= half_gap;
    }
    Rect {
        x,
        y,
        right: right.max(x + 1),
        bottom: bottom.max(y + 1),
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct PeekState {
    pub hovered: Option<(usize, Instant)>,
    pub active: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeekAction {
    Idle,
    Wait(Duration),
    Activate(usize),
    Clear,
}

impl PeekState {
    pub fn step(&mut self, hovered: Option<usize>, now: Instant) -> PeekAction {
        let Some(index) = hovered else {
            self.hovered = None;
            return if self.active.take().is_some() {
                PeekAction::Clear
            } else {
                PeekAction::Idle
            };
        };
        if self.active == Some(index) {
            self.hovered = Some((index, now));
            return PeekAction::Idle;
        }
        if self.active.is_some() {
            // Once live preview is active, switching to a sibling card is instant.
            self.hovered = Some((index, now));
            self.active = Some(index);
            return PeekAction::Activate(index);
        }
        match self.hovered {
            Some((prev, since)) if prev == index => {
                let elapsed = now.saturating_duration_since(since);
                if elapsed >= PEEK_DELAY {
                    self.active = Some(index);
                    PeekAction::Activate(index)
                } else {
                    PeekAction::Wait(PEEK_DELAY - elapsed)
                }
            }
            _ => {
                self.hovered = Some((index, now));
                PeekAction::Wait(PEEK_DELAY)
            }
        }
    }

    pub fn reset(&mut self) {
        self.hovered = None;
        self.active = None;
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
    id: u32,
    rect: Rect,
    clip: Rect,
    radius: i32,
}

#[repr(C)]
struct PeekTarget {
    src: u64,
    pid: u32,
    rect: Rect,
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
    fn tb_dwm_peek_window(owner: u64, src: u64, pid: u32) -> bool;
    fn tb_dwm_peek_group(
        owner: u64,
        monitor_bounds: Rect,
        targets: *const PeekTarget,
        count: usize,
    ) -> bool;
    fn tb_dwm_peek_clear();
}

pub(super) fn clear() {
    unsafe { tb_dwm_preview_clear() }
}

pub(super) fn clear_peek() {
    unsafe { tb_dwm_peek_clear() }
}

pub fn slot_id(card_index: usize, sub_index: usize) -> u32 {
    ((card_index as u32) << 4) | (sub_index as u32 & 0x0f)
}

impl Popup {
    pub fn preview_slot(
        &self,
        card_index: usize,
        sub_index: usize,
        w: &Window,
        synthetic: bool,
    ) -> Preview<'_> {
        let sid = slot_id(card_index, sub_index);
        let id = (w.hwnd, w.pid);
        if self.live_dwm.contains(&(sid, id)) {
            Preview::Live
        } else if synthetic && let Some(im) = self.synthetic.get(&id) {
            Preview::Synthetic(im)
        } else if w.is_minimized {
            Preview::Fallback("Minimized")
        } else {
            Preview::Fallback("Preview unavailable")
        }
    }

    pub(super) fn set_sources(
        &mut self,
        group: Option<&Group>,
        all_windows: &[Window],
        monitors: &[Monitor],
        dpi: u32,
    ) -> bool {
        self.dpi = dpi;
        self.cards = group
            .map(|g| preview_cards(g, all_windows, monitors))
            .unwrap_or_default();
        if let Some(active) = self.peek.active
            && active >= self.cards.len()
        {
            self.peek.reset();
            if !cfg!(test) {
                clear_peek();
            }
        }
        !self.cards.is_empty()
    }

    fn raw_hwnd(&self) -> Option<u64> {
        self.handle.as_ref().and_then(|handle| {
            handle
                .with_raw_handle(|raw| match raw.as_raw() {
                    rune::raw_window_handle::RawWindowHandle::Win32(win) => {
                        Some(win.hwnd.get() as u64)
                    }
                    _ => None,
                })
                .ok()
                .flatten()
        })
    }

    fn sync(&mut self) -> HashSet<(u32, WindowId)> {
        let scale = self.dpi.max(1) as f32 / 96.;
        let width = self.bounds.width() as f32 / scale;
        let layout = preview_slot_rects(width, self.dpi, self.cards.len(), self.scroll_x);
        self.scroll_x = layout.offset;
        self.refresh = Some(Instant::now());
        let inset = (4. * scale).round() as i32;
        let gap = (4. * scale).round() as i32;
        let sub_radius = (4. * scale).round().max(2.) as i32;
        let mut slots = Vec::new();
        for card in &layout.cards {
            if card.thumb.right <= layout.clip.x || card.thumb.x >= layout.clip.right {
                continue;
            }
            match &self.cards[card.index] {
                PreviewCard::Window(w) => {
                    slots.push(Slot {
                        src: w.hwnd,
                        pid: w.pid,
                        id: slot_id(card.index, 0),
                        rect: card.thumb,
                        clip: layout.clip,
                        radius: layout.radius,
                    });
                }
                PreviewCard::Group(sg) => {
                    let group_clip = rect_intersection(card.thumb, layout.clip);
                    if group_clip.width() <= 0 || group_clip.height() <= 0 {
                        continue;
                    }
                    for (j, w) in sg.windows.iter().enumerate() {
                        let tile = map_snap_tile(w.frame, sg.work, card.thumb, inset, gap);
                        if tile.right <= group_clip.x || tile.x >= group_clip.right {
                            continue;
                        }
                        slots.push(Slot {
                            src: w.hwnd,
                            pid: w.pid,
                            id: slot_id(card.index, j),
                            rect: tile,
                            clip: group_clip,
                            radius: sub_radius,
                        });
                    }
                }
            }
        }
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
            .filter_map(|(slot, flag)| (flag != 0).then_some((slot.id, (slot.src, slot.pid))))
            .collect()
    }

    fn apply_peek(&mut self, index: usize) -> bool {
        let Some(card) = self.cards.get(index) else {
            clear_peek();
            return false;
        };
        let Some(owner) = self.raw_hwnd() else {
            return false;
        };
        match card {
            PreviewCard::Window(w) => unsafe { tb_dwm_peek_window(owner, w.hwnd, w.pid) },
            PreviewCard::Group(sg) => {
                let targets: Vec<PeekTarget> = sg
                    .windows
                    .iter()
                    .map(|w| PeekTarget {
                        src: w.hwnd,
                        pid: w.pid,
                        rect: w.frame,
                    })
                    .collect();
                unsafe {
                    tb_dwm_peek_group(owner, sg.monitor_bounds, targets.as_ptr(), targets.len())
                }
            }
        }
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

    pub(super) fn sync_preview_peek(&mut self, cursor: Option<[i32; 2]>, tx: &mut Tx) {
        if !self.interactive_bar() || self.shell.motion.entrance().0 > 0. {
            return;
        }
        let Some(p) = self
            .shell
            .popup
            .as_mut()
            .filter(|p| p.kind == Surface::Preview)
        else {
            return;
        };
        let hovered = cursor
            .and_then(|pt| hovered_preview_card(p.bounds, p.dpi, p.cards.len(), p.scroll_x, pt))
            .or_else(|| if cursor.is_none() { p.hover_card } else { None });
        match p.peek.step(hovered, Instant::now()) {
            PeekAction::Idle => {}
            PeekAction::Wait(remaining) => {
                tx.wake_after(remaining.min(Duration::from_millis(60)));
            }
            PeekAction::Activate(index) => {
                if !p.apply_peek(index) {
                    p.peek.active = None;
                }
            }
            PeekAction::Clear => {
                clear_peek();
            }
        }
    }

    pub fn hover_preview_card(&mut self, index: usize, on: bool, tx: &mut Tx) {
        if let Some(p) = self
            .shell
            .popup
            .as_mut()
            .filter(|p| p.kind == Surface::Preview)
        {
            if on {
                p.hover_card = Some(index);
            } else if p.hover_card == Some(index) {
                p.hover_card = None;
            }
        }
        let cursor = if self.interactive_bar() {
            desktop::cursor()
        } else {
            None
        };
        self.sync_preview_peek(cursor, tx);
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
            let cursor = if self.interactive_bar() {
                desktop::cursor()
            } else {
                None
            };
            self.sync_preview_peek(cursor, tx);
            tx.instant();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(id: u64, w: i32, h: i32) -> Monitor {
        Monitor {
            id,
            bounds: Rect {
                x: 0,
                y: 0,
                right: w,
                bottom: h + 48,
            },
            work: Rect {
                x: 0,
                y: 0,
                right: w,
                bottom: h,
            },
            dpi: 96,
            primary: 1,
        }
    }

    fn win(hwnd: u64, exe: &str, frame: Rect) -> Window {
        Window {
            hwnd,
            pid: hwnd as u32,
            title: format!("Win {hwnd}"),
            exe_path: exe.into(),
            monitor_id: 1,
            frame,
            ..Default::default()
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
            id: 0,
            rect: Rect::default(),
            clip: Rect::default(),
            radius: 6,
        };
        let target = PeekTarget {
            src: 1,
            pid: 1,
            rect: Rect::default(),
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
            assert!(!tb_dwm_peek_window(1, 2, 2));
            assert!(!tb_dwm_peek_group(1, Rect::default(), &target, 1));
            tb_dwm_peek_clear();
            tb_dwm_preview_clear();
        }
        assert_eq!(sentinel, 99);
    }

    #[test]
    fn snap_groups_detect_halves_triples_and_reject_floating_windows() {
        let m = mon(1, 1920, 1032);
        let left = win(
            10,
            "edge.exe",
            Rect {
                x: 0,
                y: 0,
                right: 960,
                bottom: 1032,
            },
        );
        let top_right = win(
            11,
            "term.exe",
            Rect {
                x: 960,
                y: 0,
                right: 1920,
                bottom: 516,
            },
        );
        let bottom_right = win(
            12,
            "code.exe",
            Rect {
                x: 960,
                y: 516,
                right: 1920,
                bottom: 1032,
            },
        );
        let floating = win(
            13,
            "notes.exe",
            Rect {
                x: 300,
                y: 120,
                right: 1100,
                bottom: 820,
            },
        );
        let all = vec![
            left.clone(),
            top_right.clone(),
            bottom_right.clone(),
            floating.clone(),
        ];
        let g = Group {
            key: "edge.exe".into(),
            windows: vec![left.clone()],
            ..Default::default()
        };
        let found = snap_groups_for(&g, &all, &[m]);
        assert_eq!(found.len(), 1);
        let hwnds: Vec<u64> = found[0].windows.iter().map(|w| w.hwnd).collect();
        assert_eq!(hwnds, vec![10, 11, 12]);

        let float_group = Group {
            key: "notes.exe".into(),
            windows: vec![floating],
            ..Default::default()
        };
        assert!(snap_groups_for(&float_group, &all, &[m]).is_empty());

        // Deduplicates when two windows of the same app belong to the same snap group.
        let same_app = Group {
            key: "edge.exe".into(),
            windows: vec![left, top_right],
            ..Default::default()
        };
        assert_eq!(snap_groups_for(&same_app, &all, &[m]).len(), 1);
    }

    #[test]
    fn snap_tile_mapping_and_peek_state_machine() {
        let work = Rect {
            x: 0,
            y: 0,
            right: 2000,
            bottom: 1000,
        };
        let thumb = Rect {
            x: 16,
            y: 36,
            right: 216,
            bottom: 156,
        };
        let left = map_snap_tile(
            Rect {
                x: 0,
                y: 0,
                right: 1000,
                bottom: 1000,
            },
            work,
            thumb,
            4,
            4,
        );
        let right = map_snap_tile(
            Rect {
                x: 1000,
                y: 0,
                right: 2000,
                bottom: 1000,
            },
            work,
            thumb,
            4,
            4,
        );
        assert!(left.x == thumb.x + 4 && right.right == thumb.right - 4);
        assert!(left.right < right.x);

        let mut peek = PeekState::default();
        let t0 = Instant::now();
        assert!(matches!(peek.step(Some(0), t0), PeekAction::Wait(_)));
        assert!(matches!(
            peek.step(Some(0), t0 + Duration::from_millis(120)),
            PeekAction::Wait(_)
        ));
        assert_eq!(
            peek.step(Some(0), t0 + Duration::from_millis(310)),
            PeekAction::Activate(0)
        );
        // Switching cards while peek is active is immediate.
        assert_eq!(
            peek.step(Some(1), t0 + Duration::from_millis(320)),
            PeekAction::Activate(1)
        );
        // Leaving clears immediately.
        assert_eq!(
            peek.step(None, t0 + Duration::from_millis(330)),
            PeekAction::Clear
        );
        assert_eq!(
            peek.step(None, t0 + Duration::from_millis(340)),
            PeekAction::Idle
        );
    }
}
