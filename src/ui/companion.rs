use super::*;
use phone_card::{Link, PhoneCard};

pub(super) fn phone(s: &State, t: Theme, w: f32, h: f32) -> El {
    let panel = if let Some(c) = &s.phone.card {
        published(c, s, t, w, h)
    } else {
        fallback(s, t, w, h)
    };
    let bounds = rune::Live::new([0.; 4]);
    panel
        .child(
            el().size(w, 1.)
                .absolute(0., h - 52.)
                .fill(t.fg.alpha(0.10)),
        )
        .child(tip(
            s,
            btn("phone-more", "More phone actions", t)
                .radius(5.)
                .absolute(w - 46., h - 42.)
                .size(32., 32.)
                .child(glyph('\u{e712}', 15., t.fg))
                .drawn_rect_into(&bounds)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    let [x, y, w, _] = bounds.get();
                    s.bottom_menu("Phone Link", x + w - 246., y - 5., tx)
                }),
            "More phone actions",
        ))
}

fn picture(p: &Pixels, side: f32) -> El {
    el().size(side, side)
        .pixels_fit(p, SurfaceFit::Fit)
        .image_filter(rune::ImageFilter::Linear)
        .a11y_hidden()
}
pub(super) fn symbol(icon: &phone_card::Icon, dark: bool, side: f32) -> El {
    if dark
        && icon.is_mono
        && let Some(p) = &icon.dark_icon
    {
        return picture(p, side);
    }
    let pict = picture(&icon.pixels, side);
    if dark && icon.needs_backing {
        // Keep a colored unread dot intact and give its black outline contrast.
        return el()
            .size(side, side)
            .child(
                el().size(side + 6., side + 6.)
                    .absolute(-3., -3.)
                    .radius(5.)
                    .fill(WHITE.alpha(0.82)),
            )
            .child(pict);
    }
    pict
}
fn published(c: &PhoneCard, s: &State, t: Theme, w: f32, h: f32) -> El {
    let dark = s.prefs.dark;
    let compact = h < 570.;
    let top = if compact { 6. } else { 18. };
    let mut hero = btn("phone-preview", &c.device_title, t)
        .disabled(c.hero_url.is_none())
        .size(74., 80.)
        .absolute(((w - 74.) / 2.).round(), top)
        .radius(9.)
        .on_press(|s: &mut State| s.open_phone(Link::Hero));
    if let Some(hero_tip) = &c.hero_tooltip {
        hero = tip(s, hero, hero_tip);
    }
    let mut stack = el()
        .size(50., 64.)
        .clip_rounded(7.)
        .shadow(3., 9., Color::BLACK.alpha(0.23));
    for layer in &c.hero_images {
        stack = stack.child(
            el().absolute(0., 0.)
                .size(50., 64.)
                .pixels_fit(layer, SurfaceFit::Fill)
                .image_filter(rune::ImageFilter::Linear)
                .a11y_hidden(),
        );
    }
    let title = row()
        .key("phone-name")
        .size(w - 28., 26.)
        .center()
        .absolute(14., top + 82.)
        .child(label(&c.device_title, 17., 600., t.fg).min_w(0.).truncate());
    let mut strip = row()
        .key("phone-status")
        .size(w - 28., 28.)
        .center()
        .gap(8.)
        .absolute(14., top + 110.);
    for status in &c.status_items {
        let mut badge = row().center().gap(4.).h(26.);
        if !status.tooltip.is_empty() {
            badge = tip(s, badge.label(&status.tooltip), &status.tooltip);
        }
        if let Some(icon) = &status.icon {
            badge = badge.child(symbol(icon, dark, 18.));
        }
        if let Some(text) = &status.text {
            badge = badge.child(label(text, 13., 500., t.fg).truncate());
        }
        strip = strip.child(badge);
    }
    let start = top + if compact { 142. } else { 154. };
    let inner = w - 28.;
    let mut list = col()
        .key("phone-scroll")
        .absolute(14., start)
        .size(inner, h - start - 56.)
        .scroll(ScrollSpec::default())
        .scroll_margin(4.)
        .gap(2.);
    let step = 36.;
    for (i, a) in c.actions.iter().enumerate() {
        list = list.child(tip(
            s,
            btn(format!("phone-action-{i}"), &a.label, t)
                .size(inner, step)
                .min_h(step)
                .radius(6.)
                .child(symbol(&a.icon, dark, 15.).absolute(12., (step - 15.) / 2.))
                .child(
                    label(&a.label, 13., 400., t.fg)
                        .w(inner - 60.)
                        .truncate()
                        .absolute(46., ((step - 19.) / 2.).round()),
                )
                .on_press(move |s: &mut State| s.open_phone(Link::Action(i))),
            &a.tooltip,
        ));
    }
    if let Some(heading) = &c.recent_heading {
        list = list.child(
            el().size(inner, 42.).min_h(42.).child(
                label(heading, 15., 600., t.fg)
                    .role("heading")
                    .w(inner - 24.)
                    .truncate()
                    .absolute(12., 15.),
            ),
        );
    }
    for (i, r) in c.recent.iter().enumerate() {
        let mut item = btn(
            format!("phone-recent-{i}"),
            format!("{} {}", r.title, r.subtitle),
            t,
        )
        .size(inner, 48.)
        .min_h(48.)
        .radius(7.)
        .child(picture(&r.icon, 30.).clip_rounded(7.).absolute(9., 9.))
        .child(
            label(&r.title, 13., 500., t.fg)
                .w(inner - 66.)
                .truncate()
                .absolute(49., 5.),
        )
        .child(
            label(&r.subtitle, 12., 400., t.muted)
                .w(inner - 66.)
                .truncate()
                .absolute(49., 25.),
        )
        .on_press(move |s: &mut State| s.open_phone(Link::Recent(i)));
        if r.preview.is_some() {
            item = item
                .on_hover_change(move |s: &mut State, on, tx| {
                    if on {
                        s.phone.hover = Some(i)
                    } else if s.phone.hover == Some(i) {
                        s.phone.hover = None
                    }
                    s.sync_phone_tooltip(tx);
                })
                .on_focus_change(move |s: &mut State, on, tx| {
                    if on && tx.focus_visible() {
                        s.phone.focus = Some(i)
                    } else if s.phone.focus == Some(i) {
                        s.phone.focus = None
                    }
                    s.sync_phone_tooltip(tx);
                });
        } else {
            item = tip(s, item, &r.tooltip);
        }
        list = list.child(item);
    }
    material(
        el().key("fold-card").role("region").label("Phone Link"),
        s,
        t,
        w,
        h,
    )
    .size(w, h)
    .child(hero.child(stack))
    .child(title)
    .child(strip)
    .child(list)
}

pub(super) fn preview_card(s: &State, t: Theme, i: usize) -> Option<El> {
    let p = s.phone.card.as_ref()?.recent.get(i)?.preview.as_ref()?;
    let mut card = col()
        .key("phone-notification")
        .role("tooltip")
        .w(316.)
        .padding(16.)
        .gap(8.)
        .radius(8.)
        .clip_rounded(8.)
        .fill(t.field.alpha(if s.acrylic() { 0.86 } else { 0.96 }))
        .border(1. / t.scale, t.fg.alpha(0.14))
        .child(
            label(&p.heading, 15., 600., t.fg)
                .w(282.)
                .wrap_anywhere()
                .max_lines(2),
        )
        .child(
            label(&p.body, 14., 400., t.fg)
                .w(282.)
                .wrap_anywhere()
                .max_lines(12),
        );
    if !p.time.is_empty() || !p.counter.is_empty() {
        card = card
            .child(el().size(282., 1.).fill(t.fg.alpha(0.12)))
            .child(
                row()
                    .w(282.)
                    .center_y()
                    .gap(8.)
                    .child(label(&p.time, 12., 400., t.muted).min_w(0.).truncate())
                    .child(el().grow(1.))
                    .child(label(&p.counter, 12., 400., t.muted).min_w(0.).truncate()),
            );
    }
    Some(card)
}
pub(super) fn preview(s: &State, t: Theme) -> Option<El> {
    let i = s.phone.hover.or(s.phone.focus)?;
    Some(
        preview_card(s, t, i)?
            .anchored(
                format!("phone-recent-{i}"),
                rune::Side::Left,
                rune::Align::Center,
                22.,
            )
            .anchored_round(),
    )
}
fn fallback(s: &State, t: Theme, w: f32, h: f32) -> El {
    let info = s.fold.current();
    let battery = info.and_then(|r| r.battery);
    let bluetooth = info.and_then(|r| r.bluetooth);
    let name = if info.is_some() {
        "Galaxy Z Fold7"
    } else {
        "Mobile device"
    };
    let compact = h < 570.;
    let inner = w - 32.;
    let top = if compact { 10. } else { 32. };
    let ph = if compact { 64. } else { 126. };
    let pw = if compact { 36. } else { 68. };
    let y = top + ph + 9.;
    let bt = match bluetooth {
        Some(true) => "Connected",
        Some(false) => "Disconnected",
        None => "Unavailable",
    };
    let charge = battery.map_or("—".to_string(), |n| format!("{n}%"));
    let battery_icon = battery
        .and_then(|n| char::from_u32(0xe850 + u32::from(n / 10)))
        .unwrap_or('\u{e996}');
    let mut strip = row()
        .key("phone-status")
        .size(inner, 30.)
        .absolute(16., y + 26.)
        .center()
        .gap(6.)
        .child(glyph(
            '\u{e702}',
            15.,
            if bluetooth == Some(true) {
                t.accent
            } else {
                t.muted
            },
        ))
        .child(tip(s, label(bt, 12., 400., t.fg), "Classic Bluetooth"))
        .child(el().size(1., 13.).fill(t.fg.alpha(0.18)))
        .child(glyph(battery_icon, 18., t.fg));
    if info.and_then(|r| r.charging) == Some(true) {
        strip = strip.child(tip(
            s,
            glyph('\u{e945}', 13., t.accent).key("phone-charging"),
            "Charging",
        ));
    }
    strip = strip.child(tip(
        s,
        label(charge, 13., 600., t.fg),
        "Windows CrossDevice battery",
    ));
    let preview = el()
        .key("phone-preview")
        .size(pw, ph)
        .radius(9.)
        .fill(rgb(0x202020))
        .shadow(4., 12., Color::BLACK.alpha(0.25))
        .absolute(((w - pw) / 2.).round(), top)
        .child(
            el().size(pw - 6., ph - 6.)
                .absolute(3., 3.)
                .clip_rounded(7.)
                .pixels_fit(&s.silk, SurfaceFit::Fill),
        )
        .child(
            el().size(4., 4.)
                .radius(2.)
                .absolute(pw / 2. - 2., 5.)
                .fill(Color::BLACK),
        );
    let mut card = material(
        el().key("fold-card").role("region").label("Phone Link"),
        s,
        t,
        w,
        h,
    )
    .size(w, h)
    .child(preview)
    .child(
        row()
            .key("phone-name")
            .absolute(0., y)
            .size(w, 25.)
            .center()
            .child(label(name, 17., 600., t.fg)),
    )
    .child(strip);
    let start = y + if compact { 61. } else { 76. };
    let step = 38.;
    for (i, (key, name, ch, action, help)) in [
        (
            "messages",
            "Messages",
            '\u{e8bd}',
            0,
            "Open Phone Link for messages",
        ),
        ("calls", "Calls", '\u{e717}', 0, "Open Phone Link for calls"),
        (
            "photos",
            "Photos",
            '\u{eb9f}',
            1,
            "Open mobile files or Phone Link",
        ),
        (
            "share",
            "Send files",
            '\u{e724}',
            2,
            "Open mobile sharing or Phone Link",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        card = card.child(tip(
            s,
            btn(format!("phone-{key}"), name, t)
                .size(w - 28., step - 2.)
                .absolute(14., start + i as f32 * step)
                .radius(5.)
                .child(glyph(ch, 15., t.fg).absolute(13., ((step - 24.) / 2.).round()))
                .child(label(name, 13., 400., t.fg).absolute(46., ((step - 21.) / 2.).round()))
                .child(
                    glyph('\u{e76c}', 11., t.muted).absolute(w - 52., ((step - 15.) / 2.).round()),
                )
                .on_press(move |s: &mut State| s.system(SystemAction::Phone(action))),
            help,
        ));
    }
    card.child(
        label(
            "Recent activity is unavailable. Open Phone Link or refresh from the menu below.",
            12.,
            400.,
            t.muted,
        )
        .absolute(16., h - 109.)
        .w(inner)
        .max_lines(3),
    )
}
pub(super) fn footer(s: &State, t: Theme, w: f32, h: f32, status: &str) -> El {
    let top = h - 52.;
    let customize = move |s: &mut State, p: rune::PointerPress, tx: &mut Tx| {
        s.bottom_menu("Start folders", p.x - 160., top + 16., tx)
    };
    let mut bar = el()
        .key("bottom")
        .size(w, 52.)
        .absolute(0., top)
        .on_secondary_press(customize)
        .child(el().size(w, 1.).fill(t.fg.alpha(0.10)));
    let count = s.prefs.bottom_folders.iter().filter(|&&b| b).count();
    let retry = !s.loading && (s.save_failed || s.prefs.damaged);
    let undo = s.notice.is_some()
        && !s.editor.history.is_empty()
        && s.editor.moving.is_none()
        && !s.editor.renaming;
    let need = if retry || undo {
        90.
    } else if !status.is_empty() {
        55.
    } else {
        0.
    };
    let step = ((w - 83. - need) / (count + 1) as f32)
        .floor()
        .clamp(if w >= 508. { 36. } else { 23. }, 40.);
    let hit = step.min(32.);
    let start = w - 14. - (count + 1) as f32 * step;
    let user_width = (start - 24. - need).clamp(40., 176.);
    let initials: String = s
        .profile
        .0
        .split_whitespace()
        .take(2)
        .filter_map(|s| s.chars().next())
        .collect();
    let avatar = el()
        .size(28., 28.)
        .radius(14.)
        .clip_rounded(14.)
        .center()
        .fill(t.accent.alpha(0.15));
    let avatar = if let Some(px) = &s.profile.1 {
        avatar.pixels(px)
    } else {
        avatar.child(label(initials, 13., 600., t.accent))
    };
    let mut account = btn("account", &s.profile.0, t)
        .size(user_width, 40.)
        .radius(5.)
        .absolute(14., 6.)
        .on_secondary_press(customize)
        .on_press(move |s: &mut State, tx: &mut Tx| s.bottom_menu("Account", 30., top + 18., tx))
        .child(avatar.absolute(5., 6.));
    if user_width > 95. {
        account = account.child(
            label(&s.profile.0, 13., 400., t.fg)
                .w(user_width - 53.)
                .truncate()
                .absolute(47., 12.),
        )
    }
    bar = bar.child(account);
    let mut x = start;
    for i in [1, 2, 3, 4, 5, 6, 7, 8, 0] {
        let (name, ch) = editor::FOLDERS[i];
        if !s.prefs.bottom_folders[i] {
            continue;
        }
        bar = bar.child(tip(
            s,
            btn(format!("bottom-{i}"), name, t)
                .size(hit, 32.)
                .absolute(x, 10.)
                .radius(5.)
                .child(glyph(ch, 15., t.fg))
                .on_secondary_press(customize)
                .on_press(move |s: &mut State| s.system(SystemAction::Folder(i))),
            name,
        ));
        x += step;
    }
    bar = bar.child(tip(
        s,
        btn("power", "Power", t)
            .size(hit, 32.)
            .absolute(x, 10.)
            .radius(5.)
            .child(glyph('\u{e7e8}', 15., t.fg))
            .on_secondary_press(customize)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.bottom_menu("Power", w - 180., top + 18., tx)
            }),
        "Power",
    ));
    let space = start - user_width - 24.;
    if need > 0. && space > 45. {
        let mut pill = row()
            .size(space, 36.)
            .radius(9.)
            .absolute(18. + user_width, 8.)
            .center()
            .gap(4.)
            .fill(t.field.alpha(0.55))
            .on_secondary_press(customize);
        if space > if retry || undo { 120. } else { 45. } {
            pill = pill.child(tip(
                s,
                label(status, 12., 400., t.muted)
                    .role("status")
                    .truncate()
                    .min_w(0.),
                status,
            ))
        }
        if retry {
            pill = pill.child(
                tiles::tool("retry", "Retry", t)
                    .on_secondary_press(customize)
                    .on_press(|s: &mut State| s.save_failed = !s.prefs.retry(&s.apps)),
            )
        } else if undo {
            pill = pill.child(tip(
                s,
                tiles::tool("undo", "Undo", t)
                    .on_secondary_press(customize)
                    .on_press(|s: &mut State, tx: &mut Tx| s.undo(tx)),
                "Undo · Ctrl+Z",
            ))
        }
        bar = bar.child(pill)
    }
    bar
}
