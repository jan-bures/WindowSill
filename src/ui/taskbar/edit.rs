use super::*;
use crate::taskbar::{ClockPrefs, ModuleVisibility as Visibility, Popup};
fn name(m: Widget) -> &'static str {
    use Widget::*;
    match m {
        Weather => "Weather",
        Phone => "Phone Link",
        AiUsage => "AI Usage",
        NowPlaying => "Now Playing",
        Apps => "Start & apps",
        Overflow => "Hidden icons",
        Input => "Input",
        QuickStatus => "Quick status",
        Clock => "Clock",
        Notifications => "Notifications",
    }
}
fn destination(s: &State, zones: &[Zone; 3], x: f32) -> (Section, usize, Option<usize>) {
    let z = zones
        .iter()
        .min_by(|a, b| {
            let distance = |z: &Zone| (x - x.clamp(z.x, z.x + z.width)).abs();
            distance(a).total_cmp(&distance(b))
        })
        .unwrap();

    let local = x - z.x;
    let slots = &z.slots;
    if slots.is_empty() {
        return (z.section, 0, Some(0));
    }
    if (-12. ..=0.).contains(&local) {
        return (z.section, slots[0].0, None);
    }
    if (z.width..=z.width + 12.).contains(&local) {
        return (z.section, slots.last().unwrap().0 + 1, None);
    }
    for pair in slots.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.0 != b.0 && local >= a.2 + a.3 + 4. && local <= b.2 - 4. {
            return (z.section, b.0, None);
        }
    }
    let group = slots
        .chunk_by(|a, b| a.0 == b.0)
        .find(|g| {
            let a = g.last().unwrap();
            local < a.2 + a.3 + 7.
        })
        .unwrap_or_else(|| &slots[slots.len() - 1..]);
    let mut slot = 0;
    for &(_, m, left, w) in group {
        let Some((_, _, i)) = s.prefs.taskbar.layout.locate(m) else {
            continue;
        };
        slot = i + usize::from(local >= left + w / 2.);
        if slot == i {
            break;
        }
    }
    (z.section, group[0].0, Some(slot))
}
pub(super) fn handle(
    s: &State,
    t: Theme,
    id: u64,
    m: Widget,
    left: f32,
    n: f32,
    face: El,
    zones: &[Zone; 3],
) -> El {
    let metrics = s.prefs.taskbar.size.metrics();
    let zones = zones.clone();
    let accent = t.accent;
    let mut grip = btn(format!("drag-{m:?}"), format!("Drag {}", name(m)), t)
        .size(n, metrics.slot)
        .absolute(0., 2.)
        .radius(8.)
        .border(1., t.muted.alpha(0.27))
        .cursor(rune::Cursor::Grab)
        .hover_border(accent)
        .hover_fill(accent.alpha(0.17))
        .on_secondary_press(move |s: &mut State, _, tx| {
            s.show_surface(
                id,
                format!("module-{m:?}"),
                left + n / 2.,
                Surface::Menu,
                tx,
            )
        })
        .on_drag(move |s: &mut State, d, tx| {
            if !s.shell.edit_mode || d.cancelled() || d.phase == rune::Phase::Down {
                s.shell.drop_target = None;
                return;
            }
            if d.dx.abs() < 3. && s.shell.drop_target.is_none() {
                return;
            }

            let offset = s.shell.drop_target.map_or(d.x - d.dx, |a| a.offset);
            let drag_x = left + offset + d.dx;
            let (section, pill, slot) = destination(s, &zones, drag_x);
            if d.phase == rune::Phase::Up {
                s.shell.drop_target = None;
                let layout = &mut s.prefs.taskbar.layout;
                if let Some(i) = slot {
                    layout.insert_into_pill(m, section, pill, i)
                } else {
                    layout.insert_new_pill(m, section, pill)
                }
                s.save();
                tx.animated()
            } else {
                s.shell.drop_target = Some(crate::taskbar::ModuleDrag {
                    monitor: id,
                    module: m,
                    section,
                    pill,
                    slot,
                    drag_x,
                    offset,
                });
                tx.instant()
            }
        });
    for i in 0..3 {
        grip = grip.child(
            el().absolute(n / 2. - 6. + 5. * i as f32, 2.)
                .size(2.5, 2.5)
                .radius(1.25)
                .fill(t.muted),
        );
    }
    if s.shell
        .drop_target
        .is_some_and(|d| d.monitor == id && d.module == m)
    {
        grip = grip.fill(accent.alpha(0.22))
    }
    el().size(n, metrics.pill_h).child(face.inert()).child(grip)
}
pub(super) fn outline(s: &State, t: Theme, id: u64, z: &Zone, mut pill: El) -> El {
    let accent = t.accent;
    let h = s.prefs.taskbar.size.metrics().pill_h;
    let target = s
        .shell
        .drop_target
        .filter(|d| d.monitor == id && d.section == z.section);
    let color = if target.is_some() {
        accent
    } else {
        t.accent.alpha(0.75)
    };
    let mut edge = el().size(z.width, h);
    for y in [0., h - 1.5] {
        for i in 0..((z.width - 6.) / 10.) as usize {
            edge = edge.child(
                el().absolute(5. + 10. * i as f32, y)
                    .size(6., 1.5)
                    .fill(color),
            )
        }
    }
    for x in [0., z.width - 1.] {
        for i in 0..4 {
            edge = edge.child(
                el().absolute(x, 4. + (h - 14.) * i as f32 / 3.)
                    .size(1.5, 6.)
                    .fill(color),
            )
        }
    }
    if z.slots.is_empty() {
        pill = pill.child(row().size(z.width, h).center().child(label(
            format!("{:?}", z.section),
            12.,
            550.,
            t.muted,
        )))
    }

    if s.shell.drop_target.is_some() && !z.slots.is_empty() {
        for x in [-11., z.width + 1.] {
            edge = edge.child(label("+", 13., 650., accent).absolute(x, h / 2. - 9.));
        }
    }
    if let Some(d) = target {
        let x = if z.slots.is_empty() {
            z.width / 2.
        } else if let Some(i) = d.slot {
            z.slots
                .iter()
                .filter(|a| a.0 == d.pill)
                .find(|a| s.prefs.taskbar.layout.locate(a.1).is_some_and(|v| v.2 >= i))
                .map_or_else(
                    || {
                        z.slots
                            .iter()
                            .rev()
                            .find(|a| a.0 == d.pill)
                            .map_or(z.width - 3., |a| a.2 + a.3 + 1.)
                    },
                    |a| a.2 - 1.,
                )
        } else {
            z.slots
                .iter()
                .find(|a| a.0 >= d.pill)
                .map_or(z.width + 6., |a| a.2 - 11.)
        };
        edge = edge.child(
            el().key("drop-marker")
                .absolute(x - 1.5, 4.)
                .size(3., h - 8.)
                .radius(1.5)
                .fill(accent),
        )
    }
    pill.child(edge.absolute(0., 0.).inert())
}
const OPTIONS: [&str; 4] = ["Show seconds", "Show year", "Show date", "24-hour clock"];
fn option(clock: &mut ClockPrefs, i: usize) -> &mut bool {
    match i {
        0 => &mut clock.show_seconds,
        1 => &mut clock.show_year,
        2 => &mut clock.show_date,
        _ => &mut clock.use_24h,
    }
}
pub(super) fn clock_item(s: &State, t: Theme, i: usize, w: f32, y: f32) -> El {
    let mut clock = s.prefs.taskbar.clock;
    menu_toggle(
        t,
        format!("clock-{i}"),
        OPTIONS[i],
        *option(&mut clock, i),
        w,
        y,
    )
    .on_press(move |s: &mut State| {
        let flag = option(&mut s.prefs.taskbar.clock, i);
        *flag = !*flag;
        s.save();
    })
}
fn placement(s: &mut State, m: Widget, z: Section) {
    if !matches!(s.prefs.taskbar.layout.locate(m),Some((old,_,_)) if old==z) {
        s.prefs.taskbar.layout.insert(m, z, usize::MAX);
        s.save();
    }
}
fn reset(s: &mut State) {
    s.prefs.taskbar.reset_layout();
    s.save()
}
const LIST_ROWS: usize = 5;
fn monitor_rows(s: &State) -> usize {
    (2 + s.shell.monitors().len()).min(LIST_ROWS)
}
fn monitor_list(s: &State, t: Theme, m: Widget, w: f32) -> El {
    let p = &s.prefs.taskbar;
    let mode = p.module_visibility.get(&m).cloned().unwrap_or_default();
    let mut list = col()
        .size(w, MENU_ITEM * monitor_rows(s) as f32)
        .scroll(ScrollSpec::default());
    let line = |key: String, title: &str, on: bool| menu_toggle(t, key, title, on, w, 0.);
    let slot = |item: El| el().size(w, MENU_ITEM).min_h(MENU_ITEM).child(item);
    for (title, v) in [
        ("All monitors", Visibility::AllMonitors),
        ("Primary monitor only", Visibility::PrimaryOnly),
    ] {
        list = list.child(slot(
            line(format!("show-{title}"), title, v == mode).on_press(move |s: &mut State| {
                s.prefs.taskbar.module_visibility.insert(m, v.clone());
                s.save()
            }),
        ));
    }
    for (i, monitor) in s.shell.monitors().into_iter().enumerate() {
        let title = format!(
            "Monitor {}{}",
            i + 1,
            if monitor.primary != 0 {
                " (Primary)"
            } else {
                ""
            }
        );
        list = list.child(slot(
            line(format!("monitor-{i}"), &title, p.is_visible_on(m, &monitor)).on_press(
                move |s: &mut State| {
                    let p = &mut s.prefs.taskbar;
                    let mut ids = match p.module_visibility.get(&m) {
                        Some(Visibility::Monitors(ids)) => ids.clone(),
                        _ => s
                            .shell
                            .monitors()
                            .into_iter()
                            .filter(|x| p.is_visible_on(m, x))
                            .map(|x| x.id)
                            .collect(),
                    };
                    if ids.contains(&monitor.id) {
                        ids.retain(|&id| id != monitor.id)
                    } else {
                        ids.push(monitor.id)
                    }
                    p.module_visibility.insert(m, Visibility::Monitors(ids));
                    s.save()
                },
            ),
        ));
    }
    list
}

fn actions(
    s: &State,
    m: Widget,
) -> Vec<(&'static str, fn(&mut crate::taskbar::TaskbarLayout, Widget))> {
    use crate::taskbar::TaskbarLayout as Layout;
    let mut a: Vec<(&str, fn(&mut Layout, Widget))> = vec![];
    let layout = &s.prefs.taskbar.layout;
    if let Some((z, p, _)) = layout.locate(m) {
        let pills = layout.zone(z);
        if pills[p].len() > 1 {
            a.push(("Split into own pill", Layout::split_pill))
        }
        if p > 0 {
            a.push(("Merge with left pill", Layout::merge_with_prev))
        }
        if p + 1 < pills.len() {
            a.push(("Merge with right pill", Layout::merge_with_next))
        }
    }
    a
}
pub(super) fn menu_height(s: &State, key: &str) -> f32 {
    if key.starts_with("move-") {
        return menu_size(3, 0);
    }
    if key.starts_with("show-") {
        return menu_size(monitor_rows(s) + 1, 1);
    }
    let extra = key
        .strip_prefix("module-")
        .and_then(Widget::parse)
        .map_or(0, |m| actions(s, m).len());
    menu_size(7 + extra, 2)
}
pub(super) fn menu(s: &State, t: Theme, p: &Popup, width: f32) -> Option<El> {
    let (id, x) = (p.monitor, p.center);
    let mut panel = glass(s, t, width, menu_height(s, &p.key)).key("task-flyout");
    // `rules` counts the separators above the item.
    let line = |title: &str, i: usize, rules: usize| {
        let y = MENU_EDGE + MENU_ITEM * i as f32 + MENU_RULE * rules as f32;
        menu_item(t, format!("menu-{title}"), title, None, width, y)
    };
    let rule = |i: usize, rules: usize| {
        menu_rule(
            t,
            width,
            MENU_EDGE + MENU_ITEM * i as f32 + MENU_RULE * rules as f32,
        )
    };
    if let Some(m) = p.key.strip_prefix("move-").and_then(Widget::parse) {
        for (i, z) in Section::ALL.into_iter().enumerate() {
            panel = panel.child(line(&format!("Move to {z:?}"), i, 0).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    placement(s, m, z);
                    s.show_surface(id, String::new(), x, Surface::Settings, tx)
                },
            ))
        }
    } else if let Some(m) = p.key.strip_prefix("show-").and_then(Widget::parse) {
        let rows = monitor_rows(s);
        panel = panel
            .child(monitor_list(s, t, m, width).absolute(0., MENU_EDGE))
            .child(rule(rows, 0))
            .child(
                line("Back", rows, 1).on_press(move |s: &mut State, tx: &mut Tx| {
                    if s.shell.edit_mode {
                        s.show_surface(id, format!("module-{m:?}"), x, Surface::Menu, tx)
                    } else {
                        s.show_surface(id, String::new(), x, Surface::Settings, tx)
                    }
                }),
            );
    } else {
        let m = Widget::parse(p.key.strip_prefix("module-")?)?;
        for (i, z) in Section::ALL.into_iter().enumerate() {
            panel = panel.child(line(&format!("Move to {z:?}"), i, 0).on_press(
                move |s: &mut State| {
                    placement(s, m, z);
                    s.shell.editing(true)
                },
            ));
        }
        let extra = actions(s, m);
        let n = extra.len();
        for (i, (title, action)) in extra.into_iter().enumerate() {
            panel = panel.child(line(title, 3 + i, 1).on_press(move |s: &mut State| {
                action(&mut s.prefs.taskbar.layout, m);
                s.save();
                s.shell.editing(true)
            }))
        }
        panel = panel
            .child(rule(3, 0))
            .child(rule(6 + n, 1))
            .child(
                line("Show on", 3 + n, 1)
                    .child(glyph('\u{e76c}', 12., t.muted).absolute(width - 34., 7.))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        s.show_surface(id, format!("show-{m:?}"), x, Surface::Menu, tx)
                    }),
            )
            .child(
                line("Hide module", 4 + n, 1).on_press(move |s: &mut State| {
                    s.prefs.taskbar.layout.hide(m);
                    s.save();
                    s.shell.editing(true)
                }),
            )
            .child(
                line("Reset default layout", 5 + n, 1).on_press(|s: &mut State| {
                    reset(s);
                    s.shell.editing(true)
                }),
            )
            .child(line("Done editing", 6 + n, 2).on_press(|s: &mut State| s.shell.editing(false)));
    }
    Some(panel)
}
fn chip(
    t: Theme,
    key: String,
    title: &str,
    text: &str,
    icon: Option<char>,
    [x, y, w, h]: [f32; 4],
) -> El {
    let mut face = control(t, key, title, w, h)
        .absolute(x, y)
        .gap(6.)
        .child(body(text, t.fg));
    if let Some(icon) = icon {
        face = face.child(glyph(icon, 10., t.muted))
    }
    face
}

const CARD: f32 = 428.;
const MODULE: f32 = 40.;
const LIST_TOP: f32 = 52.;
fn card(t: Theme, h: f32) -> El {
    el().size(CARD, h)
        .min_h(h)
        .radius(4.)
        .fill(t.card)
        .border(1. / t.scale, t.card_line)
}
const SETTING: f32 = 64.;
fn setting(t: Theme, icon: char, title: &str, hint: &str) -> El {
    card(t, SETTING)
        .child(glyph(icon, 20., t.fg).absolute(16., 20.))
        .child(body(title, t.fg).absolute(52., 13.))
        .child(caption(hint, t.muted).absolute(52., 33.))
}
fn switch(t: Theme, key: &str, title: &str, on: bool) -> El {
    btn(key, title, t)
        .role("switch")
        .checked(on)
        .absolute(CARD - 98., (SETTING - 32.) / 2.)
        .size(90., 32.)
        .radius(4.)
        .hover_fill(Color::BLACK.alpha(0.))
        .child(body(if on { "On" } else { "Off" }, t.fg).absolute(8., 6.))
        .child(
            el().absolute(42., 6.)
                .size(40., 20.)
                .radius(10.)
                .border(1., if on { t.accent } else { t.strong })
                .fill(if on { t.accent } else { t.fg.alpha(0.024) })
                .child(
                    el().absolute(if on { 23. } else { 3. }, 3.)
                        .size(12., 12.)
                        .radius(6.)
                        .fill(if on { t.on_accent } else { t.muted }),
                ),
        )
}
fn group_title(t: Theme, title: &str) -> El {
    el().size(CARD, 40.)
        .min_h(40.)
        .child(strong(title, t.fg).role("heading").absolute(0., 14.))
}

struct SettingsControls {
    menu: Option<El>,
    viewport: rune::Live<[f32; 4]>,
    rows: Vec<(Widget, rune::Live<[f32; 4]>)>,
}
fn dropdown(
    s: &State,
    controls: &mut SettingsControls,
    t: Theme,
    title: &str,
    names: &[&str],
    keys: &[String],
    selected: usize,
    choose: impl Fn(&mut State, usize, &mut Tx) + Copy + 'static,
) -> El {
    let id = format!("select-{title}");
    let open = s.shell.settings_choice.as_ref() == Some(&id);
    let trigger = id.clone();
    let first = keys[selected].clone();
    let w = 166.;
    let name = format!("{title}, {}", names[selected]);
    let face = control(t, id.clone(), name, w, 32.)
        .role("combobox")
        .expanded(open)
        .has_popup(rune::HasPopup::Listbox)
        .absolute(CARD - w - 16., (SETTING - 32.) / 2.)
        .child(body(names[selected], t.fg).absolute(11., 6.))
        .child(glyph('\u{e70d}', 12., t.muted).absolute(w - 24., 9.))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.shell.settings_choice = Some(trigger.clone());
            tx.focus(first.clone(), false);
            tx.instant()
        });
    if open {
        let back = id.clone();
        let mut list = drop_menu(t, back, w, 8. + 32. * names.len() as f32)
            .role("listbox")
            .label(title);
        for (i, text) in names.iter().enumerate() {
            let active = i == selected;
            let back = id.clone();
            let up = keys[i.saturating_sub(1)].clone();
            let down = keys[(i + 1).min(keys.len() - 1)].clone();
            let mut option = btn(keys[i].clone(), *text, t)
                .role("option")
                .focus_selected(active)
                .absolute(5., 6. + 32. * i as f32)
                .size(w - 10., 28.)
                .radius(4.)
                .child(body(*text, t.fg).absolute(11., 4.))
                .on_key_preview(move |_: &mut State, e, tx| {
                    match e.key {
                        Key::Up => tx.focus(up.clone(), true),
                        Key::Down => tx.focus(down.clone(), true),
                        _ => return false,
                    }
                    true
                })
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.shell.settings_choice = None;
                    tx.focus(back.clone(), false);
                    choose(s, i, tx);
                    tx.instant()
                });
            if active {
                option = option.fill(t.hover).child(
                    el().size(3., 16.)
                        .radius(1.5)
                        .absolute(0., 6.)
                        .fill(t.accent),
                )
            }
            list = list.child(option)
        }
        controls.menu = Some(list)
    }
    face
}
fn module_row(s: &State, t: Theme, popup: &Popup, m: Widget, controls: &SettingsControls) -> El {
    let (id, x) = (popup.monitor, popup.center);
    let p = &s.prefs.taskbar;
    let (z, q, _) = p.layout.locate(m).unwrap();
    let bounds = controls.rows.iter().find(|r| r.0 == m).unwrap().1.clone();
    let rows = controls.rows.clone();
    let viewport = controls.viewport.clone();
    let drag = s.shell.settings_drag;
    let mut grip = btn(
        format!("reorder-{m:?}"),
        format!("Reorder {}. Drag or press Alt and an arrow key", name(m)),
        t,
    )
    .cursor(rune::Cursor::Grab)
    .absolute(4., 4.)
    .size(130., 32.)
    .radius(4.)
    .child(body(name(m), t.fg).absolute(28., 6.))
    .on_key_preview(move |s: &mut State, e, tx| {
        if !e.mods.alt {
            return false;
        }
        let delta = match e.key {
            Key::Up => -1,
            Key::Down => 1,
            _ => return false,
        };
        s.prefs.taskbar.move_widget(m, delta);
        s.save();
        tx.scroll_into_view(format!("reorder-{m:?}"));
        true
    })
    .on_drag(move |s: &mut State, d, tx| {
        if d.cancelled() || d.phase == rune::Phase::Down {
            s.shell.settings_drag = None;
            tx.instant();
            return;
        }
        if d.dy.abs() < 3. && s.shell.settings_drag.is_none() {
            return;
        }
        let y = d.window_point()[1];
        let [_, top, _, h] = viewport.get();
        let y = y.clamp(top, top + h);
        let Some((_, target, after)) = rows
            .iter()
            .map(|(item, rect)| {
                let [_, top, _, h] = rect.get();
                let delta = y - top - h / 2.;
                (delta.abs(), *item, delta >= 0.)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
        else {
            return;
        };
        if d.phase == rune::Phase::Up {
            s.shell.settings_drag = None;
            let layout = &mut s.prefs.taskbar.layout;
            if target != m
                && let Some((section, pill, slot)) = layout.locate(target)
            {
                layout.insert_into_pill(m, section, pill, slot + usize::from(after));
                s.save()
            }
        } else {
            s.shell.settings_drag = Some((m, target, after, y - top))
        }
        tx.instant()
    });
    for i in 0..6 {
        grip = grip.child(
            el().absolute(11. + (i % 2) as f32 * 4., 11. + (i / 2) as f32 * 4.)
                .size(2., 2.)
                .radius(1.)
                .fill(t.muted),
        )
    }
    let mut line = el()
        .size(CARD, MODULE)
        .drawn_rect_into(&bounds)
        .child(grip)
        .child(
            btn(format!("enable-{m:?}"), format!("Hide {}", name(m)), t)
                .role("checkbox")
                .checked(true)
                .absolute(136., 6.)
                .size(28., 28.)
                .radius(4.)
                .child(
                    row()
                        .size(20., 20.)
                        .center()
                        .radius(4.)
                        .fill(t.accent)
                        .child(glyph('\u{e73e}', 12., t.on_accent)),
                )
                .on_press(move |s: &mut State| {
                    s.prefs.taskbar.toggle_widget(m);
                    s.save()
                }),
        );
    if let Some((source, target, after, _)) = drag {
        if m == source {
            line = line.opacity(0.4)
        } else if m == target {
            line = line.child(
                el().absolute(8., if after { MODULE - 1. } else { 0. })
                    .size(CARD - 16., 2.)
                    .radius(1.)
                    .fill(t.accent)
                    .inert(),
            )
        }
    }
    line = line.child(
        control(
            t,
            format!("move-{m:?}"),
            format!("Move {} to another section", name(m)),
            86.,
            28.,
        )
        .absolute(168., 6.)
        .child(body(format!("{z:?}"), t.fg).absolute(10., 4.))
        .child(glyph('\u{e70d}', 10., t.muted).absolute(66., 8.))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.show_surface(id, format!("move-{m:?}"), x, Surface::Menu, tx)
        }),
    );
    if let Some((title, action)) = actions(s, m).first().copied() {
        let (text, icon) = if title.starts_with("Split") {
            ("Split", None)
        } else if q > 0 {
            ("Merge", Some('\u{e76b}'))
        } else {
            ("Merge", Some('\u{e76c}'))
        };
        line = line.child(
            chip(
                t,
                format!("pill-{m:?}"),
                &format!("{title}, {}", name(m)),
                text,
                icon,
                [258., 6., 74., 28.],
            )
            .on_press(move |s: &mut State| {
                action(&mut s.prefs.taskbar.layout, m);
                s.save()
            }),
        )
    }
    let badge = match p.module_visibility.get(&m) {
        Some(Visibility::PrimaryOnly) => "Primary",
        Some(Visibility::Monitors(_)) => "Custom",
        _ => "All",
    };
    line.child(
        chip(
            t,
            format!("visibility-{m:?}"),
            &format!("Show {} on", name(m)),
            badge,
            Some('\u{e76c}'),
            [336., 6., 84., 28.],
        )
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.show_surface(id, format!("show-{m:?}"), x, Surface::Menu, tx)
        }),
    )
}
pub(super) fn settings(s: &State, t: Theme, popup: &Popup, panel: El, h: f32) -> El {
    use crate::taskbar::{InputAccessoryMode as Accessory, PillGrouping};
    let p = &s.prefs.taskbar;
    let mut panel = panel
        .child(subtitle("Taskbar settings", t.fg).absolute(16., 14.))
        .child(
            chip(
                t,
                "edit-layout".into(),
                "Edit taskbar layout",
                "Edit on taskbar",
                None,
                [244., 12., 126., 32.],
            )
            .on_press(|s: &mut State| s.shell.editing(true)),
        )
        .child(
            chip(
                t,
                "reset-layout".into(),
                "Reset layout, size and provider defaults",
                "Reset",
                None,
                [378., 12., 66., 32.],
            )
            .on_press(|s: &mut State, tx: &mut Tx| {
                s.prefs.taskbar.reset_defaults();
                s.apply_taskbar_size(s.prefs.taskbar.size, tx)
            }),
        );
    let vh = (h - LIST_TOP - 1.).max(1.);
    let mut controls = SettingsControls {
        menu: None,
        viewport: rune::Live::new([0.; 4]),
        rows: Widget::ALL
            .into_iter()
            .filter(|&m| p.layout.contains(m))
            .map(|m| (m, rune::Live::new([0.; 4])))
            .collect(),
    };

    let on = p.replace_shell && !s.shell.no_replace && !s.shell.replace_failed;
    let hint = if s.shell.no_replace {
        "Disabled by --no-replace"
    } else if s.shell.replace_failed {
        "Unavailable · Retry"
    } else {
        "Use WindowSill on this desktop"
    };
    let title = "Replace Windows taskbar & Start";
    let mut list = col()
        .key("settings-list")
        .drawn_rect_into(&controls.viewport)
        .scroll_drag_auto_scroll(rune::DragAutoScroll::new(32., 420.).on_pointer_drag(true))
        .size(460., vh)
        .absolute(0., LIST_TOP)
        .scroll(ScrollSpec::default())
        .px(16.)
        .pb(16.)
        .gap(4.)
        .child(group_title(t, "General"))
        .child(
            setting(t, '\u{e7f4}', title, hint).child(
                switch(t, "replace-shell", title, on)
                    .disabled(s.shell.no_replace)
                    .on_press(|s: &mut State| s.toggle_replacement()),
            ),
        )
        .child(
            setting(t, '\u{e740}', "Taskbar size", "Icons and spacing").child(dropdown(
                s,
                &mut controls,
                t,
                "Taskbar size",
                &["Normal", "Compact"],
                &["size-Normal".into(), "size-Compact".into()],
                usize::from(p.size == TaskbarSize::Compact),
                |s, i, tx| s.apply_taskbar_size([TaskbarSize::Normal, TaskbarSize::Compact][i], tx),
            )),
        )
        .child(
            setting(t, '\u{e7f8}', "Show windows on", "Running apps").child(dropdown(
                s,
                &mut controls,
                t,
                "Show windows on",
                &["All monitors", "Active monitor"],
                &[
                    "choose-All monitors".into(),
                    "choose-Active monitor only".into(),
                ],
                usize::from(p.taskbar_monitor_mode == Mode::ActiveMonitorOnly),
                |s, i, _| {
                    s.prefs.taskbar.taskbar_monitor_mode =
                        [Mode::AllMonitors, Mode::ActiveMonitorOnly][i];
                    s.save()
                },
            )),
        )
        .child({
            let colors = crate::taskbar::NotificationBadgeColor::ALL;
            let labels: Vec<&str> = colors.iter().map(|c| c.label()).collect();
            let keys: Vec<String> = colors
                .iter()
                .map(|c| format!("badge-color-{c:?}"))
                .collect();
            let current = colors
                .iter()
                .position(|&c| c == p.notification_badge_color)
                .unwrap_or(0);
            let (swatch_fill, swatch_ink) = super::notification_badge_palette(s);
            setting(
                t,
                '\u{ea8f}',
                "Notification badges",
                "Apps, bell & Phone Link",
            )
            .child(
                row()
                    .absolute(220., 24.)
                    .size(16., 16.)
                    .center()
                    .radius(8.)
                    .fill(swatch_fill)
                    .border(1. / t.scale, t.fg.alpha(0.16))
                    .inert()
                    .child(label("3", 9.5, 650., swatch_ink)),
            )
            .child(dropdown(
                s,
                &mut controls,
                t,
                "Notification badges",
                &labels,
                &keys,
                current,
                move |s, i, _| {
                    s.prefs.taskbar.notification_badge_color = colors[i];
                    s.save()
                },
            ))
        })
        .child(group_title(t, "Pills & Layout"))
        .child(
            setting(t, '\u{e8a9}', "Pill style", "Group or split modules").child(dropdown(
                s,
                &mut controls,
                t,
                "Pill style",
                &["Grouped", "Separate", "Custom"],
                &[
                    "choose-Grouped pill".into(),
                    "choose-Separate pills".into(),
                    "choose-Custom".into(),
                ],
                match p.layout.grouping_mode() {
                    PillGrouping::Grouped => 0,
                    PillGrouping::Separate => 1,
                    PillGrouping::Custom => 2,
                },
                |s, i, _| {
                    match i {
                        0 => s.prefs.taskbar.layout.set_grouped_preset(),
                        1 => s.prefs.taskbar.layout.set_separate_preset(),
                        _ => {
                            s.shell.editing(true);
                            return;
                        }
                    }
                    s.save()
                },
            )),
        );
    for z in Section::ALL {
        let pills = p.layout.zone(z);
        list = list.child(
            el().key(format!("section-{z:?}"))
                .size(CARD, 28.)
                .min_h(28.)
                .child(body(format!("{z:?}"), t.fg).absolute(0., 6.))
                .child(
                    caption(if pills.is_empty() { "Empty" } else { "Show on" }, t.muted)
                        .absolute(346., 9.),
                ),
        );
        for (q, pill) in pills.iter().enumerate() {
            let mut group = card(t, MODULE * pill.len() as f32);
            for (i, &m) in pill.iter().enumerate() {
                group = group
                    .child(module_row(s, t, popup, m, &controls).absolute(0., MODULE * i as f32));
                if i > 0 {
                    group = group.child(
                        el().absolute(0., MODULE * i as f32)
                            .size(CARD, 1. / t.scale)
                            .fill(t.card_line)
                            .inert(),
                    )
                }
            }
            if pill.len() > 1 && pills.len() > 1 {
                let m = pill[0];
                let title = if q > 0 { "Merge left" } else { "Merge right" };
                let area = [0., 0., 112., 28.];
                list = list.child(el().size(CARD, 28.).min_h(28.).child(
                    chip(t, format!("merge-{m:?}"), title, title, None, area).on_press(
                        move |s: &mut State| {
                            let a = &mut s.prefs.taskbar.layout;
                            if q > 0 {
                                a.merge_with_prev(m)
                            } else {
                                a.merge_with_next(m)
                            }
                            s.save()
                        },
                    ),
                ));
            }
            list = list.child(group)
        }
    }
    let hidden: Vec<_> = Widget::ALL
        .into_iter()
        .filter(|&m| !p.layout.contains(m))
        .collect();
    if !hidden.is_empty() {
        list = list.child(group_title(t, "Hidden modules"));
        for chunk in hidden.chunks(3) {
            let mut row = card(t, 44.);
            for (i, &m) in chunk.iter().enumerate() {
                row = row.child(
                    chip(
                        t,
                        format!("enable-{m:?}"),
                        &format!("Show {}", name(m)),
                        name(m),
                        Some('\u{e710}'),
                        [8. + 139. * i as f32, 8., 134., 28.],
                    )
                    .on_press(move |s: &mut State| {
                        s.prefs.taskbar.toggle_widget(m);
                        s.save()
                    }),
                )
            }
            list = list.child(row)
        }
    }
    list = list.child(group_title(t, "System Integrations"));
    for (i, (icon, title, hint, native)) in [
        (
            '\u{e713}',
            "Quick settings",
            "Sound and connectivity",
            p.quick_settings_native,
        ),
        (
            '\u{e70e}',
            "Systray overflow",
            "Hidden icons",
            p.systray_native,
        ),
        (
            '\u{e765}',
            "Input switcher",
            "Keyboard layouts",
            p.input_switcher_native,
        ),
        (
            '\u{ea8f}',
            "Notifications",
            "Notification center",
            p.notifications_native,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        list = list.child(setting(t, icon, title, hint).child(dropdown(
            s,
            &mut controls,
            t,
            title,
            &["Native Windows", "WindowSill"],
            &[format!("provider-{i}-0"), format!("provider-{i}-1")],
            usize::from(!native),
            move |s, j, _| {
                let p = &mut s.prefs.taskbar;
                match i {
                    0 => p.quick_settings_native = j == 0,
                    1 => p.systray_native = j == 0,
                    2 => p.input_switcher_native = j == 0,
                    _ => p.notifications_native = j == 0,
                }
                s.save()
            },
        )))
    }
    for (i, (icon, title, mode)) in [
        ('\u{e765}', "Touch keyboard", p.touch_keyboard),
        ('\u{edfb}', "Pen / Ink", p.pen_ink),
    ]
    .into_iter()
    .enumerate()
    {
        let modes = [Accessory::Auto, Accessory::Always, Accessory::Never];
        list = list.child(setting(t, icon, title, "Taskbar shortcut").child(dropdown(
            s,
            &mut controls,
            t,
            title,
            &["Auto", "Always", "Never"],
            &modes.map(|m| format!("accessory-{i}-{m:?}")),
            modes.iter().position(|&m| m == mode).unwrap(),
            move |s, j, _| {
                let p = &mut s.prefs.taskbar;
                if i == 0 {
                    p.touch_keyboard = modes[j]
                } else {
                    p.pen_ink = modes[j]
                }
                s.save()
            },
        )))
    }
    list = list.child(group_title(t, "Clock & Date"));
    for i in [0, 2, 1, 3] {
        let mut c = p.clock;
        list = list.child(
            setting(
                t,
                if i == 0 || i == 3 {
                    '\u{e823}'
                } else {
                    '\u{e787}'
                },
                OPTIONS[i],
                [
                    "Update every second",
                    "Include the calendar year",
                    "Display below the time",
                    "Use 00 to 23 hours",
                ][i],
            )
            .child(
                switch(t, &format!("clock-{i}"), OPTIONS[i], *option(&mut c, i)).on_press(
                    move |s: &mut State| {
                        let flag = option(&mut s.prefs.taskbar.clock, i);
                        *flag = !*flag;
                        s.save()
                    },
                ),
            ),
        )
    }
    let overlay = &s.shell.right.scrollbar;
    panel = panel.child(overlay.watch(list));
    panel = panel.child(
        overlay
            .view(t, "settings-list", vh)
            .absolute(445., LIST_TOP),
    );
    if let Some((m, _, _, y)) = s.shell.settings_drag {
        panel = panel.child(
            el().size(146., 32.)
                .radius(4.)
                .absolute(22., LIST_TOP + (y - 16.).clamp(0., (vh - 32.).max(0.)))
                .fill(t.field)
                .border(1., t.accent)
                .shadow(3., 8., Color::BLACK.alpha(0.22))
                .child(body(name(m), t.fg).absolute(12., 6.))
                .inert(),
        )
    }
    if let Some(menu) = controls.menu {
        panel = panel.child(menu)
    }
    panel
}

#[test]
fn gaps_and_edges_create_pills_while_inside_targets_a_slot() {
    let mut s = State::new(Prefs::default(), true);
    s.shell.edit_mode = true;
    s.prefs.taskbar.layout.split_pill(Widget::AiUsage);
    let zones = zones(&s, 1, 1600., 4);
    let z = &zones[0];
    let last = z.slots.last().unwrap();
    let prev = z.slots[z.slots.len() - 2];
    assert_eq!(last.2 - prev.2 - prev.3 - 8., 6.);
    assert_eq!(
        destination(&s, &zones, z.x + last.2 - 7.),
        (Section::Left, 1, None)
    );
    assert_eq!(
        destination(&s, &zones, z.x + last.2 + 1.),
        (Section::Left, 1, Some(0))
    );
    assert_eq!(
        destination(&s, &zones, z.x + z.width + 6.),
        (Section::Left, 2, None)
    );
}
