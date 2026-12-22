use super::*;
use Command::*;

fn icon(cmd: &Command) -> char {
    match cmd {
        System(SystemAction::Power(0)) => '\u{e72e}',
        System(SystemAction::Power(1)) => '\u{e708}',
        System(SystemAction::Power(2)) => '\u{e7e8}',
        System(SystemAction::Power(3)) => '\u{e777}',
        System(SystemAction::Phone(0)) => '\u{e8ea}',
        System(_) => '\u{e77b}',
        View(board::AppView::Category) => '\u{e8a9}',
        View(board::AppView::Grid) => '\u{e80a}',
        View(board::AppView::List) => '\u{e8fd}',
        Import => '\u{e896}',
        RefreshPhone => '\u{e72c}',
        PhoneAction(_, glyph, _) => *glyph,
        Customize => '\u{e713}',
        ToggleFolder(i) => editor::FOLDERS[*i].1,
        Launch(_, true) => '\u{e838}',
        Launch(_, false) | Open => '\u{e8a7}',
        Resize | Size(_) => '\u{e740}',
        Groups | ToGroup(_) => '\u{e80a}',
        NewGroup | NewBelow | Add => '\u{e710}',
        ShiftGroup(-1) => '\u{e70e}',
        ShiftGroup(_) => '\u{e70d}',
        MergeAbove => '\u{e8b5}',
        EditLayout => '\u{e70f}',
        DoneEditing => '\u{e73e}',
        UnpinSelection => '\u{e77a}',
        GroupSelection => '\u{e8f4}',
        RenameGroup => '\u{e8ac}',
        Organize | Move => '\u{e7c2}',
        Front => '\u{e74a}',
        Styles | Style(_) | Accents | FolderColors | Paint(_) => '\u{e790}',
        New | Pair(_) => '\u{e8f4}',
        Into(_) | Out => '\u{e8b7}',
        Rename => '\u{e8ac}',
        Ungroup => '\u{e8a4}',
        Unpin => '\u{e77a}',
        Pin(_) => '\u{e718}',
        Locate(_) => '\u{e721}',
        Disconnect => '\u{e8cd}',
        RetryLive | ResetBackground => '\u{e72c}',
        ToggleLive => '\u{e8a9}',
        PickPhotos | PickBackground => '\u{e8e5}',
        Setup(editor::Step::SignIn(..)) => '\u{e77b}',
        Setup(editor::Step::Forecast) => '\u{e8a7}',
        Setup(editor::Step::Begin("Weather", _)) => '\u{e721}',
        Setup(editor::Step::Views | editor::Step::View(_)) => '\u{e8fd}',
        Live => '\u{e8a9}',
        _ => '\u{e713}',
    }
}
fn divider(p: &Panel, i: usize) -> bool {
    i > 0
        && match &p.choices[i].1 {
            PhoneAction(_, _, true) => matches!(p.choices[i - 1].1, PhoneAction(_, _, false)),
            RefreshPhone => matches!(p.choices[i - 1].1, PhoneAction(..)),
            Accents | DoneEditing | NewBelow | Organize | System(SystemAction::Power(0)) => true,
            Resize => !matches!(p.choices[i - 1].1, Resize),
            Style(_) => matches!(p.choices[i - 1].1, Paint(_)),
            ToGroup(_) => matches!(p.choices[i - 1].1, Move | Front),
            NewGroup => !matches!(p.choices[i - 1].1, ToGroup(_)),
            New | Out | Add | Into(_) => {
                matches!(p.choices[i - 1].1, NewGroup | ToGroup(_) | Move | Front)
            }
            Pin(_) => matches!(p.choices[i - 1].1, Launch(..)),
            _ => false,
        }
}
fn sheet(p: &Panel) -> bool {
    matches!(p.choices.first(), Some((_, ToggleFolder(_))))
}
fn offset(p: &Panel, i: usize) -> f32 {
    if sheet(p) {
        42. + i as f32 * 42.
    } else {
        4. + i as f32 * 32.
            + (0..=i.min(p.choices.len() - 1))
                .filter(|&j| divider(p, j))
                .count() as f32
                * 9.
    }
}
fn height(p: &Panel, h: f32) -> f32 {
    (offset(p, p.choices.len()) + 4.).min(h - 16.)
}
fn surface(t: Theme, w: f32, h: f32) -> El {
    el().size(w, h)
        .radius(8.)
        .clip_rounded(8.)
        .fill(t.field)
        .border(1., t.fg.alpha(if t.dark { 0.14 } else { 0.09 }))
        .shadow(
            8.,
            16.,
            Color::BLACK.alpha(if t.dark { 0.26 } else { 0.14 }),
        )
}
fn rows(s: &State, t: Theme, p: &Panel, sub: bool, w: f32, h: f32) -> El {
    let palette = matches!(p.choices.first(), Some((_, AccentColor(_))));
    let prefix = if palette {
        "swatch"
    } else if sub {
        "sub"
    } else {
        "action"
    };
    let mut list = col()
        .key(if palette {
            "swatch-choices"
        } else if sub {
            "sub-choices"
        } else {
            "choices"
        })
        .size(w - 8., h - 8.)
        .absolute(4., 4.)
        .scroll(ScrollSpec::default());
    if sheet(p) {
        list = list.child(label("Start folders", 16., 600., t.fg).px(12.).min_h(38.))
    }
    for (i, (verb, cmd)) in p.choices.iter().enumerate() {
        if divider(p, i) {
            list = list.child(
                el().size(w - 8., 9.).min_h(9.).center().child(
                    el().size(w - 24., 1.)
                        .fill(t.fg.alpha(0.09))
                        .role("separator"),
                ),
            );
        }
        let check = matches!(
            cmd,
            View(_)
                | Style(_)
                | ColorFolder(_)
                | AccentColor(_)
                | ToGroup(_)
                | Size(_)
                | Paint(_)
                | Still
                | Rotate
                | Setup(editor::Step::Badge(_) | editor::Step::Toggle(_) | editor::Step::View(_))
        );
        let name = if check {
            verb.trim_start_matches('✓').trim()
        } else {
            verb
        };
        let row_h = if sheet(p) { 42. } else { 32. };
        let key = format!("{prefix}-{i}");
        let swatch = match cmd {
            ColorFolder(color) => Some(color.rgb().map(rgb).unwrap_or_else(|| {
                if s.prefs.dark {
                    rgb(0x2c2c2c)
                } else {
                    rgb(0xf5f5f5)
                }
            })),
            AccentColor(color) => Some(rgb(color.unwrap_or(s.system_accent))),
            _ => None,
        };
        let cascade = cmd.cascades();
        let mut b = btn(key, name, t)
            .role("menuitem")
            .hover_fill(t.fg.alpha(0.06))
            .hover_border(t.fg.alpha(0.))
            .disabled(
                matches!(cmd, Import) && !s.can_import() || matches!(cmd, Add) && !s.has_other(""),
            )
            .size(w - 8., row_h)
            .min_h(row_h)
            .radius(5.)
            .child(if let Some(fill) = swatch {
                el().size(14., 14.)
                    .radius(3.)
                    .absolute(12., 9.)
                    .fill(fill)
                    .border(1., t.fg.alpha(0.22))
                    .inert()
            } else {
                glyph(
                    if name == "Unpin from Start" {
                        '\u{e77a}'
                    } else {
                        icon(cmd)
                    },
                    15.,
                    t.fg,
                )
                .absolute(11., ((row_h - 18.) / 2.).round())
            })
            .child(
                label(name, 13., 400., t.fg)
                    .w(w - if sheet(p) { 148. } else { 82. })
                    .truncate()
                    .absolute(40., ((row_h - 19.) / 2.).round()),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if palette {
                    s.perform_swatch(i, tx)
                } else if sub {
                    s.perform_sub(i, tx)
                } else {
                    s.perform(i, tx)
                }
            })
            .on_hover_change(move |s: &mut State, on, tx| {
                if !on {
                    return;
                }
                if palette {
                    s.fly.swatch = i;
                    tx.live_only()
                } else if sub {
                    s.fly.index = i;
                    if cascade {
                        s.palette(false, tx);
                    } else if s.fly.palette.take().is_none() {
                        tx.live_only()
                    }
                } else if s.panel.is_some() {
                    if s.fly.sub.is_none()
                        && s.panel
                            .as_ref()
                            .and_then(|p| p.choices.get(i))
                            .is_some_and(|(_, cmd)| !cmd.cascades())
                    {
                        tx.live_only();
                        return;
                    }
                    s.cascade(i, false, tx);
                    s.action = i;
                }
            });
        if !sub && i == s.action && s.fly.sub.is_some() || sub && cascade && s.fly.palette.is_some()
        {
            b = b.fill(t.hot)
        }
        if cmd.cascades() {
            b = b.child(glyph('\u{e76c}', 12., t.muted).absolute(w - 34., 10.))
        } else if check {
            let yes = verb.starts_with('✓');
            b = b.role("menuitemcheckbox").checked(yes);
            if yes {
                b = b.child(glyph('\u{e73e}', 14., t.accent).absolute(w - 36., 9.))
            }
        } else if let ToggleFolder(n) = cmd {
            let on = s.prefs.bottom_folders[*n];
            b = b
                .role("menuitemcheckbox")
                .checked(on)
                .child(
                    label(if on { "On" } else { "Off" }, 13., 400., t.muted).absolute(w - 99., 12.),
                )
                .child(
                    el().size(40., 20.)
                        .absolute(w - 62., 11.)
                        .radius(10.)
                        .border(1., t.muted.alpha(0.66))
                        .fill(t.accent.alpha(if on { 1. } else { 0. }))
                        .child(
                            el().size(12., 12.)
                                .radius(6.)
                                .absolute(if on { 24. } else { 4. }, 4.)
                                .fill(if on { t.field } else { t.muted }),
                        ),
                );
        }
        list = list.child(b)
    }
    list
}
pub(super) fn menu(s: &State, t: Theme, p: &Panel, w: f32, h: f32) -> El {
    let width = f32::min(
        if sheet(p) {
            344.
        } else if p.choices.iter().any(|(text, _)| text.chars().count() > 26) {
            370.
        } else if matches!(p.choices.first(), Some((_, View(_)))) {
            174.
        } else if p.title == "Account" || p.title == "Selected tiles" {
            282.
        } else if p.title == "Power" {
            182.
        } else {
            246.
        },
        w - 16.,
    );
    let height1 = height(p, h);
    let [x, y] = s.fly.anchor;
    let x = x.clamp(8., w - width - 8.);
    let y = (if s.fly.above { y - height1 } else { y }).clamp(8., (h - height1 - 8.).max(8.));
    // Rune's transparent modal input boundary catches outside presses and
    // reposts right clicks to the target underneath. It paints no scrim.
    // The modal also owns cascades outside its bounds. Clip each card independently.
    let mut menu = el()
        .size(width, height1)
        .key("actions-panel")
        .role("menu")
        .label(&p.title)
        .absolute(x, y)
        .on_any_press(|s: &mut State, _, _, _| s.editor.keyboard_focus = false)
        .modal_tx(true, |s: &mut State, tx| {
            s.dismiss(tx);
            s.pointer_press();
            tx.blur()
        })
        .modal_secondary_repost(true)
        .child(
            surface(t, width, height1)
                .absolute(0., 0.)
                .child(rows(s, t, p, false, width, height1)),
        );
    if let Some(sub) = &s.fly.sub {
        let preferred = if matches!(p.choices[s.action].1, Styles) {
            278f32
        } else if sub.choices.iter().any(|(v, _)| v.chars().count() > 26) {
            322f32
        } else if matches!(p.choices[s.action].1, Live) {
            276.
        } else {
            222.
        };
        let sw = preferred.min(w - 16.);
        let sh = height(sub, h);
        let sx = if x + width + sw + 8. <= w || w - x - width >= x {
            (x + width - 1.).min(w - sw - 6.)
        } else {
            (x - sw + 1.).max(6.)
        };
        let sy = (y + offset(p, s.action) - 4.).clamp(8., (h - sh - 8.).max(8.));
        menu = menu.child(
            surface(t, sw, sh)
                .key("submenu")
                .absolute(sx - x, sy - y)
                .role("menu")
                .label(&sub.title)
                .child(rows(s, t, sub, true, sw, sh)),
        );
        if let Some(palette) = &s.fly.palette {
            let pw = 214.;
            let ph = height(palette, h);
            let px = if sx + sw + pw + 6. <= w {
                sx + sw - 1.
            } else {
                (sx - pw + 1.).max(6.)
            };
            let py = (sy + offset(sub, s.fly.index) - 4.).min(h - ph - 8.);
            menu = menu.child(
                surface(t, pw, ph)
                    .key("accent-palette")
                    .absolute(px - x, py - y)
                    .role("menu")
                    .label("Accent color")
                    .child(rows(s, t, palette, true, pw, ph)),
            );
        }
    }
    menu
}
