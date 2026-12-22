use super::*;
use crate::taskbar::animation::BarMotion;
use crate::taskbar::{
    CARD_WIDTH, Group, NativeMenu, Preview, PreviewCard, Rect, Section, Surface, TaskbarMetrics,
    TaskbarModule as Widget, TaskbarMonitorMode as Mode, TaskbarSize, map_snap_tile,
    preview_slot_rects, reorder,
};
use std::time::{Duration, Instant};
fn metrics(s: &State) -> TaskbarMetrics {
    s.shell.motion.metrics(s.prefs.taskbar.size)
}
fn ordered(s: &State, id: u64) -> Vec<Group> {
    let mut list = s.groups(id);
    if let Some(d) = &s.shell.drag
        && d.monitor == id
        && let Some(from) = list.iter().position(|g| g.key == d.key)
    {
        let moving = list.remove(from);
        list.insert(d.target.min(list.len()), moving);
    }
    list
}
pub(crate) fn advance_bar(
    s: &State,
    id: u64,
    w: f32,
    now: Instant,
    animate: bool,
    bar: &mut BarMotion,
) -> bool {
    let list = ordered(s, id);
    let m = s.prefs.taskbar.size.metrics();
    let mut moving = bar.reconcile(now, &list, m, animate, |g| g.icon(s, m.icon * 2.));
    let animate = animate && bar.initialized;
    let mut music = false;
    for (i, z) in zones(s, id, w, list.len()).iter().enumerate() {
        moving |= bar.zones[i].update(now, z.x, z.width, animate);
        for &(_, module, x, width) in &z.slots {
            let existing = bar.widgets.contains_key(&module);
            moving |=
                bar.widgets
                    .entry(module)
                    .or_default()
                    .update(now, x, width, animate && existing);
            if module == Widget::NowPlaying {
                music = true;
                bar.song_location = Some((i, x, width));
                bar.last_song = widgets::source(s, module).map(|(b, v)| (b.clone(), v.clone()));
            }
        }
    }
    moving |= bar.music.step(now, music as u8 as f32, 200., animate);
    if !music && bar.music.value == 0. {
        bar.last_song = None;
        bar.song_location = None;
    }
    bar.initialized = true;
    moving
}

fn glass(s: &State, t: Theme, w: f32, h: f32) -> El {
    material(el().size(w, h), s, t, w, h)
}
fn fluent(t: Theme, key: impl Into<String>, name: impl Into<String>) -> El {
    btn(key, name, t)
        .radius(4.)
        .fill(t.control)
        .border(1. / t.scale, t.control_line)
        .hover_fill(t.control_hot)
        .press_brightness(0.96)
}
// MenuFlyout metrics in mouse mode: 28 px items on a 32 px pitch, inset 5 px,
// with full-width separators. `y` counts from MENU_EDGE.
const MENU_EDGE: f32 = 3.;
const MENU_ITEM: f32 = 32.;
const MENU_RULE: f32 = 3.;
const MENU_CAPTION: f32 = 28.;
fn menu_size(items: usize, rules: usize) -> f32 {
    MENU_EDGE * 2. + MENU_ITEM * items as f32 + MENU_RULE * rules as f32
}
fn menu_item(
    t: Theme,
    key: impl Into<String>,
    title: &str,
    icon: Option<char>,
    width: f32,
    y: f32,
) -> El {
    let mut item = btn(key, title, t)
        .role("menuitem")
        .size(width - 10., 28.)
        .min_h(28.)
        .radius(4.)
        .absolute(5., y + 2.);
    if let Some(icon) = icon {
        // The close cross fills its em box, unlike the other icons.
        item = item.child(if icon == '\u{e8bb}' {
            glyph(icon, 12., t.fg).absolute(12., 7.)
        } else {
            glyph(icon, 16., t.fg).absolute(10., 4.5)
        })
    }
    item.child(
        body(title, t.fg)
            .absolute(if icon.is_some() { 39. } else { 11. }, 4.)
            .w(width - if icon.is_some() { 60. } else { 32. })
            .truncate(),
    )
}
/// A checked entry keeps the icon column, as ToggleMenuFlyoutItem does.
fn menu_toggle(t: Theme, key: impl Into<String>, title: &str, on: bool, width: f32, y: f32) -> El {
    menu_item(
        t,
        key,
        title,
        Some(if on { '\u{e73e}' } else { ' ' }),
        width,
        y,
    )
    .role("menuitemcheckbox")
    .checked(on)
}
fn menu_rule(t: Theme, width: f32, y: f32) -> El {
    el().absolute(0., y + 1.)
        .size(width, 1. / t.scale)
        .fill(t.divider)
}
/// A menu that opens under the button named by `settings_choice`, inside the
/// flyout. Pressing elsewhere closes it.
fn drop_menu(t: Theme, anchor: impl Into<String>, w: f32, h: f32) -> El {
    let back = anchor.into();
    el().key("settings-options")
        .anchored(back.clone(), rune::Side::Bottom, rune::Align::End, 3.)
        .anchored_round()
        .size(w, h)
        .radius(8.)
        .fill(t.field)
        .border(1. / t.scale, t.fg.alpha(0.09))
        .shadow(
            4.,
            10.,
            Color::BLACK.alpha(if t.dark { 0.36 } else { 0.18 }),
        )
        .modal_tx(true, move |s: &mut State, tx| {
            s.shell.settings_choice = None;
            tx.focus(back.clone(), false);
            tx.instant()
        })
}
fn start_icon(size: f32) -> El {
    let tile = (size - 2.) / 2.;
    let mut icon = el().size(size, size);
    for i in 0..4 {
        icon = icon.child(
            el().absolute((i % 2) as f32 * (tile + 2.), (i / 2) as f32 * (tile + 2.))
                .size(tile, tile)
                .radius(1.)
                .gradient(rgb(0x20aeff), rgb(0x006be6)),
        );
    }
    icon
}
mod edit;
mod right;
mod widgets;
fn chrome(
    s: &State,
    t: Theme,
    key: impl Into<String>,
    name: impl Into<String>,
    active: bool,
) -> El {
    let m = metrics(s);
    let edge = WHITE.alpha(if s.prefs.dark { 0.14 } else { 0.75 });
    let fill = WHITE.alpha(if s.prefs.dark { 0.095 } else { 0.55 });
    let mut face = btn(key, name, t)
        .size(m.slot, m.slot)
        .min_w(m.slot)
        .radius(m.slot_radius)
        .focus_ring(0., 0., t.accent)
        .border(1. / t.scale, Color::BLACK.alpha(0.))
        .hover_fill(fill)
        .hover_border(edge);
    if active {
        face = face.fill(fill).border(1. / t.scale, edge).shadow(
            1. / t.scale,
            1.,
            Color::BLACK.alpha(0.13),
        )
    }
    face
}
fn indicator(m: TaskbarMetrics, active: bool) -> (f32, f32, f32, f32) {
    let w = if active { m.ind_active_w } else { m.ind_idle_w };
    ((m.slot - w) / 2., m.slot - m.ind_h - 2., w, m.ind_h)
}
fn image(s: &State, g: &Group, t: Theme, size: f32) -> El {
    if let Some(im) = g.icon(s, size * t.scale) {
        el().size(size, size).pixels(&im)
    } else {
        glyph('\u{e71d}', size, t.accent)
    }
}
fn preview(id: u64, key: String, x: f32, tx: &mut Tx) {
    tx.read_layout(format!("task-{key}"), move |s: &mut State, rect, tx| {
        let center = rect.map_or(x, |[left, _, width, _]| left + width / 2.);
        s.show_surface(id, key, center, Surface::Preview, tx);
    });
}
pub(super) fn notification_badge_palette(s: &State) -> (Color, Color) {
    let color = s.prefs.taskbar.notification_badge_color;
    let fill = rgb(color.rgb_hex(s.prefs.dark, s.system_accent));
    let ink = if color.use_dark_text(s.prefs.dark, s.system_accent) {
        rgb(0x111111)
    } else {
        WHITE
    };
    (fill, ink)
}
pub(super) fn status_count_badge(
    s: &State,
    key: &'static str,
    n: u32,
    motion_scale: f32,
) -> (El, f32, f32) {
    let size = s.prefs.taskbar.size;
    let (badge_fill, badge_ink) = notification_badge_palette(s);
    let text = if n > 99 { "99+".into() } else { n.to_string() };
    let bh = size.pick(16., 14.) * motion_scale;
    let bw = if text.len() > 2 {
        size.pick(23., 20.)
    } else if text.len() > 1 {
        size.pick(19., 16.5)
    } else {
        size.pick(16., 14.)
    } * motion_scale;
    let badge = row()
        .key(key)
        .size(bw, bh)
        .center()
        .radius(bh / 2.)
        .fill(badge_fill)
        .inert()
        .child(label(text, size.pick(9.5, 8.5), 650., badge_ink));
    (badge, bw, bh)
}

fn slot(s: &State, t: Theme, g: &Group, id: u64, lifted: bool, x: f32) -> El {
    let m = metrics(s);
    let motion = s
        .shell
        .motion
        .bars
        .get(&id)
        .and_then(|b| b.apps.get(&g.key));
    let presence = motion.map_or(1., |a| a.presence.value);
    let (bounce, hop) = s.shell.motion.bounce(id, &g.key);
    let active = g.windows.iter().any(|w| w.is_foreground && !w.is_minimized);
    let stack = g.windows.len() > 1;
    let flash = g.windows.iter().any(|w| w.is_flashing);
    let accent = t.accent;
    let highlighted = active || lifted;
    let mut item = chrome(s, t, format!("task-{}", g.key), g.name(s), highlighted);
    if stack && !highlighted && !flash {
        item = item
            .fill(WHITE.alpha(if s.prefs.dark { 0.05 } else { 0.34 }))
            .border(
                1. / t.scale,
                WHITE.alpha(if s.prefs.dark { 0.11 } else { 0.62 }),
            );
    }
    if flash {
        item = item.fill(rgb(0xffa632).alpha(0.25))
    }
    if lifted {
        item = item.shadow(2., 6., Color::BLACK.alpha(0.23))
    }
    let icon = m.icon * (0.55 + 0.45 * presence) * bounce * if lifted { 1.06 } else { 1. };
    let inset = (m.slot - icon) / 2.;
    item = item.child(image(s, g, t, icon).absolute(inset, inset + hop));
    if let Some(mark) = s.app_badge_for_group(g) {
        let size = s.prefs.taskbar.size;
        let (badge_fill, badge_ink) = notification_badge_palette(s);
        let badge = match mark {
            attention::Mark::Count(n) => {
                let text = if n > 99 { "99+".into() } else { n.to_string() };
                let bh = size.pick(15., 13.);
                let bw = match text.len() {
                    3.. => bh + 10.,
                    2 => bh + 5.,
                    _ => bh,
                };
                row()
                    .key(format!("task-badge-{}", g.key))
                    .absolute((m.slot - bw - 1.).max(0.), 1.)
                    .size(bw, bh)
                    .center()
                    .radius(bh / 2.)
                    .fill(badge_fill)
                    .inert()
                    .child(label(text, size.pick(9.5, 8.5), 650., badge_ink))
            }
            attention::Mark::Dot => {
                let d = size.pick(9., 8.);
                el().key(format!("task-badge-{}", g.key))
                    .absolute((m.slot - d - 3.).max(0.), 3.)
                    .size(d, d)
                    .radius(d / 2.)
                    .fill(badge_fill)
                    .inert()
            }
        };
        item = item.child(badge);
    }
    let (_, top, target, height) = indicator(m, active);
    let width = motion.map_or(if g.windows.is_empty() { 0. } else { target }, |a| {
        a.indicator.value
    });
    let focus = motion.map_or(active as u8 as f32, |a| a.active.value);
    if width > 0. {
        item = item.child(
            el().size(width, height)
                .absolute((m.slot - width) / 2., top)
                .radius(height / 2.)
                .fill(t.muted)
                .child(
                    el().size(width, height)
                        .radius(height / 2.)
                        .fill(accent.alpha(focus))
                        .inert(),
                ),
        );
    }
    let (a, b, c, d, e) = (
        g.key.clone(),
        g.key.clone(),
        g.key.clone(),
        g.key.clone(),
        g.key.clone(),
    );
    let face = item
        .on_press(move |s: &mut State, tx: &mut Tx| {
            let Some(g) = s.groups(id).into_iter().find(|g| g.key == a) else {
                return;
            };
            s.press_task(id, &a, g.windows.is_empty(), tx);
            match g.windows.as_slice() {
                [] => s.new_instance(&g),
                [w] => s.toggle_window(w),
                _ if s
                    .shell
                    .popup
                    .as_ref()
                    .is_some_and(|p| p.key == a && p.monitor == id) =>
                {
                    s.shell.dismiss()
                }
                _ => preview(id, a.clone(), x, tx),
            }
        })
        .on_middle_press(move |s: &mut State, tx: &mut Tx| {
            if let Some(g) = s.groups(id).into_iter().find(|g| g.key == b) {
                s.press_task(id, &b, g.windows.is_empty(), tx);
                s.new_instance(&g)
            }
        })
        .on_secondary_press(move |s: &mut State, p, tx| {
            s.show_surface(id, c.clone(), p.x, Surface::Menu, tx)
        })
        .hover_delays(Duration::from_millis(330), Duration::ZERO)
        .on_hover_change(move |s: &mut State, on, tx| {
            if on
                && !s
                    .shell
                    .popup
                    .as_ref()
                    .is_some_and(|p| p.kind != Surface::Preview || p.key == d && p.monitor == id)
                && s.groups(id)
                    .iter()
                    .any(|g| g.key == d && !g.windows.is_empty())
            {
                preview(id, d.clone(), x, tx);
            }
        })
        .on_drag(move |s: &mut State, drag, tx| {
            if drag.cancelled() || drag.phase == rune::Phase::Down {
                s.shell.drag = None;
                return;
            }
            if drag.dx.abs() < 5. && s.shell.drag.is_none() {
                return;
            }
            let slots = s.groups(id);
            let Some(from) = slots.iter().position(|g| g.key == e) else {
                return;
            };
            let d =
                crate::taskbar::TaskDrag::new(id, e.clone(), from, drag.dx, m.pitch, slots.len());
            let to = d.target;
            s.shell.dismiss();
            if drag.phase == rune::Phase::Up {
                s.shell.drag = None;
                if let Some(a) = s
                    .shell
                    .motion
                    .bars
                    .get_mut(&id)
                    .and_then(|b| b.apps.get_mut(&e))
                {
                    a.release(d.x(m.pitch))
                }
                reorder(&mut s.prefs.taskbar, &mut s.shell.order, slots, from, to);
                if from != to {
                    s.save();
                }
            } else {
                s.shell.drag = Some(d);
            }
            s.poll_motion(tx);
            tx.instant();
        });
    // Every item consumes one pitch, including space for the exposed edge.
    let slot = el().size(m.pitch, m.slot).min_w(m.pitch);
    let fraction = motion.map_or(stack as u8 as f32, |a| a.stack.value);
    let edge = m.stack_edge * fraction;
    if edge <= 0. {
        return slot.child(face.absolute(0., 0.));
    }
    let back_fill = WHITE.alpha(match (s.prefs.dark, active) {
        (false, true) => 0.48,
        (false, false) => 0.28,
        (true, true) => 0.08,
        (true, false) => 0.045,
    });
    let back_edge = WHITE.alpha(if s.prefs.dark { 0.13 } else { 0.70 });
    slot.child(
        el().absolute(m.slot, 0.)
            .key(format!("stack-edge-{}", g.key))
            .size(edge, m.slot)
            .opacity(fraction)
            .clip_rounded(0.)
            .child(
                el().absolute(-(m.slot - edge), 0.)
                    .size(m.slot, m.slot)
                    .radius(m.slot_radius)
                    .fill(back_fill)
                    .border(1. / t.scale, back_edge),
            )
            .inert(),
    )
    .child(face.absolute(0., 0.))
}
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let id = cx
        .window_key()
        .and_then(|k| k.split('-').nth(1)?.parse().ok())
        .unwrap_or(1);
    strip(s, id, cx.window_size().0, cx.env().scale)
}
const OVERFLOW_MAX_COLS: usize = 6;

pub(crate) fn app_overflow_split(width: f32, m: TaskbarMetrics, count: usize) -> (usize, bool) {
    if count == 0 {
        return (0, false);
    }
    let offset = 5. + m.pitch;
    let space = (width - offset).max(0.);
    if count as f32 * m.pitch <= space + 0.5 {
        return (count, false);
    }
    // Reserve one clean button at the right end of the pill for the overflow trigger (`···`).
    let reserve = m.slot + 5.;
    let visible = ((space - reserve).max(0.) / m.pitch).floor().max(0.) as usize;
    (visible.min(count.saturating_sub(1)), true)
}

pub fn overflow_groups(s: &State, id: u64) -> Vec<Group> {
    let list = ordered(s, id);
    if list.is_empty() {
        return Vec::new();
    }
    let monitor = s
        .shell
        .monitors()
        .into_iter()
        .find(|m| m.id == id)
        .unwrap_or_default();
    let bar_w = if monitor.bounds.width() > 0 {
        monitor.bounds.width() as f32 * 96. / monitor.dpi.max(96) as f32
    } else {
        1280.
    };
    let zones = zones(s, id, bar_w, list.len());
    let Some(apps_w) = zones
        .iter()
        .flat_map(|z| z.slots.iter())
        .find(|slot| slot.1 == Widget::Apps)
        .map(|slot| slot.3)
    else {
        return Vec::new();
    };
    let (visible, has_overflow) = app_overflow_split(apps_w, metrics(s), list.len());
    if has_overflow && visible < list.len() {
        list[visible..].to_vec()
    } else {
        Vec::new()
    }
}

fn app_overflow_size(count: usize, m: TaskbarMetrics) -> (f32, f32) {
    let count = count.max(1);
    let cols = count.min(OVERFLOW_MAX_COLS);
    let rows = count.div_ceil(OVERFLOW_MAX_COLS);
    let w = 16. + cols as f32 * m.pitch - (m.pitch - m.slot);
    let h = 16. + rows as f32 * m.slot + rows.saturating_sub(1) as f32 * 4.;
    (w, h)
}

fn apps(s: &State, t: Theme, id: u64, x: f32, width: f32, list: &[Group]) -> El {
    let m = metrics(s);
    let offset = 5. + m.pitch;
    let (visible, has_overflow) = app_overflow_split(width, m, list.len());
    let visible_list = &list[..visible.min(list.len())];
    let overflow_list = if has_overflow {
        &list[visible.min(list.len())..]
    } else {
        &[]
    };
    let start = chrome(s, t, "task-start", "Start", s.shell.open == Some(id))
        .absolute(5., 2.)
        .child(start_icon(m.start_icon * s.shell.motion.bounce(id, "").0))
        .on_secondary_press(move |s: &mut State, _, tx| {
            s.native_menu(id, NativeMenu::Start, x + 5. + m.slot / 2., "", tx)
        })
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.press_task(id, "", false, tx);
            if s.shell.open != Some(id) && s.shell.reset_search_pending {
                s.reset_search(tx);
            }
            s.shell
                .toggle_start(id, s.prefs.window_size(), s.prefs.show_phone);
            if s.shell.reset_search_pending && s.shell.start_closed() {
                s.reset_search(tx);
            }
            tx.instant()
        });
    let mut center = el().size(width, m.pill_h).key("switcher").child(start);
    let bar = s.shell.motion.bars.get(&id);
    if !visible_list.is_empty() || bar.is_some_and(|b| !b.apps.is_empty()) {
        let apps_w = if has_overflow {
            visible as f32 * m.pitch
        } else {
            (width - offset).max(0.)
        };
        let mut apps = row()
            .key("task-apps")
            .size(apps_w, m.slot)
            .absolute(offset, 2.);
        if has_overflow {
            apps = apps.clip_rounded(0.);
        }
        let mut cursor = 0.;
        let mut lifted = None;
        for g in visible_list {
            let a = bar.and_then(|b| b.apps.get(&g.key));
            let n = a.map_or(m.pitch, |a| a.width(m.pitch));
            let left = a.map_or(cursor, |a| a.x.value) - (m.pitch - n) / 2.;
            let alpha = a.map_or(1., |a| a.presence.value);
            let drag = s
                .shell
                .drag
                .as_ref()
                .filter(|d| d.monitor == id && d.key == g.key);
            let face = slot(s, t, g, id, drag.is_some(), x + offset + m.slot / 2. + left);
            let cell = el().size(n, m.slot).min_w(n);
            if let Some(d) = drag {
                lifted = Some(face.absolute(d.x(m.pitch), 0.));
                apps = apps.child(cell);
            } else {
                apps = apps.child(cell.child(face.absolute(left - cursor, 0.).opacity(alpha)))
            }
            cursor += n;
        }
        if let Some(bar) = bar {
            for (key, a, im) in bar.ghosts() {
                let alpha = a.presence.value;
                let n = a.width(m.pitch);
                let icon = m.icon * (0.55 + 0.45 * alpha);
                let inset = (m.slot - icon) / 2.;
                let image = im.map_or_else(
                    || glyph('\u{e71d}', icon, t.accent),
                    |im| el().size(icon, icon).pixels(im),
                );
                apps = apps.child(
                    el().size(n, m.slot).min_w(n).inert().child(
                        image
                            .key(format!("closing-{key}"))
                            .opacity(alpha)
                            .absolute(a.x.value - cursor + inset - (m.pitch - n) / 2., inset),
                    ),
                );
                cursor += n;
            }
        }
        if let Some(face) = lifted {
            apps = apps.child(face)
        }
        center = center.child(apps);
    }
    if has_overflow && !overflow_list.is_empty() {
        let open = s
            .shell
            .popup
            .as_ref()
            .is_some_and(|p| p.kind == Surface::AppOverflow && p.monitor == id);
        let any_active = overflow_list
            .iter()
            .any(|g| g.windows.iter().any(|w| w.is_foreground && !w.is_minimized));
        let any_running = overflow_list.iter().any(|g| !g.windows.is_empty());
        let any_flashing = overflow_list
            .iter()
            .any(|g| g.windows.iter().any(|w| w.is_flashing));
        let mut badge_count = 0u32;
        let mut badge_dot = false;
        for g in overflow_list {
            match s.app_badge_for_group(g) {
                Some(attention::Mark::Count(n)) => badge_count = badge_count.saturating_add(n),
                Some(attention::Mark::Dot) => badge_dot = true,
                None => {}
            }
        }
        let btn_x = (offset + visible as f32 * m.pitch).min((width - m.slot - 5.).max(offset));
        let center_x = x + btn_x + m.slot / 2.;
        let tip_label = if overflow_list.len() == 1 {
            "1 more app".into()
        } else {
            format!("{} more apps", overflow_list.len())
        };
        let mut overflow_btn = chrome(
            s,
            t,
            "task-apps-overflow",
            "Taskbar overflow",
            open || any_active,
        )
        .absolute(btn_x, 2.)
        .child(glyph('\u{e712}', m.icon * 0.72, t.fg))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.show_surface(id, String::new(), center_x, Surface::AppOverflow, tx)
        });
        if any_flashing {
            overflow_btn = overflow_btn.fill(rgb(0xffa632).alpha(0.25));
        }
        if any_running {
            let (_, top, ind_w, ind_h) = indicator(m, any_active);
            overflow_btn = overflow_btn.child(
                el().size(ind_w, ind_h)
                    .absolute((m.slot - ind_w) / 2., top)
                    .radius(ind_h / 2.)
                    .fill(if any_active { t.accent } else { t.muted })
                    .inert(),
            );
        }
        if badge_count > 0 || badge_dot {
            let size = s.prefs.taskbar.size;
            let (badge_fill, badge_ink) = notification_badge_palette(s);
            let badge = if badge_count > 0 {
                let text = if badge_count > 99 {
                    "99+".into()
                } else {
                    badge_count.to_string()
                };
                let bh = size.pick(15., 13.);
                let bw = match text.len() {
                    3.. => bh + 10.,
                    2 => bh + 5.,
                    _ => bh,
                };
                row()
                    .key("task-overflow-badge")
                    .absolute((m.slot - bw - 1.).max(0.), 1.)
                    .size(bw, bh)
                    .center()
                    .radius(bh / 2.)
                    .fill(badge_fill)
                    .inert()
                    .child(label(text, size.pick(9.5, 8.5), 650., badge_ink))
            } else {
                let d = size.pick(9., 8.);
                el().key("task-overflow-badge")
                    .absolute((m.slot - d - 3.).max(0.), 3.)
                    .size(d, d)
                    .radius(d / 2.)
                    .fill(badge_fill)
                    .inert()
            };
            overflow_btn = overflow_btn.child(badge);
        }
        center = center.child(tip(s, overflow_btn, tip_label));
    }
    center
}
#[derive(Clone, Debug)]
struct Zone {
    section: Section,
    x: f32,
    width: f32,
    slots: Vec<(usize, Widget, f32, f32)>,
}
fn zones(s: &State, id: u64, w: f32, count: usize) -> [Zone; 3] {
    let p = &s.prefs.taskbar;
    let metrics = p.size.metrics();
    let start_w = metrics.slot + 10.;
    let monitor = s
        .shell
        .monitors()
        .into_iter()
        .find(|m| m.id == id)
        .unwrap_or_default();
    let edit = s.shell.edit_mode;

    let available = (w - 48. - if edit { p.size.pick(74., 66.) } else { 0. }).max(0.);
    for mode in 0..=3 {
        let mut zones = Section::ALL.map(|section| {
            let mut slots = vec![];
            let mut x = 4.;
            for (i, pill) in p.layout.zone(section).iter().enumerate() {
                for &m in pill {
                    if !p.is_visible_on(m, &monitor) {
                        continue;
                    }
                    let width = match m {
                        Widget::Apps => start_w + metrics.pitch * count as f32,
                        _ if m.is_widget() => widgets::width(s, m, mode.min(2)),
                        _ => right::width(s, m, mode == 3),
                    };
                    if width == 0. {
                        continue;
                    }
                    if let Some(&(last, _, _, _)) = slots.last() {
                        x += if last == i { 2. } else { 14. }
                    }
                    slots.push((i, m, x, width));
                    x += width;
                }
            }
            let width = if slots.is_empty() {
                if edit { p.size.pick(94., 80.) } else { 0. }
            } else {
                x + 4.
            };
            Zone {
                section,
                x: 0.,
                width,
                slots,
            }
        });
        let mut extra = zones.iter().map(|z| z.width).sum::<f32>() - available;
        let main = zones
            .iter_mut()
            .find(|z| z.slots.iter().any(|a| a.1 == Widget::Apps));
        let capacity = main
            .as_ref()
            .map_or(0., |_| metrics.pitch * count.saturating_sub(3) as f32);
        if extra > capacity && mode < 3 {
            continue;
        }
        if extra > 0.
            && let Some(z) = main
        {
            let mut shift = 0.;
            for (_, m, x, n) in &mut z.slots {
                *x -= shift;
                if *m == Widget::Apps {
                    let shrunk = (*n - extra).max(start_w);
                    let (visible, has_overflow) = app_overflow_split(shrunk, metrics, count);
                    let snapped = if has_overflow {
                        (5. + metrics.pitch + visible as f32 * metrics.pitch + metrics.slot + 5.)
                            .min(shrunk)
                            .max(start_w)
                    } else {
                        shrunk
                    };
                    shift = *n - snapped;
                    *n = snapped;
                }
            }
            z.width -= shift;
            extra -= shift;
        }
        // Keep the chevron fixed and shrink scrollable strips by whole slots.
        // This is the last resort after the compact layout and app scroller.
        for module in [Widget::Overflow, Widget::AiUsage] {
            if extra <= 0. {
                break;
            }
            for z in &mut zones {
                let mut shift = 0.;
                for (_, m, x, n) in &mut z.slots {
                    *x -= shift;
                    if *m == module {
                        shift = if module == Widget::Overflow {
                            right::tray_shrink(p.size, *n, extra)
                        } else {
                            widgets::usage_shrink(s, *n, extra)
                        };
                        *n -= shift;
                    }
                }
                z.width -= shift;
                extra -= shift;
            }
        }
        let [left, center, right] = &mut zones;
        left.x = 12.;
        right.x = available + 36. - right.width;
        center.x = ((w - center.width) / 2.)
            .round()
            .min(right.x - center.width - 12.)
            .max(left.width + 24.);
        return zones;
    }
    unreachable!()
}
pub fn strip(s: &State, id: u64, w: f32, scale: f32) -> El {
    let t = Theme::of(s, scale);
    let size = s.prefs.taskbar.size;
    let metrics = metrics(s);
    let surface = |w| {
        rounded_material(
            el().size(w, metrics.pill_h),
            s,
            t,
            w,
            metrics.pill_h,
            metrics.pill_radius,
        )
    };
    let list = ordered(s, id);
    let mut zones = zones(s, id, w, list.len());
    let motion = s.shell.motion.bars.get(&id);
    if let Some(b) = motion {
        for (i, z) in zones.iter_mut().enumerate() {
            z.x = b.zones[i].x.value;
            z.width = b.zones[i].width.value;
            for (_, module, x, n) in &mut z.slots {
                if let Some(span) = b.widgets.get(module) {
                    *x = span.x.value;
                    *n = span.width.value;
                }
            }
            if let Some((section, x, n)) = b.song_location
                && section == i
                && b.last_song.is_some()
                && !z.slots.iter().any(|a| a.1 == Widget::NowPlaying)
                && !s.shell.edit_mode
            {
                let pill = s
                    .prefs
                    .taskbar
                    .layout
                    .locate(Widget::NowPlaying)
                    .map_or(usize::MAX, |v| v.1);
                z.slots.push((pill, Widget::NowPlaying, x, n));
                z.slots.sort_by_key(|a| a.0);
            }
        }
    }
    let mut rects = vec![];
    let mut lifted = None;
    let drag = s.shell.drop_target.filter(|d| d.monitor == id);
    let mut bar = el()
        .size(w, metrics.strip_h)
        .key("taskbar")
        .on_secondary_press(move |s: &mut State, p, tx| {
            s.show_surface(id, String::new(), p.x, Surface::Menu, tx)
        });
    for z in &zones {
        if z.width == 0. {
            continue;
        }

        let mut pill = el().size(z.width, metrics.pill_h);
        let mut background = |x: f32, width: f32| {
            let left = z.x + x;
            let px = |v: f32| (v * scale).round() as i32;
            rects.push(crate::taskbar::Rect {
                x: px(left),
                right: px(left + width),
                y: px(metrics.pill_y),
                bottom: px(metrics.pill_y + metrics.pill_h),
            });
            surface(width).absolute(x, 0.)
        };
        if z.slots.is_empty() {
            pill = pill.child(background(0., z.width))
        }
        for group in z.slots.chunk_by(|a, b| a.0 == b.0) {
            // During a reorder the old and new slot positions can cross.
            let x = group.iter().map(|a| a.2 - 4.).fold(f32::INFINITY, f32::min);
            let right = group.iter().map(|a| a.2 + a.3 + 4.).fold(0., f32::max);
            pill = pill.child(background(x, right - x));
        }
        for (index, &(p, m, x, n)) in z.slots.iter().enumerate() {
            let left = z.x + x;
            let mut face = match m {
                Widget::Apps => apps(s, t, id, left, n, &list),
                _ if m.is_widget() => widgets::item(s, t, id, m, left + n / 2., n),
                _ => right::status(s, t, id, m, left, n),
            };
            if index > 0 && z.slots[index - 1].0 == p && m.is_widget() && z.section == Section::Left
            {
                let h = metrics.pill_h / 2.;
                pill = pill.child(
                    el().size(1., h)
                        .fill(t.fg.alpha(0.17))
                        .absolute(x - 1., h / 2.),
                )
            }
            if s.shell.edit_mode {
                if let Some(d) = drag
                    && d.module == m
                {
                    lifted = Some(
                        el().size(n, metrics.pill_h)
                            .radius(8.)
                            .fill(t.field)
                            .border(1., t.accent)
                            .shadow(2., 6., Color::BLACK.alpha(0.25))
                            .child(face.inert())
                            .absolute(
                                (d.drag_x - d.offset).clamp(0., (w - n).max(0.)),
                                metrics.pill_y - 2.,
                            )
                            .inert(),
                    );
                    face = el()
                        .size(n, metrics.pill_h)
                        .radius(6.)
                        .fill(t.fg.alpha(0.04));
                }
                face = edit::handle(s, t, id, m, left, n, face, &zones);
            }
            let alpha = if m == Widget::NowPlaying {
                motion.map_or(1., |b| b.music.value)
            } else {
                1.
            };
            if m == Widget::NowPlaying && widgets::source(s, m).is_none() && !s.shell.edit_mode {
                face = face.inert();
            }
            let shift = if let Some(d) = drag
                && d.section == z.section
                && d.module != m
            {
                let before = p < d.pill
                    || p == d.pill
                        && d.slot.is_some_and(|i| {
                            s.prefs
                                .taskbar
                                .layout
                                .locate(m)
                                .is_some_and(|(_, _, j)| j < i)
                        });
                if before { -3. } else { 3. }
            } else {
                0.
            };
            pill = pill.child(
                face.absolute(x + shift - 10. * (1. - alpha), 0.)
                    .opacity(alpha),
            );
        }
        if s.shell.edit_mode {
            pill = edit::outline(s, t, id, z, pill)
        }
        bar = bar.child(pill.absolute(z.x, metrics.pill_y));
    }
    s.sync_pills(id, &rects);
    if let Some(face) = lifted {
        bar = bar.child(face)
    }
    if s.shell.edit_mode {
        let h = size.pick(34., 28.);
        let width = size.pick(62., 54.);
        bar = bar.child(
            btn("edit-done", "Done", t)
                .size(width, h)
                .radius(h / 2.)
                .absolute(w - width - 12., metrics.pill_y + (metrics.pill_h - h) / 2.)
                .fill(t.accent)
                .hover_fill(t.accent)
                .child(label("Done", size.pick(13., 12.), 600., t.on_accent))
                .on_press(|s: &mut State| s.shell.editing(false)),
        );
    }
    bar
}
pub(crate) fn spotify_tile(s: &State, g: &Group) -> bool {
    let spotify = |id: &str| {
        id.eq_ignore_ascii_case(adapters::SPOTIFY)
            || id
                .rsplit(['\\', '/'])
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case("spotify.exe"))
    };
    (g.windows
        .iter()
        .any(|w| spotify(&w.exe_path) || w.aumid.as_deref().is_some_and(spotify))
        || g.app.is_some_and(|i| spotify(&s.apps[i].source.identity)))
        && widgets::source(s, Widget::NowPlaying).is_some()
}
fn menu_chrome_height(has_jumps: bool, window_count: usize, can_pin: bool) -> f32 {
    menu_size(
        1 + usize::from(can_pin) + if window_count > 0 { 2 } else { 0 },
        usize::from(has_jumps),
    )
}
fn jump_height(p: &crate::taskbar::Popup) -> f32 {
    let mut last = None;
    p.jumps
        .iter()
        .map(|j| {
            let header = last != Some(&j.category);
            last = Some(&j.category);
            if header { 60. } else { 32. }
        })
        .sum::<f32>()
        .min(312.)
}
pub fn popup_size(
    s: &State,
    p: &crate::taskbar::Popup,
    group: Option<&Group>,
    work: f32,
) -> (f32, f32) {
    let count = group.map_or(0, |g| g.windows.len());
    let preview_count = if p.kind == Surface::Preview {
        if !p.cards.is_empty() {
            p.cards.len()
        } else {
            group.map_or(0, |g| s.preview_cards_for(g).len())
        }
    } else {
        count
    };
    let kind = p.kind;
    match kind {
        Surface::Overflow => (
            220.,
            right::overflow_height(s.shell.right.hidden_count(&s.prefs.taskbar)),
        ),
        Surface::AppOverflow => app_overflow_size(overflow_groups(s, p.monitor).len(), metrics(s)),
        Surface::Calendar => (336., 440.),
        Surface::Notifications => (348., right::notification_height(s, work)),
        Surface::QuickSettings => (348., 370.),
        Surface::Keyboard => (336., 216.),
        Surface::Weather => (380., widgets::weather_height(s, work)),
        Surface::Phone => (340., widgets::phone_height(s)),
        Surface::AiUsage => (396., widgets::usage_height(s, work)),
        Surface::NowPlaying => (320., 210.),
        Surface::Settings => (460., (work - 72.).clamp(1., 640.)),
        Surface::Preview => (
            16. + CARD_WIDTH * preview_count.max(1) as f32,
            if p.media != 0 || p.spotify_tile {
                208.
            } else {
                164.
            },
        ),
        Surface::Menu => (
            248.,
            if p.key.starts_with("tray:") {
                menu_size(3, 0)
            } else if p.key == "clock-options" {
                menu_size(9, 2) + MENU_CAPTION
            } else if p.key == "input-options" {
                menu_size(3, 1)
            } else if ["move-", "show-", "module-"]
                .iter()
                .any(|kind| p.key.starts_with(kind))
            {
                edit::menu_height(s, &p.key)
            } else if let Some(g) = group {
                let can_pin = g.pinned || crate::taskbar::pinnable_key(&g.key);
                jump_height(p) + menu_chrome_height(!p.jumps.is_empty(), count, can_pin)
            } else {
                menu_size(6, 1) + MENU_CAPTION
            },
        ),
    }
}
pub fn flyout(s: &State, cx: &mut Cx<State>) -> El {
    let (dy, alpha) = s.shell.motion.entrance();
    let (w, h) = cx.window_size();
    el().size(w, h).instant_changes().child(
        popup(s, (w, h), cx.env().scale)
            .absolute(0., dy)
            .opacity(alpha),
    )
}
pub fn overflow_preview_flyout(s: &State, cx: &mut Cx<State>) -> El {
    let Some(p) = &s.shell.overflow_preview else {
        return el();
    };
    let (w, h) = cx.window_size();
    el().size(w, h)
        .instant_changes()
        .child(popup_for(s, p, (w, h), cx.env().scale))
}
pub fn popup(s: &State, (width, height): (f32, f32), scale: f32) -> El {
    let Some(p) = &s.shell.popup else { return el() };
    popup_for(s, p, (width, height), scale)
}
fn popup_for(s: &State, p: &crate::taskbar::Popup, (width, height): (f32, f32), scale: f32) -> El {
    let t = Theme::of(s, scale);
    let list = s.groups(p.monitor);
    let group = list.iter().find(|g| g.key == p.key);
    let n = group.map_or(0, |g| g.windows.len());
    let mut panel = glass(s, t, width, height).key("task-flyout");
    if p.kind == Surface::Preview {
        let Some(g) = group else { return panel };
        let preview_items = if !p.cards.is_empty() {
            p.cards.clone()
        } else {
            s.preview_cards_for(g)
        };
        if p.media != 0 || p.spotify_tile {
            panel = panel.child(widgets::preview_actions(s, t, p, width));
        }
        let layout = preview_slot_rects(
            width,
            (scale * 96.).round() as u32,
            preview_items.len(),
            p.scroll_x,
        );
        let max = layout.max;
        let mut cards = row()
            .key("preview-cards")
            .size(width - 16., 164.)
            .absolute(8., 0.)
            .clip_rounded(0.)
            .instant_changes();
        if max > 0. {
            panel = panel.on_wheel(move |s: &mut State, e, tx| {
                let delta = if e.dx.abs() > e.dy.abs() { e.dx } else { e.dy };
                if !e.cancelled {
                    s.scroll_preview(-delta, max, tx);
                }
                true
            });
        }
        let synthetic = s.private_test || !s.interactive;
        for slot in layout.cards {
            let card_idx = slot.index;
            let thumb_w = slot.thumb.width() as f32 / scale;
            let thumb_h = slot.thumb.height() as f32 / scale;
            let thumb_x = (slot.thumb.x - layout.clip.x) as f32 / scale - slot.left;
            let thumb_y = slot.thumb.y as f32 / scale;
            let card = match &preview_items[card_idx] {
                PreviewCard::Window(w) => {
                    let (a, b, c) = (w.clone(), w.clone(), w.clone());
                    let mut card = btn(format!("preview-{}", w.hwnd), &w.title, t)
                        .size(CARD_WIDTH, 164.)
                        .absolute(slot.left, 0.)
                        .radius(9.)
                        .child(image(s, g, t, 16.).absolute(8., 9.))
                        .child(
                            label(&w.title, 12., 500., t.fg)
                                .size(144., 21.)
                                .absolute(31., 8.)
                                .truncate(),
                        )
                        .on_hover_change(move |s: &mut State, on, tx| {
                            s.hover_preview_card(card_idx, on, tx)
                        })
                        .on_press(move |s: &mut State| s.window_action(&a, 0))
                        .on_middle_press(move |s: &mut State| s.window_action(&c, 2));
                    let mut thumb = row()
                        .key(format!("thumb-{}", w.hwnd))
                        .size(thumb_w, thumb_h)
                        .absolute(thumb_x, thumb_y)
                        .center()
                        .clip_rounded(6.)
                        .fill(t.field);
                    thumb = match p.preview_slot(card_idx, 0, w, synthetic) {
                        Preview::Live => thumb,
                        Preview::Synthetic(im) => thumb.pixels(im),
                        Preview::Fallback(status) => {
                            let pill = if w.is_minimized { 82. } else { 134. };
                            thumb
                                .gradient(t.field, t.hot.alpha(0.7))
                                .child(image(s, g, t, 44.).absolute(78., 24.))
                                .child(
                                    row()
                                        .size(pill, 22.)
                                        .absolute((200. - pill) / 2., 84.)
                                        .center()
                                        .radius(11.)
                                        .fill(t.hot.alpha(0.65))
                                        .child(label(status, 11.5, 550., t.muted)),
                                )
                        }
                    };
                    card = card.child(thumb).child(
                        btn(format!("close-{}", w.hwnd), "Close window", t)
                            .size(28., 28.)
                            .absolute(182., 3.)
                            .radius(6.)
                            .hover_fill(rgb(0xd83b3b))
                            .child(glyph('\u{e711}', 11., t.fg))
                            .on_press(move |s: &mut State| s.window_action(&b, 2)),
                    );
                    card
                }
                PreviewCard::Group(sg) => {
                    let (sg_open, sg_close, sg_mid) = (sg.clone(), sg.clone(), sg.clone());
                    let key_id = sg.windows.first().map_or(card_idx as u64, |w| w.hwnd);
                    let mut header_icons = row().absolute(8., 9.).center_y().gap(3.);
                    for (j, w) in sg.windows.iter().take(4).enumerate() {
                        let ic = if let Some(im) = s.window_icon(w, 14.) {
                            el().size(14., 14.).pixels(&im)
                        } else {
                            glyph('\u{e737}', 12., t.muted)
                        };
                        header_icons = header_icons.child(
                            el().key(format!("snap-icon-{key_id}-{j}"))
                                .size(14., 14.)
                                .child(ic),
                        );
                    }
                    let icons_w = (sg.windows.len().min(4) as f32 * 17. - 3.).max(14.);
                    let title_x = 12. + icons_w;
                    let title_w = (176. - title_x).max(40.);
                    let mut card = btn(format!("preview-group-{key_id}"), "Group", t)
                        .size(CARD_WIDTH, 164.)
                        .absolute(slot.left, 0.)
                        .radius(9.)
                        .child(header_icons)
                        .child(
                            label("Group", 12., 550., t.fg)
                                .size(title_w, 21.)
                                .absolute(title_x, 8.)
                                .truncate(),
                        )
                        .on_hover_change(move |s: &mut State, on, tx| {
                            s.hover_preview_card(card_idx, on, tx)
                        })
                        .on_press(move |s: &mut State| s.snap_group_action(&sg_open, 0))
                        .on_middle_press(move |s: &mut State| s.snap_group_action(&sg_mid, 2));

                    let thumb_dip = Rect {
                        x: 0,
                        y: 0,
                        right: thumb_w.round() as i32,
                        bottom: thumb_h.round() as i32,
                    };
                    let mut thumb = el()
                        .key(format!("thumb-group-{key_id}"))
                        .size(thumb_w, thumb_h)
                        .absolute(thumb_x, thumb_y)
                        .clip_rounded(6.)
                        .fill(t.field);
                    for (j, w) in sg.windows.iter().enumerate() {
                        let sub = map_snap_tile(w.frame, sg.work, thumb_dip, 4, 4);
                        let (sw, sh) = (sub.width() as f32, sub.height() as f32);
                        let mut pane = row()
                            .key(format!("snap-pane-{key_id}-{j}"))
                            .size(sw, sh)
                            .absolute(sub.x as f32, sub.y as f32)
                            .center()
                            .clip_rounded(4.);
                        pane = match p.preview_slot(card_idx, j, w, synthetic) {
                            Preview::Live => pane,
                            Preview::Synthetic(im) => pane.pixels(im),
                            Preview::Fallback(_) => {
                                let mut box_el = pane
                                    .gradient(t.hot.alpha(0.55), t.field.alpha(0.9))
                                    .border(1. / t.scale, t.fg.alpha(0.16));
                                if let Some(im) = s.window_icon(w, 24.) {
                                    box_el = box_el.child(el().size(24., 24.).pixels(&im));
                                } else {
                                    box_el = box_el.child(glyph('\u{e737}', 18., t.muted));
                                }
                                box_el
                            }
                        };
                        thumb = thumb.child(pane);
                    }
                    card = card.child(thumb).child(
                        btn(format!("close-group-{key_id}"), "Close group", t)
                            .size(28., 28.)
                            .absolute(182., 3.)
                            .radius(6.)
                            .hover_fill(rgb(0xd83b3b))
                            .child(glyph('\u{e711}', 11., t.fg))
                            .on_press(move |s: &mut State| s.snap_group_action(&sg_close, 2)),
                    );
                    card
                }
            };
            cards = cards.child(card);
        }
        panel = panel.child(cards);
        for (show, key, title, icon, x, delta) in [
            (
                layout.offset > 0.,
                "preview-left",
                "Previous windows",
                '\u{e76b}',
                0.,
                -CARD_WIDTH,
            ),
            (
                layout.offset < max,
                "preview-right",
                "More windows",
                '\u{e76c}',
                width - 16.,
                CARD_WIDTH,
            ),
        ] {
            if show {
                panel = panel.child(
                    btn(key, title, t)
                        .absolute(x, 6.)
                        .size(16., 24.)
                        .radius(5.)
                        .fill(t.bg)
                        .child(glyph(icon, 10., t.fg))
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            s.scroll_preview(delta, max, tx)
                        }),
                );
            }
        }
        return panel;
    }
    if p.kind == Surface::AppOverflow {
        let m = metrics(s);
        let items = overflow_groups(s, p.monitor);
        let mon_id = p.monitor;
        let anchor_x = p.center;
        for (idx, g) in items.iter().enumerate() {
            let col_i = idx % OVERFLOW_MAX_COLS;
            let row_i = idx / OVERFLOW_MAX_COLS;
            let sx = 8. + col_i as f32 * m.pitch;
            let sy = 8. + row_i as f32 * (m.slot + 4.);
            let active = g
                .windows
                .iter()
                .any(|w| (w.is_foreground || p.prev_foreground == Some(w.hwnd)) && !w.is_minimized);
            let stack = g.windows.len() > 1;
            let flash = g.windows.iter().any(|w| w.is_flashing);
            let accent = t.accent;
            let mut item = chrome(s, t, format!("overflow-task-{}", g.key), g.name(s), active);
            if stack && !active && !flash {
                item = item
                    .fill(WHITE.alpha(if s.prefs.dark { 0.05 } else { 0.34 }))
                    .border(
                        1. / t.scale,
                        WHITE.alpha(if s.prefs.dark { 0.11 } else { 0.62 }),
                    );
            }
            if flash {
                item = item.fill(rgb(0xffa632).alpha(0.25));
            }
            let inset = (m.slot - m.icon) / 2.;
            item = item.child(image(s, g, t, m.icon).absolute(inset, inset));
            if let Some(mark) = s.app_badge_for_group(g) {
                let size = s.prefs.taskbar.size;
                let (badge_fill, badge_ink) = notification_badge_palette(s);
                let badge = match mark {
                    attention::Mark::Count(n) => {
                        let text = if n > 99 { "99+".into() } else { n.to_string() };
                        let bh = size.pick(15., 13.);
                        let bw = match text.len() {
                            3.. => bh + 10.,
                            2 => bh + 5.,
                            _ => bh,
                        };
                        row()
                            .key(format!("overflow-badge-{}", g.key))
                            .absolute((m.slot - bw - 1.).max(0.), 1.)
                            .size(bw, bh)
                            .center()
                            .radius(bh / 2.)
                            .fill(badge_fill)
                            .inert()
                            .child(label(text, size.pick(9.5, 8.5), 650., badge_ink))
                    }
                    attention::Mark::Dot => {
                        let d = size.pick(9., 8.);
                        el().key(format!("overflow-badge-{}", g.key))
                            .absolute((m.slot - d - 3.).max(0.), 3.)
                            .size(d, d)
                            .radius(d / 2.)
                            .fill(badge_fill)
                            .inert()
                    }
                };
                item = item.child(badge);
            }
            if !g.windows.is_empty() {
                let (_, top, ind_w, ind_h) = indicator(m, active);
                item = item.child(
                    el().size(ind_w, ind_h)
                        .absolute((m.slot - ind_w) / 2., top)
                        .radius(ind_h / 2.)
                        .fill(if active { accent } else { t.muted })
                        .inert(),
                );
            }
            let (a, b, c, d) = (g.key.clone(), g.key.clone(), g.key.clone(), g.key.clone());
            let has_windows = !g.windows.is_empty();
            let item_screen_x = p.bounds.x + ((sx + m.slot / 2.) * scale).round() as i32;
            let tip_name = g.name(s);
            let btn_el = item
                .absolute(sx, sy)
                .hover_delays(Duration::from_millis(260), Duration::ZERO)
                .on_hover_change(move |s: &mut State, on, tx| {
                    if !on {
                        return;
                    }
                    if s.groups(mon_id)
                        .iter()
                        .any(|g| g.key == d && !g.windows.is_empty())
                    {
                        s.show_overflow_preview(mon_id, d.clone(), item_screen_x, tx);
                    } else {
                        s.shell.dismiss_overflow_preview();
                    }
                })
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    let Some(g) = s.groups(mon_id).into_iter().find(|g| g.key == a) else {
                        return;
                    };
                    match g.windows.as_slice() {
                        [] => s.new_instance(&g),
                        [w] => s.toggle_window(w),
                        _ if s
                            .shell
                            .overflow_preview
                            .as_ref()
                            .is_some_and(|op| op.key == a && op.monitor == mon_id) =>
                        {
                            s.shell.dismiss_overflow_preview()
                        }
                        _ => s.show_overflow_preview(mon_id, a.clone(), item_screen_x, tx),
                    }
                })
                .on_middle_press(move |s: &mut State| {
                    if let Some(g) = s.groups(mon_id).into_iter().find(|g| g.key == b) {
                        s.new_instance(&g)
                    }
                })
                .on_secondary_press(move |s: &mut State, _, tx| {
                    s.show_surface(mon_id, c.clone(), anchor_x, Surface::Menu, tx)
                });
            panel = panel.child(if has_windows {
                btn_el
            } else {
                tip(s, btn_el, tip_name)
            });
        }
        return panel;
    }
    if matches!(
        p.kind,
        Surface::Calendar
            | Surface::Notifications
            | Surface::QuickSettings
            | Surface::Overflow
            | Surface::Keyboard
    ) {
        return right::panel(s, t, p, panel, height);
    }
    if p.kind == Surface::Settings {
        return edit::settings(s, t, p, panel, height);
    }
    if p.kind == Surface::Menu
        && let Some(key) = p.key.strip_prefix("tray:")
    {
        return right::tray_menu(s, t, p, panel, key);
    }
    if p.kind == Surface::Menu
        && let Some(menu) = edit::menu(s, t, p, width)
    {
        return menu;
    }
    if p.kind != Surface::Menu {
        return widgets::panel(s, t, p.kind, panel, height);
    }
    let mut y = MENU_EDGE;
    let line = |title: &'static str, icon: char, y: f32| {
        menu_item(t, format!("menu-{title}"), title, Some(icon), width, y)
    };
    if let Some(g) = group {
        let can_pin = g.pinned || crate::taskbar::pinnable_key(&g.key);
        if !p.jumps.is_empty() {
            let chrome = menu_chrome_height(true, n, can_pin);
            let h = jump_height(p).min((height - chrome).max(0.));
            let mut list = col()
                .key("jump-list")
                .size(width, h)
                .absolute(0., y)
                .scroll(ScrollSpec::default());
            let mut last = None;
            for (i, j) in p.jumps.iter().enumerate() {
                if last != Some(&j.category) {
                    list = list.child(
                        el().size(width, 28.).min_h(28.).child(
                            caption(&j.category, t.muted)
                                .absolute(16., 8.)
                                .w(width - 32.)
                                .truncate(),
                        ),
                    );
                    last = Some(&j.category);
                }
                let item = j.clone();
                list = list.child(
                    el().size(width, MENU_ITEM).min_h(MENU_ITEM).child(
                        btn(format!("jump-{i}"), &j.title, t)
                            .role("menuitem")
                            .size(width - 10., 28.)
                            .absolute(5., 2.)
                            .radius(4.)
                            .child(
                                if let Some(im) = &j.artwork {
                                    el().size(16., 16.).pixels(im)
                                } else {
                                    glyph(
                                        if j.category == "Pinned" {
                                            '\u{e718}'
                                        } else if j.category == "Recent" {
                                            '\u{e81c}'
                                        } else {
                                            '\u{e8bd}'
                                        },
                                        16.,
                                        t.fg,
                                    )
                                }
                                .absolute(10., 5.),
                            )
                            .child(
                                body(&j.title, t.fg)
                                    .absolute(39., 4.)
                                    .w(width - 60.)
                                    .truncate(),
                            )
                            .on_press(move |s: &mut State| s.launch_jump(item.clone())),
                    ),
                );
            }
            y += h;
            panel = panel.child(list).child(menu_rule(t, width, y));
            y += MENU_RULE;
        }
        let target = g.clone();
        let name = g.name(s);
        panel = panel.child(
            btn("menu-launch", &name, t)
                .role("menuitem")
                .size(width - 10., 28.)
                .radius(4.)
                .absolute(5., y + 2.)
                .child(image(s, g, t, 16.).absolute(10., 6.))
                .child(body(name, t.fg).absolute(39., 4.).w(width - 60.).truncate())
                .on_press(move |s: &mut State| s.new_instance(&target)),
        );
        y += MENU_ITEM;
        if can_pin {
            let key = g.key.clone();
            let fallback_icon = g.windows.iter().find_map(|w| w.icon.clone());
            let (pin, icon) = if g.pinned {
                ("Unpin from taskbar", '\u{e77a}')
            } else {
                ("Pin to taskbar", '\u{e718}')
            };
            panel = panel.child(line(pin, icon, y).on_press(move |s: &mut State| {
                if let Some(im) = &fallback_icon {
                    s.shell
                        .pin_icons
                        .entry(key.clone())
                        .or_insert_with(|| im.clone());
                }
                s.prefs.taskbar.toggle(&key);
                s.shell.dismiss();
                s.save();
            }));
            y += MENU_ITEM;
        }
        if n > 0 {
            let target = g.clone();
            panel = panel.child(
                line("End task", '\u{f140}', y).on_press(move |s: &mut State| s.end_group(&target)),
            );
            y += MENU_ITEM;
            let all = g.windows.clone();
            panel = panel.child(
                line(
                    if n == 1 {
                        "Close window"
                    } else {
                        "Close all windows"
                    },
                    '\u{e8bb}',
                    y,
                )
                .on_press(move |s: &mut State| {
                    for w in &all {
                        s.window_action(w, 2)
                    }
                }),
            );
        }
        return panel;
    }
    if p.key == "input-options" {
        let (monitor, center) = (p.monitor, p.center);
        for (i, (title, icon, page)) in [
            ("Language settings", '\u{f2b7}', 8),
            ("Keyboard settings", '\u{e765}', 5),
        ]
        .into_iter()
        .enumerate()
        {
            let y = MENU_EDGE + MENU_ITEM * i as f32;
            panel = panel.child(line(title, icon, y).on_press(move |s: &mut State| {
                s.shell.dismiss();
                s.shell.right.settings(page)
            }))
        }
        y += MENU_ITEM * 2.;
        return panel.child(menu_rule(t, width, y)).child(
            line("Taskbar settings", '\u{e713}', y + MENU_RULE).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    s.show_surface(monitor, String::new(), center, Surface::Settings, tx)
                },
            ),
        );
    }
    if p.key == "clock-options" {
        for i in 0..4 {
            panel = panel.child(edit::clock_item(s, t, i, width, y));
            y += MENU_ITEM;
        }
        panel = panel.child(menu_rule(t, width, y));
        y += MENU_RULE;
    } else if !p.key.is_empty() {
        return panel;
    }
    panel = panel.child(caption("Show windows on", t.muted).absolute(16., y + 8.));
    y += MENU_CAPTION;
    for (name, mode) in [
        ("All monitors", Mode::AllMonitors),
        ("Active monitor", Mode::ActiveMonitorOnly),
    ] {
        let on = mode == s.prefs.taskbar.taskbar_monitor_mode;
        panel = panel.child(
            menu_toggle(t, format!("menu-{name}"), name, on, width, y)
                .role("menuitemradio")
                .on_press(move |s: &mut State| {
                    s.prefs.taskbar.taskbar_monitor_mode = mode;
                    s.shell.dismiss();
                    s.save();
                }),
        );
        y += MENU_ITEM;
    }
    if p.key.is_empty() {
        let compact = s.prefs.taskbar.size == TaskbarSize::Compact;
        panel = panel.child(
            menu_toggle(
                t,
                "menu-Compact taskbar",
                "Compact taskbar",
                compact,
                width,
                y,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.shell.dismiss();
                s.apply_taskbar_size(
                    if compact {
                        TaskbarSize::Normal
                    } else {
                        TaskbarSize::Compact
                    },
                    tx,
                );
            }),
        );
        y += MENU_ITEM;
    }
    let (monitor, center) = (p.monitor, p.center);
    panel = panel.child(
        line(
            if s.shell.edit_mode {
                "Done editing"
            } else {
                "Edit taskbar"
            },
            '\u{e70f}',
            y,
        )
        .on_press(|s: &mut State| s.shell.editing(!s.shell.edit_mode)),
    );
    y += MENU_ITEM;
    panel = panel.child(line("Taskbar settings", '\u{e713}', y).on_press(
        move |s: &mut State, tx: &mut Tx| {
            s.show_surface(monitor, String::new(), center, Surface::Settings, tx)
        },
    ));
    y += MENU_ITEM;
    panel.child(menu_rule(t, width, y)).child(
        line("Exit WindowSill", '\u{e7e8}', y + MENU_RULE).on_press(
            |s: &mut State, tx: &mut Tx| {
                if s.shell.enabled && s.interactive && !cfg!(test) {
                    crate::taskbar::cleanup();
                    tx.quit()
                }
            },
        ),
    )
}

#[test]
fn center_metrics_and_indicators() {
    let m = TaskbarSize::Normal.metrics();
    assert_eq!(
        (m.slot, m.pitch - m.slot, m.slot_radius, m.stack_edge),
        (40., 4., 5., 2.5)
    );
    assert_eq!(indicator(m, true), (12., 35., 16., 3.));
    assert_eq!(indicator(m, false), (17., 35., 6., 3.));
}
#[test]
fn four_column_overflow_rows_and_scroll_limit() {
    for (n, h) in [(0, 110.), (4, 110.), (5, 156.), (12, 202.), (100, 340.)] {
        assert_eq!(right::overflow_height(n), h)
    }
}

#[test]
fn compact_clock_fits_glyphs_and_padding() {
    let mut c = crate::taskbar::ClockPrefs::default();
    let width = |c: crate::taskbar::ClockPrefs| {
        right::clock_width(TaskbarSize::Normal, &c.lines([14, 38, 16, 12, 2026], 22))
    };
    let full = width(c);
    c.show_year = false;
    let short = width(c);
    assert!(short < full && short <= 48.);
    c.show_date = false;
    assert!(width(c) <= short && width(c) < full);
    c.show_seconds = true;
    assert!(width(c) > short);
}

#[test]
fn center_apps_overflow_snaps_to_whole_slots_without_clipping() {
    let m = TaskbarSize::Normal.metrics();
    // 5 icons fit inside their ideal width with zero overflow.
    let ideal_5 = m.slot + 10. + 5. * m.pitch;
    assert_eq!(app_overflow_split(ideal_5, m, 5), (5, false));
    // Shrinking by half an icon triggers overflow and drops to whole icons + `···`.
    let (vis, ov) = app_overflow_split(ideal_5 - m.pitch * 0.5, m, 5);
    assert!(ov);
    assert!(vis < 5);
    assert!(5. + m.pitch + vis as f32 * m.pitch + m.slot + 5. <= ideal_5 - m.pitch * 0.5 + 0.5);
    let (ow, oh) = app_overflow_size(8, m);
    assert!(ow > 200. && oh > m.slot * 2.);
}
#[test]
fn fits_the_left_budget() {
    let mut s = State::new(Prefs::default(), true);
    for style in [
        crate::taskbar::AiPillStyle::Rings,
        crate::taskbar::AiPillStyle::ConcentricRings,
        crate::taskbar::AiPillStyle::CompactText,
    ] {
        s.prefs.taskbar.ai_pill_style = style;
        for separate in [false, true] {
            if separate {
                s.prefs.taskbar.layout.set_separate_preset()
            } else {
                s.prefs.taskbar.layout.set_grouped_preset()
            }
            for edit in [false, true] {
                s.shell.edit_mode = edit;
                for w in (640..1600).step_by(13) {
                    let [l, c, r] = zones(&s, 1, w as f32, 18);
                    assert!(
                        l.x + l.width <= c.x && c.x + c.width <= r.x,
                        "{style:?}, w={w}, {l:?} {c:?} {r:?}"
                    );
                    assert_eq!(l.slots.len(), if edit { 3 } else { 2 });
                    assert_eq!(r.slots.len(), 6);
                    for zone in [l, c, r] {
                        for (_, _, x, n) in zone.slots {
                            assert!(x + n <= zone.width)
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn overflow_width_tracks_only_visible_slots() {
    use crate::taskbar::right::TrayItem;
    let mut s = State::new(Prefs::default(), true);
    let width = |s: &State| right::width(s, Widget::Overflow, false);
    assert_eq!(width(&s), 26.);
    s.shell.right.tray = vec![
        TrayItem::new("Microphone in use", false),
        TrayItem::new("Cloud", false),
    ];
    assert_eq!(width(&s), 54.);
    s.prefs.taskbar.set_promoted("cloud", true);
    assert_eq!(width(&s), 82.);
    s.prefs.taskbar.set_promoted("microphone", false);
    assert_eq!(width(&s), 54.);
    s.shell.right.tray.clear();
    assert_eq!(width(&s), 26.);
    s.shell.right.tray = (0..32)
        .map(|i| TrayItem::new(&format!("App {i}"), true))
        .collect();
    for w in [640., 800., 1024., 1360.] {
        let [l, c, r] = zones(&s, 1, w, 18);
        assert!(l.x + l.width <= c.x && c.x + c.width <= r.x);
        let n = r
            .slots
            .iter()
            .find(|slot| slot.1 == Widget::Overflow)
            .unwrap()
            .3;
        assert!(n >= 54. && (n - 26.) % 28. == 0.);
    }
}

#[test]
fn idle_music_has_no_slot_gap_or_separator_except_in_edit_mode() {
    let mut s = State::new(Prefs::default(), true);
    let layout = |s: &State| zones(s, 1, 1600., 0)[0].width;
    let idle = layout(&s);
    assert_eq!(widgets::width(&s, Widget::NowPlaying, 0), 0.);
    s.prefs.taskbar.layout.hide(Widget::NowPlaying);
    assert_eq!(layout(&s), idle);
    s.prefs
        .taskbar
        .layout
        .insert(Widget::NowPlaying, Section::Left, usize::MAX);
    s.shell.edit_mode = true;
    assert_eq!(widgets::width(&s, Widget::NowPlaying, 0), 78.);
    assert_eq!(widgets::width(&s, Widget::NowPlaying, 2), 36.);
    assert!(layout(&s) > idle);
}

#[test]
fn taskbar_size_metrics_fit_the_strip() {
    for (size, strip, pill, radius, slot, pitch, icon, start, active, idle, height) in [
        (
            TaskbarSize::Normal,
            54.,
            44.,
            8.,
            40.,
            44.,
            24.,
            22.,
            16.,
            6.,
            3.,
        ),
        (
            TaskbarSize::Compact,
            44.,
            36.,
            8.,
            32.,
            35.,
            18.,
            18.,
            12.,
            5.,
            2.5,
        ),
    ] {
        let m = size.metrics();
        assert_eq!(
            (m.strip_h, m.pill_h, m.pill_y, m.pill_radius),
            (strip, pill, 4., radius)
        );
        assert_eq!(
            (m.slot, m.pitch, m.icon, m.start_icon),
            (slot, pitch, icon, start)
        );
        assert!(m.pill_y + pill <= strip && slot + m.stack_edge < pitch);
        for on in [true, false] {
            let (x, y, w, h) = indicator(m, on);
            assert_eq!((w, h), (if on { active } else { idle }, height));
            assert_eq!(x * 2. + w, slot);
            assert!(y > (slot + icon) / 2. && y + h < slot);
        }
    }
}

#[test]
fn small_icon_clock_tracks_date_seconds_and_digit_widths() {
    let mut c = crate::taskbar::ClockPrefs::default();
    let width = |c: crate::taskbar::ClockPrefs, hour| {
        let lines = c.lines([hour, 38, 16, 12, 2026], 22);
        let w = right::clock_width(TaskbarSize::Compact, &lines);
        assert!(w < right::clock_width(TaskbarSize::Normal, &lines));
        w
    };
    let full = width(c, 14);
    c.show_year = false;
    let short = width(c, 14);
    assert!(short < full && short <= 44.);
    c.show_date = false;
    assert!(width(c, 11) < width(c, 20) && width(c, 11) <= 42.);
    c.show_seconds = true;
    assert!(width(c, 14) > short);
    c.use_24h = false;
    assert!(width(c, 11) > width(c, 14));
}
