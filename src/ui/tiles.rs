use super::*;
use attention::Mark;
use board::{AppTile, FolderColor, FolderTile, Placement, STEP, TileSize, TileStyle, TileSurface};

fn badge(mark: Mark, width: f32) -> El {
    let text = mark.text();
    let (w, h) = if let Some(n) = &text {
        (
            if n.len() == 3 { 34. } else { 26. },
            if width == board::UNIT { 18. } else { 22. },
        )
    } else {
        (14., 14.)
    };
    let mut pill = el()
        .absolute(width - w - 4., 4.)
        .size(w, h)
        .radius(h / 2.)
        .fill(rgb(0x263e60))
        .border(2., WHITE)
        .center()
        .a11y_hidden()
        .inert();
    if let Some(n) = text {
        pill = pill.child(label(n, 11., 600., WHITE))
    }
    pill
}
fn metro_mark(mark: Mark, edge: f32, top: f32, c: Color) -> El {
    if let Some(n) = mark.text() {
        right(n, edge, top, 32., 15., 600., c)
    } else {
        el().absolute(edge - 6., top + 8.)
            .size(6., 6.)
            .radius(3.)
            .fill(c)
            .inert()
            .a11y_hidden()
    }
}
fn live_mark(attention: Option<Mark>, app_mark: Option<Mark>) -> Option<Mark> {
    match (attention, app_mark) {
        (Some(Mark::Count(n)), _) => Some(Mark::Count(n)),
        (_, Some(Mark::Count(n))) => Some(Mark::Count(n)),
        (Some(Mark::Dot), _) | (_, Some(Mark::Dot)) => Some(Mark::Dot),
        (None, None) => None,
    }
}
fn primary(s: &State, p: &Placement, title: String, fill: Color, tab: bool) -> El {
    let (w, h) = p.size.pixels();
    let id = &p.instance_id;
    if s.editor
        .moving
        .as_ref()
        .is_some_and(|m| m.drag && m.block.contains(id))
    {
        // This is the inert floating copy. Only the original owns capture.
        return el().size(w, h).absolute(0., 0.).radius(7.).fill(fill);
    }
    target(s, p, title, fill, tab)
}
fn target(s: &State, p: &Placement, title: String, fill: Color, tab: bool) -> El {
    let (w, h) = p.size.pixels();
    let id = &p.instance_id;
    let (press, context, drag, focus) = (id.clone(), id.clone(), id.clone(), id.clone());
    let tip_text = s.title(id).to_owned();
    let mut target = el()
        .key(format!("tile-{id}"))
        .role("button")
        .label(&title)
        .size(w, h)
        .absolute(0., 0.)
        .radius(7.)
        .fill(fill)
        .focusable(true)
        .tab_index(if tab { 0 } else { -1 })
        .hover_brightness(1.09)
        .press_brightness(0.9)
        .no_focus_ring()
        .on_focus_change(move |s: &mut State, on, tx| {
            if on {
                s.editor.keyboard_focus = tx.focus_visible();
                s.remember(&focus)
            }
        })
        .on_press(move |s: &mut State, tx: &mut Tx| s.activate_tile(&press, tx))
        .on_secondary_press(move |s: &mut State, p, tx| {
            s.editor.keyboard_focus = false;
            s.tile_menu(&context, tx);
            s.fly.anchor = [p.x, p.y]
        })
        .on_drag(move |s: &mut State, d, tx| s.drag(&drag, d, tx));
    if s.editor.editing {
        let hot = id.clone();
        let split = s.split_start();
        if !split && !tip_text.is_empty() {
            target = target.help(&tip_text);
        }
        target = target
            .role("checkbox")
            .checked(s.editor.selected_tiles.contains(id))
            .on_hover_change(move |s: &mut State, on, tx| {
                if on {
                    s.editor.hot_tile = Some(hot.clone());
                    if split && !tip_text.is_empty() {
                        s.schedule_text_tooltip(tip_text.clone(), tx);
                    }
                } else {
                    if s.editor.hot_tile.as_ref() == Some(&hot) {
                        s.editor.hot_tile = None;
                    }
                    if split && !tip_text.is_empty() {
                        s.clear_tooltip_if(&tip_text);
                    }
                }
            });
    } else {
        target = tip(s, target, tip_text);
    }
    target
}
fn caption(name: &str, w: f32, h: f32, color: Color) -> El {
    row()
        .size(w - 12., 18.)
        .absolute(6., h - 24.)
        .center()
        .a11y_hidden()
        .child(label(name, 12., 400., color).truncate())
}
#[derive(Clone, Copy)]
struct Slice {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}
impl Slice {
    fn offset(self, x: f32, y: f32) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
            ..self
        }
    }
    fn image(self, s: &State, w: f32, h: f32, id: &str) -> El {
        el().absolute(0., 0.)
            .size(w, h)
            .clip_rounded(7.)
            .inert()
            .a11y_hidden()
            .child(
                el().key(format!("wallpaper-{id}"))
                    .absolute(-self.x, -self.y)
                    .size(self.width, self.height)
                    .pixels_fit(
                        s.background.pixels.as_ref().unwrap_or(&s.silk),
                        SurfaceFit::Fill,
                    ),
            )
            .child(
                el().absolute(0., 0.)
                    .size(w, h)
                    .gradient(Color::BLACK.alpha(0.18), Color::BLACK.alpha(0.52))
                    .radius(7.)
                    .border(1., WHITE.alpha(0.14)),
            )
    }
}
fn folder(s: &State, t: Theme, f: &FolderTile, tab: bool, now: Instant, slice: Slice) -> El {
    let (w, h) = f.size.pixels();
    let mut folder_count = 0u32;
    let mut folder_dot = false;
    for child in f
        .children
        .iter()
        .filter(|child| child.badge_mode != board::BadgeMode::Hidden)
    {
        if let Some(idx) = s.app_index(&child.key)
            && let Some(m) = s.app_badge_for_app(&s.apps[idx])
        {
            match m {
                Mark::Count(n) => folder_count = folder_count.saturating_add(n),
                Mark::Dot => folder_dot = true,
            }
        }
    }
    let mark = if folder_count > 0 {
        Some(Mark::Count(folder_count))
    } else if folder_dot {
        Some(Mark::Dot)
    } else {
        s.attention.folder(f, now)
    };
    let count = f.children.len();
    let title = format!(
        "{}, folder, {count} item{}{}",
        s.title(&f.instance_id),
        if count == 1 { "" } else { "s" },
        if mark.is_some() {
            ", needs attention"
        } else {
            ""
        }
    );
    let dark = s.prefs.dark;
    let (fill, edge, ink) = match f.color {
        FolderColor::Default if dark => (rgb(0x2c2c2c).alpha(0.90), WHITE.alpha(0.18), WHITE),
        FolderColor::Default => (rgb(0xf5f5f5).alpha(0.84), rgb(0x1a1a1a).alpha(0.18), t.fg),
        FolderColor::Light => (rgb(0xfafafa), rgb(0x1a1a1a).alpha(0.16), rgb(0x1a1a1a)),
        color => (rgb(color.rgb().unwrap()), WHITE.alpha(0.12), WHITE),
    };
    if s.editor.open.as_ref() == Some(&f.instance_id) {
        return primary(
            s,
            f,
            format!("Collapse {}", s.title(&f.instance_id)),
            fill.alpha(0.82),
            tab,
        )
        .border(1., edge)
        .center()
        .child(glyph('\u{e70e}', 22., ink).key("collapse-chevron").inert());
    }
    let image = f.color == FolderColor::Default && s.prefs.tile_style == TileStyle::BackgroundImage;
    let ink = if image { WHITE } else { ink };
    let mut b = primary(s, f, title, fill, tab).shadow(0., 2., Color::BLACK.alpha(0.08));
    b = if image {
        b.child(slice.image(s, w, h, &f.instance_id))
    } else {
        b.border(1., edge)
    };
    let (cols, size, gap, top) = match f.size {
        TileSize::Small => (2, 20., 2., 17.),
        TileSize::Medium => (2, 29., 5., 12.),
        TileSize::Wide => (4, 30., 8., 10.),
        TileSize::Large => (4, 36., 9., 12.),
    };
    let n = f.children.len().min(f.size.capacity());
    let top = if n <= cols && f.size != TileSize::Small {
        ((h - 24. - size) / 2.).round()
    } else {
        top
    };
    let left = ((w - (size + gap) * cols.min(n) as f32 + gap) / 2.).round();
    for (i, a) in f.children.iter().take(n).enumerate() {
        if let Some(index) = s.app_index(&a.key) {
            b = b.child(
                normal_icon(t, &s.apps[index], size)
                    .key(format!("preview-{}-{i}", f.instance_id))
                    .absolute(
                        left + (i % cols) as f32 * (size + gap),
                        top + (i / cols) as f32 * (size + gap),
                    )
                    .inert(),
            )
        }
    }
    if f.size != TileSize::Small {
        b = b.child(caption(&f.label, w, h, ink))
    }
    if let Some(mark) = mark {
        b = b.child(badge(mark, w))
    }
    b
}
fn app(s: &State, t: Theme, tile: &AppTile, tab: bool, now: Instant, slice: Slice) -> El {
    let (w, h) = tile.size.pixels();
    let Some(i) = s.app_index(&tile.key) else {
        return el();
    };
    let a = &s.apps[i];
    let name = &a.source.name;
    let (bg, fg) = match tile.surface {
        TileSurface::Accent => (rgb(a.color), WHITE),
        TileSurface::Light => (rgb(0xfafafa), rgb(0x1a1a1a)),
    };
    let app_mark = if tile.badge_mode == board::BadgeMode::Hidden {
        None
    } else {
        s.app_badge_for_app(a)
    };
    let mark = live_mark(s.attention.mark(tile, now), app_mark);
    let title = match (&tile.adapter, mark) {
        (board::AdapterBinding::ToDo(_), Some(Mark::Dot)) => format!("{name}, open tasks"),
        (board::AdapterBinding::ToDo(_), Some(Mark::Count(1))) => format!("{name}, 1 open task"),
        (board::AdapterBinding::ToDo(_), Some(Mark::Count(n))) => format!("{name}, {n} open tasks"),
        (_, Some(m)) => m.describe(name),
        _ => name.clone(),
    };
    let snapshot = s.live.view(tile);
    if let Some(view) = snapshot
        && let Some(live) = live_tile(s, t, tile, a, view, bg, fg, tab, now, app_mark)
    {
        return live;
    }
    let style = if tile.surface == TileSurface::Light {
        TileStyle::IconColor
    } else {
        s.prefs.tile_style
    };
    let (bg, fg) = match style {
        TileStyle::IconColor => (bg, fg),
        TileStyle::Accent => (rgb(s.prefs.tile_accent.unwrap_or(s.system_accent)), WHITE),
        TileStyle::Transparent if s.prefs.dark => (WHITE.alpha(0.08), WHITE),
        TileStyle::Transparent => (t.fg.alpha(0.06), t.fg),
        TileStyle::BackgroundImage => (Color::BLACK, WHITE),
    };
    let mut b = primary(s, tile, title, bg, tab);
    if style == TileStyle::BackgroundImage {
        b = b.child(slice.image(s, w, h, &tile.instance_id));
    }
    if style == TileStyle::Transparent {
        b = b.border(1., t.fg.alpha(0.12)).hover_fill(t.fg.alpha(0.12));
    }
    if tile.size == TileSize::Small
        && let Some(Mark::Count(n)) = mark
    {
        let text = if n > 99 { "99+".into() } else { n.to_string() };
        let (icon_side, font_size, gap) = match text.len() {
            3.. => (20., 12.5, 2.),
            2 => (22., 15., 3.5),
            _ => (24., 17., 4.),
        };
        b = b.child(
            row()
                .size(w, h)
                .center()
                .gap(gap)
                .a11y_hidden()
                .inert()
                .child(normal_icon(t, a, icon_side))
                .child(label(text, font_size, 450., fg)),
        );
    } else {
        let side = match tile.size {
            TileSize::Small => 30.,
            TileSize::Medium => 48.,
            TileSize::Wide => 54.,
            TileSize::Large => 88.,
        };
        let top = if tile.size == TileSize::Small {
            12.
        } else {
            ((h - side - 16.) / 2.).round()
        };
        b = b.child(normal_icon(t, a, side).absolute((w - side) / 2., top));
        if tile.size != TileSize::Small {
            b = b.child(
                label(name, 12., 400., fg)
                    .w(w - 16. - if mark.is_some() { 34. } else { 0. })
                    .truncate()
                    .absolute(8., h - 22.)
                    .a11y_hidden()
                    .inert(),
            );
        }
        if let Some(mark) = mark {
            b = b.child(if tile.size == TileSize::Small {
                el().absolute(w - 11., h - 11.)
                    .size(6., 6.)
                    .radius(3.)
                    .fill(fg)
                    .a11y_hidden()
                    .inert()
            } else {
                metro_mark(mark, w - 8., h - 27., fg)
            })
        }
    }
    b
}
fn face(s: &State, t: Theme, id: &str, tab: bool, now: Instant, slice: Slice) -> Option<El> {
    if let Some(f) = s.prefs.folder(id) {
        Some(folder(s, t, f, tab, now, slice))
    } else {
        Some(app(s, t, s.prefs.app(id)?, tab, now, slice))
    }
}
pub(super) fn floating(s: &State, t: Theme) -> Option<El> {
    let m = s.editor.moving.as_ref().filter(|m| m.drag)?;
    let (w, h) = (
        board::span_px(m.block.span.0),
        board::span_px(m.block.span.1),
    );
    let tile = el()
        .key("drag-floating")
        .size(w, h)
        .absolute(m.cursor[0] - m.grab[0], m.cursor[1] - m.grab[1])
        .instant_changes()
        .inert()
        .a11y_hidden();
    // Once a merge is armed, carry a compact copy at the grip. The full
    // target, its caption and the outer ring remain legible behind it.
    if m.combine.is_some() {
        let app = &s.apps[s.app_index(&s.prefs.app(&m.id)?.key)?];
        let chip = el()
            .key("merge-grip")
            .absolute(m.grab[0] - 19., m.grab[1] - 19.)
            .size(38., 38.)
            .radius(8.)
            .shadow(3., 6., Color::BLACK.alpha(0.35))
            .fill(t.field)
            .border(1., t.accent)
            .child(normal_icon(t, app, 26.).absolute(6., 6.))
            .child(
                el().absolute(24., 24.)
                    .size(20., 20.)
                    .radius(10.)
                    .fill(rgb(0x004494))
                    .border(1., WHITE)
                    .center()
                    .child(glyph('\u{e710}', 12., WHITE)),
            );
        return Some(tile.child(chip));
    }
    let mut tile = tile.opacity(0.91);
    let [left, top, width, height] = s.editor.root.get();
    let slice = Slice {
        x: m.cursor[0] - m.grab[0] - left - board::inset(width),
        y: m.cursor[1] - m.grab[1] - top,
        width: board::span_px(board::columns(width)),
        height,
    };
    for p in &m.block.cells {
        let (w, h) = p.size.pixels();
        tile = tile.child(
            el().key(format!("floating-{}", p.instance_id))
                .absolute(f32::from(p.anchor.0) * STEP, f32::from(p.anchor.1) * STEP)
                .size(w, h)
                .radius(7.)
                .shadow(6., 10., Color::BLACK.alpha(0.35))
                .child(face(
                    s,
                    t,
                    &p.instance_id,
                    false,
                    Instant::now(),
                    slice.offset(f32::from(p.anchor.0) * STEP, f32::from(p.anchor.1) * STEP),
                )?)
                .child(
                    el().absolute(0., 0.)
                        .size(w, h)
                        .radius(7.)
                        .border(1., WHITE.alpha(0.65)),
                )
                .inert(),
        );
    }
    Some(tile)
}
fn animate(node: El, reduced: bool) -> El {
    if reduced {
        node
    } else {
        node.animate_layout()
            .frame_motion(rune::Curve::tween(0.16, rune::Easing::EASE_OUT))
    }
}

pub(super) fn canvas(s: &State, t: Theme, width: f32, reduced: bool) -> El {
    let cols = board::columns(width);
    let inset = board::inset(width);
    let w = board::span_px(cols);
    let sections = s.sections(cols);
    let mut surface = el()
        .key("root-grid")
        .on_secondary_press(personalize)
        .role("group")
        .label("Pinned apps")
        .drawn_rect_into(&s.editor.root);
    let mut height = 0f32;
    let mut line = None;
    let insert = s.editor.moving.as_ref().and_then(|m| m.insert);
    let slot = insert.or_else(|| s.editor.group_drag.map(|(_, slot)| slot));
    let reserve = insert
        .and_then(|_| s.editor.moving.as_ref())
        .map_or(0., |m| board::span_px(m.block.span.1) + editor::GROUP_GAP);
    let canvas_height = sections.last().map_or(0., |r| r.bottom) + reserve;
    let mut extra = 0.;
    for r in &sections {
        if insert == Some(r.index) {
            extra = reserve;
        }
        let g = &s.prefs.groups[r.index];
        if r.top > r.header {
            let head = group_header(s, t, g, w);
            surface = surface.child(animate(head.absolute(inset, r.header + extra), reduced));
        }
        let slice = Slice {
            x: 0.,
            y: r.top + extra,
            width: w,
            height: canvas_height,
        };
        let body = tiles(s, t, width, r, None, reduced, slice);
        surface = surface.child(animate(body.absolute(0., r.top + extra), reduced));
        height = r.bottom + extra;
        if slot == Some(r.index) {
            line = Some(if r.index == 0 {
                0.
            } else {
                r.header - editor::GROUP_GAP / 2.
            });
        }
    }
    if slot == Some(sections.len()) {
        line = Some(height + editor::GROUP_GAP / 2.);
    }
    if s.editor.moving.as_ref().is_some_and(|m| m.drag) {
        height += 2. * STEP;
    }
    if let Some(y) = line {
        let mut bar = el()
            .key("group-insertion")
            .absolute(inset, y)
            .size(w, 3.)
            .fill(t.accent)
            .inert();
        if insert.is_some()
            && let Some(m) = &s.editor.moving
        {
            for (i, p) in m.block.at(m.point).enumerate() {
                let (w, h) = p.size.pixels();
                let top = y + editor::GROUP_GAP / 2. + STEP * f32::from(p.anchor.1);
                height = height.max(top + h);
                surface = surface.child(
                    el().key(if i == 0 {
                        "outline".to_owned()
                    } else {
                        format!("outline-{i}")
                    })
                    .absolute(inset + STEP * f32::from(p.anchor.0), top)
                    .size(w, h)
                    .radius(7.)
                    .fill(t.accent.alpha(0.12))
                    .border(2., t.accent)
                    .instant_changes()
                    .inert(),
                );
            }
            bar = bar.child(
                el().absolute((w - 194.) / 2., -12.)
                    .size(194., 27.)
                    .radius(4.)
                    .center()
                    .fill(t.accent)
                    .child(label("Drop to create new group", 13., 600., t.on_accent)),
            );
        }
        surface = surface.child(bar);
    }
    surface.size(width, height).min_h(height)
}
fn group_header(s: &State, t: Theme, g: &board::TileGroup, w: f32) -> El {
    let id = &g.id;
    let h = editor::GROUP_HEADER;
    let unnamed = g.label.trim().is_empty();
    let hot = s.editor.hot_group.as_ref() == Some(id);
    let hover = id.clone();
    let edit = id.clone();
    let menu = id.clone();
    let grip = id.clone();
    let drag = id.clone();
    let title = if unnamed { "Name group" } else { &g.label };
    let mut head =
        el().key(format!("header-{id}"))
            .size(w, h)
            .on_hover_change(move |s: &mut State, on, _| {
                if on {
                    s.editor.hot_group = Some(hover.clone())
                } else if s.editor.hot_group.as_ref() == Some(&hover) {
                    s.editor.hot_group = None;
                }
            });
    let name = if s.editor.renaming && s.editor.editing_group.as_ref() == Some(id) {
        name_field(s, t, w - 34., h, "Group name")
    } else {
        btn(format!("group-{id}"), title, t)
            .size(w - 34., h)
            .absolute(0., 0.)
            .hover_fill(t.fg.alpha(0.055))
            .radius(3.)
            .on_press(move |s: &mut State, tx: &mut Tx| s.edit_group(&edit, tx))
            .on_secondary_press(move |s: &mut State, p, tx| s.group_menu(&menu, [p.x, p.y], tx))
            .child(
                label(title, 14., 600., if unnamed { t.muted } else { t.fg })
                    .role("heading")
                    .absolute(0., ((h - 19.) / 2.).round())
                    .w(w - 40.)
                    .truncate()
                    .inert(),
            )
    };
    let right = id.clone();
    let mut handle = tip(
        s,
        btn(format!("grip-{id}"), "Group actions", t)
            .size(34., h)
            .absolute(w - 34., 0.)
            .on_drag(move |s: &mut State, d, tx| s.drag_group(&drag, d, tx))
            .on_secondary_press(move |s: &mut State, p, tx| s.group_menu(&right, [p.x, p.y], tx))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                let [x, y, width, _] = s.editor.root.get();
                if let Some(i) = s.prefs.group_index(&grip)
                    && let Some(r) = s.sections(s.cols()).get(i)
                {
                    s.group_menu(
                        &grip,
                        [x + width - board::inset(width) - 34., y + r.top],
                        tx,
                    )
                }
            }),
        "Drag to reorder or click for group actions",
    );
    if unnamed || hot || s.editor.editing || s.editor.group_drag.is_some() {
        handle = handle.child(
            glyph(
                '\u{e700}',
                14.,
                if hot { t.fg } else { t.muted.alpha(0.62) },
            )
            .inert(),
        );
    }
    head = head.child(name).child(handle);
    head
}
fn tiles(
    s: &State,
    t: Theme,
    width: f32,
    r: &editor::Section,
    parent: Option<&str>,
    reduced: bool,
    slice: Slice,
) -> El {
    let cols = board::columns(width);
    let group = &s.prefs.groups[r.index];
    let child = parent.is_some();
    let inset = board::inset(width);
    let moving = s.editor.moving.as_ref();
    let crossing =
        moving.filter(|m| m.parent != s.parent(&m.id) || s.prefs.owner(&m.id) != Some(m.group));
    let grid = if child {
        moving
            .filter(|m| m.parent.as_deref() == parent)
            .and_then(|m| m.preview.as_ref())
            .unwrap_or(&s.prefs.board)
            .grid(parent, cols)
    } else {
        r.grid.clone()
    };
    let cut = if child { None } else { r.cut };
    let tray_y = f32::from(cut.unwrap_or(0)) * STEP;
    let tray_height = r.tray;
    let offset = tray_height + board::GAP;
    let at = |p: &Placement| {
        (
            inset + f32::from(p.anchor.0) * STEP,
            f32::from(p.anchor.1) * STEP
                + if cut.is_some_and(|row| p.anchor.1 >= row) {
                    offset
                } else {
                    0.
                },
        )
    };
    let bottom = |p: &Placement| at(p).1 + p.size.pixels().1;
    let mut height = grid.iter().map(bottom).fold(0., f32::max);
    let mut surface = if child {
        el().key("child-grid")
            .role("group")
            .label("Folder contents")
            .drawn_rect_into(&s.editor.children)
    } else {
        el().key(format!("grid-{}", group.id))
            .role("group")
            .label(&group.label)
    };
    if s.editor.editing && s.editor.moving.is_none() {
        let index = r.index;
        let owner = parent.map(str::to_owned);
        surface = surface.child(
            el().key(format!("marquee-base-{}", parent.unwrap_or(&group.id)))
                .absolute(0., 0.)
                .size(width, height)
                .on_drag(move |s: &mut State, d, tx| {
                    s.marquee_drag(index, owner.as_deref(), d, tx)
                }),
        );
    }
    if !child {
        height = height.max(r.bottom - r.top);
        // Keep the original tray mounted even when the candidate would
        // dissolve it. Its child owns the drag until pointer-up.
        for p in &group.items {
            let Some(f) = s.prefs.folder(&p.instance_id) else {
                continue;
            };
            let open = cut.is_some() && s.editor.open.as_ref() == Some(&p.instance_id);
            let w = board::span_px(cols);
            let mut tray = el()
                .key(format!("tray-clip-{}", p.instance_id))
                .absolute(
                    inset,
                    if open {
                        tray_y
                    } else {
                        at(p).1 + p.size.pixels().1 + board::GAP
                    },
                )
                .size(w, if open { tray_height } else { 0. })
                .clip_rounded(0.);
            if open {
                tray = tray.drawn_rect_into(&s.editor.tray).child(
                    el().key("folder-tray")
                        .size(w, tray_height)
                        .absolute(0., 0.)
                        .child(toolbar(s, t, w, f).absolute(0., 0.))
                        .child(
                            tiles(
                                s,
                                t,
                                w,
                                r,
                                Some(&f.instance_id),
                                reduced,
                                slice.offset(0., tray_y + editor::CONTENT),
                            )
                            .absolute(0., editor::CONTENT),
                        ),
                );
            }
            surface = surface.child(animate(tray, reduced));
        }
    }
    let active = s
        .editor
        .active
        .as_ref()
        .filter(|id| grid.iter().any(|p| &p.instance_id == *id))
        .or_else(|| grid.first().map(|p| &p.instance_id));
    let now = Instant::now();
    for p in &grid {
        let id = &p.instance_id;
        if crossing.is_some_and(|m| {
            m.parent.as_deref() == parent && m.group == r.index && m.block.contains(id)
        }) {
            continue;
        }
        let tab = active == Some(id)
            && (child || s.editor.open.is_none() || s.editor.active.as_ref() == Some(id));
        let (w, h) = p.size.pixels();
        if let Some(m) = moving.filter(|m| m.drag && m.block.contains(id)) {
            if m.id != *id {
                continue;
            }
            let Some(original) = m.source(id) else {
                continue;
            };
            let (x, y) = at(&original);
            surface = surface.child(
                el().key(format!("frame-{id}"))
                    .size(w, h)
                    .absolute(x, y)
                    .instant_changes()
                    .opacity(0.)
                    .child(target(s, p, s.title(id), Color::BLACK, tab)),
            );
            continue;
        }
        let (x, y) = at(p);
        let Some(body) = face(s, t, id, tab, now, slice.offset(x - inset, y)) else {
            continue;
        };
        let mut frame = el()
            .size(w, h)
            .absolute(x, y)
            .key(format!("frame-{id}"))
            .child(body);
        if s.editor.editing {
            let selected = s.editor.selected_tiles.contains(id);
            if selected {
                frame = frame.child(
                    el().size(w, h)
                        .absolute(0., 0.)
                        .radius(7.)
                        .border(3., t.accent)
                        .inert()
                        .child(
                            el().absolute(3., 3.)
                                .size(w - 6., h - 6.)
                                .radius(4.)
                                .border(1., t.field.alpha(0.84))
                                .inert(),
                        ),
                );
            }
            if selected || s.editor.hot_tile.as_ref() == Some(id) {
                let mut check = el()
                    .key(format!("select-{id}"))
                    .absolute(4., 4.)
                    .size(19., 19.)
                    .radius(9.5)
                    .border(1.5, t.field)
                    .fill(if selected { t.accent } else { t.fg.alpha(0.26) })
                    .center()
                    .inert();
                if selected {
                    check = check.child(glyph('\u{e73e}', 12., t.on_accent));
                }
                frame = frame.child(check);
            }
        }
        if s.editor.keyboard_focus
            && s.editor.active.as_ref() == Some(id)
            && s.panel.is_none()
            && !s.editor.renaming
        {
            let edge = if s.prefs.dark { WHITE } else { rgb(0x1a1a1a) };
            let inner = if s.prefs.dark { rgb(0x383838) } else { WHITE };
            frame = frame.child(
                el().key("tile-keyboard-ring")
                    .size(w, h)
                    .absolute(0., 0.)
                    .radius(7.)
                    .border(2., edge)
                    .inert()
                    .child(
                        el().absolute(2., 2.)
                            .size(w - 4., h - 4.)
                            .border(1., inner)
                            .radius(5.)
                            .inert(),
                    ),
            );
        }
        if !child && s.dimmed(id) && !(s.editor.editing && s.editor.selected_tiles.contains(id)) {
            frame = frame.opacity(0.42);
        }
        if !reduced && !moving.is_some_and(|m| m.hover.is_some()) {
            frame = frame
                .animate_layout()
                .frame_motion(rune::Curve::tween(0.16, rune::Easing::EASE_OUT))
        }
        surface = surface.child(frame)
    }
    if let Some(m) = s
        .editor
        .marquee
        .as_ref()
        .filter(|m| m.group == r.index && m.parent.as_deref() == parent)
    {
        let [x, y, w, h] = m.rect();
        surface = surface.child(
            el().key("marquee")
                .absolute(x, y)
                .size(w, h)
                .fill(t.accent.alpha(0.16))
                .border(1., t.accent)
                .instant_changes()
                .inert(),
        );
    }
    if let Some(m) = &s.editor.moving {
        let matches = m.parent.as_deref() == parent && m.group == r.index && m.insert.is_none();
        if matches && m.valid && (m.hover.is_none() || m.combine.is_some()) {
            for (i, outline) in m.block.at(m.point).enumerate() {
                let merge = m.combine.is_some();
                if merge && i > 0 {
                    break;
                }
                let target = grid
                    .iter()
                    .find(|p| {
                        Some(&p.instance_id) == m.combine.as_ref()
                            || m.preview.is_some() && p.instance_id == outline.instance_id
                    })
                    .unwrap_or(&outline);
                let (x, y) = at(target);
                let (w, h) = target.size.pixels();
                if !child || !m.drag {
                    height = height.max(y + h);
                }
                let pad = if merge {
                    4.
                } else if m.drag {
                    2.
                } else {
                    0.
                };
                let mut ring = el()
                    .key(if i == 0 {
                        "outline".to_owned()
                    } else {
                        format!("outline-{i}")
                    })
                    .size(w + 2. * pad, h + 2. * pad)
                    .absolute(x - pad, y - pad)
                    .radius(7. + pad)
                    .border(if merge { 4. } else { 2. }, t.accent)
                    .fill(t.accent.alpha(if merge { 0.22 } else { 0.12 }))
                    .instant_changes()
                    .inert()
                    .child(
                        el().size(w - 4., h - 4.)
                            .absolute(2. + pad, 2. + pad)
                            .radius(5.)
                            .border(1., WHITE.alpha(0.8))
                            .inert(),
                    );
                if let Some(id) = &m.combine {
                    let text = if s.prefs.folder(id).is_some() {
                        format!("Add to {}", s.title(id))
                    } else {
                        "Create folder".into()
                    };
                    let pill = (text.chars().count() as f32 * 7. + 26.).min(194.);
                    let px = (x + (w - pill) / 2.).clamp(0., width - pill) - x + pad;
                    ring = ring.shadow(0., 10., t.accent.alpha(0.55)).child(
                        el().key("merge-pill")
                            .size(pill, 24.)
                            .radius(12.)
                            .absolute(px, h + pad - 13.)
                            .center()
                            .fill(t.accent)
                            .border(1., t.field)
                            .child(label(text, 12., 600., t.on_accent).w(pill - 16.).truncate())
                            .inert(),
                    );
                }
                surface = surface.child(ring);
            }
        }
        if child && matches && !m.drag {
            height += STEP * 2.;
        }
        if matches && !m.drag {
            surface = surface.child(
                el().size(width, height)
                    .absolute(0., 0.)
                    .key("destination")
                    .on_drag(move |s: &mut State, d, tx| {
                        if !d.cancelled()
                            && matches!(d.phase, rune::Phase::Up)
                            && let Some(m) = &mut s.editor.moving
                        {
                            m.point = (
                                (((d.x - inset) / STEP).floor() as u16).min(cols - m.block.span.0),
                                ((d.y
                                    - if cut.is_some() && d.y >= tray_y + tray_height {
                                        offset
                                    } else {
                                        0.
                                    })
                                    / STEP)
                                    .floor() as u16,
                            );
                            m.index = None;
                            s.commit_move(tx)
                        }
                    }),
            )
        }
    }
    surface.size(width, height).min_h(height)
}
fn name_field(s: &State, t: Theme, w: f32, h: f32, title: &'static str) -> El {
    el().key("name-input")
        .size(w, h)
        .fill(t.field)
        .border(1., t.fg.alpha(0.16))
        .focus_visible_within_ring(2., -2., t.accent)
        .on_any_press(|s: &mut State, _, p, tx| {
            if p.x < 0. || p.x >= p.w || p.y < 0. || p.y >= p.h {
                s.finish_rename(tx);
            }
        })
        .child(
            text_input(&s.editor.name_edit, style(14., 400.))
                .key("rename-field")
                .label(title)
                .single_line()
                .select_all_on_focus(true)
                .color(t.fg)
                .size(w - 34., h)
                .align_y(rune::Align::Center)
                .px(10.)
                .on_edit(|s: &mut State| &mut s.editor.name_edit)
                .on_input_key(keys)
                .on_submit(|s: &mut State, tx| s.finish_rename(tx)),
        )
        .child(
            btn("clear-name", "Clear name", t)
                .absolute(w - 32., 2.)
                .size(30., h - 4.)
                .hover_fill(t.fg.alpha(0.09))
                .child(glyph('\u{e711}', 13., t.fg))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.editor.name_edit.clear();
                    tx.focus("rename-field", false);
                }),
        )
}
fn toolbar(s: &State, t: Theme, width: f32, f: &FolderTile) -> El {
    if s.editor.renaming && s.editor.editing_group.is_none() {
        return name_field(s, t, width, editor::HEADER, "Folder name");
    }
    let id = f.instance_id.clone();
    let (name, color) = if f.label.is_empty() {
        ("Name folder", t.muted)
    } else {
        (f.label.as_str(), t.fg)
    };
    btn("rename", "Rename folder", t)
        .size(width, editor::HEADER)
        .radius(3.)
        .hover_fill(t.fg.alpha(0.055))
        .child(
            label(name, 14., 600., color)
                .key("folder-name")
                .absolute(0., 7.)
                .w(width)
                .truncate()
                .role("heading")
                .inert(),
        )
        .on_press(move |s: &mut State, tx: &mut Tx| s.begin_rename(&id, tx))
}
pub(super) fn tool(key: &str, name: &str, t: Theme) -> El {
    btn(key, name, t)
        .h(34.)
        .px(11.)
        .radius(6.)
        .fill(t.field.alpha(0.78))
        .child(label(name, 13., 600., t.fg))
}

fn line(
    value: impl Into<String>,
    x: f32,
    y: f32,
    width: f32,
    size: f32,
    weight: f32,
    c: Color,
) -> El {
    label(value, size, weight, c)
        .w(width)
        .truncate()
        .absolute(x, y)
        .a11y_hidden()
        .inert()
}
fn right(
    value: impl Into<String>,
    edge: f32,
    y: f32,
    width: f32,
    size: f32,
    weight: f32,
    c: Color,
) -> El {
    row()
        .absolute(edge - width, y)
        .size(width, size * 1.4)
        .justify_end()
        .child(label(value, size, weight, c).truncate())
        .inert()
        .a11y_hidden()
}
fn rule(w: f32, y: f32, c: Color) -> El {
    el().absolute(12., y).size(w - 24., 1.).fill(c).inert()
}
pub(super) fn sky(code: u64) -> (u32, u32, char) {
    match code {
        0 | 1 => (0x1976d2, 0x0d47a1, '\u{e706}'),
        2 => (0x2b6cb0, 0x1a4a7a, '\u{e753}'),
        51..=67 | 80..=82 => (0x26466d, 0x172b45, '\u{e753}'),
        71..=77 | 85 | 86 => (0x4a779d, 0x2d4f6c, '\u{2744}'),
        95..=99 => (0x2d3561, 0x1a1e3a, '\u{e945}'),
        _ => (0x455a64, 0x2b3b45, '\u{e753}'),
    }
}
fn weather_icon(code: u64, size: f32) -> El {
    let (_, _, ch) = sky(code);
    let icon = if ch == '\u{2744}' {
        text(ch.to_string())
            .font(TextStyle::new(size, 400.).family(Family::Named("Segoe UI Symbol")))
            .color(WHITE)
    } else {
        glyph(ch, size, WHITE)
    };
    let mut area = el()
        .size(size, size * 1.25)
        .child(icon)
        .inert()
        .a11y_hidden();
    if matches!(code,45|48|51..=67|80..=82) {
        for i in 0..3 {
            let (x, y, w, h) = if code <= 48 {
                (0.13, 0.93 + i as f32 * 0.1, 0.74, 0.04)
            } else {
                (0.24 + i as f32 * 0.23, 0.94, 0.055, 0.16)
            };
            area = area.child(
                el().absolute(x * size, y * size)
                    .size(w * size, h * size)
                    .radius(1.)
                    .fill(WHITE)
                    .inert(),
            )
        }
    }
    area
}
#[test]
fn atmospheric_forecasts() {
    for (codes, expected) in [
        (&[0, 1][..], (0x1976d2, 0x0d47a1, '\u{e706}')),
        (&[2], (0x2b6cb0, 0x1a4a7a, '\u{e753}')),
        (&[3, 45, 48], (0x455a64, 0x2b3b45, '\u{e753}')),
        (&[51, 57, 61, 67, 80, 82], (0x26466d, 0x172b45, '\u{e753}')),
        (&[71, 77, 85, 86], (0x4a779d, 0x2d4f6c, '\u{2744}')),
        (&[95, 96, 99], (0x2d3561, 0x1a1e3a, '\u{e945}')),
    ] {
        for code in codes {
            assert_eq!(sky(*code), expected)
        }
    }
}
#[test]
fn live_mark_prefers_counts_and_falls_back_to_os_badges() {
    assert_eq!(live_mark(None, None), None);
    assert_eq!(live_mark(None, Some(Mark::Count(1))), Some(Mark::Count(1)));
    assert_eq!(live_mark(None, Some(Mark::Dot)), Some(Mark::Dot));
    assert_eq!(
        live_mark(Some(Mark::Count(5)), Some(Mark::Count(1))),
        Some(Mark::Count(5))
    );
    assert_eq!(
        live_mark(Some(Mark::Dot), Some(Mark::Count(2))),
        Some(Mark::Count(2))
    );
    assert_eq!(live_mark(Some(Mark::Dot), None), Some(Mark::Dot));
}
fn live_tile(
    s: &State,
    t: Theme,
    tile: &AppTile,
    app: &App,
    view: &adapters::TileSnapshot,
    bg: Color,
    fg: Color,
    tab: bool,
    at: Instant,
    app_mark: Option<Mark>,
) -> Option<El> {
    use adapters::{LivePayload, TileAction::*, graph};
    let (w, h) = tile.size.pixels();
    let medium = tile.size == TileSize::Medium;
    let large = tile.size == TileSize::Large;
    let small = tile.size == TileSize::Small;
    let id = &tile.instance_id;
    let name = &app.source.name;
    let warning = view.warning();
    let now = catalog::now();
    let [year, month, weekday, day, ..] = adapters::http::time(now, true);
    let pad = if medium { 8. } else { 12. };
    let inner = w - pad * 2.;
    let mut b = primary(s, tile, name.clone(), bg, tab).clip_rounded(7.);
    let muted = fg.alpha(0.86);
    let mut controls = vec![];
    let mut group = el().role("group").size(w, h).instant_changes();
    let mut scrubber = None;
    let enabled = !s.editor.editing && !s.dimmed(id);
    let mut description = vec![name.clone()];
    let footer = |brand: &str, ch: char, c: Color, mark: Option<Mark>| {
        let mut bar = el()
            .absolute(0., h - 27.)
            .size(w, 27.)
            .inert()
            .a11y_hidden();
        let x = if medium { 6. } else { 12. };
        let size = if medium { 14. } else { 15. };
        let width = w - x * 2. - size - 4. - if mark.is_some() { 30. } else { 0. };
        bar = bar
            .child(glyph(ch, size, c.alpha(0.9)).absolute(x, 3.))
            .child(line(
                brand,
                x + size + 4.,
                3.,
                width,
                if medium && brand.len() > 10 {
                    9.5
                } else {
                    11.5
                },
                400.,
                c.alpha(0.86),
            ));
        if let Some(mark) = mark {
            bar = bar.child(metro_mark(mark, w - x, 0., c))
        }
        bar
    };
    let art = || {
        view.artwork.as_ref().map(|pixels| {
            el().absolute(0., 0.)
                .size(w, h)
                .pixels_fit(pixels, SurfaceFit::Fill)
                .radius(7.)
                .a11y_hidden()
                .inert()
        })
    };
    match &view.payload {
        LivePayload::Spotify {
            source: media_source,
            playing,
            title,
            artist,
            saved,
            can_seek,
            duration_ms,
            position_ms,
            track,
            ..
        } => {
            if small {
                return playing.then(|| {
                    let mut out = b.label(if let Some(m) = app_mark {
                        format!("{}, playing", m.describe(name))
                    } else {
                        format!("{name}, playing")
                    });
                    if let Some(Mark::Count(n)) = app_mark {
                        let text = if n > 99 { "99+".into() } else { n.to_string() };
                        let (icon_side, font_size, gap) = match text.len() {
                            3.. => (20., 12.5, 2.),
                            2 => (22., 15., 3.5),
                            _ => (24., 17., 4.),
                        };
                        out = out.child(
                            row()
                                .size(w, h)
                                .center()
                                .gap(gap)
                                .a11y_hidden()
                                .inert()
                                .child(normal_icon(t, app, icon_side))
                                .child(label(text, font_size, 450., fg)),
                        );
                    } else {
                        out = out.child(normal_icon(t, app, 30.).absolute(11., 11.));
                        if app_mark == Some(Mark::Dot) {
                            out = out.child(
                                el().absolute(w - 11., h - 11.)
                                    .size(6., 6.)
                                    .radius(3.)
                                    .fill(fg)
                                    .inert()
                                    .a11y_hidden(),
                            );
                        }
                    }
                    out.child(
                        el().size(8., 8.)
                            .radius(4.)
                            .absolute(39., 5.)
                            .fill(fg)
                            .inert()
                            .a11y_hidden(),
                    )
                });
            }
            if let Some(m) = app_mark {
                description.push(m.describe(name));
            }
            description.extend([
                if *playing {
                    "Playing".into()
                } else {
                    "Paused".into()
                },
                title.clone(),
                artist.clone(),
            ]);
            if let Some(cover) = art() {
                let black = Color::BLACK;
                b = b.child(cover).child(
                    el().absolute(0., 0.)
                        .size(w, h)
                        .linear_gradient(
                            std::f32::consts::PI,
                            [
                                (0., black.alpha(0.59)),
                                (0.22, black.alpha(if large { 0.18 } else { 0.56 })),
                                (0.52, black.alpha(0.56)),
                                (1., black.alpha(0.86)),
                            ],
                        )
                        .inert(),
                );
            } else if *media_source == crate::adapters::MediaSource::YouTubeMusic {
                b = b.gradient(rgb(0x8c1125), rgb(0x24050b))
            } else {
                b = b.gradient(rgb(0x126951), rgb(0x071c20))
            }
            let x = if medium { 7. } else { 14. };
            b = b.child(
                (if app.icon.is_none() {
                    glyph('\u{e8d6}', 14., WHITE)
                } else {
                    normal_icon(t, app, 14.)
                })
                .absolute(
                    if medium || large { x } else { w - 26. },
                    if large { 12. } else { 7. },
                )
                .inert(),
            );
            if large {
                b = b.child(line(
                    media_source.label(),
                    x + 19.,
                    11.,
                    120.,
                    11.5,
                    400.,
                    WHITE.alpha(0.9),
                ))
            }
            let y = if large {
                h - 119.
            } else if medium {
                25.
            } else {
                9.
            };
            b = b
                .child(line(
                    title,
                    x,
                    y,
                    w - x * 2.
                        - if medium || large {
                            0.
                        } else if app_mark.is_some() {
                            48.
                        } else {
                            20.
                        },
                    if large {
                        20.
                    } else if medium {
                        12.5
                    } else {
                        16.
                    },
                    500.,
                    WHITE,
                ))
                .child(line(
                    artist,
                    x,
                    y + if large {
                        28.
                    } else if medium {
                        17.
                    } else {
                        23.
                    },
                    w - 2. * x,
                    if large {
                        14.
                    } else if medium {
                        11.5
                    } else {
                        13.
                    },
                    400.,
                    WHITE.alpha(0.9),
                ));
            let mut buttons = vec![];
            for (action, key, verb, ch) in [
                (SpotifyPrevious, "prev", "Previous", '\u{e892}'),
                (SpotifyPlay, "toggle", "Play", '\u{e768}'),
                (SpotifyPause, "toggle", "Pause", '\u{e769}'),
                (SpotifyNext, "next", "Next track", '\u{e893}'),
            ] {
                if view.actions.contains(&action) {
                    buttons.push((action, key, verb, ch))
                }
            }
            let heart = view.actions.contains(&SpotifySave)
                || view.actions.contains(&SpotifyUnsave)
                || saved.is_some();
            let step = if medium { 33. } else { 40. };
            let n = buttons.len() + usize::from(heart && !medium);
            let left = (w - step * n as f32) / 2. + (step - 32.) / 2.;
            let cy = if large { h - 42. } else { h - 35. };
            for (i, (action, key, verb, ch)) in buttons.iter().copied().enumerate() {
                controls.push((
                    action,
                    key,
                    verb,
                    ch,
                    left + i as f32 * step,
                    cy,
                    if key == "toggle" { 19. } else { 15. },
                    WHITE.alpha(if key == "toggle" { 1. } else { 0.92 }),
                ))
            }
            if heart {
                let filled = *saved == Some(true);
                let (action, verb, ch, color) = if filled {
                    (
                        SpotifyUnsave,
                        "Remove from Library",
                        '\u{eb52}',
                        rgb(0x1ed760),
                    )
                } else {
                    (
                        SpotifySave,
                        "Save to Library",
                        '\u{eb51}',
                        WHITE.alpha(0.88),
                    )
                };
                let (hx, hy) = if medium {
                    (w - 32., 0.)
                } else {
                    (left + buttons.len() as f32 * step, cy)
                };
                controls.push((action, "save", verb, ch, hx, hy, 16., color));
            }
            if let Some(m) = app_mark {
                let (mx, my) = if large {
                    (w - 14., 8.)
                } else if medium {
                    (if heart { w - 34. } else { w - 7. }, 5.)
                } else {
                    (w - 32., 4.)
                };
                b = b.child(metro_mark(m, mx, my, WHITE));
            }
            if *duration_ms > 0 {
                let width = w - x * 2.;
                let elapsed = if *playing {
                    view.checked_at.elapsed().as_millis() as u64
                } else {
                    0
                };
                let current = (position_ms.saturating_add(elapsed).min(*duration_ms) as f32
                    / *duration_ms as f32)
                    .clamp(0., 1.);
                let preview = s
                    .live
                    .scrub
                    .as_ref()
                    .filter(|(key, stamp, _)| key == id && stamp == track)
                    .map(|p| p.2);
                let active =
                    *can_seek && (preview.is_some() || s.live.hover_seek.as_ref() == Some(id));
                let pos = width * preview.unwrap_or(current);
                let thick = if active { 4.5 } else { 3. };
                let mut hit = el()
                    .key(format!("seek-{id}"))
                    .absolute(x, cy - 15.)
                    .size(width, 15.)
                    .instant_changes();
                for (length, color) in [(width, WHITE.alpha(0.33)), (pos, WHITE)] {
                    hit = hit.child(
                        el().size(length, thick)
                            .radius(thick / 2.)
                            .absolute(0., (15. - thick) / 2.)
                            .fill(color)
                            .inert(),
                    );
                }
                if active {
                    hit = hit.child(
                        el().size(10., 10.)
                            .radius(5.)
                            .absolute(pos - 5., 2.5)
                            .fill(WHITE)
                            .inert(),
                    )
                }
                let drag = id.clone();
                let hover = id.clone();
                let binding = tile.adapter.clone();
                let generation = view.generation;
                let stamp = *track;
                scrubber = Some(if *can_seek && enabled {
                    hit.label("Seek")
                        .on_hover_change(move |s: &mut State, on, tx| {
                            if on {
                                s.live.hover_seek = Some(hover.clone())
                            } else if s.live.hover_seek.as_ref() == Some(&hover) {
                                s.live.hover_seek = None
                            }
                            tx.instant()
                        })
                        .on_drag(move |s: &mut State, d, tx| {
                            let ratio = (d.x / width).clamp(0., 1.);
                            let owns = s
                                .live
                                .scrub
                                .as_ref()
                                .is_some_and(|(key, t, _)| key == &drag && *t == stamp);
                            if d.cancelled() {
                                s.live.scrub = None
                            } else if d.phase == rune::Phase::Down || owns {
                                if d.phase == rune::Phase::Up {
                                    s.live.scrub = None;
                                    if !s.live.media_action(
                                        &binding,
                                        generation,
                                        stamp,
                                        SpotifySeek(ratio),
                                    ) {
                                        s.notice = Some("Track changed · Try again".into())
                                    }
                                } else {
                                    s.live.scrub = Some((drag.clone(), stamp, ratio))
                                }
                            }
                            tx.instant()
                        })
                } else {
                    hit.inert()
                })
            }
        }
        LivePayload::Photos { .. } => {
            b = b.child(art()?);
            if let Some(m) = app_mark {
                description.push(m.describe(name));
            }
            if small {
                if let Some(m) = app_mark {
                    b = b
                        .child(
                            el().size(w, h)
                                .absolute(0., 0.)
                                .gradient(Color::BLACK.alpha(0.), Color::BLACK.alpha(0.55))
                                .inert(),
                        )
                        .child(if let Some(n) = m.text() {
                            right(n, w - 5., h - 19., 32., 13., 600., WHITE)
                        } else {
                            el().absolute(w - 11., h - 11.)
                                .size(6., 6.)
                                .radius(3.)
                                .fill(WHITE)
                                .inert()
                                .a11y_hidden()
                        });
                }
            } else {
                let has_next = view.actions.contains(&PhotoNext) && !medium;
                b = b
                    .child(
                        el().size(w, h)
                            .absolute(0., 0.)
                            .gradient(Color::BLACK.alpha(0.), Color::BLACK.alpha(0.58))
                            .inert(),
                    )
                    .child(footer(
                        "Photos",
                        '\u{eb9f}',
                        WHITE,
                        if has_next { None } else { app_mark },
                    ));
                if has_next {
                    if let Some(m) = app_mark {
                        b = b.child(metro_mark(m, w - 40., h - 27., WHITE));
                    }
                    controls.push((
                        PhotoNext,
                        "next",
                        "Next",
                        '\u{e76c}',
                        w - 36.,
                        h - 33.,
                        15.,
                        WHITE.alpha(0.88),
                    ))
                }
            }
        }
        LivePayload::Mail(n) => {
            let att = s.attention.mark(tile, at);
            let mark = live_mark(att, app_mark);
            if *n == 0
                && let Some(m) = mark
            {
                description.push(m.describe(name));
            } else {
                description.push(graph::summary(*n, tile.badge_mode));
            }
            b = b.child(footer("Outlook", '\u{e715}', fg, mark));
            if *n == 0 || view.messages.is_empty() {
                b = b.child(
                    normal_icon(t, app, if large { 72. } else { 42. })
                        .absolute(
                            w / 2. - if large { 36. } else { 21. },
                            if large { 60. } else { 21. },
                        )
                        .inert(),
                )
            } else {
                for (i, msg) in view
                    .messages
                    .iter()
                    .take(if large { 3 } else { 1 })
                    .enumerate()
                {
                    description.extend([msg.sender.clone(), msg.subject.clone()]);
                    let y = pad + i as f32 * 62.;
                    if i > 0 {
                        b = b.child(rule(w, y - 7., fg.alpha(0.14)))
                    }
                    if large && let Some(at) = msg.received {
                        let age = now.saturating_sub(at) / 60;
                        b = b.child(right(
                            if age < 60 {
                                format!("{}m", age.max(1))
                            } else {
                                graph::local_clock(at)
                            },
                            w - pad,
                            y + 2.,
                            47.,
                            11.,
                            400.,
                            fg.alpha(0.68),
                        ));
                    }
                    b = b
                        .child(line(
                            &msg.sender,
                            pad,
                            y,
                            inner - if large { 49. } else { 0. },
                            if medium { 12. } else { 13.5 },
                            500.,
                            fg,
                        ))
                        .child(
                            label(
                                &msg.subject,
                                if medium { 11.5 } else { 12.5 },
                                400.,
                                fg.alpha(0.88),
                            )
                            .w(inner)
                            .max_lines(2)
                            .absolute(pad, y + 19.)
                            .inert()
                            .a11y_hidden(),
                        )
                }
            }
        }
        LivePayload::Calendar(events) => {
            let weekday = [
                "Sunday",
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
            ][weekday as usize];
            description.push(format!("{weekday} {day}"));
            let mark = live_mark(s.attention.mark(tile, at), app_mark);
            if let Some(m) = mark {
                description.push(m.describe(name));
            }
            b = b.child(footer("Calendar", '\u{e787}', fg, mark));
            let events: Vec<_> = events
                .iter()
                .filter(|e| e.end > now)
                .take(if large { 4 } else { 1 })
                .collect();
            let soon = medium && events.first().is_some_and(|e| e.start <= now + 3600);
            if !soon {
                b = b
                    .child(line(
                        if medium || large {
                            weekday
                        } else {
                            &weekday[..3]
                        },
                        pad,
                        pad,
                        if medium || large { inner } else { 46. },
                        13.,
                        400.,
                        muted,
                    ))
                    .child(line(
                        day.to_string(),
                        pad,
                        pad + 14.,
                        60.,
                        if medium { 36. } else { 34. },
                        300.,
                        fg,
                    ));
            }
            if events.is_empty() && !medium {
                b = b.child(line(
                    "No more events today",
                    if large { pad } else { 67. },
                    if large { 88. } else { 30. },
                    w - 80.,
                    13.,
                    400.,
                    muted,
                ))
            }
            for (i, e) in events.iter().enumerate() {
                if medium && !soon {
                    break;
                }
                let title = e.title.as_deref().unwrap_or("Busy");
                let range = e.range(now);
                let countdown = e.countdown(now).replace("Starts in ", "In ");
                description.extend([title.into(), range.clone(), countdown.clone()]);
                if large {
                    let y = 80. + i as f32 * 28.;
                    let time = if e.all_day {
                        "All day".into()
                    } else {
                        graph::local_clock(e.start)
                    };
                    b = b
                        .child(line(time, pad, y, 51., 12., 400., muted))
                        .child(
                            el().absolute(67., y + 1.)
                                .size(2., 16.)
                                .fill(fg.alpha(0.48))
                                .inert(),
                        )
                        .child(line(title, 77., y, w - 89., 12.5, 400., fg))
                } else {
                    let x = if medium { pad } else { 67. };
                    let width = w - x - pad;
                    b = b
                        .child(
                            label(title, if medium { 12. } else { 13.5 }, 500., fg)
                                .max_lines(2)
                                .absolute(x, pad)
                                .w(width)
                                .inert()
                                .a11y_hidden(),
                        )
                        .child(line(
                            range.trim_start_matches("Today "),
                            x,
                            if medium { 47. } else { 48. },
                            width,
                            12.,
                            400.,
                            muted,
                        ))
                        .child(line(
                            countdown,
                            x,
                            if medium { 64. } else { 65. },
                            width,
                            11.,
                            400.,
                            fg.alpha(0.75),
                        ));
                }
            }
        }

        LivePayload::Weather(f) => {
            let (top, bottom, _) = sky(f.weather_code);
            description.extend([
                f.city.clone(),
                f.temp.clone(),
                f.condition.into(),
                f.range.clone(),
                "Open-Meteo".into(),
            ]);
            b = b.gradient(rgb(top), rgb(bottom));
            let temp = f.temp.trim_end_matches(['C', 'F']);
            let size = if medium {
                32.
            } else if large {
                44.
            } else {
                38.
            };
            let icon = if medium {
                22.
            } else if large {
                38.
            } else {
                30.
            };
            let y = if medium {
                7.
            } else if large {
                21.
            } else {
                14.
            };
            b = b
                .child(line(
                    temp,
                    pad,
                    y,
                    if medium { 74. } else { 100. },
                    if temp.chars().count() > 3 {
                        size * 0.78
                    } else {
                        size
                    },
                    300.,
                    WHITE,
                ))
                .child(weather_icon(f.weather_code, icon).absolute(
                    if medium {
                        w - 31.
                    } else if large {
                        w - 56.
                    } else {
                        if temp.chars().count() > 3 { 80. } else { 70. }
                    },
                    y + 7.,
                ))
                .child(line(
                    f.condition,
                    if medium || large { pad } else { 111. },
                    if medium {
                        53.
                    } else if large {
                        83.
                    } else {
                        22.
                    },
                    if medium || large { inner } else { 108. },
                    if medium {
                        12.
                    } else if large {
                        15.
                    } else {
                        13.
                    },
                    400.,
                    WHITE,
                ));
            if !medium {
                b = b.child(line(
                    &f.range,
                    if large { pad } else { 111. },
                    if large { 105. } else { 43. },
                    109.,
                    12.,
                    400.,
                    WHITE.alpha(0.85),
                ))
            }
            if large {
                b = b.child(rule(w, 133., WHITE.alpha(0.18)));
                let col = inner / f.hours.len().max(1) as f32;
                for (i, (hour, temp)) in f.hours.iter().enumerate() {
                    let x = pad + col * i as f32;
                    for (value, y, size) in [(hour, 145., 11.), (temp, 165., 14.)] {
                        b = b.child(
                            row()
                                .size(col, 20.)
                                .absolute(x, y)
                                .center()
                                .child(label(
                                    value,
                                    size,
                                    400.,
                                    WHITE.alpha(if size > 12. { 1. } else { 0.78 }),
                                ))
                                .inert()
                                .a11y_hidden(),
                        )
                    }
                }
            }
            if let Some(m) = app_mark {
                description.push(m.describe(name));
            }
            b = b
                .child(line(
                    &f.city,
                    pad,
                    h - 24.,
                    if medium {
                        inner - if app_mark.is_some() { 30. } else { 0. }
                    } else {
                        inner - 69. - if app_mark.is_some() { 30. } else { 0. }
                    },
                    12.,
                    500.,
                    WHITE,
                ))
                .child(right(
                    "Open-Meteo",
                    w - pad
                        - if !medium && app_mark.is_some() {
                            30.
                        } else {
                            0.
                        },
                    if medium { h - 13. } else { h - 22. },
                    65.,
                    if medium { 8.5 } else { 10. },
                    400.,
                    WHITE.alpha(0.6),
                ));
            if let Some(m) = app_mark {
                b = b.child(metro_mark(
                    m,
                    w - pad,
                    if medium { h - 36. } else { h - 27. },
                    WHITE,
                ));
            }
        }
        LivePayload::ToDo(a) => {
            let today = format!("{year:04}-{month:02}-{day:02}");
            let warm = if tile.surface == TileSurface::Light {
                rgb(0x9d4900)
            } else {
                rgb(0xffb454)
            };
            description.extend([a.label.clone(), a.signal(medium)]);
            let att = if medium {
                None
            } else {
                s.attention.mark(tile, at)
            };
            let mark = live_mark(att, app_mark);
            if att.is_none()
                && let Some(m) = app_mark
            {
                description.push(m.describe(name));
            }
            b = b
                .child(footer("To-do or not to do", '\u{e73e}', fg, mark))
                .child(line(
                    &a.label,
                    pad,
                    if medium { 6. } else { 8. },
                    if medium || a.overdue_count == 0 {
                        inner
                    } else {
                        inner - 80.
                    },
                    13.,
                    500.,
                    fg,
                ));
            if a.overdue_count > 0 {
                let overdue = format!("{} overdue", a.overdue_count);
                b = b.child(if medium {
                    line(overdue, pad, 61., inner, 11., 400., warm)
                } else {
                    right(overdue, w - pad, 9., 82., 11.5, 400., warm)
                })
            }
            if medium || a.upcoming.is_empty() {
                b = b.child(line(
                    if medium {
                        a.open_count.to_string()
                    } else {
                        a.signal(true)
                    },
                    pad,
                    if medium {
                        17.
                    } else if large {
                        75.
                    } else {
                        31.
                    },
                    inner,
                    if medium || large { 34. } else { 24. },
                    300.,
                    fg,
                ))
            } else {
                for (i, task) in a
                    .upcoming
                    .iter()
                    .take(if large { 5 } else { 2 })
                    .enumerate()
                {
                    let y = if large {
                        39. + 32. * i as f32
                    } else {
                        32. + 24. * i as f32
                    };
                    let color = if task.overdue { warm } else { fg.alpha(0.75) };
                    let due = task
                        .due_label
                        .as_deref()
                        .map(|d| adapters::todo::due_label(d, &today))
                        .unwrap_or_default();
                    let space = if due.is_empty() {
                        0.
                    } else if due.len() > 8 {
                        79.
                    } else {
                        61.
                    };
                    description.push(task.title.clone());
                    if task.overdue {
                        description.push("overdue".into())
                    }
                    if !due.is_empty() {
                        description.push(due.clone());
                        b = b.child(right(due, w - pad, y + 1., space, 11., 400., color))
                    }
                    if large && i > 0 {
                        b = b.child(rule(w, y - 7., fg.alpha(0.12)))
                    }
                    b = b
                        .child(
                            el().size(7., 7.)
                                .absolute(pad, y + 5.)
                                .radius(3.5)
                                .border(1.3, color)
                                .inert(),
                        )
                        .child(line(
                            &task.title,
                            pad + 14.,
                            y,
                            inner - 17. - space,
                            12.5,
                            400.,
                            fg,
                        ));
                }
            }
        }
        LivePayload::Empty if warning.is_some() && !small => {
            b = b.child(
                normal_icon(t, app, 36.)
                    .absolute((w - 36.) / 2., 18.)
                    .inert(),
            );
            let mark = live_mark(s.attention.mark(tile, at), app_mark);
            if let Some(m) = mark {
                description.push(m.describe(name));
                b = b.child(metro_mark(m, w - pad, h - 24., fg));
            }
        }
        _ => return None,
    }
    if let Some(status) = warning {
        description.push(status.clone());
        b = b.child(line(
            status,
            pad,
            if matches!(view.payload, LivePayload::Empty) {
                h - 39.
            } else {
                h - 13.
            },
            inner,
            10.,
            400.,
            fg,
        ));
    }
    if view.provider == "ToDo"
        && !medium
        && !small
        && (view.source_time.is_some() || matches!(view.payload, LivePayload::Empty))
        && view.actions.contains(&RefreshTile)
    {
        controls.push((
            RefreshTile,
            "refresh",
            "Refresh",
            '\u{e72c}',
            w - 69.,
            h - 31.,
            13.,
            muted,
        ))
    }
    group = group.child(b.label(description.join(", ")));
    if let Some(hit) = scrubber {
        group = group.child(hit)
    }
    for (action, key, verb, ch, x, y, size, color) in controls {
        let focus = id.clone();
        let context = id.clone();
        let binding = tile.adapter.clone();
        let generation = view.generation;
        let checked_at = view.checked_at;
        let track = if let LivePayload::Spotify { track, .. } = view.payload {
            Some(track)
        } else {
            None
        };
        let button = tip(
            s,
            row()
                .key(format!("inline-{key}-{id}"))
                .role("button")
                .label(verb)
                .focusable(true)
                .center()
                .size(32., 32.)
                .absolute(x, y)
                .radius(16.)
                .tab_index(0)
                .focus_ring(1.5, -2., color)
                .hover_fill(WHITE.alpha(0.18))
                .press_fill(WHITE.alpha(0.23))
                .child(glyph(ch, size, color).inert())
                .on_focus_change(move |s: &mut State, on, tx| {
                    if on {
                        s.editor.keyboard_focus = tx.focus_visible();
                        s.remember(&focus)
                    }
                })
                .on_secondary_press(move |s: &mut State, p, tx| {
                    s.editor.keyboard_focus = false;
                    s.tile_menu(&context, tx);
                    s.fly.anchor = [p.x, p.y]
                }),
            verb,
        )
        .on_press(move |s: &mut State, tx: &mut Tx| {
            let sent = if let Some(track) = track {
                s.live.media_action(&binding, generation, track, action)
            } else {
                s.live.invoke(&binding, generation, checked_at, action)
            };
            if !sent {
                s.notice = Some("Tile changed · Try again".into())
            }
            tx.instant()
        });
        group = group.child(if enabled && view.actions.contains(&action) {
            button
        } else {
            button.inert()
        })
    }
    Some(group)
}
