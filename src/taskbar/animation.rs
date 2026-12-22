use super::{Instant, Rect};

/// Offsets are physical pixels until the shell converts them to Rune DIPs.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub(super) enum StartAnim {
    #[default]
    Closed,
    Opening {
        started: Instant,
        waiting: bool,
        monitor: u64,
        target: Rect,
        initial: f32,
    },
    Open {
        monitor: u64,
    },
    Closing {
        started: Instant,
        monitor: u64,
        from: Rect,
        initial: f32,
    },
}
impl StartAnim {
    pub fn monitor(self) -> Option<u64> {
        match self {
            Self::Closed => None,
            Self::Opening { monitor, .. }
            | Self::Open { monitor }
            | Self::Closing { monitor, .. } => Some(monitor),
        }
    }
    pub fn moving(self) -> bool {
        matches!(self, Self::Opening { .. } | Self::Closing { .. })
    }
    pub fn open(&mut self, now: Instant, monitor: u64, target: Rect, animate: bool) {
        let initial = if matches!(*self,Self::Closing{monitor:id,..} if id==monitor) {
            self.step(now).1
        } else {
            target.height() as f32
        };
        *self = if animate {
            Self::Opening {
                started: now,
                waiting: false,
                monitor,
                target,
                initial,
            }
        } else {
            Self::Open { monitor }
        };
    }
    pub fn stage_open(&mut self, screen_bottom: i32) {
        if let Self::Opening {
            initial,
            target,
            waiting,
            ..
        } = self
        {
            // Keep a pixel on the chosen monitor so the compositor can present.
            *initial = (screen_bottom - 1 - target.y).max(0) as f32;
            *waiting = true;
        }
    }
    pub fn wait_for_cards(&mut self, now: Instant, ready: impl FnOnce() -> bool) -> bool {
        if let Self::Opening {
            started, waiting, ..
        } = self
            && *waiting
        {
            // A missing companion must never leave Start stranded off screen.
            if now.saturating_duration_since(*started) < std::time::Duration::from_millis(500)
                && !ready()
            {
                return true;
            }
            *waiting = false;
            *started = now;
        }
        false
    }
    pub fn close(&mut self, now: Instant, monitor: u64, from: Rect, animate: bool) {
        if matches!(self, Self::Opening { waiting: true, .. }) {
            *self = Self::Closed;
            return;
        }
        let (_, y, _) = self.step(now);
        *self = if animate && *self != Self::Closed {
            Self::Closing {
                started: now,
                monitor,
                from,
                initial: y,
            }
        } else {
            Self::Closed
        };
    }
    pub fn step(&mut self, now: Instant) -> (Rect, f32, f32) {
        let elapsed = |start| now.saturating_duration_since(start).as_secs_f32();
        match *self {
            Self::Closed => (Rect::default(), 0., 1.),
            Self::Open { .. } => (Rect::default(), 0., 1.),
            Self::Opening {
                started,
                waiting,
                monitor,
                target,
                initial: y,
            } => {
                if waiting {
                    return (target, y, 1.);
                }
                let t = (elapsed(started) / 0.220).min(1.);
                if t >= 1. {
                    *self = Self::Open { monitor }
                }
                (target, y * (1. - t).powi(5), 1.)
            }
            Self::Closing {
                started,
                from,
                initial: y,
                ..
            } => {
                let t = (elapsed(started) / 0.150).min(1.);
                if t >= 1. {
                    *self = Self::Closed
                }
                let k = t.powi(3);
                (from, y + (from.height() as f32 - y) * k, 1.)
            }
        }
    }
}
#[test]
fn start_waits_for_both_cards_before_timing_the_slide() {
    let t = Instant::now();
    let after = |ms| t + std::time::Duration::from_millis(ms);
    let r = Rect {
        y: 187,
        bottom: 1018,
        ..Default::default()
    };
    let mut anim = StartAnim::Closed;
    anim.open(t, 1, r, true);
    anim.stage_open(1080);
    let mut cancelled = anim;
    cancelled.close(after(20), 1, r, true);
    assert_eq!(cancelled, StartAnim::Closed);
    let mut timeout = anim;
    assert!(!timeout.wait_for_cards(after(500), || false));
    assert_eq!(timeout.step(after(720)).1, 0.);
    assert!(anim.wait_for_cards(after(80), || false));
    assert_eq!(anim.step(after(80)).1, 892.);
    assert!(!anim.wait_for_cards(after(100), || true));
    assert_eq!(anim.step(after(100)).1, 892.);
    assert!(!anim.wait_for_cards(after(140), || panic!("already presented")));
    assert_eq!(anim.step(after(210)).1, 892. / 32.);
    assert_eq!(anim.step(after(320)).1, 0.);
}

#[test]
fn full_height_quintic_open_cubic_close_and_reversal() {
    let at = |base: Instant, n| base + std::time::Duration::from_millis(n);
    let start = Instant::now();
    let r = Rect {
        y: 123,
        bottom: 763,
        ..Default::default()
    };
    let mut a = StartAnim::Closed;
    a.open(start, 7, r, true);
    assert_eq!(a.step(start), (r, 640., 1.));
    assert_eq!(a.step(at(start, 110)), (r, 20., 1.));
    let end = at(start, 220);
    assert_eq!(a.step(end), (r, 0., 1.));
    assert_eq!(a, StartAnim::Open { monitor: 7 });
    a.close(end, 7, r, true);
    let mid = at(end, 75);
    let frame = a.step(mid);
    assert_eq!(frame, (r, 80., 1.));
    a.open(mid, 7, r, true);
    assert_eq!(a.step(mid), frame);
    a.close(at(mid, 220), 7, r, true);
    assert_eq!(a.step(at(mid, 370)), (r, 640., 1.));
    assert_eq!(a, StartAnim::Closed);
}
#[test]
fn reduced_motion_has_no_transition_frames() {
    let t = Instant::now();
    let mut a = StartAnim::Closed;
    a.open(
        t,
        1,
        Rect {
            bottom: 720,
            ..Default::default()
        },
        false,
    );
    assert!(!a.moving() && a.step(t) == (Rect::default(), 0., 1.));
    a.close(t, 1, Rect::default(), false);
    assert_eq!(a, StartAnim::Closed);
}

use super::{Group, HashMap, Pixels, Surface, TaskbarMetrics, TaskbarModule, TaskbarSize};
use crate::{adapters::TileSnapshot, board::AdapterBinding};

fn progress(now: Instant, start: Instant, ms: f32) -> f32 {
    (now.saturating_duration_since(start).as_secs_f32() * 1000. / ms).min(1.)
}
fn ease(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

#[derive(Default, Clone, Copy)]
pub struct Track {
    start: Option<Instant>,
    from: f32,
    to: f32,
    pub value: f32,
}
impl Track {
    fn fixed(value: f32) -> Self {
        Self {
            value,
            from: value,
            to: value,
            start: None,
        }
    }
    pub fn step(&mut self, now: Instant, target: f32, ms: f32, animate: bool) -> bool {
        if !animate {
            *self = Self::fixed(target);
            return false;
        }
        if self.to != target {
            self.from = self.value;
            self.to = target;
            self.start = Some(now);
        }
        let Some(at) = self.start else {
            return false;
        };
        let t = progress(now, at, ms);
        if t >= 1. {
            *self = Self::fixed(target);
            return false;
        }
        self.value = self.from + (target - self.from) * ease(t);
        true
    }
}
#[derive(Default)]
pub struct Span {
    pub x: Track,
    pub width: Track,
}
impl Span {
    pub fn update(&mut self, now: Instant, x: f32, w: f32, animate: bool) -> bool {
        self.x.step(now, x, 200., animate) | self.width.step(now, w, 200., animate)
    }
}
#[derive(Default)]
pub struct AppMotion {
    settling: bool,
    pub x: Track,
    pub presence: Track,
    pub indicator: Track,
    pub active: Track,
    pub stack: Track,
    icon: Option<Pixels>,
    pinned: bool,
    pub closing: bool,
}
impl AppMotion {
    pub fn release(&mut self, x: f32) {
        self.x = Track::fixed(x);
        self.settling = true;
    }
    fn glide(&mut self, now: Instant, x: f32, animate: bool) -> bool {
        let moving = self
            .x
            .step(now, x, if self.settling { 160. } else { 190. }, animate);
        self.settling &= moving;
        moving
    }

    pub fn width(&self, pitch: f32) -> f32 {
        self.presence.value * pitch
    }
}
#[derive(Default)]
pub struct BarMotion {
    pub initialized: bool,
    pub zones: [Span; 3],
    pub widgets: HashMap<TaskbarModule, Span>,
    pub apps: HashMap<String, AppMotion>,
    pub music: Track,
    pub last_song: Option<(AdapterBinding, TileSnapshot)>,
    pub song_location: Option<(usize, f32, f32)>,
}
impl BarMotion {
    pub fn reconcile(
        &mut self,
        now: Instant,
        list: &[Group],
        m: TaskbarMetrics,
        animate: bool,
        mut icon: impl FnMut(&Group) -> Option<Pixels>,
    ) -> bool {
        let animate = animate && self.initialized;
        let mut moving = false;
        for (i, g) in list.iter().enumerate() {
            let x = i as f32 * m.pitch;
            let a = self.apps.entry(g.key.clone()).or_insert_with(|| AppMotion {
                x: Track::fixed(x),
                presence: Track::fixed(if g.pinned { 1. } else { 0. }),
                ..Default::default()
            });
            a.closing = false;
            a.pinned = g.pinned;
            a.icon = icon(g);
            let active = g.windows.iter().any(|w| w.is_foreground && !w.is_minimized);
            let width = if active {
                m.ind_active_w
            } else if g.windows.is_empty() {
                0.
            } else {
                m.ind_idle_w
            };
            moving |= a.glide(now, x, animate);
            moving |= a.presence.step(now, 1., 220., animate);
            moving |= a.indicator.step(now, width, 180., animate);
            moving |= a.active.step(now, active as u8 as f32, 180., animate);
            moving |= a
                .stack
                .step(now, (g.windows.len() > 1) as u8 as f32, 180., animate);
        }
        self.apps.retain(|key, a| {
            if list.iter().any(|g| g.key == *key) {
                return true;
            }
            a.closing = true;
            let keep =
                !a.pinned && a.presence.value > 0. && a.presence.step(now, 0., 200., animate);
            moving |= keep;
            keep
        });
        moving
    }
    pub fn ghosts(&self) -> impl Iterator<Item = (&str, &AppMotion, Option<&Pixels>)> {
        self.apps
            .iter()
            .filter(|(_, a)| a.closing)
            .map(|(key, a)| (key.as_str(), a, a.icon.as_ref()))
    }
}

struct Press {
    at: Instant,
    cold: bool,
    start: bool,
}
impl Press {
    fn sample(&self, now: Instant) -> (f32, f32) {
        let t = progress(now, self.at, if self.start { 160. } else { 240. });
        if t >= 1. {
            return (1., 0.);
        }
        let smooth = |v: f32| v * v * (3. - 2. * v);
        let scale = if self.start {
            1. - 0.12 * smooth(1. - (2. * t - 1.).abs())
        } else if t < 0.25 {
            1. - 0.16 * smooth(t * 4.)
        } else if t < 0.625 {
            0.84 + 0.21 * smooth((t - 0.25) / 0.375)
        } else {
            1.05 - 0.05 * smooth((t - 0.625) / 0.375)
        };
        let dy = if self.cold {
            -5. * (std::f32::consts::PI * t).sin()
        } else {
            0.
        };
        (scale, dy)
    }
}

#[derive(Default)]
pub struct TaskbarMotion {
    pub bars: HashMap<u64, BarMotion>,
    pub moving: bool,
    size: Option<Track>,
    presses: HashMap<(u64, String), Press>,
    now: Option<Instant>,
    flyout: Option<(Instant, bool)>,
    badge: Option<Instant>,
    count: Option<usize>,
    bell: Option<Track>,
}
impl TaskbarMotion {
    pub fn active(&self) -> bool {
        self.moving || !self.presses.is_empty() || self.flyout.is_some() || self.badge.is_some()
    }
    pub fn metrics(&self, size: TaskbarSize) -> TaskbarMetrics {
        TaskbarMetrics::at(self.size.map_or(size.pick(0., 1.), |t| t.value))
    }
    pub fn press(&mut self, id: u64, key: &str, cold: bool, now: Instant) {
        self.presses.insert(
            (id, key.into()),
            Press {
                at: now,
                cold,
                start: key.is_empty(),
            },
        );
        self.now = Some(now);
    }
    pub fn bounce(&self, id: u64, key: &str) -> (f32, f32) {
        if self.presses.is_empty() {
            return (1., 0.);
        }
        self.presses
            .get(&(id, key.into()))
            .map_or((1., 0.), |p| p.sample(self.now.unwrap()))
    }
    pub fn dismiss(&mut self) {
        self.flyout = None;
    }
    pub fn open(&mut self, kind: Surface, now: Instant, animate: bool) {
        self.now = Some(now);
        self.flyout = animate.then_some((now, kind == Surface::Preview));
    }
    pub fn entrance(&self) -> (f32, f32) {
        let Some((at, preview)) = self.flyout else {
            return (0., 1.);
        };
        let alpha = ease(progress(
            self.now.unwrap(),
            at,
            if preview { 130. } else { 160. },
        ));
        ((1. - alpha) * if preview { 8. } else { 12. }, alpha)
    }
    pub fn badge_scale(&self) -> f32 {
        self.badge.map_or(1., |at| {
            let t = progress(self.now.unwrap(), at, 180.);
            if t < 0.55 {
                0.6 + 0.55 * ease(t / 0.55)
            } else {
                1.15 - 0.15 * ease((t - 0.55) / 0.45)
            }
        })
    }
    pub fn bell_x(&self, empty: bool) -> f32 {
        self.bell.map_or(bell_target(empty), |b| b.value)
    }
    pub fn advance(
        &mut self,
        now: Instant,
        animate: bool,
        size: TaskbarSize,
        notices: usize,
        badge: usize,
    ) {
        self.now = Some(now);
        self.moving = false;
        let compact = size.pick(0., 1.);
        self.moving |= self
            .size
            .get_or_insert(Track::fixed(compact))
            .step(now, compact, 200., animate);
        let x = bell_target(notices == 0);
        self.moving |= self
            .bell
            .get_or_insert(Track::fixed(x))
            .step(now, x, 180., animate);
        if self.count.is_some_and(|n| badge > n) {
            self.badge = Some(now);
        }
        self.count = Some(badge);
        if !animate || badge == 0 || self.badge.is_some_and(|at| progress(now, at, 180.) >= 1.) {
            self.badge = None;
        }
        self.presses
            .retain(|_, p| animate && progress(now, p.at, if p.start { 160. } else { 240. }) < 1.);
        if !animate || self.entrance().1 >= 1. {
            self.flyout = None;
        }
    }
}
fn bell_target(empty: bool) -> f32 {
    if empty { 348. - 16. - 30. } else { 216. }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskbar::Window;
    use std::time::Duration;
    fn at(t: Instant, ms: u64) -> Instant {
        t + Duration::from_millis(ms)
    }
    fn group(key: &str) -> Group {
        Group {
            key: key.into(),
            windows: vec![Window::default()],
            ..Default::default()
        }
    }
    #[test]
    fn enter_reorder_close_and_restore_mid_exit() {
        let start = Instant::now();
        let m = TaskbarSize::Normal.metrics();
        let mut b = BarMotion::default();
        let step = |b: &mut BarMotion, ms, keys: &[&str]| {
            let groups = keys.iter().map(|k| group(k)).collect::<Vec<_>>();
            b.reconcile(at(start, ms), &groups, m, true, |_| {
                Some(Pixels::from_rgba(1, 1, vec![255; 4]))
            })
        };
        assert!(!step(&mut b, 0, &["a"]));
        b.initialized = true;
        assert!(step(&mut b, 10, &["a", "b"]));
        assert_eq!(b.apps["b"].width(m.pitch), 0.);
        assert!(step(&mut b, 120, &["a", "b"]));
        assert!((1.0..44.).contains(&b.apps["b"].width(m.pitch)));
        assert!(!step(&mut b, 230, &["a", "b"]));
        assert!(step(&mut b, 240, &["b", "a"]));
        assert!(step(&mut b, 335, &["b", "a"]));
        assert!((0.1..44.).contains(&b.apps["a"].x.value));
        assert!(!step(&mut b, 430, &["b", "a"]));
        assert_eq!(b.apps["a"].x.value, 44.);
        assert!(step(&mut b, 440, &["a"]));
        assert!(step(&mut b, 540, &["a"]));
        let (_, g, im) = b.ghosts().next().unwrap();
        assert!(im.is_some() && (0.1..44.).contains(&g.width(m.pitch)));
        let width = g.width(m.pitch);
        assert!(step(&mut b, 541, &["b", "a"]));
        assert_eq!(b.apps["b"].width(m.pitch), width);
        assert_eq!(b.ghosts().count(), 0);
        assert!(!step(&mut b, 800, &["b", "a"]));
        assert!(step(&mut b, 810, &["a"]));
        assert!(!step(&mut b, 1010, &["a"]));
        assert!(!b.apps.contains_key("b"));
        assert_eq!(b.apps["a"].x.value, 0.);
    }
    #[test]
    fn indicator_stack_and_reduced_motion() {
        let t = Instant::now();
        let mut b = BarMotion::default();
        let m = TaskbarSize::Compact.metrics();
        let mut g = group("a");
        g.pinned = true;
        b.reconcile(t, &[g.clone()], m, false, |_| None);
        b.initialized = true;
        g.windows[0].is_foreground = true;
        g.windows.push(Window::default());
        for ms in [0, 90] {
            assert!(b.reconcile(at(t, ms), &[g.clone()], m, true, |_| None));
        }
        let a = &b.apps["a"];
        assert!((5.1..12.).contains(&a.indicator.value));
        assert!(a.active.value > 0. && a.active.value < 1. && a.stack.value == a.active.value);
        assert!(!b.reconcile(at(t, 180), &[g.clone()], m, true, |_| None));
        assert_eq!(b.apps["a"].indicator.value, 12.);
        g.windows.clear();
        assert!(!b.reconcile(at(t, 181), &[g, group("b")], m, false, |_| None));
        assert_eq!(b.apps["a"].indicator.value, 0.);
        assert_eq!(b.apps["b"].width(m.pitch), 35.);
        assert!(!b.reconcile(at(t, 182), &[], m, false, |_| None));
        assert!(b.apps.is_empty());
    }
    #[test]
    fn launch_hop_start_bounce_and_idle() {
        let t = Instant::now();
        let mut a = TaskbarMotion::default();
        a.press(1, "app", true, t);
        a.press(1, "", false, t);
        a.advance(at(t, 60), true, TaskbarSize::Normal, 0, 0);
        assert!((a.bounce(1, "app").0 - 0.84).abs() < 0.001);
        assert!(a.bounce(1, "").0 < 1.);
        a.advance(at(t, 120), true, TaskbarSize::Normal, 0, 0);
        assert_eq!(a.bounce(1, "app").1, -5.);
        a.advance(at(t, 160), true, TaskbarSize::Normal, 0, 0);
        assert!(a.bounce(1, "app").0 > 1.);
        assert_eq!(a.bounce(1, ""), (1., 0.));
        a.advance(at(t, 240), true, TaskbarSize::Normal, 0, 0);
        assert_eq!(a.bounce(1, "app"), (1., 0.));
        assert!(!a.active());
    }
    #[test]
    fn spans_size_bell_badge_and_snap() {
        let t = Instant::now();
        let mut span = Span::default();
        span.update(t, 100., 200., false);
        assert!(span.update(t, 80., 240., true));
        assert!(span.update(at(t, 100), 80., 240., true));
        assert_eq!((span.x.value, span.width.value), (82.5, 235.));
        assert!(!span.update(at(t, 200), 80., 240., true));
        assert_eq!((span.x.value, span.width.value), (80., 240.));
        let mut a = TaskbarMotion::default();
        assert_eq!(a.bell_x(false), 216.);
        assert_eq!(a.bell_x(true), 302.);
        a.advance(t, true, TaskbarSize::Normal, 2, 2);
        for ms in [1, 91] {
            a.advance(at(t, ms), true, TaskbarSize::Compact, 0, 0);
        }
        assert!((216.1..302.).contains(&a.bell_x(true)));
        assert!((32.1..40.).contains(&a.metrics(TaskbarSize::Compact).slot));
        a.advance(at(t, 201), true, TaskbarSize::Compact, 0, 0);
        assert_eq!(a.bell_x(true), 302.);
        assert!(!a.active());
        a.advance(at(t, 220), true, TaskbarSize::Compact, 2, 2);
        assert!(a.badge_scale() < 1.);
        a.press(1, "a", true, at(t, 221));
        a.open(Surface::Menu, at(t, 222), true);
        a.advance(at(t, 223), false, TaskbarSize::Normal, 2, 2);
        assert_eq!(a.bell_x(false), 216.);
        assert_eq!(a.entrance(), (0., 1.));
        assert_eq!(a.metrics(TaskbarSize::Normal).slot, 40.);
        assert!(!a.active());
    }
    #[test]
    fn preview_and_flyout_entrance_settle() {
        for (kind, dy, ms) in [
            (Surface::Preview, 8., 130),
            (Surface::Notifications, 12., 160),
        ] {
            let t = Instant::now();
            let mut a = TaskbarMotion::default();
            a.open(kind, t, true);
            assert_eq!(a.entrance(), (dy, 0.));
            a.advance(at(t, ms / 2), true, TaskbarSize::Normal, 0, 0);
            assert_eq!(a.entrance(), (dy / 8., 0.875));
            a.advance(at(t, ms), true, TaskbarSize::Normal, 0, 0);
            assert_eq!(a.entrance(), (0., 1.));
            assert!(!a.active());
            a.open(kind, t, false);
            assert!(!a.active());
        }
    }
}

#[test]
fn drag_follows_pointer_and_settles() {
    let drag = |dx| super::TaskDrag::new(1, String::new(), 1, dx, 44., 3);
    assert_eq!(drag(-100.).x(44.), 0.);
    assert_eq!(drag(100.).x(44.), 88.);
    assert_eq!(drag(21.9).target, 1);
    assert_eq!(drag(22.).target, 2);
    let mut a = AppMotion::default();
    let now = Instant::now();
    a.release(drag(29.).x(44.));
    assert!(a.glide(now, 88., true));
    assert_eq!(a.x.value, 73.);
    assert!(a.glide(now + std::time::Duration::from_millis(80), 88., true));
    assert!(a.x.value > 80. && a.x.value < 88.);
    assert!(!a.glide(now + std::time::Duration::from_millis(160), 88., true));
    assert_eq!(a.x.value, 88.);
}
