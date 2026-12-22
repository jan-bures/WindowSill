pub mod ai_usage;
pub(crate) mod animation;
mod desktop;
mod hotkeys;
mod native_flyout;
use animation::StartAnim;
mod model;
mod preview;
pub use preview::{
    CARD_WIDTH, PeekState, Preview, PreviewCard, SnapGroup, map_snap_tile, preview_cards,
    preview_slot_rects,
};
pub mod right;
use super::*;
pub use desktop::Jump;
pub use model::*;
use rune::{SharedWindowSpec, WindowHandle, WindowOptions};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Preview,
    AppOverflow,
    Menu,
    Weather,
    Phone,
    AiUsage,
    NowPlaying,
    Settings,
    Overflow,
    QuickSettings,
    Keyboard,
    Calendar,
    Notifications,
}
/// Buttons whose right-click menu belongs to Explorer. The input indicator has
/// none on Windows 11.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NativeMenu {
    Start = 1,
    Network,
    Sound,
    Clock,
}
pub struct Popup {
    pub kind: Surface,
    pub monitor: u64,
    pub key: String,
    pub center: f32,
    pub bounds: Rect,
    pub jumps: Vec<Jump>,
    pub media: i32,
    pub spotify_tile: bool,
    transport: Option<std::sync::mpsc::SyncSender<i32>>,
    anchor: Rect,
    leave: Option<Instant>,
    refresh: Option<Instant>,
    pub scroll_x: f32,
    dpi: u32,
    pub cards: Vec<PreviewCard>,
    live_dwm: HashSet<(u32, WindowId)>,
    peek: PeekState,
    pub(crate) hover_card: Option<usize>,
    pub synthetic: HashMap<WindowId, Pixels>,
    pub prev_foreground: Option<u64>,
    handle: Option<WindowHandle>,
}
impl Popup {
    pub fn new(kind: Surface, monitor: u64, key: String) -> Self {
        Self {
            kind,
            monitor,
            key,
            center: 0.,
            bounds: Default::default(),
            jumps: vec![],
            media: 0,
            spotify_tile: false,
            transport: None,
            anchor: Default::default(),
            leave: None,
            refresh: None,
            scroll_x: 0.,
            dpi: 96,
            cards: Vec::new(),
            live_dwm: HashSet::new(),
            peek: PeekState::default(),
            hover_card: None,
            synthetic: HashMap::new(),
            prev_foreground: None,
            handle: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModuleDrag {
    pub monitor: u64,
    pub module: TaskbarModule,
    pub section: Section,
    pub pill: usize,
    pub slot: Option<usize>,
    pub drag_x: f32,
    pub offset: f32,
}
pub struct TaskDrag {
    pub monitor: u64,
    pub key: String,
    pub from: usize,
    pub target: usize,
    pub dx: f32,
}
impl TaskDrag {
    pub fn new(monitor: u64, key: String, from: usize, dx: f32, pitch: f32, count: usize) -> Self {
        let x = (from as f32 * pitch + dx).clamp(0., count.saturating_sub(1) as f32 * pitch);
        Self {
            monitor,
            key,
            from,
            target: (x / pitch).round() as usize,
            dx: x - from as f32 * pitch,
        }
    }
    pub fn x(&self, pitch: f32) -> f32 {
        self.from as f32 * pitch + self.dx
    }
}
type WindowId = (u64, u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartResizeEdge {
    Top,
    Left,
    Right,
    TopLeft,
    TopRight,
}
#[derive(Clone, Copy, Debug)]
struct StartResize {
    edge: StartResizeEdge,
    origin: [i32; 2],
    start_cols: u16,
    start_height: f32,
}
pub(crate) fn snap_start_resize(
    edge: StartResizeEdge,
    start_cols: u16,
    start_height: f32,
    dx_dip: f32,
    dy_dip: f32,
    show_phone: bool,
    max_w_dip: f32,
    max_h_dip: f32,
) -> (u16, f32) {
    use StartResizeEdge::*;
    let max_h = max_h_dip.max(board::MIN_HEIGHT).floor();
    let height = match edge {
        Top | TopLeft | TopRight => (start_height - dy_dip)
            .clamp(board::MIN_HEIGHT, max_h)
            .round(),
        Left | Right => start_height.clamp(board::MIN_HEIGHT, max_h).round(),
    };
    let signed_dx = match edge {
        Left | TopLeft => Some(-dx_dip),
        Right | TopRight => Some(dx_dip),
        Top => None,
    };
    let cols = if let Some(delta) = signed_dx {
        let phone =
            show_phone && max_w_dip.round() >= board::window_client_width(board::MIN_MEDIUM, true);
        let max_cols = (((max_w_dip - board::window_client_width(0, phone)) / (2. * board::STEP))
            .floor() as i32)
            .max(board::MIN_MEDIUM as i32) as u16;
        let base_w = board::window_client_width(start_cols, phone);
        board::nearest_medium(base_w + 2. * delta, phone).clamp(board::MIN_MEDIUM, max_cols)
    } else {
        start_cols
    };
    (cols, height)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaMarquee {
    Pill(u64),
    Flyout,
}
#[derive(Clone, Debug, PartialEq)]
pub enum TooltipKind {
    AiUsage(Vec<String>),
    PhonePreview(usize),
    Text(Vec<String>),
}
struct PendingTooltip {
    kind: TooltipKind,
    due: Instant,
    anchor: Option<(u64, f32)>,
}
pub struct Tooltip {
    pub kind: TooltipKind,
    pub handle: WindowHandle,
}
#[derive(Default)]
pub struct Shell {
    pub motion: animation::TaskbarMotion,
    pub enabled: bool,
    pub no_replace: bool,
    pub replace_failed: bool,
    replace_started: bool,
    search_requested: bool,
    hotkeys: Option<std::sync::mpsc::Receiver<hotkeys::ShellHotkey>>,
    #[cfg(test)]
    pub(crate) last_window_action: Option<(u64, i32)>,
    /// Draws the acrylic that Windows adds to real windows, for the README images.
    #[cfg(test)]
    pub(crate) showcase_acrylic: bool,
    native_fallback: Option<(Surface, u64, f32, u64)>,
    pub edit_mode: bool,
    pub drop_target: Option<ModuleDrag>,
    pub settings_choice: Option<String>,
    pub settings_drag: Option<(TaskbarModule, TaskbarModule, bool, f32)>,

    clock_tick: Option<(u64, u64)>,
    pub usage: ai_usage::Usage,
    pub seek: Option<(Instant, f32)>,
    native_watch: Option<native_flyout::Watch>,
    native_pending: Option<(u64, u64)>,
    native_blur: Option<(Surface, u64, Instant)>,
    active_bars: Vec<u64>,
    defer_bar_sync: bool,
    dismiss_generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    blurred: Option<(Surface, u64, Instant)>,
    launcher: Option<rune::AppHandle<State>>,
    bars: HashMap<u64, (Monitor, WindowHandle)>,
    tracker: Option<desktop::Tracker>,
    pub windows: Vec<Window>,
    pub order: Vec<String>,
    pub pin_icons: HashMap<String, Pixels>,
    pub pin_names: HashMap<String, String>,
    pub open: Option<u64>,
    pub reset_search_pending: bool,
    start_anim: StartAnim,
    start_resize: Option<StartResize>,
    dock: Rect,
    phone: Option<(Rect, WindowHandle)>,
    pub tooltip: Option<Tooltip>,
    pending_tooltip: Option<PendingTooltip>,
    pub media_marquee: Option<(MediaMarquee, Instant, String)>,
    appearance: Option<(bool, bool)>,

    scale: f32,
    pub slide_y: f32,
    pub start_alpha: Option<f32>,
    pub popup: Option<Popup>,
    pub overflow_preview: Option<Popup>,
    pub clock: [u16; 5],
    pub drag: Option<TaskDrag>,
    pub right: right::Right,
    pub serial: u64,
    pub overflow_serial: u64,
}
impl Shell {
    pub fn monitors(&self) -> Vec<Monitor> {
        let mut monitors: Vec<_> = self.bars.values().map(|(m, _)| *m).collect();
        if monitors.is_empty() {
            monitors.push(Monitor {
                id: 1,
                primary: 1,
                dpi: 96,
                ..Default::default()
            })
        }
        monitors.sort_by_key(|m| (m.primary == 0, m.bounds.x, m.bounds.y, m.id));
        monitors
    }
    pub(super) fn active_bar_monitors(&self) -> Vec<u64> {
        let mut monitors = Vec::new();
        let mut add = |id: u64| {
            if !monitors.contains(&id) {
                monitors.push(id);
            }
        };
        if self.edit_mode {
            for &id in self.bars.keys() {
                add(id);
            }
        }
        if let Some(id) = self.open {
            add(id);
        }
        if let Some(id) = self.start_anim.monitor() {
            add(id);
        }
        if let Some(p) = &self.popup {
            add(p.monitor);
        }
        if let Some(p) = &self.overflow_preview {
            add(p.monitor);
        }
        if let Some(w) = &self.native_watch {
            add(w.monitor);
        }
        if let Some((serial, id)) = self.native_pending
            && (serial == 0 || serial == self.serial)
        {
            add(id);
        }
        monitors.sort_unstable();
        monitors
    }
    pub(super) fn sync_active_monitors(&mut self) {
        if self.defer_bar_sync {
            return;
        }
        let monitors = self.active_bar_monitors();
        if monitors == self.active_bars {
            return;
        }
        self.active_bars = monitors;
        if !cfg!(test) && self.enabled {
            unsafe {
                desktop::tb_set_active_monitors(
                    self.active_bars.as_ptr(),
                    self.active_bars.len(),
                );
            }
        }
    }
    pub fn editing(&mut self, active: bool) {
        let monitor = self.popup.as_ref().map(|p| p.monitor);
        self.defer_bar_sync = true;
        self.edit_mode = active;
        self.native_pending = None;
        self.drop_target = None;
        self.drag = None;
        self.hide_start();
        if active
            && !cfg!(test)
            && self.tracker.is_some()
            && let Some(id) = monitor
        {
            unsafe { desktop::tb_focus_bar(id) }
        }
        self.dismiss();
        self.defer_bar_sync = false;
        self.sync_active_monitors();
    }
    pub fn start(&mut self, wake: rune::Waker, pins: Vec<String>) {
        if self.enabled && !cfg!(test) {
            self.connect_keys(wake.clone());
            self.tracker = Some(desktop::Tracker::spawn(wake, pins));
        }
    }
    pub fn start_closed(&self) -> bool {
        self.open.is_none() && self.start_anim == StartAnim::Closed
    }
    pub fn hide_start(&mut self) {
        self.search_requested = false;
        let Some(id) = self.open.take() else { return };
        self.reset_search_pending = true;
        let animate = !cfg!(test) && self.launcher.is_some() && unsafe { desktop::tb_animate() };
        self.start_anim
            .close(Instant::now(), id, self.dock, animate);
        if matches!(self.start_anim, StartAnim::Closed) {
            self.finish_hide();
        } else if let Some(h) = &self.launcher {
            h.update(|_, tx| tx.wake_after(Duration::from_millis(8)));
        }
    }
    pub fn hide_tooltip(&mut self) {
        self.pending_tooltip = None;
        if let Some(tip) = self.tooltip.take() {
            tip.handle.close();
        }
    }
    fn finish_hide(&mut self) {
        self.reset_search_pending = true;
        self.start_resize = None;
        self.hide_tooltip();
        if let Some((_, phone)) = self.phone.take() {
            phone.close()
        }

        self.slide_y = 0.;
        self.start_alpha = None;
        if let Some(h) = &self.launcher {
            // Rune's Win::hide calls set_visible(false) before resetting DWM cloaking.
            h.hide();
            if !cfg!(test) {
                unsafe {
                    desktop::tb_start_window(std::ptr::null());
                }
            }
        }
        self.sync_active_monitors();
    }
    fn prepare_native_tray(&mut self) {
        // A blur may already have started the closing animation. Finish it
        // before Explorer takes focus so a later hide cannot disturb the tray.
        if self.open.take().is_some() || self.start_anim != StartAnim::Closed {
            self.start_anim = StartAnim::Closed;
            self.finish_hide();
        }
        self.dismiss();
        self.blurred = None;
    }
    fn animate_start(&mut self, tx: &mut Tx) -> bool {
        if !self.start_anim.moving() {
            return false;
        }
        let now = Instant::now();
        if matches!(self.start_anim, StartAnim::Opening { waiting: true, .. }) {
            let start = self.move_cards();
            let phone = self.phone.as_ref();
            if self.start_anim.wait_for_cards(now, || {
                desktop::card_presented(start)
                    && phone.is_none_or(|(_, h)| {
                        h.with_raw_handle(|raw| {
                            matches!(raw.as_raw(), rune::raw_window_handle::RawWindowHandle::Win32(win)
                                if desktop::card_presented(win.hwnd.get() as u64))
                        })
                        .unwrap_or(false)
                    })
            }) {
                tx.wake_after(Duration::from_millis(8));
                return false;
            }
        }
        let (_, dy, alpha) = self.start_anim.step(now);
        if matches!(self.start_anim, StartAnim::Closed) {
            self.finish_hide();
        } else {
            self.start_alpha = Some(alpha);
            self.slide_y = dy / self.scale.max(1.);
            self.move_cards();
        }
        tx.instant();
        if self.start_anim.moving() {
            tx.wake_after(Duration::from_millis(8));
        }
        true
    }
    pub fn active_preview_mut(&mut self) -> Option<&mut Popup> {
        if self.overflow_preview.is_some() {
            self.overflow_preview.as_mut()
        } else {
            self.popup.as_mut().filter(|p| p.kind == Surface::Preview)
        }
    }
    pub fn dismiss_overflow_preview(&mut self) {
        if let Some(p) = self.overflow_preview.take()
            && let Some(h) = p.handle
        {
            if !cfg!(test) {
                preview::clear();
            }
            h.close();
        }
        self.sync_active_monitors();
    }
    pub fn dismiss(&mut self) {
        self.dismiss_overflow_preview();
        self.hide_tooltip();
        self.settings_choice = None;
        self.settings_drag = None;
        self.motion.dismiss();
        if let Some(p) = self.popup.take()
            && let Some(h) = p.handle
        {
            if p.kind == Surface::Preview && !cfg!(test) {
                preview::clear();
            }
            h.close();
        }
        self.right.tray_drop = None;
        self.right.picker = false;
        self.right.hover = None;
        self.right.notice_drag = None;
        self.right.expanded.clear();
        self.right.scrollbar = Default::default();
        self.right.selected = None;
        self.seek = None;
        if self
            .media_marquee
            .as_ref()
            .is_some_and(|(m, _, _)| *m == MediaMarquee::Flyout)
        {
            self.media_marquee = None;
        }
        self.sync_active_monitors();
    }
    pub fn toggle_start(&mut self, id: u64, size: (f32, f32), phone: bool) {
        self.defer_bar_sync = true;
        self.dismiss();
        if self.open == Some(id) {
            self.hide_start();
        } else {
            self.position_start(id, size, phone);
        }
        self.defer_bar_sync = false;
        self.sync_active_monitors();
    }

    pub fn phone_open(&self) -> bool {
        self.phone.is_some()
    }
    fn phone_is_foreground(&self) -> bool {
        if cfg!(test) {
            return false;
        }
        let Some((_, h)) = &self.phone else {
            return false;
        };
        let mut active = false;
        let _ = h.with_raw_handle(|raw| {
            if let rune::raw_window_handle::RawWindowHandle::Win32(win) = raw.as_raw() {
                active = unsafe { desktop::tb_is_foreground(win.hwnd.get() as u64) };
            }
        });
        active
    }
    fn start_is_foreground(&self) -> bool {
        !cfg!(test) && unsafe { desktop::tb_start_is_foreground() }
    }
    fn shifted(&self, mut r: Rect) -> Rect {
        let delta = (self.slide_y * self.scale).round() as i32;
        r.y += delta;
        r.bottom += delta;
        r
    }
    fn move_cards(&self) -> u64 {
        if cfg!(test) || self.launcher.is_none() {
            return 0;
        }
        let start = unsafe { desktop::tb_start_window(&self.shifted(self.dock)) };
        if let Some((r, h)) = &self.phone {
            let r = self.shifted(*r);
            let _ = h.with_raw_handle(|raw| {
                if let rune::raw_window_handle::RawWindowHandle::Win32(win) = raw.as_raw() {
                    let phone = win.hwnd.get() as u64;
                    unsafe {
                        if start != 0 {
                            desktop::tb_attach_companion(start, phone);
                        }
                        desktop::tb_fit_popup(phone, &r);
                    }
                }
            });
        }
        start
    }
    fn anchor_start(&self) {
        let hwnd = self.move_cards();
        if hwnd != 0
            && let Some((dark, on)) = self.appearance
        {
            unsafe {
                desktop::tb_apply_acrylic(hwnd, dark, 2, on);
            }
        }
    }
    pub fn resize_start_live(&mut self, size: (f32, f32), phone: bool) {
        let Some(id) = self.open else { return };
        let Some(h) = &self.launcher else { return };
        let Some((m, bar)) = desktop::placement(id) else {
            return;
        };
        let (r, companion) = m.start_cards(bar, size, phone);
        let inv = 96. / m.dpi as f32;
        self.dock = r;
        self.scale = 1. / inv;
        self.start_anim.open(Instant::now(), id, r, false);
        self.slide_y = 0.;
        self.start_alpha = Some(1.);
        let (dark, on) = self.appearance.unwrap_or_default();
        if let Some(card) = companion {
            if let Some((old_rect, ph)) = &mut self.phone {
                *old_rect = card;
                ph.resize_instant((card.width() as f32 * inv, card.height() as f32 * inv));
            } else {
                self.serial += 1;
                let spec = SharedWindowSpec::new(
                    format!("start-phone-{}", self.serial),
                    "WindowSill Phone Link",
                    (card.width() as f32 * inv, card.height() as f32 * inv),
                    ui::phone_window,
                )
                .options(card_options(self.shifted(card)))
                .open_inactive()
                .on_created(move |h| style_card(&h, dark, on, true))
                .on_focus(|s, on, _| {
                    if !on && !s.shell.start_is_foreground() {
                        s.shell.hide_start()
                    }
                })
                .on_key_capture(|s, e, _| {
                    if e.key == Key::Escape {
                        s.shell.hide_start();
                        true
                    } else {
                        false
                    }
                });
                self.phone = Some((card, h.open_shared_window(spec)));
            }
        } else if let Some((_, old)) = self.phone.take() {
            old.close();
        }
        h.update(move |_, tx| {
            tx.resize_window_instant((r.width() as f32 * inv, r.height() as f32 * inv));
            tx.instant();
        });
        self.move_cards();
    }
    pub fn position_start(&mut self, id: u64, size: (f32, f32), phone: bool) {
        if let Some(h) = self.launcher.clone() {
            let Some((m, bar)) = desktop::placement(id) else {
                return;
            };

            let (r, companion) = m.start_cards(bar, size, phone);
            let scale = 96. / m.dpi as f32;
            self.dock = r;
            self.scale = 1. / scale;
            let now = Instant::now();
            let animate = !cfg!(test) && self.open != Some(id) && unsafe { desktop::tb_animate() };
            let reversing = matches!(self.start_anim, StartAnim::Closing { monitor, .. } if monitor == id);
            self.start_anim.open(now, id, r, animate);
            if animate && !reversing {
                self.start_anim.stage_open(m.bounds.bottom);
            }
            let (_, dy, alpha) = self.start_anim.step(now);
            self.start_alpha = Some(alpha);
            self.slide_y = dy * scale;

            let (dark, on) = self.appearance.unwrap_or_default();
            let at = self.shifted(r);
            h.set_position((at.x, at.y));
            if let Some((_, old)) = self.phone.take() {
                old.close()
            }
            if let Some(card) = companion {
                self.serial += 1;
                let spec = SharedWindowSpec::new(
                    format!("start-phone-{}", self.serial),
                    "WindowSill Phone Link",
                    (card.width() as f32 * scale, card.height() as f32 * scale),
                    ui::phone_window,
                )
                .options(card_options(self.shifted(card)))
                .open_inactive()
                .on_created(move |h| style_card(&h, dark, on, true))
                .on_focus(|s, on, _| {
                    if !on && !s.shell.start_is_foreground() {
                        s.shell.hide_start()
                    }
                })
                .on_key_capture(|s, e, _| {
                    if e.key == Key::Escape {
                        s.shell.hide_start();
                        true
                    } else {
                        false
                    }
                });
                self.phone = Some((card, h.open_shared_window(spec)));
            }

            h.update(move |_, tx| {
                tx.set_color_scheme(scheme(dark));
                if animate {
                    tx.wake_after(Duration::from_millis(8));
                }
                tx.resize_window_instant((r.width() as f32 * scale, r.height() as f32 * scale));
                tx.focus("search", false);
                tx.instant();
            });
            self.open = Some(id);
            self.native_pending = None;
            self.sync_active_monitors();
            h.open();
            // The first open creates the window asynchronously. Reapply the physical
            // bounds once Rune has processed the logical resize and monitor change.
            self.anchor_start();
            h.update(|s, _| {
                if s.shell.open.is_some() {
                    s.shell.anchor_start()
                }
            });
        } else {
            self.open = Some(id);
            self.native_pending = None;
            self.sync_active_monitors();
        }
    }
}

fn scheme(dark: bool) -> rune::ColorScheme {
    if dark {
        rune::ColorScheme::Dark
    } else {
        rune::ColorScheme::Light
    }
}
fn card_options(r: Rect) -> WindowOptions {
    options(r).windows(|w| w.tool_window(true))
}
fn style_card(handle: &WindowHandle, dark: bool, on: bool, no_activate: bool) {
    style_window(handle, dark, on, no_activate, ROUND)
}
/// DWM_WINDOW_CORNER_PREFERENCE: 8 px for flyouts, 4 px for tooltips.
const ROUND: i32 = 2;
const ROUND_SMALL: i32 = 3;
fn style_window(handle: &WindowHandle, dark: bool, on: bool, no_activate: bool, corner: i32) {
    if cfg!(test) {
        return;
    }
    handle.set_color_scheme(scheme(dark));
    let _ = handle.with_raw_handle(|raw| {
        if let rune::raw_window_handle::RawWindowHandle::Win32(win) = raw.as_raw() {
            unsafe {
                desktop::tb_apply_acrylic(win.hwnd.get() as u64, dark, corner, on);
                if no_activate {
                    desktop::tb_no_activate(win.hwnd.get() as u64);
                }
            }
        }
    });
}
fn options(r: Rect) -> WindowOptions {
    WindowOptions::default()
        .min_size((1., 1.))
        .transparent(true)
        .borderless(true)
        .always_on_top(true)
        .resizable(false)
        .position((r.x, r.y))
        .physical_size((r.width() as u32, r.height() as u32))
        .windows(|w| w.tool_window(true))
}
fn bar(m: Monitor, serial: u64, strip_h: f32) -> SharedWindowSpec<State> {
    let rect = m.strip(strip_h);
    SharedWindowSpec::new(
        format!("bar-{}-{serial}", m.id),
        "WindowSill Taskbar",
        (rect.width() as f32 * 96. / m.dpi as f32, strip_h),
        ui::taskbar::view,
    )
    .options(options(rect))
    .open_inactive()
    .on_key_capture(|s, e, _| {
        if s.shell.edit_mode && e.key == Key::Escape {
            s.shell.editing(false);
            true
        } else {
            false
        }
    })
    .on_created(move |handle| {
        let _ = handle.with_raw_handle(|raw| {
            if let rune::raw_window_handle::RawWindowHandle::Win32(win) = raw.as_raw() {
                unsafe { desktop::tb_dock(win.hwnd.get() as u64, m.id) };
            }
        });
    })
}
pub fn cleanup() {
    unsafe { desktop::tb_cleanup() }
}
pub fn run(app: rune::App<State>, strip_h: f32) {
    unsafe {
        desktop::tb_enable();
        desktop::tb_set_strip_height(strip_h as i32);
    }
    let monitors = desktop::monitors();
    if monitors.is_empty() {
        cleanup();
        return;
    }
    let mut app = app
        // Rune still runs setup and polls the windowless host on worker wakes.
        // Defer creating the topmost Start HWND until its first positioned open.
        .windowless()
        .window_options(
            WindowOptions::default()
                .transparent(true)
                .borderless(true)
                .always_on_top(true)
                .resizable(false)
                .windows(|w| w.tool_window(true)),
        )
        .on_focus(|s, on, _| {
            if !on {
                if !s.shell.phone_is_foreground() {
                    s.shell.hide_start()
                }
            } else if s.shell.open.is_some() {
                s.shell.anchor_start()
            }
        })
        .on_key_capture(|s, e, _| {
            if e.key == Key::Escape {
                s.shell.editing(false);
                true
            } else {
                false
            }
        })
        .on_close_request(|s, _| {
            s.shell.hide_start();
            rune::CloseResponse::Defer
        })
        .on_quit(|_, _| cleanup());
    let mut bars = HashMap::new();
    for m in monitors {
        bars.insert(m.id, (m, app.shared_window(bar(m, 0, strip_h))));
    }
    let handle = app.handle();
    app.handle().update(move |s, _| {
        s.shell.launcher = Some(handle);
        s.shell.bars = bars;
    });
    app.run();
    cleanup();
}

impl State {
    pub fn split_start(&self) -> bool {
        self.interactive && !self.private_test && !cfg!(test) && self.shell.enabled
    }
    pub fn drag_start_resize(&mut self, edge: StartResizeEdge, d: &rune::Drag, tx: &mut Tx) {
        if !self.split_start() {
            return;
        }
        let Some(id) = self.shell.open else { return };
        let Some((m, bar)) = desktop::placement(id) else {
            return;
        };
        if d.cancelled() {
            if let Some(drag) = self.shell.start_resize.take() {
                self.prefs.window_cols = Some(drag.start_cols);
                self.prefs.window_height = Some(drag.start_height);
                self.shell
                    .resize_start_live(self.prefs.window_size(), self.prefs.show_phone);
                tx.instant();
            }
            return;
        }
        match d.phase {
            rune::Phase::Down => {
                let Some(origin) = desktop::cursor() else {
                    return;
                };
                self.panel = None;
                self.shell.start_resize = Some(StartResize {
                    edge,
                    origin,
                    start_cols: self.prefs.window_cols.unwrap_or(board::DEFAULT_MEDIUM),
                    start_height: self.prefs.window_height.unwrap_or(board::DEFAULT_HEIGHT),
                });
            }
            rune::Phase::Move => {
                let Some(drag) = self.shell.start_resize else {
                    return;
                };
                let Some(pt) = desktop::cursor() else { return };
                let scale = (m.dpi as f32 / 96.).max(1.);
                let dx = (pt[0] - drag.origin[0]) as f32 / scale;
                let dy = (pt[1] - drag.origin[1]) as f32 / scale;
                let max_w = m.work.width() as f32 / scale + board::FRAME_MARGIN;
                let max_h =
                    (bar.y - m.px(8.) - m.work.y).max(1) as f32 / scale + board::FRAME_MARGIN;
                let (cols, height) = snap_start_resize(
                    drag.edge,
                    drag.start_cols,
                    drag.start_height,
                    dx,
                    dy,
                    self.prefs.show_phone,
                    max_w,
                    max_h,
                );
                let cur_cols = self.prefs.window_cols.unwrap_or(board::DEFAULT_MEDIUM);
                let cur_h = self.prefs.window_height.unwrap_or(board::DEFAULT_HEIGHT);
                if cols != cur_cols || (height - cur_h).abs() >= 0.5 {
                    self.prefs.window_cols = Some(cols);
                    self.prefs.window_height = Some(height);
                    self.shell
                        .resize_start_live(self.prefs.window_size(), self.prefs.show_phone);
                    tx.instant();
                }
            }
            rune::Phase::Up => {
                if self.shell.start_resize.take().is_some() {
                    self.save();
                }
            }
        }
    }
    pub fn acrylic(&self) -> bool {
        self.interactive_bar() && self.shell.appearance.is_some_and(|(_, on)| on)
    }
    pub fn sync_pills(&self, id: u64, rects: &[Rect]) {
        if self.split_start() {
            let click_through = !self.shell.edit_mode && self.shell.drag.is_none();
            unsafe {
                desktop::tb_sync_pills(
                    id,
                    rects.as_ptr(),
                    rects.len(),
                    self.prefs.dark,
                    self.acrylic(),
                    click_through,
                )
            }
        }
    }
    pub fn groups(&self, id: u64) -> Vec<Group> {
        groups(
            &self.apps,
            &self.shell.windows,
            &self.prefs.taskbar,
            &self.shell.order,
            id,
        )
    }
    fn interactive_bar(&self) -> bool {
        self.shell.enabled
            && self.interactive
            && !self.private_test
            && !cfg!(test)
            && !self.live.locked
    }
    pub fn press_task(&mut self, id: u64, key: &str, cold: bool, tx: &mut Tx) {
        if self.interactive_bar() && unsafe { desktop::tb_animate() } {
            self.shell.motion.press(id, key, cold, Instant::now());
            tx.wake_after(Duration::from_millis(8));
        }
    }
    pub fn poll_motion(&mut self, tx: &mut Tx) -> bool {
        if !self.interactive_bar() {
            self.shell.motion = Default::default();
            return false;
        }
        let now = Instant::now();
        let animate = unsafe { desktop::tb_animate() };
        let mut motion = std::mem::take(&mut self.shell.motion);
        let was_active = motion.active();
        let rising = motion.entrance().0 > 0.;
        let count = self.notices().len();
        motion.advance(
            now,
            animate,
            self.prefs.taskbar.size,
            count,
            self.shell.right.badge(count),
        );
        motion.bars.retain(|id, _| self.shell.bars.contains_key(id));
        for (&id, (monitor, _)) in &self.shell.bars {
            let width = desktop::placement(id).map_or(monitor.bounds.width(), |(_, r)| r.width())
                as f32
                * 96.
                / monitor.dpi as f32;
            motion.moving |= ui::taskbar::advance_bar(
                self,
                id,
                width,
                now,
                animate,
                motion.bars.entry(id).or_default(),
            );
        }
        let active = motion.active();
        self.shell.motion = motion;
        if self.shell.media_marquee.as_ref().is_some_and(|(m, _, _)| {
            !animate
                || (*m == MediaMarquee::Flyout
                    && !self
                        .shell
                        .popup
                        .as_ref()
                        .is_some_and(|p| p.kind == Surface::NowPlaying))
        }) {
            self.shell.media_marquee = None;
        }
        let marquee_active = self.shell.media_marquee.is_some();
        if rising && self.shell.motion.entrance().0 == 0. {
            self.sync_dwm_preview();
        }
        if active {
            tx.wake_after(Duration::from_millis(8));
        } else if marquee_active {
            tx.wake_after(Duration::from_millis(16));
        }
        if was_active || active || marquee_active {
            tx.instant();
        }
        was_active || active || marquee_active
    }
    pub fn apply_taskbar_size(&mut self, size: TaskbarSize, tx: &mut Tx) {
        self.prefs.taskbar.size = size;
        self.shell.drag = None;
        self.shell.drop_target = None;
        if self.interactive_bar() {
            let strip_h = size.metrics().strip_h;
            // Native placement completes synchronously. In side-by-side mode
            // the actual work area can be narrower than the monitor.
            unsafe { desktop::tb_set_strip_height(strip_h as i32) };
            for (&id, (_, handle)) in &self.shell.bars {
                if let Some((m, bar)) = desktop::placement(id) {
                    handle.resize_instant((bar.width() as f32 * 96. / m.dpi as f32, strip_h));
                }
            }
            if let Some(id) = self.shell.open {
                self.shell
                    .position_start(id, self.prefs.window_size(), self.prefs.show_phone);
            }
            self.fit_popup();
        }
        self.save();
        tx.instant();
    }
    pub fn over_chevron(&self, id: u64, left: f32, width: f32, fixture: bool) -> bool {
        if !self.interactive_bar() {
            return fixture;
        }
        desktop::placement(id).is_some_and(|(m, bar)| {
            desktop::cursor().is_some_and(|pt| {
                bar.contains(pt) && (m.px(left)..m.px(left + width)).contains(&(pt[0] - bar.x))
            })
        })
    }
    pub fn past_overflow_bottom(&self, fixture: bool) -> bool {
        if !self.interactive_bar() {
            return fixture;
        }
        self.shell.popup.as_ref().is_some_and(|p| {
            p.kind == Surface::Overflow
                && desktop::cursor().is_some_and(|pt| pt[1] >= p.bounds.bottom)
        })
    }
    pub fn status_click(&mut self, id: u64, x: f32, width: f32, kind: Surface, tx: &mut Tx) {
        if self.interactive_bar() {
            if kind == Surface::Keyboard && self.prefs.taskbar.input_switcher_native {
                self.native_tray(id, x, width, kind, tx);
                return;
            }
            if kind == Surface::Overflow && self.prefs.taskbar.systray_native {
                self.native_tray(id, x, width, kind, tx);
                return;
            }
            if kind == Surface::QuickSettings && self.prefs.taskbar.quick_settings_native {
                self.native_tray(id, x, width, kind, tx);
                return;
            }
            if kind == Surface::Notifications && self.prefs.taskbar.notifications_native {
                self.native_tray(id, x, width, kind, tx);
                return;
            }
        }
        self.show_surface(id, String::new(), x, kind, tx);
    }
    pub fn windows_tray(&mut self, id: u64, x: f32, tx: &mut Tx) {
        self.native_tray(id, x, 0., Surface::Overflow, tx)
    }
    fn native_tray(&mut self, id: u64, x: f32, width: f32, kind: Surface, tx: &mut Tx) {
        self.shell.native_pending = Some((0, id));
        self.shell.prepare_native_tray();
        if self.interactive_bar()
            && let Some(handle) = self.shell.launcher.clone()
        {
            if self.shell.toggle_native(id, kind) {
                self.shell.native_pending = None;
                self.shell.sync_active_monitors();
                tx.instant();
                return;
            }
            // UI Automation requires a separate MTA. Ignore a late failure
            // if another surface has already replaced this request.
            self.shell.serial += 1;
            let serial = self.shell.serial;
            self.shell.native_pending = Some((serial, id));
            self.shell.sync_active_monitors();
            let current = move |s: &State| {
                s.interactive_bar()
                    && s.shell.serial == serial
                    && s.shell.open.is_none()
                    && !s.shell.edit_mode
                    && s.shell.bars.contains_key(&id)
            };
            // Queue behind the hide/close requests on Rune's UI thread.
            handle.clone().update(move |s, _| {
                if !current(s) {
                    if s.shell.native_pending == Some((serial, id)) {
                        s.shell.native_pending = None;
                        s.shell.sync_active_monitors();
                    }
                    return;
                }
                std::thread::spawn(move || {
                    let before = if kind == Surface::Keyboard {
                        unsafe { native_flyout::tb_input_focus() }
                    } else {
                        0
                    };
                    let lease = native_flyout::Lease(match kind {
                        Surface::Keyboard => right::native_input(),
                        Surface::QuickSettings => u64::from(desktop::open_native_quick_settings()),
                        Surface::Notifications => u64::from(desktop::open_native_notifications()),
                        _ => desktop::open_native_systray_overflow(),
                    });
                    handle.update(move |s, tx| {
                        if s.shell.native_pending == Some((serial, id)) {
                            s.shell.native_pending = None;
                        }
                        if current(s) {
                            if lease.0 == 0 {
                                s.show_surface(id, String::new(), x, kind, tx)
                            } else {
                                s.shell.watch_native(kind, id, x, width, lease, before, tx);
                            }
                        } else {
                            s.shell.sync_active_monitors();
                        }
                    });
                });
            });
        } else {
            self.shell.native_pending = None;
            self.show_surface(id, String::new(), x, kind, tx);
        }
    }
    /// Right-click on a button that Windows has its own menu for. `fallback` is
    /// the WindowSill menu shown when Explorer does not answer.
    pub fn native_menu(
        &mut self,
        id: u64,
        menu: NativeMenu,
        x: f32,
        fallback: &'static str,
        tx: &mut Tx,
    ) {
        let place = self
            .interactive_bar()
            .then(|| desktop::placement(id).zip(self.shell.launcher.clone()))
            .flatten();
        let Some(((m, bar), handle)) = place.filter(|_| !self.shell.edit_mode) else {
            self.show_surface(id, fallback.into(), x, Surface::Menu, tx);
            return;
        };
        let (center, bottom) = (bar.x + m.px(x), bar.y - m.px(4.));
        self.shell.hide_tooltip();
        self.shell.hide_start();
        self.shell.dismiss();
        self.shell.serial += 1;
        let serial = self.shell.serial;
        // Keeps this bar in front until the menu closes.
        self.shell.native_pending = Some((serial, id));
        self.shell.sync_active_monitors();
        std::thread::spawn(move || {
            let shown = desktop::native_menu(menu, center, bottom);
            handle.update(move |s, tx| {
                if s.shell.native_pending == Some((serial, id)) {
                    s.shell.native_pending = None;
                    s.shell.sync_active_monitors();
                }
                if !shown && s.interactive_bar() && s.shell.serial == serial {
                    s.show_surface(id, fallback.into(), x, Surface::Menu, tx)
                }
            });
        });
        tx.instant();
    }
    fn tooltip_delay(&self) -> Duration {
        if self.shell.tooltip.is_some() {
            Duration::from_millis(60)
        } else {
            Duration::from_millis(420)
        }
    }
    pub fn schedule_text_tooltip(&mut self, text: String, tx: &mut Tx) {
        if !self.split_start()
            || self.shell.edit_mode
            || self.shell.drag.is_some()
            || self.live.locked
        {
            self.shell.hide_tooltip();
            return;
        }
        let lines: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        if lines.is_empty() {
            self.shell.hide_tooltip();
            return;
        }
        let kind = TooltipKind::Text(lines);
        if self.shell.tooltip.as_ref().is_some_and(|t| t.kind == kind) {
            self.shell.pending_tooltip = None;
            return;
        }
        let delay = self.tooltip_delay();
        self.shell.pending_tooltip = Some(PendingTooltip {
            kind,
            due: Instant::now() + delay,
            anchor: None,
        });
        tx.wake_after(delay);
    }
    pub fn clear_tooltip_if(&mut self, text: &str) {
        let lines: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        let kind = TooltipKind::Text(lines);
        if self
            .shell
            .pending_tooltip
            .as_ref()
            .is_some_and(|p| p.kind == kind)
        {
            self.shell.pending_tooltip = None;
        }
        if self.shell.tooltip.as_ref().is_some_and(|t| t.kind == kind) {
            self.shell.hide_tooltip();
        }
    }
    pub fn schedule_ai_tooltip(&mut self, id: u64, center: f32, lines: Vec<String>, tx: &mut Tx) {
        if !self.split_start()
            || self.shell.edit_mode
            || self.shell.drag.is_some()
            || self.live.locked
            || self.shell.popup.is_some()
            || lines.is_empty()
        {
            self.shell.hide_tooltip();
            return;
        }
        let kind = TooltipKind::AiUsage(lines);
        if self.shell.tooltip.as_ref().is_some_and(|t| t.kind == kind) {
            self.shell.pending_tooltip = None;
            return;
        }
        let delay = self.tooltip_delay();
        self.shell.pending_tooltip = Some(PendingTooltip {
            kind,
            due: Instant::now() + delay,
            anchor: Some((id, center)),
        });
        tx.wake_after(delay);
    }
    pub fn clear_ai_tooltip(&mut self) {
        if self
            .shell
            .pending_tooltip
            .as_ref()
            .is_some_and(|p| matches!(p.kind, TooltipKind::AiUsage(_)))
        {
            self.shell.pending_tooltip = None;
        }
        if self
            .shell
            .tooltip
            .as_ref()
            .is_some_and(|t| matches!(t.kind, TooltipKind::AiUsage(_)))
        {
            self.shell.hide_tooltip();
        }
    }
    pub fn poll_tooltip(&mut self, tx: &mut Tx) -> bool {
        if self.live.locked || self.shell.edit_mode || self.shell.drag.is_some() {
            if self.shell.tooltip.is_some() || self.shell.pending_tooltip.is_some() {
                self.shell.hide_tooltip();
                return true;
            }
            return false;
        }
        let Some(due) = self.shell.pending_tooltip.as_ref().map(|p| p.due) else {
            return false;
        };
        let now = Instant::now();
        if now < due {
            tx.wake_after(due - now);
            return false;
        }
        let Some(pending) = self.shell.pending_tooltip.take() else {
            return false;
        };
        match pending.kind {
            TooltipKind::AiUsage(lines) => {
                if self.shell.popup.is_some() {
                    return false;
                }
                let Some((id, center)) = pending.anchor else {
                    return false;
                };
                let Some((m, bar)) = desktop::placement(id) else {
                    return false;
                };
                let scale = m.dpi as f32 / 96.;
                let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(12);
                let lw = (max_chars as f32 * 6.5 + 24.).clamp(170., 380.);
                let lh = 18. + lines.len() as f32 * 18.;
                let (pw, ph) = ((lw * scale).round() as i32, (lh * scale).round() as i32);
                let pad = (8. * scale).round() as i32;
                let x = (bar.x + (center * scale).round() as i32 - pw / 2).clamp(
                    m.bounds.x + pad,
                    (m.bounds.right - pw - pad).max(m.bounds.x),
                );
                let y = (bar.y - ph - pad).max(m.bounds.y + pad);
                self.open_tooltip(
                    TooltipKind::AiUsage(lines),
                    (lw, lh),
                    Rect {
                        x,
                        y,
                        right: x + pw,
                        bottom: y + ph,
                    },
                    tx,
                );
                true
            }
            TooltipKind::Text(lines) => {
                let Some(pt) = desktop::cursor() else {
                    return false;
                };
                let monitors = self.shell.monitors();
                let Some(m) = monitors
                    .iter()
                    .find(|m| m.bounds.contains(pt))
                    .or_else(|| monitors.first())
                else {
                    return false;
                };
                let scale = m.dpi as f32 / 96.;
                let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(8);
                let lw = (max_chars as f32 * 6.8 + 20.).clamp(56., 340.);
                let wrap_cols = ((lw - 20.) / 6.8).floor().max(10.) as usize;
                let visual_lines: usize = lines
                    .iter()
                    .map(|l| l.chars().count().max(1).div_ceil(wrap_cols))
                    .sum();
                let lh = (14. + visual_lines.min(10) as f32 * 17.).clamp(28., 190.);
                let (pw, ph) = ((lw * scale).round() as i32, (lh * scale).round() as i32);
                let pad = (8. * scale).round() as i32;
                let above = (14. * scale).round() as i32;
                let below = (22. * scale).round() as i32;
                let x = (pt[0] - pw / 2).clamp(
                    m.bounds.x + pad,
                    (m.bounds.right - pw - pad).max(m.bounds.x),
                );
                let y = if pt[1] - ph - above >= m.bounds.y + pad {
                    pt[1] - ph - above
                } else {
                    (pt[1] + below).min(m.bounds.bottom - ph - pad)
                };
                self.open_tooltip(
                    TooltipKind::Text(lines),
                    (lw, lh),
                    Rect {
                        x,
                        y,
                        right: x + pw,
                        bottom: y + ph,
                    },
                    tx,
                );
                true
            }
            TooltipKind::PhonePreview(_) => false,
        }
    }
    fn clear_phone_tooltip(&mut self) {
        if self
            .shell
            .tooltip
            .as_ref()
            .is_some_and(|t| matches!(t.kind, TooltipKind::PhonePreview(_)))
        {
            self.shell.hide_tooltip();
        }
    }
    pub fn sync_phone_tooltip(&mut self, tx: &mut Tx) {
        if !self.split_start() || self.live.locked || self.panel.is_some() {
            self.clear_phone_tooltip();
            return;
        }
        let Some(idx) = self.phone.hover.or(self.phone.focus) else {
            self.clear_phone_tooltip();
            return;
        };
        let Some(p) = self
            .phone
            .card
            .as_ref()
            .and_then(|c| c.recent.get(idx))
            .and_then(|r| r.preview.as_ref())
        else {
            self.clear_phone_tooltip();
            return;
        };
        let Some((phone_rect, _)) = &self.shell.phone else {
            self.clear_phone_tooltip();
            return;
        };
        let phone_rect = *phone_rect;
        let scale = self.shell.scale.max(1.);
        let heading_lines = (p.heading.chars().count().div_ceil(34)).clamp(1, 2);
        let body_lines = (p.body.chars().count().div_ceil(38)).clamp(1, 12);
        let footer = if !p.time.is_empty() || !p.counter.is_empty() {
            28.
        } else {
            0.
        };
        let lw = 316.;
        let lh = (32. + heading_lines as f32 * 21. + 8. + body_lines as f32 * 20. + footer)
            .clamp(88., 340.);
        let (pw, ph) = ((lw * scale).round() as i32, (lh * scale).round() as i32);
        let gap = (12. * scale).round() as i32;
        let est_row_y = ((330. + idx as f32 * 48.) * scale).round() as i32;
        let x = (phone_rect.x - pw - gap).max(self.shell.dock.x);
        let y = (phone_rect.y + est_row_y - ph / 2).clamp(
            phone_rect.y + gap,
            (phone_rect.bottom - ph - gap).max(phone_rect.y),
        );
        let rect = Rect {
            x,
            y,
            right: x + pw,
            bottom: y + ph,
        };
        self.open_tooltip(TooltipKind::PhonePreview(idx), (lw, lh), rect, tx);
    }
    fn open_tooltip(&mut self, kind: TooltipKind, logical: (f32, f32), rect: Rect, tx: &mut Tx) {
        if self.shell.tooltip.as_ref().is_some_and(|t| t.kind == kind) {
            return;
        }
        self.shell.hide_tooltip();
        let dark = self.prefs.dark;
        let on = self.acrylic();
        let corner = match kind {
            TooltipKind::PhonePreview(_) => ROUND,
            _ => ROUND_SMALL,
        };
        self.shell.serial += 1;
        let spec = SharedWindowSpec::new(
            format!("tooltip-{}", self.shell.serial),
            "WindowSill Tooltip",
            logical,
            ui::tooltip_window,
        )
        .options(card_options(rect))
        .open_inactive()
        .on_created(move |h| {
            style_window(&h, dark, on, true, corner);
            let _ = h.with_raw_handle(|raw| {
                if let rune::raw_window_handle::RawWindowHandle::Win32(win) = raw.as_raw() {
                    unsafe { desktop::tb_click_through(win.hwnd.get() as u64) };
                }
            });
        });
        let handle = tx.open_shared_window(spec);
        self.shell.tooltip = Some(Tooltip { kind, handle });
    }
    pub fn show_surface(&mut self, id: u64, key: String, x: f32, kind: Surface, tx: &mut Tx) {
        let prev = self.shell.defer_bar_sync;
        self.shell.defer_bar_sync = true;
        self.show_surface_inner(id, key, x, kind, tx);
        self.shell.defer_bar_sync = prev;
        self.shell.sync_active_monitors();
    }
    fn show_surface_inner(&mut self, id: u64, key: String, x: f32, kind: Surface, tx: &mut Tx) {
        if self.shell.drag.is_some() || self.live.locked {
            return;
        }
        if kind == Surface::Preview
            && self
                .shell
                .popup
                .as_ref()
                .is_some_and(|p| p.kind != Surface::Preview)
        {
            return;
        }
        if kind != Surface::Preview {
            self.shell.hide_start();
            // The bar may receive focus before Rune delivers the release on a toggle.
            let blurred = self.shell.blurred.take();
            if kind != Surface::Menu
                && (self
                    .shell
                    .popup
                    .as_ref()
                    .is_some_and(|p| p.kind == kind && p.monitor == id)
                    || blurred.is_some_and(|(k, m, at)| {
                        k == kind && id == m && at.elapsed() < Duration::from_millis(350)
                    }))
            {
                self.shell.dismiss();
                return;
            }
        }
        let mut popup = Popup::new(kind, id, key);
        popup.center = x;
        if kind == Surface::AppOverflow {
            popup.prev_foreground =
                if self.shell.enabled && self.interactive && !self.private_test && !cfg!(test) {
                    let fg = unsafe { desktop::tb_foreground_window() };
                    (fg != 0).then_some(fg)
                } else {
                    self.shell
                        .windows
                        .iter()
                        .find(|w| w.is_foreground && !w.is_minimized)
                        .map(|w| w.hwnd)
                };
        }
        if kind == Surface::Preview
            && let Some(g) = self.groups(id).iter().find(|g| g.key == popup.key)
        {
            popup.spotify_tile = ui::taskbar::spotify_tile(self, g);
        }
        self.shell.dismiss();
        self.shell.right.refresh_on_open(kind);
        if self.shell.enabled && self.interactive && !self.private_test && !cfg!(test) {
            let Some((m, bar)) = desktop::placement(id) else {
                return;
            };
            if kind == Surface::Keyboard {
                unsafe { desktop::tb_remember_input() }
            }
            let groups = self.groups(id);
            let group = groups.iter().find(|g| g.key == popup.key);
            let monitors = self.shell.monitors();
            if kind == Surface::Preview
                && !popup.set_sources(group, &self.shell.windows, &monitors, m.dpi)
            {
                return;
            }
            let size = ui::taskbar::popup_size(
                self,
                &popup,
                group,
                m.work.height() as f32 * 96. / m.dpi as f32,
            );
            let center = bar.x + m.px(x);
            let r = m.above(bar, center, size);
            popup.bounds = r;
            popup.anchor = Rect {
                x: center - m.px(24.),
                right: center + m.px(24.),
                y: r.bottom,
                bottom: bar.bottom,
            };
            self.shell.serial += 1;
            let name = format!("task-popup-{}", self.shell.serial);
            let serial = self.shell.serial;
            let launcher = self.shell.launcher.clone();
            let (dark, on) = (self.prefs.dark, self.acrylic());
            let mut spec =
                SharedWindowSpec::new(name, "WindowSill Flyout", size, ui::taskbar::flyout)
                    .options(card_options(r))
                    .on_created(move |h| {
                        style_card(&h, dark, on, kind == Surface::Preview);
                        if kind == Surface::Preview
                            && let Some(app) = launcher
                        {
                            app.update(move |s, tx| {
                                if s.shell.serial == serial && s.sync_dwm_preview() {
                                    tx.instant();
                                }
                            });
                        }
                    })
                    .on_key_capture(|s, e, tx| {
                        if e.key == Key::Escape {
                            if let Some(key) = s.shell.settings_choice.take() {
                                tx.focus(key, true);
                                return true;
                            }
                            if s.shell.settings_drag.take().is_some() {
                                tx.instant();
                                return true;
                            }

                            s.shell.editing(false);
                            true
                        } else {
                            false
                        }
                    })
                    .on_focus(|s, on, tx| {
                        // Previews open inactive. Their bounds/anchor leave timer
                        // owns dismissal, just as for overflow previews.
                        if !on
                            && s.shell
                                .popup
                                .as_ref()
                                .filter(|p| p.kind != Surface::Preview)
                                .and_then(|p| p.handle.as_ref())
                                .is_some_and(|h| Some(h.key()) == tx.window_key())
                        {
                            if let Some(p) = &s.shell.popup
                                && desktop::placement(p.monitor).is_some_and(|(_, bar)| {
                                    desktop::cursor().is_some_and(|pt| bar.contains(pt))
                                })
                            {
                                s.shell.blurred = Some((p.kind, p.monitor, Instant::now()));
                            }
                            s.shell.dismiss();
                        }
                    });
            if kind == Surface::Preview {
                spec = spec
                    .open_inactive()
                    .poll(|s, _, tx| s.poll_shell(tx) | s.poll_motion(tx));
            } else if kind == Surface::NowPlaying {
                spec = spec.poll(|s, _, tx| s.poll_motion(tx));
            }
            self.shell
                .motion
                .open(kind, Instant::now(), unsafe { desktop::tb_animate() });
            if self.shell.motion.active() {
                tx.wake_after(Duration::from_millis(8));
            }
            popup.handle = Some(tx.open_shared_window(spec));
            if matches!(kind, Surface::Preview | Surface::Menu)
                && let Some(g) = group
                && let Some(h) = self.shell.launcher.clone()
            {
                let w = g.windows.first();
                let source = g
                    .app
                    .and_then(|i| self.apps.get(i))
                    .and_then(|a| a.source.identity.lines().next())
                    .unwrap_or(&g.key);
                let app = w.and_then(|w| w.aumid.as_deref()).unwrap_or(source);
                let exe = w
                    .map(|w| w.exe_path.as_str())
                    .filter(|p| !p.is_empty())
                    .unwrap_or(if local_exe(source) { source } else { "" });
                popup.transport =
                    desktop::details(h, self.shell.serial, kind, app.into(), exe.into());
            }
        }
        self.shell.popup = Some(popup);
        tx.instant();
        tx.wake_after(Duration::from_millis(32));
    }
    pub fn show_overflow_preview(&mut self, id: u64, key: String, screen_x: i32, tx: &mut Tx) {
        if self.shell.drag.is_some() || self.live.locked {
            return;
        }
        let Some(overflow_bounds) = self
            .shell
            .popup
            .as_ref()
            .filter(|p| p.kind == Surface::AppOverflow && p.monitor == id)
            .map(|p| p.bounds)
        else {
            return;
        };
        if self
            .shell
            .overflow_preview
            .as_ref()
            .is_some_and(|p| p.monitor == id && p.key == key)
        {
            return;
        }
        let groups = self.groups(id);
        let Some(group) = groups
            .iter()
            .find(|g| g.key == key && !g.windows.is_empty())
        else {
            self.shell.dismiss_overflow_preview();
            return;
        };
        self.shell.dismiss_overflow_preview();
        let mut popup = Popup::new(Surface::Preview, id, key);
        popup.spotify_tile = ui::taskbar::spotify_tile(self, group);
        let monitors = self.shell.monitors();
        if self.shell.enabled && self.interactive && !self.private_test && !cfg!(test) {
            let Some((m, _)) = desktop::placement(id) else {
                return;
            };
            if !popup.set_sources(Some(group), &self.shell.windows, &monitors, m.dpi) {
                return;
            }
            let size = ui::taskbar::popup_size(
                self,
                &popup,
                Some(group),
                m.work.height() as f32 * 96. / m.dpi as f32,
            );
            let r = m.above(overflow_bounds, screen_x, size);
            popup.center = (screen_x - overflow_bounds.x) as f32 * 96. / m.dpi.max(96) as f32;
            popup.bounds = r;
            popup.anchor = Rect {
                x: overflow_bounds.x,
                y: r.bottom,
                right: overflow_bounds.right,
                bottom: overflow_bounds.bottom,
            };
            self.shell.overflow_serial += 1;
            let serial = self.shell.overflow_serial;
            let name = format!("task-overflow-preview-{serial}");
            let launcher = self.shell.launcher.clone();
            let (dark, on) = (self.prefs.dark, self.acrylic());
            let spec = SharedWindowSpec::new(
                name,
                "WindowSill Flyout",
                size,
                ui::taskbar::overflow_preview_flyout,
            )
            .options(card_options(r))
            .open_inactive()
            .poll(|s, _, tx| s.poll_shell(tx) | s.poll_motion(tx))
            .on_created(move |h| {
                style_card(&h, dark, on, true);
                if let Some(app) = launcher {
                    app.update(move |s, tx| {
                        if s.shell.overflow_serial == serial && s.sync_dwm_preview() {
                            tx.instant();
                        }
                    });
                }
            });
            popup.handle = Some(tx.open_shared_window(spec));
            if let Some(h) = self.shell.launcher.clone() {
                let w = group.windows.first();
                let source = group
                    .app
                    .and_then(|i| self.apps.get(i))
                    .and_then(|a| a.source.identity.lines().next())
                    .unwrap_or(&group.key);
                let app = w.and_then(|w| w.aumid.as_deref()).unwrap_or(source);
                let exe = w
                    .map(|w| w.exe_path.as_str())
                    .filter(|p| !p.is_empty())
                    .unwrap_or(if local_exe(source) { source } else { "" });
                popup.transport = desktop::details(
                    h,
                    self.shell.overflow_serial,
                    Surface::Preview,
                    app.into(),
                    exe.into(),
                );
            }
        } else {
            let dpi = monitors
                .iter()
                .find(|m| m.id == id)
                .map_or(96, |m| m.dpi.max(96));
            if !popup.set_sources(Some(group), &self.shell.windows, &monitors, dpi) {
                return;
            }
        }
        self.shell.overflow_preview = Some(popup);
        self.shell.sync_active_monitors();
        tx.instant();
        tx.wake_after(Duration::from_millis(32));
    }
    pub(super) fn fit_overflow_preview(&mut self) {
        if !self.interactive_bar() {
            return;
        }
        let Some(p) = &self.shell.overflow_preview else {
            return;
        };
        let Some(overflow_bounds) = self
            .shell
            .popup
            .as_ref()
            .filter(|o| o.kind == Surface::AppOverflow && o.monitor == p.monitor)
            .map(|o| o.bounds)
        else {
            self.shell.dismiss_overflow_preview();
            return;
        };
        let Some((m, _)) = desktop::placement(p.monitor) else {
            return;
        };
        let groups = self.groups(p.monitor);
        let group = groups
            .iter()
            .find(|g| g.key == p.key && !g.windows.is_empty());
        let Some(group) = group else {
            self.shell.dismiss_overflow_preview();
            return;
        };
        let monitors = self.shell.monitors();
        let dpi = m.dpi;
        let center_x = overflow_bounds.x + m.px(p.center);
        let size = ui::taskbar::popup_size(
            self,
            p,
            Some(group),
            m.work.height() as f32 * 96. / dpi as f32,
        );
        let bounds = m.above(overflow_bounds, center_x, size);
        let p = self.shell.overflow_preview.as_mut().unwrap();
        if bounds != p.bounds
            && let Some(h) = &p.handle
        {
            p.bounds = bounds;
            p.anchor = Rect {
                x: overflow_bounds.x,
                y: bounds.bottom,
                right: overflow_bounds.right,
                bottom: overflow_bounds.bottom,
            };
            let _ = h.with_raw_handle(move |raw| {
                if let rune::raw_window_handle::RawWindowHandle::Win32(win) = raw.as_raw() {
                    unsafe { desktop::tb_fit_popup(win.hwnd.get() as u64, &bounds) }
                }
            });
        }
        if p.set_sources(Some(group), &self.shell.windows, &monitors, dpi) {
            self.sync_dwm_preview();
        } else {
            self.shell.dismiss_overflow_preview();
        }
    }
    pub fn fit_notifications(&mut self) {
        if self
            .shell
            .popup
            .as_ref()
            .is_some_and(|p| p.kind == Surface::Notifications)
        {
            self.fit_popup();
        }
    }
    fn fit_popup(&mut self) {
        if !self.interactive_bar() {
            return;
        }
        let Some(p) = &self.shell.popup else { return };
        let Some((m, bar)) = desktop::placement(p.monitor) else {
            return;
        };
        let groups = if p.kind == Surface::Notifications {
            Vec::new()
        } else {
            self.groups(p.monitor)
        };
        let group = groups.iter().find(|g| g.key == p.key);
        let size =
            ui::taskbar::popup_size(self, p, group, m.work.height() as f32 * 96. / m.dpi as f32);
        let bounds = m.above(bar, bar.x + m.px(p.center), size);
        let p = self.shell.popup.as_mut().unwrap();
        if bounds != p.bounds
            && let Some(h) = &p.handle
        {
            p.bounds = bounds;
            p.anchor.y = bounds.bottom;
            p.anchor.bottom = bar.bottom;
            let _ = h.with_raw_handle(move |raw| {
                if let rune::raw_window_handle::RawWindowHandle::Win32(win) = raw.as_raw() {
                    unsafe { desktop::tb_fit_popup(win.hwnd.get() as u64, &bounds) }
                }
            });
        }
        let kind = p.kind;
        let mon = p.monitor;
        if kind == Surface::Preview {
            let monitors = self.shell.monitors();
            let p = self.shell.popup.as_mut().unwrap();
            if p.set_sources(group, &self.shell.windows, &monitors, m.dpi) {
                self.sync_dwm_preview();
            } else {
                self.shell.dismiss();
            }
        } else if kind == Surface::AppOverflow && ui::taskbar::overflow_groups(self, mon).is_empty()
        {
            self.shell.dismiss();
        }
    }
    pub fn transport(&self, op: i32) {
        if self.interactive_bar()
            && let Some(tx) = self
                .shell
                .overflow_preview
                .as_ref()
                .or(self.shell.popup.as_ref())
                .and_then(|p| p.transport.as_ref())
        {
            let _ = tx.try_send(op);
        }
    }
    pub fn launch_jump(&mut self, item: Jump) {
        self.shell.dismiss();
        if self.interactive_bar() {
            desktop::launch(item)
        }
    }
    pub fn end_group(&mut self, group: &Group) {
        self.shell.dismiss();
        if !self.interactive_bar() {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        for w in &group.windows {
            if seen.insert(w.pid) {
                unsafe { desktop::tb_end_task(w.pid, w.hwnd) }
            }
        }
    }
    pub fn calendar_setup(&mut self, monitor: u64) {
        self.shell
            .toggle_start(monitor, self.prefs.window_size(), self.prefs.show_phone);
        if let Some(h) = &self.shell.launcher {
            h.update(|s, tx| {
                if s.live.locked {
                    return;
                }
                let tile = s
                    .prefs
                    .apps()
                    .filter(|a| {
                        s.app_index(&a.key)
                            .is_some_and(|i| adapters::supports(&s.apps[i].source, "Calendar"))
                    })
                    .min_by_key(|a| match a.adapter {
                        board::AdapterBinding::Calendar(_) => 0,
                        board::AdapterBinding::None => 1,
                        _ => 2,
                    })
                    .map(|a| a.instance_id.clone());
                if let Some(id) = tile {
                    s.run_command(&id, Command::Live, tx)
                } else if let Some(i) = s
                    .apps
                    .iter()
                    .position(|a| adapters::supports(&a.source, "Calendar"))
                {
                    s.actions(Hit::App(i), tx);
                    s.notice = Some("Pin Outlook, then choose Live tile → Calendar".into());
                } else {
                    s.notice = Some("Install and pin Outlook to connect Calendar".into())
                }
            });
        }
    }
    pub fn preview_cards_for(&self, group: &Group) -> Vec<PreviewCard> {
        let monitors = self.shell.monitors();
        preview_cards(group, &self.shell.windows, &monitors)
    }
    pub fn window_icon(&self, w: &Window, size: f32) -> Option<Pixels> {
        if let Some(im) = &w.icon {
            return Some(im.clone());
        }
        let win_aumid = w.aumid.as_deref().filter(|id| !id.is_empty());
        if let Some(app) = self.apps.iter().find(|a| {
            win_aumid.is_some_and(|id| {
                a.key.eq_ignore_ascii_case(id) || a.source.identity.eq_ignore_ascii_case(id)
            }) || (!w.exe_path.is_empty() && a.source.path.eq_ignore_ascii_case(&w.exe_path))
        }) && let Some(icon) = &app.icon
        {
            return Some(icon.at(size));
        }
        self.shell.pin_icons.get(&w.exe_path).cloned().or_else(|| {
            win_aumid.and_then(|id| {
                self.shell
                    .pin_icons
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(id))
                    .map(|(_, im)| im.clone())
            })
        })
    }
    pub fn toggle_window(&mut self, w: &Window) {
        let overflow_fg = self
            .shell
            .popup
            .as_ref()
            .filter(|p| p.kind == Surface::AppOverflow)
            .and_then(|p| p.prev_foreground);
        let blocking_surface = self.shell.open.is_some()
            || self
                .shell
                .popup
                .as_ref()
                .is_some_and(|p| !matches!(p.kind, Surface::Preview | Surface::AppOverflow));
        let live = self.interactive && self.shell.enabled && !self.private_test && !cfg!(test);
        let minimized = if live {
            unsafe { desktop::tb_is_iconic(w.hwnd) }
        } else {
            w.is_minimized
        };
        let active = if live {
            unsafe { desktop::tb_is_foreground(w.hwnd) }
        } else {
            w.is_foreground
        };
        let focused = !blocking_surface && !minimized && (active || overflow_fg == Some(w.hwnd));
        self.window_action(w, i32::from(focused));
    }
    pub fn window_action(&mut self, w: &Window, action: i32) {
        #[cfg(test)]
        {
            self.shell.last_window_action = Some((w.hwnd, action));
        }
        self.shell.hide_start();
        self.shell.dismiss();
        if self.interactive && self.shell.enabled && !self.private_test && !cfg!(test) {
            unsafe { desktop::tb_action(w.hwnd, w.pid, action) }
        }
    }
    pub fn snap_group_action(&mut self, sg: &SnapGroup, action: i32) {
        #[cfg(test)]
        {
            if let Some(w) = sg.windows.first() {
                self.shell.last_window_action = Some((w.hwnd, action));
            }
        }
        self.shell.hide_start();
        self.shell.dismiss();
        if self.interactive && self.shell.enabled && !self.private_test && !cfg!(test) {
            let hwnds: Vec<u64> = sg.windows.iter().map(|w| w.hwnd).collect();
            let pids: Vec<u32> = sg.windows.iter().map(|w| w.pid).collect();
            unsafe {
                desktop::tb_action_group(hwnds.as_ptr(), pids.as_ptr(), hwnds.len(), action);
            }
        }
    }
    pub fn focus_media_source(
        &mut self,
        source: crate::adapters::MediaSource,
        source_app: &str,
        title: &str,
        artist: &str,
        album: &str,
        playing: bool,
    ) {
        use crate::adapters::MediaSource;
        let is_browser_exe = |exe: &str| {
            matches!(
                exe,
                "msedge.exe"
                    | "chrome.exe"
                    | "brave.exe"
                    | "firefox.exe"
                    | "opera.exe"
                    | "vivaldi.exe"
                    | "arc.exe"
            )
        };
        let app_low = source_app.trim().to_ascii_lowercase();
        let title_low = title.trim().to_ascii_lowercase();
        let browser_exe = if app_low.starts_with("msedge")
            || app_low.starts_with("microsoftedge")
            || app_low.starts_with("microsoft.microsoftedge")
        {
            Some("msedge.exe")
        } else if app_low.starts_with("chrome") {
            Some("chrome.exe")
        } else if app_low.starts_with("brave") {
            Some("brave.exe")
        } else if app_low.starts_with("firefox") {
            Some("firefox.exe")
        } else if app_low.starts_with("opera") {
            Some("opera.exe")
        } else if app_low.starts_with("vivaldi") {
            Some("vivaldi.exe")
        } else if app_low.starts_with("arc") {
            Some("arc.exe")
        } else {
            None
        };
        let mut ranked: Vec<(i32, String, String, Window)> = self
            .shell
            .windows
            .iter()
            .filter_map(|w| {
                let mut score = 0i32;
                let aumid_low = w.aumid.as_deref().unwrap_or("").to_ascii_lowercase();
                let exe_name = w
                    .exe_path
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let w_title = w.title.to_ascii_lowercase();
                if !app_low.is_empty() && aumid_low == app_low {
                    score += 100;
                }
                match source {
                    MediaSource::Spotify => {
                        if aumid_low == adapters::SPOTIFY.to_ascii_lowercase()
                            || exe_name == "spotify.exe"
                        {
                            score += 90;
                        }
                        if w_title.contains("spotify") {
                            score += 70;
                        }
                        if let Some(bexe) = browser_exe
                            && exe_name == bexe
                            && !aumid_low.contains("_crx_")
                        {
                            score += 40;
                        }
                    }
                    MediaSource::YouTubeMusic => {
                        if aumid_low.contains(adapters::YOUTUBE_MUSIC_CRX)
                            || exe_name.contains("youtube-music")
                            || exe_name.contains("youtubemusic")
                            || exe_name.contains("ytmdesktop")
                            || exe_name.contains("pear-desktop")
                        {
                            score += 90;
                        }
                        if w_title.contains("youtube music") {
                            score += 80;
                        }
                        if let Some(bexe) = browser_exe
                            && exe_name == bexe
                            && !aumid_low.contains("_crx_")
                        {
                            score += 40;
                        }
                        if !title_low.is_empty() && w_title.contains(&title_low) {
                            score += 25;
                        }
                    }
                    MediaSource::YouTube => {
                        if aumid_low.contains(adapters::YOUTUBE_CRX) {
                            score += 90;
                        }
                        if (w_title == "youtube"
                            || w_title.contains(" - youtube")
                            || w_title.starts_with("youtube "))
                            && !w_title.contains("youtube music")
                        {
                            score += 80;
                        }
                        if let Some(bexe) = browser_exe
                            && exe_name == bexe
                            && !aumid_low.contains("_crx_")
                        {
                            score += 40;
                        }
                        if !title_low.is_empty() && w_title.contains(&title_low) {
                            score += 25;
                        }
                    }
                    MediaSource::Browser => {
                        if let Some(bexe) = browser_exe
                            && exe_name == bexe
                            && !aumid_low.contains("_crx_")
                        {
                            score += 40;
                        }
                        if !title_low.is_empty() && w_title.contains(&title_low) {
                            score += 50;
                        }
                    }
                }
                (score > 0).then_some((score, exe_name, aumid_low, w.clone()))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, top_exe, top_aumid, win)) = ranked.first().cloned() {
            let top_is_browser = is_browser_exe(&top_exe) && !top_aumid.contains("_crx_");
            if top_is_browser
                && self.interactive
                && self.shell.enabled
                && !self.private_test
                && !cfg!(test)
            {
                let mut hwnds = Vec::new();
                let mut pids = Vec::new();
                for (_, exe, aumid, w) in &ranked {
                    if exe == &top_exe && !aumid.contains("_crx_") && !hwnds.contains(&w.hwnd) {
                        hwnds.push(w.hwnd);
                        pids.push(w.pid);
                    }
                }
                for w in &self.shell.windows {
                    let exe = w
                        .exe_path
                        .rsplit(['\\', '/'])
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let aumid = w.aumid.as_deref().unwrap_or("").to_ascii_lowercase();
                    if exe == top_exe && !aumid.contains("_crx_") && !hwnds.contains(&w.hwnd) {
                        hwnds.push(w.hwnd);
                        pids.push(w.pid);
                    }
                }
                if hwnds.is_empty() {
                    hwnds.push(win.hwnd);
                    pids.push(win.pid);
                }
                let fallback_hwnd = win.hwnd;
                let fallback_pid = win.pid;
                let source_code = match source {
                    MediaSource::Spotify => 1,
                    MediaSource::YouTubeMusic => 2,
                    MediaSource::YouTube => 3,
                    MediaSource::Browser => 4,
                };
                let title_w: Vec<u16> = title.encode_utf16().chain([0]).collect();
                let artist_w: Vec<u16> = artist.encode_utf16().chain([0]).collect();
                let album_w: Vec<u16> = album.encode_utf16().chain([0]).collect();
                let handle = self.shell.launcher.clone();
                std::thread::spawn(move || {
                    let focused = unsafe {
                        desktop::tb_focus_media_tab(
                            hwnds.as_ptr(),
                            pids.as_ptr(),
                            hwnds.len(),
                            source_code,
                            playing,
                            title_w.as_ptr(),
                            artist_w.as_ptr(),
                            album_w.as_ptr(),
                        )
                    };
                    if !focused {
                        unsafe { desktop::tb_action(fallback_hwnd, fallback_pid, 0) };
                    }
                    if let Some(h) = handle {
                        h.update(|s, _| {
                            s.shell.hide_start();
                            s.shell.dismiss();
                        });
                    }
                });
                return;
            }
            self.window_action(&win, 0);
            return;
        }
        self.shell.hide_start();
        self.shell.dismiss();
        if !self.interactive || !self.shell.enabled || self.private_test || cfg!(test) {
            return;
        }
        let provider = match source {
            MediaSource::Spotify => Some("Spotify"),
            MediaSource::YouTubeMusic => Some("YouTubeMusic"),
            MediaSource::YouTube | MediaSource::Browser => None,
        };
        if let Some(provider) = provider
            && let Some(app) = self
                .apps
                .iter()
                .find(|a| adapters::supports(&a.source, provider))
            && let Some(w) = &self.workers
        {
            let _ = w.launch.send(Target::App(app.source.clone()));
        } else if shell_aumid(source_app) {
            let id = source_app.to_owned();
            std::thread::spawn(move || {
                let _ = windows::launch_aumid(&id);
            });
        } else if source == MediaSource::YouTubeMusic {
            let _ = adapters::http::open("https://music.youtube.com");
        } else if source == MediaSource::YouTube {
            let _ = adapters::http::open("https://www.youtube.com");
        }
    }
    pub fn new_instance(&mut self, g: &Group) {
        self.shell.dismiss();
        if !self.interactive || !self.shell.enabled || self.private_test || cfg!(test) {
            return;
        }
        if let Some(i) = g.app
            && let Some(app) = self.apps.get(i).filter(|a| a.key == g.key)
            && let Some(w) = &self.workers
        {
            let _ = w.launch.send(Target::App(app.source.clone()));
        } else if local_exe(&g.key) {
            let path = g.key.clone();
            std::thread::spawn(move || {
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new(path)
                    .creation_flags(0x08000000)
                    .spawn();
            });
        } else if shell_aumid(&g.key) {
            let aumid = g.key.clone();
            std::thread::spawn(move || {
                let _ = windows::launch_aumid(&aumid);
            });
        }
    }
    pub fn poll_shell(&mut self, tx: &mut Tx) -> bool {
        if !self.shell.enabled || !self.interactive || self.private_test || cfg!(test) {
            return false;
        }
        let shell = &mut self.shell;
        let now = catalog::now();
        let interval = self.prefs.taskbar.clock.interval(
            shell
                .popup
                .as_ref()
                .is_some_and(|p| p.kind == Surface::Calendar),
        );
        let tick = (interval, now / interval);

        let (dark, on) = (
            self.prefs.dark,
            !self.live.locked && unsafe { desktop::tb_transparency() },
        );
        let accents = background::accents();
        let changed = shell.appearance != Some((dark, on)) || self.accents != accents;
        self.accents = accents;
        if changed {
            shell.appearance = Some((dark, on));
            if let Some(h) = &shell.launcher {
                h.set_color_scheme(scheme(dark));
            }
            if shell.open.is_some() {
                shell.anchor_start()
            }
            if let Some((_, h)) = &shell.phone {
                style_card(h, dark, on, true)
            }
            if let Some(p) = &shell.popup
                && let Some(h) = &p.handle
            {
                style_card(h, dark, on, p.kind == Surface::Preview)
            }
            if let Some(p) = &shell.overflow_preview
                && let Some(h) = &p.handle
            {
                style_card(h, dark, on, true)
            }
            tx.instant();
        }
        let mut dirty = shell.animate_start(tx) || changed;
        if self.live.locked {
            shell.native_watch = None;
            shell.native_pending = None;
            shell.native_blur = None;
            shell.sync_active_monitors();
        } else {
            dirty |= shell.poll_native(tx);
            if let Some((kind, id, x, serial)) = shell.native_fallback.take()
                && shell.serial == serial
                && shell.open.is_none()
                && !shell.edit_mode
                && shell.bars.contains_key(&id)
            {
                self.show_surface(id, String::new(), x, kind, tx);
                return true;
            }
        }
        if shell.clock_tick != Some(tick) {
            shell.clock_tick = Some(tick);
            shell.clock = desktop::clock();
            shell.right.seconds = (now % 60) as u16;
            dirty = true;
        }
        tx.wake_after(Duration::from_secs(interval - now % interval));
        let time = shell.clock;
        let mut resize_usage = false;
        if let Some(wake) = &self.live.wake {
            if !self.live.locked {
                dirty |= shell.right.poll(wake);
            }
            resize_usage = shell.usage.poll(
                !self.live.locked && self.prefs.taskbar.layout.contains(TaskbarModule::AiUsage),
                wake,
                time,
            );
            dirty |= resize_usage;
        }
        if unsafe { desktop::tb_changed() } {
            shell.editing(false);
            let monitors = desktop::monitors();
            shell.bars.retain(|_, (old, h)| {
                let keep = monitors.iter().any(|m| {
                    m.id == old.id
                        && m.bounds == old.bounds
                        && m.dpi == old.dpi
                        && m.primary == old.primary
                });
                if !keep {
                    h.close()
                }
                keep
            });
            for m in monitors {
                shell.serial += 1;
                shell.bars.entry(m.id).or_insert_with(|| {
                    (
                        m,
                        tx.open_shared_window(bar(
                            m,
                            shell.serial,
                            self.prefs.taskbar.size.metrics().strip_h,
                        )),
                    )
                });
            }
            dirty = true;
        }
        let Some(tracker) = &shell.tracker else {
            return dirty;
        };
        let mut list_changed = false;
        while let Ok(update) = tracker.rx.try_recv() {
            use desktop::Update::*;
            match update {
                List(windows) => {
                    for w in &windows {
                        if let Some(i) = &w.icon {
                            if self.prefs.taskbar.taskbar_pins.contains(&w.exe_path) {
                                shell.pin_icons.insert(w.exe_path.clone(), i.clone());
                            }
                            if let Some(id) = w.aumid.as_deref()
                                && self
                                    .prefs
                                    .taskbar
                                    .taskbar_pins
                                    .iter()
                                    .any(|k| k.eq_ignore_ascii_case(id))
                            {
                                shell
                                    .pin_icons
                                    .entry(id.to_owned())
                                    .or_insert_with(|| i.clone());
                            }
                        }
                    }
                    shell.windows = windows;
                    list_changed = true;
                    let slots = groups(
                        &self.apps,
                        &shell.windows,
                        &self.prefs.taskbar,
                        &shell.order,
                        0,
                    );
                    shell.order.retain(|k| {
                        shell.windows.iter().any(|w| w.exe_path == *k)
                            || slots.iter().any(|g| g.key == *k)
                    });
                    for g in slots {
                        if !shell.order.contains(&g.key) {
                            shell.order.push(g.key)
                        }
                    }
                }
                Pin(key, im) => {
                    shell.pin_icons.insert(key, im);
                }
                PinName(key, name) => {
                    shell.pin_names.insert(key.to_ascii_lowercase(), name);
                }
            }
            dirty = true;
        }
        if self.live.locked {
            shell.editing(false);
            shell.windows.clear();
            return dirty;
        }
        if let Some(p) = &mut shell.overflow_preview {
            let cursor = desktop::cursor();
            let inside = cursor.is_some_and(|pt| p.bounds.contains(pt) || p.anchor.contains(pt));
            if inside {
                p.leave = None;
            }
            if !inside
                && p.leave.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(240)
            {
                shell.dismiss_overflow_preview();
                return true;
            }
            tx.wake_after(Duration::from_millis(60));
            if list_changed {
                self.fit_popup();
                self.fit_overflow_preview();
            } else if p
                .refresh
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(250))
            {
                dirty |= self.sync_dwm_preview();
            }
            self.sync_preview_peek(cursor, tx);
        } else if let Some(p) = &mut shell.popup
            && p.kind == Surface::Preview
        {
            let cursor = desktop::cursor();
            let inside = cursor.is_some_and(|pt| p.bounds.contains(pt) || p.anchor.contains(pt));
            if inside {
                p.leave = None
            }
            if !inside
                && p.leave.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(240)
            {
                shell.dismiss();
                return true;
            }
            tx.wake_after(Duration::from_millis(60));
            if list_changed {
                self.fit_popup();
            } else if p
                .refresh
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(250))
            {
                dirty |= self.sync_dwm_preview();
            }
            self.sync_preview_peek(cursor, tx);
        } else if (list_changed
            && shell
                .popup
                .as_ref()
                .is_some_and(|p| p.kind == Surface::AppOverflow))
            || (resize_usage
                && shell
                    .popup
                    .as_ref()
                    .is_some_and(|p| p.kind == Surface::AiUsage))
        {
            self.fit_popup();
        }
        dirty
    }
}

#[cfg(test)]
mod tests;
