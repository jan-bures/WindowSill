use super::*;
use rune::{Live, Phase, ScrollPos};

#[derive(Clone, Copy, Debug, Default)]
struct Geometry {
    viewport: f32,
    max: f32,
    offset: f32,
    top: f32,
    height: f32,
    travel: f32,
}
impl Geometry {
    const STEP: f32 = 14.;
    fn new(h: f32, max: f32, offset: f32) -> Self {
        if max <= 1. || h <= 2. * Self::STEP {
            return Self::default();
        }
        let lane = h - 2. * Self::STEP;
        let height = (lane * h / (h + max)).max(28.).min(lane);
        let travel = lane - height;
        let offset = offset.clamp(0., max);
        Self {
            viewport: h,
            max,
            offset,
            top: Self::STEP + travel * offset / max,
            height,
            travel,
        }
    }
    fn drag(self, dy: f32) -> f32 {
        if self.travel <= 0. {
            return self.offset;
        }
        (self.offset + dy * self.max / self.travel).clamp(0., self.max)
    }
    fn jump(self, y: f32) -> Option<f32> {
        let delta = if y < Self::STEP {
            -80.
        } else if y >= self.viewport - Self::STEP {
            80.
        } else if y < self.top {
            -0.85 * self.viewport
        } else if y > self.top + self.height {
            0.85 * self.viewport
        } else {
            return None;
        };
        Some((self.offset + delta).clamp(0., self.max))
    }
    fn bounds(expanded: bool) -> (f32, f32) {
        if expanded { (4., 6.) } else { (5.75, 2.5) }
    }
}
pub(crate) struct Overlay {
    position: std::rc::Rc<std::cell::Cell<Geometry>>,
    offset: Live<[f32; 2]>,
    height: Live<f32>,
    visible: Live<f32>,
    hover: bool,
    drag: Option<Geometry>,
}
impl Default for Overlay {
    fn default() -> Self {
        Self {
            position: Default::default(),
            offset: Live::new([0.; 2]),
            height: Live::new(0.),
            visible: Live::new(0.),
            hover: false,
            drag: None,
        }
    }
}
impl Overlay {
    pub(crate) fn offset_y(&self) -> f32 {
        self.position.get().offset
    }
    fn select<'a>(s: &'a mut State, key: &str) -> &'a mut Self {
        if matches!(key, "notification-list" | "usage-list" | "settings-list") {
            &mut s.shell.right.scrollbar
        } else {
            &mut s.scrollbar
        }
    }
    pub(super) fn watch(&self, viewport: El) -> El {
        let (position, offset, height, visible) = (
            self.position.clone(),
            self.offset.clone(),
            self.height.clone(),
            self.visible.clone(),
        );
        // Scroll observers run after layout, including wheel and keyboard motion without a view rebuild.
        viewport.chain_scroll_offset(move |p: ScrollPos| {
            let g = Geometry::new(p.viewport[1], p.max[1], p.offset[1]);
            position.set(g);
            offset.set([0., g.top]);
            height.set(g.height);
            visible.set(if g.max > 1. { 1. } else { 0. });
        })
    }
    pub(super) fn view(&self, t: Theme, key: &'static str, h: f32) -> El {
        let expanded = self.hover || self.drag.is_some();
        let (x, width) = Geometry::bounds(expanded);
        let mut zone = el()
            .key(format!("{key}-scrollbar"))
            .size(14., h)
            .live_opacity(&self.visible)
            .focusable(false)
            .on_hover_change(move |s: &mut State, on, tx| {
                Self::select(s, key).hover = on;
                tx.animated()
            })
            .on_drag(move |s: &mut State, d, tx| {
                let bar = Self::select(s, key);
                if d.cancelled() {
                    bar.drag = None;
                    return;
                }
                if d.phase == Phase::Down {
                    let g = bar.position.get();
                    if let Some(y) = g.jump(d.y) {
                        tx.scroll_to_instant(key, 0., y);
                    } else {
                        bar.drag = Some(g);
                    }
                } else if let Some(origin) = bar.drag {
                    tx.scroll_to_instant(key, 0., origin.drag(d.dy));
                    if d.phase == Phase::Up {
                        bar.drag = None;
                    }
                }
                tx.instant();
            });
        if expanded {
            zone = zone.child(
                el().absolute(1., 0.)
                    .size(12., h)
                    .radius(6.)
                    .fill(t.field.alpha(0.63))
                    .border(1., t.fg.alpha(0.10))
                    .inert(),
            );
            for (arrow, y) in [("▲", 0.), ("▼", h - 14.)] {
                zone = zone.child(
                    row()
                        .size(14., 14.)
                        .absolute(0., y)
                        .center()
                        .child(label(arrow, 9., 500., t.muted))
                        .inert(),
                );
            }
        }
        zone.child(
            el().key("scroll-thumb")
                .absolute(x, 0.)
                .w(width)
                .live_height(&self.height)
                .live_offset(&self.offset)
                .radius(width / 2.)
                .fill(t.fg.alpha(if expanded { 0.57 } else { 0.36 }))
                .inert(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::Geometry as G;
    #[test]
    fn hidden_and_expanded_bounds() {
        for m in [-1., 0., 1.] {
            assert_eq!(G::new(400., m, 0.).height, 0.)
        }
        for e in [false, true] {
            let (x, w) = G::bounds(e);
            assert_eq!(2. * x + w, 14.);
            assert_eq!(w, if e { 6. } else { 2.5 })
        }
        assert_eq!(G::new(400., 400., 0.).height, 186.);
        assert_eq!(G::new(400., 50000., 0.).height, 28.);
    }
    #[test]
    fn drag_roundtrip_and_bounds() {
        let g = G::new(400., 5000., 0.);
        for y in [0., 150., 2000., 5000.] {
            let at = G::new(400., 5000., y);
            assert!((g.drag(at.top - g.top) - y).abs() < 0.001);
        }
        assert_eq!(g.drag(-10.), 0.);
        assert_eq!(g.drag(400.), 5000.);
    }
    #[test]
    fn page_and_step() {
        let g = G::new(400., 1000., 500.);
        for (y, target) in [(0., 420.), (399., 580.), (20., 160.), (380., 840.)] {
            assert_eq!(g.jump(y), Some(target))
        }
        assert_eq!(g.jump(200.), None);
        assert_eq!(G::new(400., 1000., 25.).jump(1.), Some(0.));
        assert_eq!(G::new(400., 1000., 990.).jump(398.), Some(1000.));
    }
}
