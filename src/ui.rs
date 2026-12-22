pub(crate) mod apps;
mod companion;
mod flyouts;
pub(crate) mod scrollbar;
pub(crate) mod taskbar;
mod tiles;
use super::*;
use rune::{
    Color, Cx, El, Family, ScrollSpec, SurfaceFit, TextStyle, col, el, row, text, text_input,
};
const WHITE: Color = Color::WHITE;
pub(crate) fn tip(s: &State, el: El, text: impl Into<String>) -> El {
    let text = text.into();
    if text.is_empty() {
        return el;
    }
    if !s.split_start() {
        return el.help(text);
    }
    el.on_hover_change(move |s: &mut State, on, tx| {
        if on {
            s.schedule_text_tooltip(text.clone(), tx);
        } else {
            s.clear_tooltip_if(&text);
        }
    })
}
fn rgb(n: u32) -> Color {
    Color::srgb(n)
}
// WinUI 2.8 theme resources, so app-drawn surfaces sit next to Explorer's own.
#[derive(Clone, Copy)]
struct Theme {
    dark: bool,
    scale: f32,
    /// SubtleFillColorSecondary
    hover: Color,
    fg: Color,
    muted: Color,
    bg: Color,
    /// Opaque fill for surfaces that cover other content, such as open lists.
    field: Color,
    accent: Color,
    /// TextOnAccentFillColorPrimary
    on_accent: Color,
    hot: Color,
    /// CardBackgroundFillColorDefault and its stroke
    card: Color,
    card_line: Color,
    /// ControlFillColorDefault, Secondary and the elevation border
    control: Color,
    control_hot: Color,
    control_line: Color,
    control_base: Color,
    divider: Color,
    /// ControlStrongStrokeColorDefault
    strong: Color,
    caution: Color,
    critical: Color,
}
impl Theme {
    fn of(s: &State, scale: f32) -> Self {
        let accent = rgb(s.accents[usize::from(s.prefs.dark)]);
        Self {
            accent,
            ..Self::new(s.prefs.dark, scale)
        }
    }
    fn new(dark: bool, scale: f32) -> Self {
        let accent = rgb(ACCENTS[usize::from(dark)]);
        if dark {
            Self {
                dark,
                scale,
                hover: WHITE.alpha(0.06),
                fg: rgb(0xffffff),
                muted: rgb(0xc5c5c5),
                bg: rgb(0x202020),
                field: rgb(0x2c2c2c),
                accent,
                on_accent: Color::BLACK,
                hot: rgb(0x383838),
                card: WHITE.alpha(0.05),
                card_line: Color::BLACK.alpha(0.10),
                control: WHITE.alpha(0.06),
                control_hot: WHITE.alpha(0.084),
                control_line: WHITE.alpha(0.07),
                control_base: WHITE.alpha(0.09),
                divider: WHITE.alpha(0.084),
                strong: WHITE.alpha(0.545),
                caution: rgb(0xfce100),
                critical: rgb(0xff99a4),
            }
        } else {
            Self {
                dark,
                scale,
                hover: Color::BLACK.alpha(0.037),
                fg: rgb(0x1a1a1a),
                muted: rgb(0x5d5d5d),
                bg: rgb(0xf3f3f3),
                field: rgb(0xf9f9f9),
                accent,
                on_accent: WHITE,
                hot: rgb(0xe8e8e8),
                card: WHITE.alpha(0.70),
                card_line: Color::BLACK.alpha(0.058),
                control: WHITE.alpha(0.70),
                control_hot: rgb(0xf9f9f9).alpha(0.50),
                control_line: Color::BLACK.alpha(0.058),
                control_base: Color::BLACK.alpha(0.16),
                divider: Color::BLACK.alpha(0.08),
                strong: Color::BLACK.alpha(0.446),
                caution: rgb(0x9d5d00),
                critical: rgb(0xc42b1c),
            }
        }
    }
}
/// AccentDark1 and AccentLight2 of the default Windows accent.
pub(crate) const ACCENTS: [u32; 2] = [0x005fb8, 0x60cdff];
fn style(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .family(Family::Named("Segoe UI Variable Text, Segoe UI"))
        .lh((size * 1.35).round())
}
fn label(t: impl Into<String>, size: f32, weight: f32, c: Color) -> El {
    text(t.into()).font(style(size, weight)).color(c)
}
// The Windows 11 type ramp: Caption, Body, Body Strong and Subtitle.
fn ramp(t: impl Into<String>, face: &'static str, size: f32, weight: f32, lh: f32, c: Color) -> El {
    text(t.into())
        .font(
            TextStyle::new(size, weight)
                .family(Family::Named(face))
                .lh(lh),
        )
        .color(c)
}
fn caption(t: impl Into<String>, c: Color) -> El {
    ramp(t, "Segoe UI Variable Small, Segoe UI", 12., 400., 16., c)
}
fn body(t: impl Into<String>, c: Color) -> El {
    ramp(t, "Segoe UI Variable Text, Segoe UI", 14., 400., 20., c)
}
fn strong(t: impl Into<String>, c: Color) -> El {
    ramp(t, "Segoe UI Variable Text, Segoe UI", 14., 600., 20., c)
}
fn subtitle(t: impl Into<String>, c: Color) -> El {
    ramp(t, "Segoe UI Variable Display, Segoe UI", 20., 600., 28., c).role("heading")
}
fn glyph(ch: char, size: f32, c: Color) -> El {
    text(ch.to_string())
        .font(
            TextStyle::new(size, 400.)
                .family(Family::Named("Segoe Fluent Icons, Segoe MDL2 Assets"))
                .lh((size * 1.2).round()),
        )
        .color(c)
        .a11y_hidden()
}
fn btn(key: impl Into<String>, name: impl Into<String>, t: Theme) -> El {
    row()
        .key(key.into())
        .label(name.into())
        .role("button")
        .focusable(true)
        .center()
        .hover_fill(t.hover)
        .border(1., Color::BLACK.alpha(0.))
        .press_brightness(0.90)
        .focus_ring(2., -2., t.accent)
}
/// A standard button of a known size, with WinUI's one-pixel elevation edge.
fn control(t: Theme, key: impl Into<String>, name: impl Into<String>, w: f32, h: f32) -> El {
    let line = 1. / t.scale;
    btn(key, name, t)
        .size(w, h)
        .radius(4.)
        .fill(t.control)
        .hover_fill(t.control_hot)
        .border(line, t.control_line)
        .press_brightness(0.96)
        .child(
            el().absolute(3., if t.dark { 0. } else { h - line })
                .size((w - 6.).max(0.), line)
                .fill(t.control_base)
                .inert(),
        )
}
/// The command strip that closes Explorer's flyouts, with its divider.
fn footer_band(t: Theme, w: f32, h: f32, band: f32) -> El {
    el().absolute(0., h - band)
        .size(w, band)
        .fill(t.fg.alpha(if t.dark { 0.02 } else { 0.03 }))
        .child(el().size(w, 1. / t.scale).fill(t.divider))
        .inert()
}
fn material(menu: El, s: &State, t: Theme, w: f32, h: f32) -> El {
    rounded_material(menu, s, t, w, h, 8.)
}
/// The window's own acrylic is the background. Only the hairline that Explorer
/// draws around its flyouts, or the solid fallback, is painted here.
fn rounded_material(menu: El, s: &State, t: Theme, _: f32, _: f32, radius: f32) -> El {
    let menu = menu.radius(radius).clip_rounded(radius).border(
        1. / t.scale,
        if s.prefs.dark {
            rgb(0x757575).alpha(0.40)
        } else {
            Color::BLACK.alpha(0.09)
        },
    );
    #[cfg(test)]
    if s.shell.showcase_acrylic {
        // The tints of tb_apply_acrylic.
        let tint = rgb(if s.prefs.dark { 0x2c2c2c } else { 0xfcfcfc });
        return menu.fill(tint.alpha(217. / 255.)).backdrop_blur(30.);
    }
    if s.acrylic() {
        menu
    } else {
        menu.fill(t.field)
    }
}

fn heading(t: Theme, w: f32, title: &str) -> El {
    row()
        .size(w, 28.)
        .min_h(28.)
        .center_y()
        .child(label(title, 14., 600., t.fg).role("heading"))
        .child(el().grow(1.))
}
fn search(s: &State, t: Theme, w: f32) -> El {
    let mut field = text_input(&s.field, style(13.5, 400.))
        .key("search")
        .label("Search apps, settings, files, or run a command")
        .autofocus()
        .single_line()
        .color(t.fg)
        .placeholder("Search apps, settings, files, or run a command", t.muted)
        .grow(1.)
        .min_w(0.)
        .on_edit(|s: &mut State| &mut s.field)
        .on_input_key(keys)
        .on_input_change(|s: &mut State, tx| s.refresh(tx))
        .on_submit(|s: &mut State, tx| {
            if let Some(hit) = s.selected {
                s.activate(hit, false, tx);
            }
        });
    if let Some(hit) = s.selected {
        field = field.active_descendant(s.visible_key(hit));
    }
    let mut bar = row()
        .key("search-bar")
        .size(w, 34.)
        .radius(17.)
        .border(1., t.fg.alpha(0.10))
        .fill(t.field.alpha(0.97))
        .center_y()
        .px(15.)
        .gap(12.)
        .child(glyph('\u{e721}', 14., t.accent))
        .child(field);
    if !s.field.text.is_empty() {
        bar = bar.child(
            btn("clear", "Clear search", t)
                .size(28., 28.)
                .radius(14.)
                .child(glyph('\u{e711}', 13., t.fg))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.field.clear();
                    s.refresh(tx);
                    s.restore(tx);
                }),
        );
    }
    bar
}
fn normal_icon(t: Theme, a: &App, size: f32) -> El {
    let area = el().size(size, size).a11y_hidden();
    match &a.icon {
        Some(p) => area
            .pixels_fit(&p.at(size * t.scale), SurfaceFit::Fit)
            .image_filter(rune::ImageFilter::Linear),
        None => area,
    }
}
fn hit_button(s: &State, t: Theme, hit: Hit, key: String, title: &str) -> El {
    let current = s.selected == Some(hit) && key == s.visible_key(hit);
    let bounds = rune::Live::new([0.; 4]);
    let mut b = btn(key, title, t)
        .drawn_rect_into(&bounds)
        .on_focus_change(move |s: &mut State, on, tx| {
            if on {
                s.focus_bounds = bounds.clone()
            }
            tx.live_only()
        })
        .on_press(move |s: &mut State, tx: &mut Tx| s.activate(hit, false, tx))
        .on_secondary_press(move |s: &mut State, p, tx| {
            s.actions(hit, tx);
            s.fly.anchor = [p.x, p.y];
        });
    if current {
        if s.editor.keyboard_focus {
            b = b.border(2., t.accent);
        }
        b = b.fill(t.hot).drawn_rect_into(&s.fly_hit);
    }
    b
}
fn personalize(s: &mut State, p: rune::PointerPress, tx: &mut Tx) {
    s.bottom_menu("Start personalization", p.x, p.y, tx)
}
fn home(s: &State, t: Theme, w: f32, height: f32, reduced: bool) -> El {
    let recent = s.prefs.recent_ids(&s.apps);
    let mut content = col().w(w).gap(8.);
    let mut pinned = heading(t, w, "Pinned");
    if s.editor.editing {
        let n = s.editor.selected_tiles.len();
        let title = if w < 420. && n == 0 {
            "Edit mode".to_owned()
        } else if w < 420. {
            format!("{n} selected")
        } else if n == 0 {
            "Edit mode · Click or drag to select".to_owned()
        } else {
            format!("Edit mode · {n} selected")
        };
        pinned = heading(t, w, &title);
        if n > 1 {
            pinned = pinned
                .child(
                    btn("clear-selection", "Clear selection", t)
                        .size(64., 28.)
                        .radius(5.)
                        .child(label("Clear", 14., 500., t.fg))
                        .on_press(|s: &mut State| s.editor.selected_tiles.clear()),
                )
                .child(el().w(8.));
        }
        pinned = pinned.child(
            btn("edit-done", "Done", t)
                .size(78., 28.)
                .radius(5.)
                .fill(t.accent)
                .hover_fill(t.accent.alpha(0.88))
                .child(label("Done", 14., 400., t.on_accent))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.set_editing(false);
                    s.restore(tx);
                }),
        );
    } else if s
        .prefs
        .grid(None, board::columns(w))
        .iter()
        .any(|p| p.anchor.1 + p.size.units().1 > 6)
    {
        pinned = pinned.child(el().w(6.)).child(
            toggle(
                "expand",
                if s.collapsed {
                    "Show more"
                } else {
                    "Show less"
                },
                !s.collapsed,
                t,
            )
            .on_press(|s: &mut State, tx: &mut Tx| {
                if !s.collapsed {
                    s.close_folder(tx);
                    s.editor.renaming = false;
                    s.editor.active = None;
                }
                s.collapsed = !s.collapsed;
                tx.scroll_to_instant("home", 0., 0.);
            }),
        );
    }
    content = content.child(pinned.key("pinned-heading").on_secondary_press(personalize));
    if s.prefs.groups.is_empty() {
        content = content.child(
            label(
                "Right-click an app below to pin it here.",
                14.,
                400.,
                t.muted,
            )
            .on_secondary_press(personalize),
        );
    }
    if !s.prefs.groups.is_empty() {
        content = content.child(tiles::canvas(s, t, w, reduced))
    }
    if !s.prefs.recovery.is_empty() {
        let count = s.prefs.recovery.len();
        let text = if count == 1 {
            "1 unavailable pin saved for recovery".to_owned()
        } else {
            format!("{count} unavailable pins saved for recovery")
        };
        content = content.child(
            row()
                .w(w)
                .center_y()
                .gap(8.)
                .child(label(text, 13., 400., t.muted).role("status"))
                .child(
                    btn("clear-recovery", "Clear unavailable pins", t)
                        .h(24.)
                        .pl(8.)
                        .pr(8.)
                        .radius(4.)
                        .child(label("Clear", 12., 500., t.accent))
                        .on_press(|s: &mut State, tx: &mut Tx| {
                            let mut next = s.prefs.board.clone();
                            next.recovery.clear();
                            s.commit(next, "Cleared unavailable pins", tx);
                        }),
                ),
        );
    }
    if !recent.is_empty() {
        let cols = State::recent_columns(w);
        let mut header = heading(t, w, "Recent");
        if recent.len() > cols {
            header = header.child(
                toggle(
                    "recent-toggle",
                    if s.recent_all {
                        "Show less"
                    } else {
                        "Show all"
                    },
                    s.recent_all,
                    t,
                )
                .on_press(|s: &mut State| s.recent_all = !s.recent_all),
            );
        }
        content = content.child(el().min_h(4.)).child(header);
        for chunk in recent
            .chunks(cols)
            .take(if s.recent_all { usize::MAX } else { 1 })
        {
            let mut line = row().w(w).h(46.).min_h(46.);
            for &i in chunk {
                let a = &s.apps[i];
                let age = s.prefs.age(&a.key, s.minute * 60).unwrap_or_default();
                let key = format!("recent-{i}");
                line = line.child(
                    hit_button(s, t, Hit::App(i), key, &a.source.name)
                        .size((w / cols as f32).floor() - 4., 46.)
                        .radius(7.)
                        .child(normal_icon(t, a, 28.).absolute(7., 9.))
                        .child(
                            label(&a.source.name, 13., 500., t.fg)
                                .w((w / cols as f32).floor() - 58.)
                                .truncate()
                                .absolute(45., 5.),
                        )
                        .child(label(age, 12., 400., t.muted).absolute(45., 24.)),
                );
            }
            content = content.child(line);
        }
    }
    let bounds = rune::Live::new([0.; 4]);
    content = content.child(el().min_h(4.)).child(
        heading(t, w, "All").child(
            toggle("view", &format!("View: {:?}", s.prefs.app_view), false, t)
                .drawn_rect_into(&bounds)
                .on_press(move |s: &mut State, tx: &mut Tx| s.view_menu(bounds.get(), tx)),
        ),
    );
    let version = (
        (s.prefs.app_view, t.scale.to_bits(), height.to_bits()),
        s.prefs.dark,
        s.prefs.damaged,
        w.to_bits(),
        s.apps.len(),
        s.art_revision,
        (s.selected.map(Hit::key), s.editor.keyboard_focus),
    );
    content.child(rune::memo("all-apps", version, || {
        apps::catalog_grid(s, t, w, height)
    }))
}
fn toggle(key: &str, name: &str, up: bool, t: Theme) -> El {
    btn(key, name, t)
        .h(28.)
        .hover_border(Color::BLACK.alpha(0.))
        .px(12.)
        .gap(9.)
        .radius(5.)
        .child(label(name, 12.5, 400., t.fg))
        .child(glyph(
            if up {
                '\u{e70e}'
            } else if key == "recent-toggle" {
                '\u{e76c}'
            } else {
                '\u{e70d}'
            },
            11.,
            t.fg,
        ))
}
fn result_row(s: &State, t: Theme, w: f32, hit: Hit) -> El {
    let (name, subtitle, icon) = match hit {
        Hit::App(i) => {
            let a = &s.apps[i];
            (
                &a.source.name,
                if a.art_missing {
                    "Icon unavailable"
                } else {
                    match a.source.kind {
                        0 => "Desktop app",
                        1 => "Desktop app · All users",
                        _ => "Packaged app",
                    }
                }
                .to_owned(),
                normal_icon(t, a, 32.),
            )
        }
        Hit::File(i) => {
            let f = &s.files[i];
            let sub = f.path.rsplit_once('\\').map_or("", |p| p.0).to_owned();
            let shape = if f.folder { '\u{e8b7}' } else { '\u{e8a5}' };
            let icon = el()
                .size(32., 32.)
                .center()
                .child(glyph(shape, 24., t.accent));
            return line(s, t, w, hit, f.name(), sub, icon);
        }
        Hit::Setting(i) => {
            let entry = &search::SETTINGS[s.settings_hits[i].index];
            let icon = el()
                .size(32., 32.)
                .radius(7.)
                .fill(t.accent.alpha(0.14))
                .center()
                .child(glyph(entry.glyph, 17., t.accent));
            return line(s, t, w, hit, entry.title, entry.category.to_owned(), icon);
        }
        Hit::Command(i) => {
            let c = &s.command_hits[i];
            let icon = el()
                .size(32., 32.)
                .radius(7.)
                .fill(t.fg.alpha(0.08))
                .center()
                .child(glyph('\u{e756}', 17., t.fg));
            return line(s, t, w, hit, &c.name, c.dir.clone(), icon);
        }
        Hit::Quick(i) => match &s.quick_hits[i] {
            search::QuickHit::Calc {
                expr, formatted, ..
            } => {
                let icon = el()
                    .size(32., 32.)
                    .radius(7.)
                    .fill(t.accent.alpha(0.16))
                    .center()
                    .child(glyph('\u{e8ef}', 17., t.accent));
                let title = format!("= {formatted}");
                let sub = format!("{expr} · Press Enter to copy");
                return line(s, t, w, hit, &title, sub, icon);
            }
            search::QuickHit::Path {
                display,
                path,
                folder,
            } => {
                let shape = if *folder { '\u{e8b7}' } else { '\u{e8a5}' };
                let icon = el()
                    .size(32., 32.)
                    .radius(7.)
                    .fill(t.accent.alpha(0.14))
                    .center()
                    .child(glyph(shape, 18., t.accent));
                let sub = if path.eq_ignore_ascii_case(display) {
                    if *folder {
                        "Open folder".to_owned()
                    } else {
                        "Open file".to_owned()
                    }
                } else {
                    path.clone()
                };
                return line(s, t, w, hit, display, sub, icon);
            }
            search::QuickHit::Run {
                display, subtitle, ..
            } => {
                let icon = el()
                    .size(32., 32.)
                    .radius(7.)
                    .fill(t.accent.alpha(0.14))
                    .center()
                    .child(glyph('\u{e756}', 17., t.accent));
                return line(s, t, w, hit, display, subtitle.clone(), icon);
            }
        },
    };
    line(s, t, w, hit, name, subtitle, icon)
}
fn line(s: &State, t: Theme, w: f32, hit: Hit, name: &str, subtitle: String, icon: El) -> El {
    let b = tip(
        s,
        hit_button(s, t, hit, hit.key(), name)
            .size(w - 48., 55.)
            .radius(8.)
            .child(icon.absolute(12., 11.))
            .child(
                label(name, 15., 600., t.fg)
                    .w(w - 120.)
                    .truncate()
                    .absolute(56., 5.),
            )
            .child(
                label(&subtitle, 13., 400., t.muted)
                    .w(w - 120.)
                    .truncate_middle()
                    .absolute(56., 28.),
            ),
        format!("{name}\n{subtitle}"),
    );
    let action = match hit {
        Hit::App(i) => {
            if !s.can_pin(i) {
                return row().size(w, 55.).min_h(55.).child(b);
            }
            let pinned = s.prefs.pin_for(&s.apps[i].key).is_some();
            let verb = if pinned { "Unpin" } else { "Pin" };
            tip(
                s,
                btn(format!("pin-{i}"), format!("{verb} {name}"), t)
                    .child(glyph(
                        if pinned { '\u{e77a}' } else { '\u{e718}' },
                        17.,
                        if pinned { t.accent } else { t.muted },
                    ))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.pin(i, tx)),
                verb,
            )
        }
        Hit::File(i) => tip(
            s,
            btn(format!("location-{i}"), "Open file location", t)
                .child(glyph('\u{e8a7}', 16., t.muted))
                .on_press(move |s: &mut State, tx: &mut Tx| s.activate(hit, true, tx)),
            "Open file location",
        ),
        Hit::Setting(_) => {
            return row().size(w, 55.).min_h(55.).child(b);
        }
        Hit::Command(i) => tip(
            s,
            btn(format!("cmd-loc-{i}"), "Open file location", t)
                .child(glyph('\u{e8a7}', 16., t.muted))
                .on_press(move |s: &mut State, tx: &mut Tx| s.activate(hit, true, tx)),
            "Open file location",
        ),
        Hit::Quick(i) => match &s.quick_hits[i] {
            search::QuickHit::Calc { .. } => tip(
                s,
                btn(format!("quick-copy-{i}"), "Copy result", t)
                    .child(glyph('\u{e8c8}', 16., t.muted))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.activate(hit, false, tx)),
                "Copy result",
            ),
            search::QuickHit::Path { .. } => tip(
                s,
                btn(format!("quick-loc-{i}"), "Open file location", t)
                    .child(glyph('\u{e8a7}', 16., t.muted))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.activate(hit, true, tx)),
                "Open file location",
            ),
            search::QuickHit::Run { .. } => tip(
                s,
                btn(format!("quick-admin-{i}"), "Run as administrator", t)
                    .child(glyph('\u{ea18}', 16., t.muted))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.activate_mode(hit, 2, tx)),
                "Run as administrator",
            ),
        },
    };
    row()
        .size(w, 55.)
        .min_h(55.)
        .center_y()
        .gap(6.)
        .child(b)
        .child(
            action
                .size(34., 34.)
                .radius(6.)
                .fill(Color::BLACK.alpha(0.))
                .border(0., Color::BLACK.alpha(0.))
                .hover_border(Color::BLACK.alpha(0.))
                .hover_fill(t.fg.alpha(0.06)),
        )
}
fn results(s: &State, t: Theme, w: f32) -> El {
    let mut out = col().w(w).gap(3.);
    if s.searching() {
        let mut rendered_section = false;
        for &sec in &s.search_sections {
            if rendered_section {
                out = out.child(el().min_h(7.));
            }
            match sec {
                search::SearchSection::Promoted => {
                    let title = match s.quick_hits.first() {
                        Some(search::QuickHit::Calc { .. }) => "Calculator",
                        Some(search::QuickHit::Path { .. }) => "Path",
                        _ => "Run",
                    };
                    out = out.child(heading(t, w, title));
                    for i in 0..s.quick_promoted {
                        out = out.child(result_row(s, t, w, Hit::Quick(i)));
                    }
                    rendered_section = true;
                }
                search::SearchSection::Apps => {
                    out = out.child(heading(t, w, "Apps"));
                    if s.matches.is_empty() {
                        out = out.child(
                            label(
                                if s.loading {
                                    "Loading apps…"
                                } else {
                                    "No matching apps"
                                },
                                14.,
                                400.,
                                t.muted,
                            )
                            .h(35.),
                        );
                    }
                    for &i in &s.matches {
                        out = out.child(result_row(s, t, w, Hit::App(i)));
                    }
                    rendered_section = true;
                }
                search::SearchSection::Settings => {
                    out = out.child(heading(t, w, "Settings"));
                    for i in 0..s.settings_hits.len() {
                        out = out.child(result_row(s, t, w, Hit::Setting(i)));
                    }
                    rendered_section = true;
                }
                search::SearchSection::Commands => {
                    out = out.child(heading(t, w, "Commands"));
                    for i in 0..s.command_hits.len() {
                        out = out.child(result_row(s, t, w, Hit::Command(i)));
                    }
                    rendered_section = true;
                }
                search::SearchSection::FallbackRun => {
                    out = out.child(heading(t, w, "Run"));
                    for i in s.quick_promoted..s.quick_hits.len() {
                        out = out.child(result_row(s, t, w, Hit::Quick(i)));
                    }
                    rendered_section = true;
                }
            }
        }
        if rendered_section {
            out = out.child(el().min_h(7.));
        }
        out = out.child(heading(t, w, "Files"));
        let hint = match s.status {
            Status::Pending => "Searching the Windows index…",
            Status::Slow => "Windows Search is taking longer than usual.",
            Status::Unavailable => "Windows Search is unavailable. App search still works.",
            Status::Long => "Use fewer characters to search indexed files.",
            Status::Ready if s.files.is_empty() => "No matching indexed files or folders",
            _ => "",
        };
        if !hint.is_empty() {
            out = out.child(label(hint, 14., 400., t.muted).role("status").min_h(32.));
        }
        for i in 0..s.files.len() {
            out = out.child(result_row(s, t, w, Hit::File(i)));
        }
    }
    out
}

fn panel(s: &State, t: Theme, p: &Panel, w: f32, h: f32) -> El {
    let setup = s.editor.setup.as_ref();
    let width = if setup.is_some() { 484f32 } else { 358f32 }.min(w - 32.);
    let extra = 0.;
    let extra_setup = setup.map_or(0., |c| if c.prompt.is_some() { 116. } else { 62. });
    let row_height = if p.choices.iter().any(|(_, c)| {
        matches!(
            c,
            Command::Setup(editor::Step::Pick(_) | editor::Step::SelectView(_))
        )
    }) {
        70.
    } else {
        40.
    };
    let height =
        (82. + extra + extra_setup + p.choices.len() as f32 * (row_height + 2.)).min(h - 52.);
    let mut list = col()
        .key("choices")
        .w(width - 28.)
        .h(height - 72. - extra)
        .scroll(ScrollSpec::default())
        .gap(2.);
    if let Some(cfg) = setup {
        list = list.child(
            label(&cfg.detail, 14., 400., t.fg)
                .w(width - 44.)
                .min_h(54.)
                .max_lines(3),
        );
        if let Some(prompt) = cfg.prompt {
            list = list.child(
                text_input(&cfg.input, style(16., 400.))
                    .key("setup-input")
                    .label(prompt)
                    .placeholder(prompt, t.muted)
                    .single_line()
                    .fill(t.hot)
                    .color(t.fg)
                    .radius(5.)
                    .h(42.)
                    .min_h(42.)
                    .w(width - 36.)
                    .px(8.)
                    .on_edit(|s: &mut State| &mut s.editor.setup.as_mut().unwrap().input)
                    .on_input_key(keys)
                    .on_submit(|s: &mut State, tx| s.perform(0, tx)),
            );
        }
    }
    for (i, (verb, cmd)) in p.choices.iter().enumerate() {
        let mut b = btn(format!("action-{i}"), verb, t)
            .w(width - 28.)
            .h(row_height)
            .min_h(row_height)
            .radius(6.)
            .child(
                label(verb, 15., 400., t.fg)
                    .w(width - 54.)
                    .max_lines(if row_height > 40. { 3 } else { 1 })
                    .absolute(12., 9.),
            )
            .on_hover_change(move |s: &mut State, on, _| {
                if on {
                    s.action = i
                }
            })
            .on_focus_change(move |s: &mut State, on, _| {
                if on {
                    s.action = i
                }
            })
            .on_press(move |s: &mut State, tx: &mut Tx| s.perform(i, tx));
        if matches!(
            cmd,
            Command::Still
                | Command::Rotate
                | Command::Setup(editor::Step::Toggle(_) | editor::Step::NoSave)
        ) {
            b = b.role("checkbox").checked(verb.starts_with('✓'));
        }
        if matches!(
            cmd,
            Command::Size(_) | Command::Paint(_) | Command::Setup(editor::Step::Badge(_))
        ) {
            b = b.role("radio").checked(verb.starts_with('✓'));
        }
        if s.action == i && s.editor.keyboard_focus {
            b = b.fill(t.hot)
        }
        list = list.child(b)
    }
    let card = col()
        .size(width, height)
        .key("actions-panel")
        .role("dialog")
        .label(format!("Actions for {}", p.title))
        .radius(8.)
        .clip_rounded(8.)
        .fill(t.field)
        .border(1., t.fg.alpha(0.14))
        .padding(12.)
        .gap(6.)
        .child(
            row()
                .w(width - 28.)
                .min_h(38.)
                .center_y()
                .child(label(&p.title, 16., 600., t.fg).w(width - 70.).truncate())
                .child(
                    btn("cancel", "Close actions", t)
                        .size(34., 34.)
                        .radius(5.)
                        .child(glyph('\u{e711}', 14., t.fg))
                        .on_press(|s: &mut State, tx: &mut Tx| s.dismiss(tx)),
                ),
        )
        .child(list);
    card.absolute((w - width) / 2., (h - height) / 2.)
        .on_any_press(|s: &mut State, _, _, _| s.editor.keyboard_focus = false)
        .modal_tx(true, |s: &mut State, tx| {
            s.dismiss(tx);
            s.pointer_press();
            tx.blur()
        })
}
fn tooltip(t: Theme, dark: bool) -> rune::HelpLook {
    rune::HelpLook::system(dark)
        .fill(t.field)
        .ink(t.fg)
        .ring(1., t.fg.alpha(0.12))
        .font(style(12., 400.))
        .padding(10., 6.)
        .radius(6.)
        .side(rune::Side::Top)
        .gap(9.)
        .shadows([rune::Shadow::core_animation(
            0.,
            3.,
            5.,
            Color::BLACK.alpha(0.18),
        )])
}

fn add_resize_handles(mut root: El, w: f32, h: f32, include_left: bool, tag: &'static str) -> El {
    use crate::taskbar::StartResizeEdge::*;
    let edge = 6.;
    let corner = 12.;
    let mut zones: Vec<(
        crate::taskbar::StartResizeEdge,
        &str,
        f32,
        f32,
        f32,
        f32,
        rune::Cursor,
    )> = vec![
        (
            Top,
            "top",
            corner,
            0.,
            (w - corner * 2.).max(0.),
            edge,
            rune::Cursor::ResizeNs,
        ),
        (
            Right,
            "right",
            w - edge,
            corner,
            edge,
            (h - corner - edge).max(0.),
            rune::Cursor::ResizeEw,
        ),
        (
            TopRight,
            "top-right",
            w - corner,
            0.,
            corner,
            corner,
            rune::Cursor::ResizeNesw,
        ),
    ];
    if include_left {
        zones.push((
            Left,
            "left",
            0.,
            corner,
            edge,
            (h - corner - edge).max(0.),
            rune::Cursor::ResizeEw,
        ));
        zones.push((
            TopLeft,
            "top-left",
            0.,
            0.,
            corner,
            corner,
            rune::Cursor::ResizeNwse,
        ));
    }
    for (kind, name, x, y, rw, rh, cursor) in zones {
        if rw <= 0. || rh <= 0. {
            continue;
        }
        root = root.child(
            el().key(format!("resize-{tag}-{name}"))
                .absolute(x, y)
                .size(rw, rh)
                .hit()
                .cursor(cursor)
                .a11y_hidden()
                .on_drag(move |s: &mut State, d, tx| s.drag_start_resize(kind, d, tx)),
        );
    }
    root
}

pub(crate) fn phone_window(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    let t = Theme::of(s, cx.env().scale);
    if s.live.locked {
        return el();
    }
    let mut root = el()
        .size(w, h)
        .on_any_press(|s: &mut State, _, _, _| s.pointer_press())
        .child(companion::phone(s, t, w, h));
    if s.split_start() {
        root = add_resize_handles(root, w, h, false, "phone");
    }
    if let Some(p) = &s.panel
        && s.fly.above
        && p.title == "Phone Link"
    {
        root = root.child(flyouts::menu(s, t, p, w, h))
    } else if !s.split_start()
        && s.panel.is_none()
        && let Some(preview) = companion::preview(s, t)
    {
        root = root.child(preview)
    }
    root
}
pub(crate) fn tooltip_window(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    let t = Theme::of(s, cx.env().scale);
    if s.live.locked {
        return el();
    }
    let Some(tip) = &s.shell.tooltip else {
        return el();
    };
    match &tip.kind {
        crate::taskbar::TooltipKind::AiUsage(lines) => {
            let mut box_el = col().size(w, h).pl(12.).pr(12.).pt(8.).pb(10.).gap(2.);
            for (i, line) in lines.iter().enumerate() {
                box_el = box_el.child(
                    caption(line, if i == 0 { t.fg } else { t.muted })
                        .w((w - 24.).max(0.))
                        .truncate(),
                );
            }
            rounded_material(box_el, s, t, w, h, 4.)
        }
        crate::taskbar::TooltipKind::Text(lines) => {
            let mut box_el = col().size(w, h).pl(10.).pr(10.).pt(6.).pb(8.).gap(1.);
            for (i, line) in lines.iter().enumerate() {
                box_el = box_el.child(
                    caption(line, if i == 0 { t.fg } else { t.muted })
                        .w((w - 20.).max(0.))
                        .wrap_anywhere()
                        .max_lines(4),
                );
            }
            rounded_material(box_el, s, t, w, h, 4.)
        }
        crate::taskbar::TooltipKind::PhonePreview(i) => companion::preview_card(s, t, *i)
            .map(|c| c.size(w, h))
            .unwrap_or_else(el),
    }
}
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    // A final redraw may precede the queued native hide. Keep that frame clear.
    let settled = if s.shell.enabled && s.shell.open.is_none() {
        0.
    } else {
        1.
    };
    workspace(s, cx, cx.window_size()).opacity(s.shell.start_alpha.unwrap_or(settled))
}
pub(crate) fn workspace(s: &State, cx: &mut Cx<State>, size: (f32, f32)) -> El {
    cx.press_on_return();
    s.live.reduced.set(cx.system_reduced_motion());
    cx.reduced_motion(cx.system_reduced_motion());
    let split = s.split_start();
    let extra = if split { board::FRAME_MARGIN } else { 0. };
    let (window, h) = (size.0 + extra, size.1 + extra);
    let (window, h) = (window.round(), h.round());
    let phone = !split
        && s.prefs.show_phone
        && window >= board::window_client_width(board::MIN_MEDIUM, true)
        && !s.live.locked;
    let right = board::PHONE_PANEL_W;
    let w = if phone {
        window - right - board::PHONE_GAP
    } else {
        window
    };
    let t = Theme::of(s, cx.env().scale);
    cx.help_look(tooltip(t, s.prefs.dark));
    let pad = board::LAUNCHER_PAD / 2.;
    let usable = w - board::LAUNCHER_PAD - board::FRAME_MARGIN;
    let width = usable.max(board::span_px(4));
    let mut frame = material(
        el().key("start")
            .role("region")
            .label("WindowSill")
            .size(w - 32., h - 32.)
            .absolute(16. - extra / 2., 16. - extra / 2.),
        s,
        t,
        w - 32.,
        h - 32.,
    );
    let phone = phone || s.shell.phone_open();
    let dark = s.prefs.dark;
    let theme_name = if dark { "Light theme" } else { "Dark theme" };
    frame = frame
        .child(search(s, t, usable - 82.).absolute(pad, 16.))
        .child(tip(
            s,
            btn("phone-toggle", "Phone panel", t)
                .size(32., 32.)
                .radius(5.)
                .absolute(w - pad - 104., 17.)
                .role("switch")
                .checked(phone)
                .child(glyph('\u{e8ea}', 15., if phone { t.accent } else { t.fg }))
                .on_press(|s: &mut State| {
                    s.prefs.show_phone = !s.prefs.show_phone;
                    s.resize_phone();
                    if s.prefs.show_phone {
                        s.start_phone()
                    } else if !s.shell.enabled {
                        s.phone = Default::default()
                    }
                    s.save()
                }),
            "Toggle phone panel",
        ))
        .child(tip(
            s,
            btn("theme", theme_name, t)
                .size(32., 32.)
                .radius(5.)
                .absolute(w - pad - 64., 17.)
                .child(glyph(if dark { '\u{e793}' } else { '\u{e708}' }, 15., t.fg))
                .on_press(|s: &mut State| {
                    s.prefs.dark = !s.prefs.dark;
                    s.save();
                }),
            theme_name,
        ));
    if let Some(jump) = &s.editor.jump {
        frame = frame.child(apps::index(t, usable, h - 154., jump).absolute(pad, 62.));
    } else {
        let content = if s.loading && !s.searching() {
            label("Loading your apps…", 16., 400., t.muted).role("status")
        } else if s.apps.is_empty() && !s.searching() {
            label("No launchable Start entries found.", 16., 400., t.muted).role("status")
        } else if s.home() {
            home(s, t, width, h - 154., cx.system_reduced_motion())
        } else {
            results(s, t, width)
        };
        let scroll = if s.searching() { "results" } else { "home" };
        let mut viewport = col()
            .key(scroll)
            .absolute(pad, 62.)
            .size(usable, h - 154.)
            .scroll_xy();
        if s.home() {
            let pos = s.editor.scroll.clone();
            viewport = viewport
                .scroll_margin(16.)
                .drawn_rect_into(&s.editor.viewport)
                .on_scroll_offset(move |p| {
                    pos.set(p.offset);
                });
        }
        viewport = s.scrollbar.watch(viewport);
        frame = frame
            .child(viewport.child(if s.home() {
                content.min_w(width)
            } else {
                content.instant_changes()
            }))
            .child(s.scrollbar.view(t, scroll, h - 154.).absolute(w - 48., 62.));
    }
    let movement;
    let status = if s.prefs.damaged {
        "Settings unreadable · File preserved"
    } else if s.save_failed {
        "Couldn’t save preferences"
    } else if let Some(m) = &s.editor.moving {
        movement = if !m.valid {
            "Release to cancel".into()
        } else if m.insert.is_some() {
            "Drop to create new group".into()
        } else if let Some(id) = &m.combine {
            if s.prefs.folder(id).is_some() {
                "Add to folder".into()
            } else {
                "Create folder".into()
            }
        } else {
            format!(
                "Column {}, row {} · {} displaced · Esc cancels",
                m.point.0 + 1,
                m.point.1 + 1,
                m.collisions()
            )
        };
        &movement
    } else if s.launching {
        "Opening…"
    } else if s.importing {
        "Importing Windows Start pins…"
    } else if let Some(n) = s.notice.as_deref() {
        n
    } else if s.partial {
        "Some app sources are unavailable"
    } else {
        ""
    };
    frame = frame.child(companion::footer(s, t, w - 32., h - 32., status));
    let launcher_width = w - extra;
    let (w, h) = (window - extra, h - extra);
    let destination = cx.window_layout("destination");
    let mut root = el()
        .key("workspace")
        .on_any_press(move |s: &mut State, button, p, _| {
            // A click in Move mode commits on release. Keep its target mounted.
            if button == rune::PointerButton::Primary
                && s.editor.moving.as_ref().is_some_and(|m| !m.drag)
                && destination.is_some_and(|[x, y, w, h]| {
                    p.window_x >= x && p.window_x < x + w && p.window_y >= y && p.window_y < y + h
                })
            {
                s.editor.keyboard_focus = false;
            } else {
                s.pointer_press();
            }
        })
        .on_key_preview(|s: &mut State, e, tx| {
            s.editor.keyboard_focus = true;
            if e.key == Key::Tab && s.panel.is_none() && !s.editor.renaming {
                s.editor.active = None;
            }
            (e.is_command('e')
                || s.editor.editing
                    && !s.editor.renaming
                    && (e.mods.shift
                        || matches!(&e.key,Key::Text(t) if t==" ")
                        || e.key == Key::Escape
                        || e.is_command('z'))
                || s.editor.jump.is_some()
                || s.editor.category.is_some()
                || s.editor.moving.is_some()
                || s.editor.group_drag.is_some()
                || s.panel.is_some() && s.editor.setup.is_none())
                && keys(s, e, tx)
        })
        .size(w, h)
        .instant_entrances();
    if !s.shell.enabled {
        root = root
            .fill(t.bg)
            .child(
                el().size(w, h)
                    .absolute(0., 0.)
                    .pixels_fit(&s.silk, SurfaceFit::Fill),
            )
            .child(el().size(w, h).absolute(0., 0.).fill(if dark {
                Color::BLACK.alpha(0.26)
            } else {
                WHITE.alpha(0.45)
            }));
    }
    root = root.on_background_press(|s: &mut State, tx: &mut Tx| {
        if s.editor.open.is_some() && s.home() && !s.editor.editing {
            s.close_folder(tx);
        }
        s.pointer_press();
        tx.blur();
    });
    let floating = |card: El| {
        if s.shell.enabled && !split {
            card.shadow(3., 10., Color::BLACK.alpha(if dark { 0.34 } else { 0.14 }))
        } else {
            card
        }
    };
    root = root.child(floating(frame));
    if phone && !split {
        root = root.child(
            floating(companion::phone(s, t, right, h - 32.)).absolute(window - right - 16., 16.),
        );
        if s.panel.is_none()
            && s.editor.category.is_none()
            && let Some(preview) = companion::preview(s, t)
        {
            root = root.child(preview);
        }
    }
    if let Some(category) = &s.editor.category {
        root = root.child(apps::expanded(s, t, launcher_width, h, category.name));
    }
    if let Some(p) = &s.panel
        && !(split && s.fly.above && p.title == "Phone Link")
    {
        root = root.child(if s.editor.setup.is_some() {
            panel(s, t, p, w, h)
        } else {
            flyouts::menu(s, t, p, w, h)
        })
    }
    if let Some(floating) = tiles::floating(s, t) {
        root = root.child(floating);
    }
    if split && s.panel.is_none() && s.editor.category.is_none() {
        root = add_resize_handles(root, w, h, true, "start");
    }
    if s.shell.enabled && !split {
        el().size(w, h)
            .clip_rounded(0.)
            .child(root.absolute(0., s.shell.slide_y))
    } else {
        root
    }
}

#[test]
fn native_feedback() {
    for dark in [false, true] {
        let t = Theme::new(dark, 1.);
        assert_eq!(
            t.hover,
            if dark {
                WHITE.alpha(0.06)
            } else {
                Color::BLACK.alpha(0.037)
            }
        );
        assert_eq!(
            tooltip(t, dark),
            rune::HelpLook::system(dark)
                .fill(t.field)
                .ink(t.fg)
                .ring(1., t.fg.alpha(0.12))
                .font(style(12., 400.))
                .padding(10., 6.)
                .radius(6.)
                .side(rune::Side::Top)
                .gap(9.)
                .shadows([rune::Shadow::core_animation(
                    0.,
                    3.,
                    5.,
                    Color::BLACK.alpha(0.18)
                )])
        );
    }
}
