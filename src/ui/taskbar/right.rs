use super::*;
use crate::taskbar::{
    Popup,
    right::{Controls, NOTICE_WIDTH, Notice, Right, Source, TrayItem},
};
use Surface::*;
fn volume(c: &Controls) -> char {
    match (c.muted, c.volume.unwrap_or(0)) {
        (true, _) | (_, 0) => '\u{e74f}',
        (_, 1..=33) => '\u{e993}',
        (_, 34..=66) => '\u{e994}',
        _ => '\u{e995}',
    }
}
fn net(c: &Controls) -> (char, &'static str) {
    match c.network {
        1 => ('\u{e839}', "Ethernet"),
        2 => ('\u{e701}', "Connected"),
        _ => ('\u{e774}', "Offline"),
    }
}
fn battery(c: &Controls, t: Theme, size: TaskbarSize) -> El {
    let level = c.battery.unwrap_or(0);
    let ink = if level < 15 { rgb(0xd34b35) } else { t.fg };
    let k = size.pick(1., 0.875);
    let mut b = el()
        .size(21. * k, 16. * k)
        .child(
            el().absolute(0., 3. * k)
                .size(18. * k, 10. * k)
                .radius(2.5)
                .border(1., ink),
        )
        .child(
            el().absolute(19. * k, 6. * k)
                .size(1.5 * k, 4. * k)
                .radius(0.75)
                .fill(ink),
        )
        .child(
            el().absolute(2. * k, 5. * k)
                .size(14. * k * level as f32 / 100., 6. * k)
                .radius(1.)
                .fill(if c.charging { rgb(0x129455) } else { ink }),
        );
    if c.charging {
        b = b.child(glyph('\u{e945}', 13. * k, t.accent).absolute(3. * k, 0.))
    }
    b
}
// Segoe UI Variable Text design units at the two weights used below (2048/em).
// Measure the actual digits, including narrow ones, without querying the desktop.
fn time_font(size: TaskbarSize, has_date: bool) -> f32 {
    if has_date { size.pick(12., 11.) } else { 12. }
}
pub(super) fn clock_width(size: TaskbarSize, (time, date): &(String, Option<String>)) -> f32 {
    fn measure(text: &str, date: bool, font: f32) -> f32 {
        let units = text
            .chars()
            .map(|ch| match (ch, date) {
                ('1', true) => 789,
                ('4', true) => 1123,
                ('6' | '9', true) => 1114,
                ('7', true) => 1103,
                ('.', true) => 457,
                (_, true) => 1112,
                ('1', false) => 815,
                ('4', false) => 1161,
                ('6' | '9', false) => 1133,
                ('7', false) => 1100,
                (':', false) => 481,
                (' ', false) => 562,
                ('A', false) => 1361,
                ('P', false) => 1184,
                ('M', false) => 1879,
                _ => 1129,
            })
            .sum::<u32>();
        units as f32 * font / 2048.
    }
    size.pick(16., 12.)
        + measure(time, false, time_font(size, date.is_some()))
            .max(date.as_ref().map_or(0., |d| measure(d, true, 11.)))
            .ceil()
}
fn accessories(s: &State) -> [bool; 2] {
    let p = &s.prefs.taskbar;
    let c = &s.shell.right.controls;
    [p.touch_keyboard.visible(c.touch), p.pen_ink.visible(c.pen)]
}
fn tray_metrics(size: TaskbarSize) -> (f32, f32) {
    (size.pick(26., 22.), size.pick(28., 24.))
}
pub(super) fn tray_shrink(size: TaskbarSize, width: f32, excess: f32) -> f32 {
    let (chevron_w, pitch) = tray_metrics(size);
    ((excess / pitch).ceil() * pitch).min((width - chevron_w - pitch).max(0.))
}
pub(super) fn width(s: &State, m: Widget, compact: bool) -> f32 {
    let size = s.prefs.taskbar.size;
    let (chevron_w, pitch) = tray_metrics(size);
    match m {
        Widget::Overflow => {
            chevron_w
                + pitch
                    * s.shell
                        .right
                        .tray
                        .iter()
                        .filter(|i| i.promoted(&s.prefs.taskbar))
                        .count() as f32
        }
        Widget::Input => {
            size.pick(36., 32.) + pitch * accessories(s).into_iter().filter(|v| *v).count() as f32
        }
        Widget::QuickStatus => {
            if compact {
                size.pick(32., 28.)
            } else if s.shell.right.controls.battery.is_some() {
                size.pick(80., 68.)
            } else {
                size.pick(54., 46.)
            }
        }
        Widget::Clock => clock_width(
            size,
            &s.prefs
                .taskbar
                .clock
                .lines(s.shell.clock, s.shell.right.seconds),
        ),
        Widget::Notifications => size.pick(34., 30.),
        _ => unreachable!(),
    }
}
fn active(r: &Right, popup: Option<&Popup>, id: u64, kind: Surface) -> bool {
    popup.is_some_and(|p| p.monitor == id && p.kind == kind)
        || kind == QuickSettings && r.native_quick_open
        || kind == Overflow && r.native_overflow_open
        || kind == Notifications && r.native_notifications_open
}
fn chevron(open: bool) -> char {
    if open { '\u{e70d}' } else { '\u{e70e}' }
}
pub(super) fn status(s: &State, t: Theme, id: u64, module: Widget, left: f32, width: f32) -> El {
    let size = s.prefs.taskbar.size;
    let h = metrics(s).pill_h;
    let (chevron_w, pitch) = tray_metrics(size);
    let r = &s.shell.right;
    let c = &r.controls;
    let button = |key: &'static str, name: &'static str, kind: Surface, x: f32, n: f32| {
        let center = left + x + n / 2.;
        let mut b = btn(key, name, t)
            .size(n, h - 6.)
            .absolute(x, 3.)
            .radius(5.)
            .gap(size.pick(7., 5.))
            .on_secondary_press(move |s: &mut State, _, tx| {
                s.show_surface(id, String::new(), center, Menu, tx)
            })
            .on_press(move |s: &mut State, tx: &mut Tx| s.status_click(id, center, n, kind, tx));
        if active(r, s.shell.popup.as_ref(), id, kind) {
            b = b
                .fill(WHITE.alpha(if s.prefs.dark { 0.12 } else { 0.65 }))
                .border(
                    1. / t.scale,
                    WHITE.alpha(if s.prefs.dark { 0.16 } else { 0.8 }),
                )
                .shadow(1. / t.scale, 1., Color::BLACK.alpha(0.13));
        }
        b
    };
    let mut panel = el().size(width, h);
    match module {
        Widget::Overflow => {
            let mut toggle =
                button("overflow", "Hidden icons", Overflow, 0., chevron_w).child(glyph(
                    chevron(active(r, s.shell.popup.as_ref(), id, Overflow)),
                    12.,
                    t.fg,
                ));
            if r.tray_drop == Some((id, false)) {
                toggle = toggle.fill(t.accent.alpha(0.22)).border(1., t.accent);
            }
            panel = panel.child(toggle);
            if width <= chevron_w {
                return panel;
            }
            let mut strip = row()
                .size(width - chevron_w, h - 8.)
                .absolute(chevron_w, 4.)
                .scroll_x();
            for (index, item) in r
                .tray
                .iter()
                .filter(|i| i.promoted(&s.prefs.taskbar))
                .enumerate()
            {
                let x = chevron_w + index as f32 * pitch;
                strip = strip.child(tray_button(
                    s,
                    item,
                    t,
                    id,
                    left + x + pitch / 2.,
                    Some(x),
                    0.,
                ));
            }
            return panel.child(strip);
        }
        Widget::Input => {
            let mut x = 0.;
            for (show, (key, name, ch, page)) in accessories(s).into_iter().zip([
                ("touch-keyboard", "Touch keyboard", '\u{e765}', 7),
                ("pen-ink", "Windows Ink", '\u{ee56}', 6),
            ]) {
                if show {
                    panel = panel.child(
                        btn(key, name, t)
                            .absolute(x, 3.)
                            .size(pitch - 2., h - 6.)
                            .radius(5.)
                            .child(glyph(ch, size.pick(16., 14.), t.fg))
                            .on_press(move |s: &mut State| {
                                s.shell.dismiss();
                                s.shell.right.settings(page)
                            }),
                    );
                    x += pitch;
                }
            }
            let code = c
                .layouts
                .iter()
                .find(|l| l.selected)
                .or(c.layouts.first())
                .map_or("IME", |l| l.metadata().0);
            return panel.child(
                button("keyboard", "Input language", Keyboard, x, width - x)
                    .child(label(code, 11., 550., t.fg)),
            );
        }
        Widget::Clock => {
            let (time, date) = s.prefs.taskbar.clock.lines(s.shell.clock, r.seconds);
            let stacked = date.is_some();
            let line = |value: String, font, weight| {
                let mut font = style(font, weight);
                if stacked && size == TaskbarSize::Compact {
                    font = font.lh(13.);
                }
                text(value).font(font).color(t.fg)
            };
            let mut clock = col()
                .center()
                .child(line(time, time_font(size, stacked), 550.));
            if let Some(date) = date {
                clock = clock.child(line(date, 11., 450.))
            }
            return panel.child(
                button("calendar", "Clock and calendar", Calendar, 0., width)
                    .child(clock)
                    .on_secondary_press(move |s: &mut State, _, tx| {
                        s.show_surface(
                            id,
                            "clock-options".into(),
                            left + width / 2.,
                            Surface::Menu,
                            tx,
                        )
                    }),
            );
        }
        Widget::QuickStatus => {
            let compact = width < 40.;
            let mut quick = button("quick", "Quick settings", QuickSettings, 0., width);
            if !compact {
                quick = quick.child(glyph(net(c).0, size.pick(15., 14.), t.fg))
            }
            quick = quick.child(glyph(volume(c), size.pick(16., 15.), t.fg));
            if !compact && c.battery.is_some() {
                quick = quick.child(battery(c, t, size))
            }
            return panel.child(quick);
        }
        Widget::Notifications => {}
        _ => unreachable!(),
    }
    let mut bell = button("notifications", "Notifications", Notifications, 0., width).child(glyph(
        if r.dnd { '\u{e708}' } else { '\u{ea8f}' },
        size.pick(17., 15.),
        t.fg,
    ));
    let count = if s.prefs.taskbar.notifications_native && s.split_start() {
        r.toast_count()
    } else {
        s.notices().len()
    };
    let n = r.badge(count);
    if n > 0 {
        let badge = size.pick(16., 14.) * s.shell.motion.badge_scale();
        let (badge_fill, badge_ink) = super::notification_badge_palette(s);
        bell = bell.child(
            row()
                .key("notifications-badge")
                .absolute(width - badge, 1.)
                .size(badge, badge)
                .center()
                .radius(8.)
                .fill(badge_fill)
                .child(label(n.to_string(), size.pick(10., 9.), 650., badge_ink)),
        )
    }
    panel.child(bell)
}
pub(super) fn panel(s: &State, t: Theme, p: &Popup, base: El, height: f32) -> El {
    match p.kind {
        Overflow => overflow(s, t, p, base, height),
        QuickSettings => quick(s, t, p, base),
        Calendar => calendar(s, t, p.monitor, base),
        Notifications => notifications(s, t, base, height),
        Keyboard => keyboard(s, t, base, height),
        _ => base,
    }
}
pub(super) fn overflow_height(count: usize) -> f32 {
    64. + 46. * count.div_ceil(4).clamp(1, 6) as f32
}
fn tray_symbol(name: &str) -> (char, u32) {
    let name = name.to_lowercase();
    for (word, ch, color) in [
        ("windows update", '\u{e895}', 0x1374d6),
        ("microphone", '\u{e720}', 0x106abe),
        ("onedrive", '\u{e753}', 0x0078d4),
        ("secur", '\u{ea18}', 0x1175dc),
        ("bluetooth", '\u{e702}', 0x2165dd),
        ("teams", '\u{e716}', 0x6554c0),
        ("sound", '\u{e767}', 0x535353),
        ("power", '\u{e945}', 0x11855a),
        ("sync", '\u{e895}', 0x058692),
        ("display", '\u{e7f4}', 0x525252),
        ("headphone", '\u{e7f6}', 0x565656),
        ("outlook", '\u{e715}', 0x0078d4),
        ("mail", '\u{e715}', 0x0078d4),
        ("camera", '\u{e722}', 0xc54d80),
        ("location", '\u{e707}', 0x326abd),
    ] {
        if name.contains(word) {
            return (ch, color);
        }
    }
    ('\0', 0x686868)
}
fn tray_art(item: &TrayItem, size: f32) -> El {
    if let Some(icon) = &item.icon {
        return el().size(size, size).pixels(icon);
    }
    let (ch, color) = tray_symbol(&item.label);
    let badge = if ch == '\0' {
        label(
            item.label
                .chars()
                .take(1)
                .collect::<String>()
                .to_uppercase(),
            size * 0.58,
            600.,
            WHITE,
        )
    } else {
        glyph(ch, size * 0.65, WHITE)
    };
    row()
        .size(size, size)
        .center()
        .radius(size * 0.26)
        .fill(rgb(color))
        .child(badge)
}
fn move_tray(s: &mut State, key: &str, pin: bool) {
    s.shell.dismiss();
    s.prefs.taskbar.set_promoted(key, pin);
    s.save();
}
fn tray_button(
    s: &State,
    item: &TrayItem,
    t: Theme,
    id: u64,
    center: f32,
    slot_x: Option<f32>,
    bottom: f32,
) -> El {
    let mode = s.prefs.taskbar.size;
    let (a, b, key) = (item.key.clone(), item.key.clone(), item.key.clone());
    let (chevron_w, pitch) = tray_metrics(mode);
    let pin = slot_x.is_none();
    let (w, h, size) = if pin {
        (46., 44., 24.)
    } else {
        (pitch, mode.metrics().pill_h - 8., mode.pick(18., 15.))
    };
    let mut button = tip(
        s,
        btn(format!("tray-{key}"), &item.label, t)
            .size(w, h)
            .min_w(w)
            .radius(6.)
            .child(tray_art(item, size)),
        &item.label,
    )
    .on_press(move |s: &mut State| {
        s.shell.hide_start();
        s.shell.dismiss();
        s.shell.right.activate(&a)
    })
    .on_secondary_press(move |s: &mut State, pos, tx| {
        s.show_surface(
            id,
            format!("tray:{b}"),
            if pin { center } else { pos.x },
            Menu,
            tx,
        )
    })
    .on_drag(move |s: &mut State, d, tx| {
        if d.cancelled() || d.phase == rune::Phase::Down || s.live.locked {
            s.shell.right.tray_drop = None;
            return;
        }
        let target = if let Some(x) = slot_x {
            d.dy < -16. && d.y < 0.
                || s.over_chevron(
                    id,
                    center - x - pitch / 2.,
                    chevron_w,
                    (0. ..chevron_w).contains(&(x + d.x)) && (-4. ..h + 4.).contains(&d.y),
                )
        } else {
            d.dy > 5. && s.past_overflow_bottom(d.y >= bottom)
        };
        if d.phase == rune::Phase::Up {
            s.shell.right.tray_drop = None;
            if target {
                move_tray(s, &key, pin)
            }
        } else {
            s.shell.right.tray_drop = target.then_some((id, pin));
        }
        tx.instant();
    });
    if item.urgent {
        button = button.child(
            el().size(7., 7.)
                .absolute((w + size) / 2. - 5., (h + size) / 2. - 5.)
                .radius(3.5)
                .border(1., t.bg)
                .fill(t.accent)
                .inert(),
        );
    }
    button
}
pub(super) fn tray_menu(s: &State, t: Theme, p: &Popup, base: El, key: &str) -> El {
    let pin = !s
        .shell
        .right
        .tray
        .iter()
        .any(|i| i.key == key && i.promoted(&s.prefs.taskbar));
    let (id, center) = (p.monitor, p.center);
    let (open, change) = (key.to_owned(), key.to_owned());
    let line = |name: &'static str, ch, y| {
        btn(format!("tray-action-{name}"), name, t)
            .role("menuitem")
            .size(236., 34.)
            .radius(6.)
            .absolute(6., y)
            .child(glyph(ch, 14., t.fg).absolute(11., 9.))
            .child(label(name, 13., 500., t.fg).absolute(38., 7.))
    };
    base.child(line("Open", '\u{e8a7}', 6.).on_press(move |s: &mut State| {
        s.shell.dismiss();
        s.shell.right.activate(&open)
    }))
    .child(
        line(
            if pin {
                "Pin to taskbar"
            } else {
                "Move to hidden icons"
            },
            if pin { '\u{e718}' } else { '\u{e77a}' },
            41.,
        )
        .on_press(move |s: &mut State| move_tray(s, &change, pin)),
    )
    .child(
        line("Open Windows tray", '\u{e8a7}', 76.)
            .on_press(move |s: &mut State, tx: &mut Tx| s.windows_tray(id, center, tx)),
    )
}
fn overflow(s: &State, t: Theme, p: &Popup, base: El, h: f32) -> El {
    let (id, center) = (p.monitor, p.center);
    let hidden: Vec<_> = s
        .shell
        .right
        .tray
        .iter()
        .filter(|i| !i.promoted(&s.prefs.taskbar))
        .collect();
    let mut grid = col()
        .size(200., h - 64.)
        .absolute(12., 9.)
        .scroll(ScrollSpec::default());
    if hidden.is_empty() {
        grid = grid.child(row().size(196., 46.).center().child(label(
            "No hidden tray icons",
            13.,
            480.,
            t.muted,
        )));
    }
    for (row_index, chunk) in hidden.chunks(4).enumerate() {
        let mut line = row().size(200., 46.).min_h(46.).center_y().gap(4.);
        for item in chunk {
            line = line.child(tray_button(
                s,
                item,
                t,
                id,
                center,
                None,
                h - 10. - 46. * row_index as f32,
            ));
        }
        grid = grid.child(line)
    }
    let ready = s.shell.right.tray_drop == Some((id, true));
    let ink = if ready { t.accent } else { t.muted };
    let mut panel = base
        .child(grid)
        .child(
            el().absolute(12., h - 46.)
                .size(196., 1.)
                .fill(t.muted.alpha(0.2)),
        )
        .child(
            btn("windows-tray", "Open Windows tray", t)
                .size(104., 32.)
                .absolute(109., h - 39.)
                .radius(6.)
                .gap(5.)
                .child(label("Windows tray", 12., 550., t.accent))
                .child(glyph('\u{e8a7}', 11., t.accent))
                .on_press(move |s: &mut State, tx: &mut Tx| s.windows_tray(id, center, tx)),
        );
    if !hidden.is_empty() {
        let mut hint = row()
            .absolute(7., h - 39.)
            .size(102., 32.)
            .center()
            .gap(4.)
            .radius(6.);
        if ready {
            hint = hint.fill(t.accent.alpha(0.14));
        }
        panel = panel.child(hint.child(glyph('\u{e74b}', 11., ink)).child(label(
            if ready {
                "Pin to taskbar"
            } else {
                "Drag to pin"
            },
            11.,
            550.,
            ink,
        )));
    }
    panel
}
fn keyboard(s: &State, t: Theme, mut base: El, h: f32) -> El {
    base = base
        .child(label("Keyboard layout", 15., 620., t.fg).absolute(18., 15.))
        .child(label("+", 12., 500., t.muted).absolute(251., 17.));
    let mut win = el().size(11., 11.).label("Windows");
    for i in 0..4 {
        win = win.child(
            el().absolute((i % 2) as f32 * 6., (i / 2) as f32 * 6.)
                .size(5., 5.)
                .fill(t.fg),
        )
    }
    for (x, w, content) in [
        (218., 26., win),
        (266., 54., label("Space", 12., 500., t.fg)),
    ] {
        base = base.child(
            row()
                .absolute(x, 13.)
                .size(w, 24.)
                .radius(5.)
                .center()
                .fill(t.field.alpha(0.65))
                .border(1. / t.scale, t.muted.alpha(0.24))
                .child(content),
        );
    }
    let mut list = col().size(320., h - 104.).scroll(ScrollSpec::default());
    for (i, item) in s.shell.right.controls.layouts.iter().enumerate() {
        let key = item.id.clone();
        let (code, language, layout) = item.metadata();
        let mut b = btn(format!("choice-{i}"), item.name.replace('\n', " "), t)
            .size(320., 56.)
            .min_h(56.)
            .radius(6.)
            .child(label(code, 13., 550., t.fg).absolute(16., 19.))
            .child(
                label(language, 14., 500., t.fg)
                    .absolute(64., 7.)
                    .w(244.)
                    .truncate(),
            )
            .child(
                label(layout, 12., 400., t.muted)
                    .absolute(64., 29.)
                    .w(244.)
                    .truncate(),
            )
            .on_press(move |s: &mut State| {
                s.shell.right.choose(true, &key);
                s.shell.dismiss()
            });
        if item.selected {
            b = b.fill(t.fg.alpha(0.065)).child(
                el().absolute(0., 18.)
                    .size(3., 20.)
                    .radius(1.5)
                    .fill(rgb(s.system_accent)),
            );
        }
        list = list.child(b);
    }
    base.child(list.absolute(8., 50.))
        .child(
            el().size(336., 1. / t.scale)
                .absolute(0., h - 48.)
                .fill(t.muted.alpha(0.22)),
        )
        .child(
            btn("typing-settings", "More keyboard settings", t)
                .size(320., 36.)
                .absolute(8., h - 42.)
                .radius(5.)
                .child(label("More keyboard settings", 13., 500., t.accent).absolute(10., 9.))
                .on_press(|s: &mut State| {
                    s.shell.dismiss();
                    s.shell.right.settings(5)
                }),
        )
}
fn choices(s: &State, t: Theme) -> El {
    let (items, w, h) = (&s.shell.right.controls.outputs, 312., 188.);
    let mut list = col().size(w, h).scroll(ScrollSpec::default()).gap(4.);
    for (i, item) in items.iter().enumerate() {
        let key = item.id.clone();
        let name = item.name.replace('\n', "   ");
        let mut b = btn(format!("choice-{i}"), &name, t)
            .size(w, 42.)
            .min_h(42.)
            .radius(6.)
            .child(glyph('\u{e767}', 16., t.fg).absolute(12., 11.))
            .child(
                label(&name, 13., 500., t.fg)
                    .w(w - 74.)
                    .truncate()
                    .absolute(39., 12.),
            )
            .on_press(move |s: &mut State| {
                s.shell.right.choose(false, &key);
            });
        if item.selected {
            b = b
                .fill(t.hover)
                .child(glyph('\u{e73e}', 14., t.accent).absolute(w - 26., 12.))
        }
        list = list.child(b)
    }
    if items.is_empty() {
        list = list.child(label("No devices available", 13., 450., t.muted))
    }
    list
}
fn slider(s: &State, t: Theme, light: bool, y: f32) -> El {
    let c = &s.shell.right.controls;
    let (key, title, value, icon) = if light {
        (
            "brightness",
            "Brightness",
            s.shell.right.brightness,
            '\u{e706}',
        )
    } else {
        ("volume", "Volume", c.volume, volume(c))
    };
    let x = 190. * value.unwrap_or(0) as f32 / 100.;
    let ink = if value.is_some() {
        rgb(s.system_accent)
    } else {
        t.muted.alpha(0.35)
    };
    let track = el()
        .size(210., 36.)
        .absolute(38., 0.)
        .key(key)
        .label(title)
        .role("slider")
        .disabled(value.is_none())
        .child(
            el().absolute(10., 16.)
                .size(190., 4.)
                .radius(2.)
                .fill(t.fg.alpha(0.34))
                .inert(),
        )
        .child(
            el().absolute(10., 16.)
                .size(x, 4.)
                .radius(2.)
                .fill(ink)
                .inert(),
        )
        .child(
            el().absolute(x, 8.)
                .size(20., 20.)
                .radius(10.)
                .fill(ink)
                .border(4., t.field)
                .shadow(1., 3., Color::BLACK.alpha(0.24))
                .inert(),
        )
        .on_drag(move |s: &mut State, d, tx| {
            if !d.cancelled() {
                let percent = ((d.x - 10.) / 1.9).round() as i32;
                if light {
                    s.shell.right.light(percent)
                } else {
                    s.shell.right.volume(percent)
                }
                tx.instant();
            }
        });
    let mut symbol = btn(
        if light { "sun" } else { "mute" },
        if light { "Brightness" } else { "Toggle mute" },
        t,
    )
    .radius(6.)
    .size(34., 36.)
    .absolute(0., 0.)
    .child(glyph(
        icon,
        17.,
        if value.is_some() { t.fg } else { t.muted },
    ));
    if !light {
        symbol = symbol.on_press(|s: &mut State| s.shell.right.mute())
    } else {
        symbol = symbol.disabled(true)
    }
    let mut line = el()
        .size(316., 36.)
        .absolute(16., y)
        .child(symbol)
        .child(track)
        .child(
            label(
                value.map_or("—".into(), |v| format!("{v}%")),
                12.,
                550.,
                t.muted,
            )
            .absolute(252., 10.),
        );
    if !light && !s.shell.right.picker {
        line = line.child(
            btn("output", "Sound output", t)
                .size(30., 34.)
                .radius(6.)
                .absolute(289., 1.)
                .child(glyph('\u{e76c}', 12., t.fg))
                .on_press(|s: &mut State| s.shell.right.picker = true),
        )
    }
    line
}
fn quick(s: &State, t: Theme, p: &Popup, mut base: El) -> El {
    let r = &s.shell.right;
    let c = &r.controls;
    let accent = rgb(s.system_accent);
    let monitor = p.monitor;
    let center = p.center;
    if r.picker {
        return base
            .child(
                btn("output-back", "Back", t)
                    .size(32., 32.)
                    .radius(6.)
                    .absolute(12., 12.)
                    .child(glyph('\u{e72b}', 15., t.fg))
                    .on_press(|s: &mut State| s.shell.right.picker = false),
            )
            .child(label("Sound output", 17., 640., t.fg).absolute(54., 16.))
            .child(choices(s, t).absolute(18., 60.))
            .child(slider(s, t, false, 258.))
            .child(
                btn("sound-settings", "Sound settings", t)
                    .size(312., 40.)
                    .radius(7.)
                    .absolute(18., 314.)
                    .fill(t.hover)
                    .child(label("Sound settings", 13., 550., t.accent))
                    .on_press(|s: &mut State| s.shell.right.settings(4)),
            );
    }
    let on = |v| if v { "On" } else { "Off" };
    let tiles = [
        ("wifi", "Wi-Fi", net(c).0, c.network == 2, net(c).1),
        (
            "bluetooth",
            "Bluetooth",
            '\u{e702}',
            c.bluetooth == Some(true),
            c.bluetooth.map_or("Unavailable", on),
        ),
        ("dnd", "Do not disturb", '\u{e708}', r.dnd, on(r.dnd)),
        (
            "dark",
            "Dark mode",
            '\u{e793}',
            s.prefs.dark,
            on(s.prefs.dark),
        ),
        (
            "power",
            "Power",
            '\u{e945}',
            c.saver,
            if c.saver {
                "Saver on"
            } else if c.charging {
                "Charging"
            } else if c.battery.is_some() {
                "On battery"
            } else {
                "Plugged in"
            },
        ),
        ("task-settings", "Taskbar", '\u{e713}', false, "Settings"),
    ];
    for (i, (key, title, icon, active, status)) in tiles.into_iter().enumerate() {
        let fill = if active { accent } else { t.field.alpha(0.74) };
        let tile = btn(key, title, t)
            .absolute(16. + 107. * (i % 3) as f32, 16. + 89. * (i / 3) as f32)
            .size(102., 82.)
            .radius(8.)
            .child(
                row()
                    .absolute(1., 0.)
                    .size(100., 42.)
                    .radius(7.)
                    .fill(fill)
                    .border(1., t.fg.alpha(0.09))
                    .center()
                    .child(glyph(icon, 18., if active { WHITE } else { t.fg })),
            )
            .child(
                row()
                    .absolute(0., 45.)
                    .size(102., 18.)
                    .center()
                    .child(label(title, 12., 570., t.fg)),
            )
            .child(
                row()
                    .absolute(0., 62.)
                    .size(102., 16.)
                    .center()
                    .child(label(status, 11., 430., t.muted)),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| match key {
                "dnd" => s.shell.right.dnd = !s.shell.right.dnd,
                "dark" => {
                    s.prefs.dark = !s.prefs.dark;
                    s.save()
                }
                "task-settings" => s.show_surface(monitor, String::new(), center, Settings, tx),
                _ => s.shell.right.settings(match key {
                    "wifi" => 1,
                    "bluetooth" => 2,
                    _ => 3,
                }),
            });
        base = base.child(tile)
    }
    let mut footer = el()
        .absolute(1., 312.)
        .size(346., 57.)
        .radius(12.)
        .fill(t.fg.alpha(0.045))
        .child(
            btn("settings-gear", "Windows Settings", t)
                .size(38., 38.)
                .radius(6.)
                .absolute(294., 9.)
                .child(glyph('\u{e713}', 17., t.fg))
                .on_press(|s: &mut State| s.shell.right.settings(0)),
        );
    if let Some(percent) = c.battery {
        let time = if c.charging {
            "Charging".into()
        } else {
            c.minutes.map_or(String::new(), |m| {
                format!("{}h {:02}m remaining", m / 60, m % 60)
            })
        };
        footer = footer.child(
            row()
                .size(260., 32.)
                .absolute(18., 12.)
                .center_y()
                .gap(9.)
                .child(battery(c, t, TaskbarSize::Normal))
                .child(label(format!("{percent}%"), 13., 600., t.fg))
                .child(label(time, 12., 430., t.muted)),
        )
    }
    base.child(slider(s, t, true, 202.))
        .child(slider(s, t, false, 257.))
        .child(footer)
}

fn calendar(s: &State, t: Theme, monitor: u64, mut base: El) -> El {
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let week = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    let today = s.today();
    let sel = s.shell.right.selected.unwrap_or(today);
    let accent = rgb(s.system_accent);
    let events = s.agenda();
    let [h, m, ..] = s.shell.clock;
    base = base
        .child(
            label(
                format!("{h:02}:{m:02}:{:02}", s.shell.right.seconds),
                25.,
                590.,
                t.fg,
            )
            .absolute(19., 9.),
        )
        .child(
            label(
                format!(
                    "{}, {} {}, {}",
                    week[today.weekday()],
                    months[today.1 as usize - 1],
                    today.2,
                    today.0
                ),
                12.5,
                500.,
                t.accent,
            )
            .absolute(20., 44.),
        )
        .child(el().absolute(1., 72.).size(334., 1.).fill(t.fg.alpha(0.09)))
        .child(
            label(
                format!("{} {}", months[sel.1 as usize - 1], sel.0),
                15.,
                620.,
                t.fg,
            )
            .absolute(20., 82.),
        );
    base = base.child(
        fluent(t, "today", "Today")
            .size(64., 28.)
            .absolute(251., 22.)
            .child(label("Today", 12., 550., t.accent))
            .on_press(|s: &mut State| s.shell.right.selected = None),
    );
    for (offset, x, key, name, icon) in [
        (-1, 246., "prev-month", "Previous month", '\u{e70e}'),
        (1, 284., "next-month", "Next month", '\u{e70d}'),
    ] {
        let next = sel.month(offset);
        base = base.child(
            fluent(t, key, name)
                .absolute(x, 78.)
                .size(32., 28.)
                .disabled(!(2..=9998).contains(&next.0))
                .child(glyph(icon, 12., t.fg))
                .on_press(move |s: &mut State| s.shell.right.selected = Some(next)),
        )
    }
    for (i, d) in week.iter().enumerate() {
        base = base.child(
            row()
                .absolute(14. + 44. * i as f32, 109.)
                .size(44., 20.)
                .center()
                .child(label(&d[..2], 11., 550., t.muted)),
        )
    }
    for (i, date) in sel.grid().into_iter().enumerate() {
        let now = date == today;
        let color = if now {
            WHITE
        } else if date.1 != sel.1 {
            t.muted.alpha(0.6)
        } else {
            t.fg
        };
        let mut b = btn(
            format!("day-{}-{}-{}", date.0, date.1, date.2),
            format!("{} {}, {}", months[date.1 as usize - 1], date.2, date.0),
            t,
        )
        .size(28., 28.)
        .radius(14.)
        .absolute(22. + 44. * (i % 7) as f32, 132. + 30. * (i / 7) as f32)
        .child(label(
            date.2.to_string(),
            12.,
            if now { 650. } else { 480. },
            color,
        ))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.shell.right.selected = Some(date);
            tx.scroll_to_instant("agenda", 0., 0.);
        });
        if now {
            b = b.fill(accent).hover_fill(accent)
        } else if date == sel {
            b = b.fill(accent.alpha(0.1)).border(1.5, accent)
        }
        if events
            .as_ref()
            .is_some_and(|v| v.iter().any(|e| e.includes(date)))
        {
            b = b.child(
                el().absolute(12., 22.)
                    .size(4., 4.)
                    .radius(2.)
                    .fill(if now { WHITE } else { accent })
                    .inert(),
            )
        }
        base = base.child(b)
    }
    base = base
        .child(
            el().absolute(1., 319.)
                .size(334., 120.)
                .radius(11.)
                .fill(t.field.alpha(0.42)),
        )
        .child(
            label(
                format!("{} {}  ·  Outlook", months[sel.1 as usize - 1], sel.2),
                13.,
                600.,
                t.fg,
            )
            .absolute(19., 329.),
        );
    let Some(events) = events else {
        if let Some(message) = s.prefs.apps().find_map(|tile| {
            let v = s.live.widget(tile)?;
            if v.provider != "Calendar" {
                return None;
            }
            match v.status {
                adapters::Status::Inactive => Some("Loading calendar…"),
                adapters::Status::Error {
                    message: "Update failed" | "Waiting to retry",
                    ..
                } => Some("Calendar temporarily unavailable"),
                _ => None,
            }
        }) {
            return base.child(label(message, 13., 450., t.muted).absolute(20., 369.));
        }
        return base.child(
            fluent(t, "calendar-setup", "Sign in to Outlook Calendar")
                .size(296., 28.)
                .absolute(20., 363.)
                .child(label("Sign in to Outlook Calendar", 13., 580., t.accent))
                .on_press(move |s: &mut State| s.calendar_setup(monitor)),
        );
    };
    let mut agenda = col()
        .key("agenda")
        .size(302., 74.)
        .absolute(18., 353.)
        .gap(4.)
        .scroll(ScrollSpec::default());
    let mut empty = true;
    for e in events.iter().filter(|e| e.includes(sel)) {
        empty = false;
        agenda = agenda.child(
            row()
                .size(300., 28.)
                .min_h(28.)
                .radius(4.)
                .border(1. / t.scale, t.fg.alpha(0.12))
                .fill(t.field.alpha(0.7))
                .hover_fill(t.hot)
                .center_y()
                .gap(10.)
                .child(el().size(3., 24.).radius(1.5).fill(accent))
                .child(label(&e.time, 12., 500., t.muted).w(86.))
                .child(tip(
                    s,
                    label(&e.title, 13., 550., t.fg).w(188.).truncate(),
                    &e.title,
                )),
        );
    }
    if empty {
        agenda = agenda.child(label("No events for this day", 13., 450., t.muted))
    }
    base.child(agenda)
}

const ROW: f32 = 26.;
const GAP: f32 = 6.;
const BOTTOM: f32 = 14.;
fn wrapped_lines(text: &str, cols: usize, max: usize) -> usize {
    if text.trim().is_empty() {
        return 0;
    }
    let cols = cols.max(1);
    text.lines()
        .map(|l| l.chars().count().max(1).div_ceil(cols))
        .sum::<usize>()
        .clamp(1, max)
}
fn card_metrics(item: &Notice, expanded: bool, left: f32) -> (f32, f32) {
    let phone = matches!(item.id, Source::Phone(_));
    let base = if phone { 115. } else { 95. };
    if !expanded {
        return (base, 51.);
    }
    let avail = (307. - left).max(120.);
    let title_cols = (avail / 7.8).floor() as usize;
    let body_cols = (avail / 6.7).floor() as usize;
    let title_lines = wrapped_lines(&item.title, title_cols, 4).max(1);
    let body_lines = wrapped_lines(&item.body, body_cols, 14);
    let body_y = 29. + title_lines as f32 * 19. + 4.;
    let body_h = body_lines as f32 * 17.;
    let footer = if phone { 30. } else { 14. };
    ((body_y + body_h + footer).clamp(base, 340.), body_y)
}
struct NoticeLayout {
    groups: Vec<Vec<usize>>,
    top: f32,
    content: f32,
}
impl NoticeLayout {
    fn new(items: &[Notice], r: &Right) -> Self {
        let groups = Right::grouped(items);
        let mut content = 0.;
        for group in &groups {
            content += ROW + GAP;
            if group.len() > 1 {
                content += ROW + GAP;
            }
            let expanded = r.expanded.contains(&items[group[0]].app);
            for &i in group.iter().take(if expanded { group.len() } else { 1 }) {
                let left = if matches!(items[i].id, Source::Phone(_)) {
                    56.
                } else {
                    13.
                };
                let (h, _) = card_metrics(&items[i], r.expanded_cards.contains(&items[i].id), left);
                content += h + GAP;
            }
        }
        Self {
            groups,
            top: if r.dnd { 72. } else { 53. },
            content: (content - GAP).max(0.),
        }
    }
    fn height(&self, work: f32) -> f32 {
        (self.top + self.content + BOTTOM).clamp(148., (work - 96.).clamp(148., 540.))
    }
}
pub(super) fn notification_height(s: &State, work: f32) -> f32 {
    NoticeLayout::new(&s.notices(), &s.shell.right).height(work)
}

fn notifications(s: &State, t: Theme, mut base: El, height: f32) -> El {
    let items = s.notices();
    let r = &s.shell.right;
    let dnd = r.dnd;
    let ids = items.iter().map(|n| n.id).collect::<Vec<_>>();
    let mut bell = tip(
        s,
        fluent(t, "notify-dnd", "Do not disturb")
            .size(30., 26.)
            .absolute(s.shell.motion.bell_x(items.is_empty()), 15.)
            .child(glyph(
                if dnd { '\u{e708}' } else { '\u{ea8f}' },
                14.,
                if dnd { WHITE } else { t.fg },
            ))
            .child(label("z", 9., 700., if dnd { WHITE } else { t.fg }).absolute(21., 0.))
            .on_press(|s: &mut State| {
                s.shell.right.dnd = !s.shell.right.dnd;
                s.fit_notifications()
            }),
        "Do not disturb",
    );
    if dnd {
        bell = bell
            .fill(rgb(s.system_accent))
            .hover_fill(rgb(s.system_accent).alpha(0.85));
    }
    base = base
        .child(label("Notifications", 18., 640., t.fg).absolute(17., 15.))
        .child(bell);
    let layout = NoticeLayout::new(&items, r);
    if dnd {
        base = base.child(
            label("Do Not Disturb is on", 12., 550., t.accent)
                .key("notice-dnd-caption")
                .absolute(18., 47.),
        )
    }
    if items.is_empty() {
        return base.child(
            row()
                .size(348., (height - layout.top - BOTTOM).max(0.))
                .absolute(0., layout.top)
                .center()
                .child(label("All caught up", 16., 580., t.muted)),
        );
    }
    base = base.child(
        fluent(t, "clear-all", "Clear all")
            .size(78., 26.)
            .opacity(((224. - s.shell.motion.bell_x(false)) / 8.).clamp(0., 1.))
            .absolute(254., 15.)
            .child(label("Clear all", 12., 520., t.fg))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.shell.right.dismiss(&ids);
                s.shell.right.expanded.clear();
                s.shell.right.expanded_cards.clear();
                s.fit_notifications();
                s.poll_motion(tx);
            }),
    );
    let top = layout.top;
    let h = (height - BOTTOM - top).max(1.);
    let mut list = col()
        .key("notification-list")
        .absolute(12., top)
        .size(NOTICE_WIDTH, h)
        .scroll(ScrollSpec::default())
        .gap(GAP);
    for group in layout.groups {
        let first = group[0];
        let app = &items[first].app;
        let (symbol, color) = tray_symbol(app);
        let phone_icon = s
            .phone
            .card
            .as_ref()
            .and_then(|c| c.recent.iter().find(|item| &item.title == app))
            .map(|item| &item.icon);
        let icon = s
            .apps
            .iter()
            .find(|a| a.source.name.eq_ignore_ascii_case(app))
            .and_then(|a| a.icon.as_ref())
            .map(|i| i.at(20. * t.scale));
        let art = if let Some(im) = icon.as_ref().or(phone_icon) {
            el().size(19., 19.).pixels(im)
        } else {
            row()
                .size(19., 19.)
                .radius(5.)
                .center()
                .fill(rgb(color))
                .child(glyph(
                    if symbol == '\0' { '\u{ea8f}' } else { symbol },
                    12.,
                    WHITE,
                ))
        };
        let group_ids: Vec<Source> = group.iter().map(|&i| items[i].id).collect();
        let (group_dx, group_opacity) = r.group_offset(app);
        let app_hover = app.clone();
        let app_clear = app.clone();
        let ids_clear = group_ids.clone();
        let app_drag = app.clone();
        let ids_drag = group_ids.clone();
        let header = row()
            .key(format!("notice-group-header-{app}"))
            .absolute(group_dx, 0.)
            .size(NOTICE_WIDTH, ROW)
            .opacity(group_opacity)
            .animate_layout()
            .frame_motion(rune::Curve::tween(0.16, rune::Easing::EASE_OUT))
            .center_y()
            .gap(8.)
            .child(el().w(3.))
            .child(art)
            .child(label(app, 12.5, 540., t.fg).w(248.).truncate())
            .child(
                tip(
                    s,
                    btn(
                        format!("dismiss-group-{first}"),
                        format!("Dismiss all from {app}"),
                        t,
                    )
                    .size(26., ROW)
                    .radius(4.)
                    .child(glyph(
                        '\u{e711}',
                        10.5,
                        if r.hover_group.as_deref() == Some(app.as_str()) {
                            t.fg
                        } else {
                            t.muted.alpha(0.55)
                        },
                    )),
                    format!("Dismiss all from {app}"),
                )
                .on_press(move |s: &mut State| {
                    s.shell.right.dismiss(&ids_clear);
                    s.shell.right.expanded.remove(&app_clear);
                    s.fit_notifications()
                }),
            )
            .on_hover_change(move |s: &mut State, on, _| {
                if on {
                    s.shell.right.hover_group = Some(app_hover.clone());
                } else if s.shell.right.hover_group.as_deref() == Some(app_hover.as_str()) {
                    s.shell.right.hover_group = None;
                }
            });
        list = list.child(
            el().key(format!("notice-group-row-{app}"))
                .size(NOTICE_WIDTH, ROW)
                .min_h(ROW)
                .clip_rounded(0.)
                .on_drag(move |s: &mut State, d, tx| {
                    let r = &mut s.shell.right;
                    if !d.cancelled()
                        && let Some(y) = r.drag_group(&app_drag, d.dx, d.dy)
                    {
                        tx.scroll_to_instant("notification-list", 0., y);
                    }
                    if d.cancelled() || d.phase == rune::Phase::Up {
                        r.finish_group_drag(&app_drag, &ids_drag);
                        s.fit_notifications();
                        tx.animated();
                    } else {
                        tx.instant();
                    }
                })
                .child(header),
        );
        let expanded = r.expanded.contains(app);
        for &i in group.iter().take(if expanded { group.len() } else { 1 }) {
            let item = &items[i];
            let id = item.id;
            let phone = matches!(id, Source::Phone(_));
            let stamp = if item.epoch > 0 {
                adapters::graph::local_clock(item.epoch)
            } else {
                item.time.clone()
            };
            let left = if phone && phone_icon.is_some() {
                56.
            } else {
                13.
            };
            let card_expanded = r.expanded_cards.contains(&id);
            let (height, body_y) = card_metrics(item, card_expanded, left);
            let (card_dx, card_opacity) = r.notice_offset(id);
            let (dx, opacity) = if group_dx > 0. {
                (group_dx, group_opacity)
            } else {
                (card_dx, card_opacity)
            };
            let notice_click = item.clone();
            let mut title_el = label(&item.title, 14., 620., t.fg)
                .w(307. - left)
                .absolute(left, 29.);
            title_el = if card_expanded {
                title_el.wrap_anywhere().max_lines(4)
            } else {
                title_el.truncate()
            };
            let mut body_el = label(&item.body, 12.5, 440., t.muted)
                .w(307. - left)
                .max_lines(if card_expanded { 14 } else { 2 })
                .absolute(left, body_y);
            if card_expanded {
                body_el = body_el.wrap_anywhere();
            }
            let expand_label = if card_expanded {
                "Collapse notification"
            } else {
                "Expand notification"
            };
            let mut card = el()
                .key(format!("notice-{id:?}"))
                .absolute(dx, 0.)
                .size(NOTICE_WIDTH, height)
                .opacity(opacity)
                .animate_layout()
                .frame_motion(rune::Curve::tween(0.16, rune::Easing::EASE_OUT))
                .radius(7.)
                .fill(t.field.alpha(0.74))
                .hover_fill(t.hot.alpha(0.65))
                .border(1. / t.scale, t.fg.alpha(0.11))
                .child(
                    label(stamp, 11., 450., t.muted)
                        .w(160.)
                        .truncate()
                        .absolute(13., 8.),
                )
                .child(title_el)
                .child(body_el)
                .on_hover_change(move |s: &mut State, on, _| {
                    if on {
                        s.shell.right.hover = Some(id)
                    } else if s.shell.right.hover == Some(id) {
                        s.shell.right.hover = None
                    }
                });
            if phone {
                if let Some(im) = phone_icon {
                    card = card.child(
                        el().size(32., 32.)
                            .absolute(13., 33.)
                            .clip_rounded(6.)
                            .pixels(im),
                    );
                }
                card = card
                    .child(label("via Phone Link", 11., 450., t.muted).absolute(left, height - 25.))
            }
            card = card
                .child(
                    tip(
                        s,
                        btn(format!("expand-card-{i}"), expand_label, t)
                            .size(26., 26.)
                            .absolute(258., 3.)
                            .radius(4.)
                            .child(glyph(
                                if card_expanded {
                                    '\u{e70e}'
                                } else {
                                    '\u{e70d}'
                                },
                                10.,
                                t.muted,
                            )),
                        expand_label,
                    )
                    .on_press(move |s: &mut State| {
                        s.shell.right.toggle_card(id);
                        s.fit_notifications()
                    }),
                )
                .child(
                    btn(format!("dismiss-{i}"), "Dismiss notification", t)
                        .size(26., 26.)
                        .absolute(287., 3.)
                        .radius(4.)
                        .child(glyph(
                            '\u{e711}',
                            11.,
                            if r.hover == Some(id) {
                                t.fg
                            } else {
                                t.fg.alpha(0.)
                            },
                        ))
                        .on_press(move |s: &mut State| {
                            s.shell.right.dismiss(&[id]);
                            s.fit_notifications()
                        }),
                );
            // Capture on the stationary row. The moving card can leave
            // its clip entirely without changing the drag origin.
            list = list.child(
                el().key(format!("notice-row-{id:?}"))
                    .role("button")
                    .label(format!("{}: {}", item.app, item.title))
                    .size(NOTICE_WIDTH, height)
                    .min_h(height)
                    .clip_rounded(0.)
                    .on_press(move |s: &mut State| {
                        if !s.shell.right.consume_notice_click_suppress() {
                            s.activate_notice(&notice_click);
                        }
                    })
                    .on_drag(move |s: &mut State, d, tx| {
                        let r = &mut s.shell.right;
                        if !d.cancelled()
                            && let Some(y) = r.drag_notice(id, d.dx, d.dy)
                        {
                            tx.scroll_to_instant("notification-list", 0., y);
                        }
                        if d.cancelled() || d.phase == rune::Phase::Up {
                            r.finish_notice_drag(id);
                            s.fit_notifications();
                            tx.animated();
                        } else {
                            tx.instant();
                        }
                    })
                    .child(card),
            );
            if i == first && group.len() > 1 {
                let title = if expanded {
                    "Show less".into()
                } else {
                    format!(
                        "+{} notification{}",
                        group.len() - 1,
                        if group.len() == 2 { "" } else { "s" }
                    )
                };
                let app = app.clone();
                list = list.child(
                    fluent(t, format!("expand-{first}"), &title)
                        .size(138., ROW)
                        .min_h(ROW)
                        .child(label(title, 12., 520., t.fg))
                        .on_press(move |s: &mut State| {
                            s.shell.right.toggle_group(&app);
                            s.fit_notifications()
                        }),
                );
            }
        }
    }
    if layout.content <= h + 0.5 {
        return base.child(r.scrollbar.watch(list));
    }
    base.child(r.scrollbar.watch(list)).child(
        r.scrollbar
            .view(t, "notification-list", h)
            .absolute(333., top),
    )
}

#[test]
fn notification_height_tracks_visible_rows_and_work_area() {
    let mut r = Right::default();
    let mut items = Vec::new();
    let height = |items: &[Notice], r: &Right, work| NoticeLayout::new(items, r).height(work);
    assert_eq!(height(&items, &r, 1080.), 148.);
    r.dnd = true;
    assert_eq!(height(&items, &r, 1080.), 148.);
    r.dnd = false;
    for (i, expected) in [194., 327., 460.].into_iter().enumerate() {
        items.push(Notice {
            id: Source::Toast(i as u32),
            app: i.to_string(),
            aumid: String::new(),
            title: String::new(),
            body: String::new(),
            time: String::new(),
            epoch: 0,
        });
        assert_eq!(height(&items, &r, 1080.), expected);
    }
    items[1].app = "0".into();
    items[2].app = "0".into();
    items[2].id = Source::Phone(5);
    assert_eq!(height(&items, &r, 1080.), 226.);
    r.toggle_group("0");
    assert_eq!(height(&items, &r, 1080.), 448.);
    assert_eq!(height(&items, &r, 500.), 404.);
    items.push(Notice {
        id: Source::Toast(8),
        ..items[0].clone()
    });
    assert_eq!(height(&items, &r, 1080.), 540.);
    r.toggle_group("0");
    assert_eq!(height(&items, &r, 1080.), 226.);
}

#[test]
fn native_and_mirrored_active_states() {
    let mut r = Right::default();
    assert_eq!(chevron(active(&r, None, 1, Overflow)), '\u{e70e}');
    r.native_quick_open = true;
    assert!(active(&r, None, 1, QuickSettings));
    assert!(!active(&r, None, 1, Overflow));
    r.native_overflow_open = true;
    assert_eq!(chevron(active(&r, None, 1, Overflow)), '\u{e70d}');
    r.native_notifications_open = true;
    assert!(active(&r, None, 1, Notifications));
    for kind in [Overflow, QuickSettings, Notifications] {
        let popup = Popup::new(kind, 1, String::new());
        assert!(active(&Right::default(), Some(&popup), 1, kind));
        assert!(!active(&Right::default(), Some(&popup), 2, kind));
    }
}

#[test]
fn notification_badge_uses_shared_configurable_palette_and_hides_when_zero_or_dnd() {
    use crate::taskbar::NotificationBadgeColor;
    let mut s = State::new(Prefs::default(), true);
    s.system_accent = 0x0078d4;
    // Default is Fluent red in both light and dark modes with white text.
    assert_eq!(
        s.prefs.taskbar.notification_badge_color,
        NotificationBadgeColor::Red
    );
    assert_eq!(
        super::notification_badge_palette(&s),
        (rgb(0xc42b1c), WHITE)
    );
    s.prefs.dark = true;
    assert_eq!(
        super::notification_badge_palette(&s),
        (rgb(0xd13438), WHITE)
    );

    // Switching to SystemAccent follows s.system_accent and picks dark text on pale accents.
    s.prefs.taskbar.notification_badge_color = NotificationBadgeColor::SystemAccent;
    assert_eq!(
        super::notification_badge_palette(&s),
        (rgb(0x0078d4), WHITE)
    );
    s.system_accent = 0xffe066;
    assert_eq!(
        super::notification_badge_palette(&s),
        (rgb(0xffe066), rgb(0x111111))
    );

    // Every named preset maintains accessible contrast and uses WHITE ink.
    for color in NotificationBadgeColor::ALL {
        if color == NotificationBadgeColor::SystemAccent {
            continue;
        }
        assert!(!color.use_dark_text(false, 0x0078d4));
        assert!(!color.use_dark_text(true, 0x0078d4));
    }

    // Zero count and DND hide the badge cleanly.
    let mut r = Right::default();
    assert_eq!(r.badge(0), 0);
    assert_eq!(r.badge(25), 25);
    r.dnd = true;
    assert_eq!(r.badge(25), 0);
}
