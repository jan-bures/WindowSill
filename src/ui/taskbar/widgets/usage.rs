use super::*;
use ai_usage::Provider;

const TOP: f32 = 58.;
const GAP: f32 = 8.;
const WIDTH: f32 = 364.;
const PAD: f32 = 14.;

fn grid(p: &Provider) -> bool {
    p.windows.len() == 2
        && p.windows.iter().all(|w| {
            matches!(
                w.name.as_str(),
                "5h Session" | "Weekly" | "Daily" | "Monthly"
            )
        })
}
// Reserve extra baselines even for long, unbroken model identifiers.
fn lines(name: &str) -> Vec<String> {
    let mut result = vec![];
    let mut line = String::new();
    let mut units = 0;
    for c in name.chars() {
        let width = match c {
            'a'..='z' | '0'..='9' if c != 'm' && c != 'w' => 8,
            ' ' | '/' | '-' => 6,
            _ => 14,
        };
        if units + width > 236 {
            result.push(std::mem::take(&mut line));
            units = 0;
        }
        line.push(c);
        units += width;
    }
    result.push(line);
    result
}
fn card_height(p: &Provider) -> f32 {
    if p.windows.is_empty() {
        40.
    } else if grid(p) {
        112.
    } else {
        let rows: f32 = p
            .windows
            .iter()
            .map(|w| 54. + 17. * (lines(&w.name).len() - 1) as f32)
            .sum();
        44. + rows + 4. * p.windows.len().saturating_sub(1) as f32 + 4.
    }
}
pub(in crate::ui::taskbar) fn usage_height(s: &State, work: f32) -> f32 {
    let cards = &s.shell.usage.providers;
    let body =
        cards.iter().map(card_height).sum::<f32>() + GAP * cards.len().saturating_sub(1) as f32;
    (TOP + body.max(58.) + 12.)
        .min(540.)
        .min((work - 96.).max(1.))
}
fn segment(s: &State, t: Theme, names: [&'static str; 2], x: f32, width: f32, style: bool) -> El {
    let selected = if style {
        s.prefs.taskbar.ai_pill_style == AiPillStyle::CompactText
    } else {
        s.prefs.taskbar.ai_usage_show_left
    };
    let mut group = row()
        .size(width, 28.)
        .absolute(x, 15.)
        .radius(6.)
        .fill(t.fg.alpha(0.055))
        .border(1. / t.scale, t.fg.alpha(0.085));
    let w = (width - 6.) / 2.;
    for (i, name) in names.into_iter().enumerate() {
        let second = i == 1;
        let active = selected == second;
        let mut button = btn(format!("usage-{name}"), name, t)
            .size(w, 22.)
            .absolute(3. + i as f32 * w, 3.)
            .radius(4.)
            .child(label(
                name,
                11.5,
                if active { 600. } else { 480. },
                if active { t.fg } else { t.muted },
            ))
            .on_press(move |s: &mut State| {
                if style {
                    s.prefs.taskbar.ai_pill_style = if second {
                        AiPillStyle::CompactText
                    } else {
                        AiPillStyle::Rings
                    };
                } else {
                    s.prefs.taskbar.ai_usage_show_left = second;
                }
                s.save();
            });
        if active {
            button = button
                .fill(t.field)
                .border(1. / t.scale, t.fg.alpha(0.09))
                .shadow(0., 1., Color::BLACK.alpha(0.08));
        }
        group = group.child(button);
    }
    group
}
fn pace_badge(pace: &str, dark: bool) -> Option<(&str, Color, bool)> {
    let p = pace.trim();
    if p.is_empty() || p.eq_ignore_ascii_case("unknown") {
        return None;
    }
    let (text, tint, warn) = match p.to_ascii_lowercase().as_str() {
        "lasts until reset" | "on track" | "on pace" | "ok" => {
            ("On pace", rgb(gauges::color(0, dark)), false)
        }
        "runs out before reset" | "fast" | "fast pace" | "high" => {
            ("Fast pace", rgb(gauges::color(70, dark)), true)
        }
        "exhausted" | "limit reached" => ("Exhausted", rgb(gauges::color(95, dark)), true),
        _ => (p, rgb(if dark { 0xc5c5c5 } else { 0x5d5d5d }), false),
    };
    Some((text, tint, warn))
}
fn card(s: &State, t: Theme, p: &Provider, elapsed: u64) -> El {
    let h = card_height(p);
    let no_data = p.windows.is_empty();
    let stale = s.shell.usage.failed || p.status.eq_ignore_ascii_case("stale");
    let mut card = el()
        .key(format!("usage-card-{}", p.name))
        .size(WIDTH, h)
        .min_h(h)
        .radius(8.)
        .fill(t.field.alpha(if no_data { 0.38 } else { 0.72 }))
        .border(1. / t.scale, t.fg.alpha(0.085))
        .child(gauges::icon(&p.name, None, s.prefs.dark, 18., t.scale).absolute(PAD, 10.))
        .child(label(&p.name, 13.5, 620., if no_data { t.muted } else { t.fg }).absolute(40., 10.));
    if no_data || stale {
        let (status, ink) = if no_data {
            ("No data", t.muted)
        } else {
            ("Stale", rgb(gauges::color(70, s.prefs.dark)))
        };
        card = card.child(
            row()
                .size(56., 20.)
                .absolute(WIDTH - PAD - 56., 9.)
                .center()
                .radius(4.)
                .fill(ink.alpha(0.10))
                .child(label(status, 11., 540., ink)),
        );
    } else {
        card = card
            .child(
                el().size(6., 6.)
                    .absolute(WIDTH - PAD - 6., 16.)
                    .radius(3.)
                    .fill(rgb(gauges::color(0, s.prefs.dark)))
                    .inert(),
            )
            .child(
                el().absolute(PAD, 36.)
                    .size(WIDTH - PAD * 2., 1. / t.scale)
                    .fill(t.fg.alpha(0.065))
                    .inert(),
            );
    }
    let left = s.prefs.taskbar.ai_usage_show_left;
    let mode = if left { "left" } else { "used" };
    let grid = grid(p);
    let inner_w = WIDTH - PAD * 2.;
    let w = if grid { (inner_w - 16.) / 2. } else { inner_w };
    let mut y = 44.;
    for (i, window) in p.windows.iter().enumerate() {
        if !grid && i > 0 {
            card = card.child(
                el().absolute(PAD, y - 5.)
                    .size(inner_w, 1. / t.scale)
                    .fill(t.fg.alpha(0.05))
                    .inert(),
            );
        }
        let x = PAD + if grid { i as f32 * (w + 16.) } else { 0. };
        let pct = window.percent(left);
        let color = rgb(gauges::color(window.used, s.prefs.dark));
        let names = lines(&window.name);
        for (j, name) in names.iter().enumerate() {
            card = card.child(label(name, 12.5, 520., t.fg).absolute(x, y + 1. + 17. * j as f32));
        }
        card = card.child(
            row()
                .size(88., 19.)
                .absolute(x + w - 88., y)
                .items_end()
                .justify_end()
                .gap(3.5)
                .child(label(format!("{pct}%"), 13.5, 650., color))
                .child(label(mode, 11., 460., t.muted).pb(1.)),
        );
        let bar_y = y + 22. + 17. * (names.len() - 1) as f32;
        let mut bar = el()
            .size(w, 4.)
            .absolute(x, bar_y)
            .radius(2.)
            .fill(t.fg.alpha(0.085));
        if pct > 0 {
            bar = bar.child(
                el().size((w * pct as f32 / 100.).max(4.), 4.)
                    .radius(2.)
                    .fill(color),
            );
        }
        let reset = window.reset(elapsed);
        let (first, second) = if grid {
            reset.split_once(" · ").unwrap_or((&reset, ""))
        } else {
            (reset.as_str(), "")
        };
        let pace = pace_badge(&window.pace, s.prefs.dark);
        let badge_w = if grid { 62. } else { 68. };
        let reset_w = if !grid && pace.is_some() {
            (w - 15. - badge_w - 8.).max(60.)
        } else {
            (w - 15.).max(60.)
        };
        card = card
            .child(bar)
            .child(glyph('\u{e823}', 10.5, t.muted.alpha(0.85)).absolute(x, bar_y + 10.))
            .child(
                label(first, 11., 440., t.muted)
                    .w(reset_w)
                    .truncate()
                    .absolute(x + 15., bar_y + 8.),
            );
        if !second.is_empty() {
            let second_w = if pace.is_some() {
                (w - 15. - badge_w - 6.).max(40.)
            } else {
                (w - 15.).max(40.)
            };
            card = card.child(
                label(second, 11., 440., t.muted)
                    .w(second_w)
                    .truncate()
                    .absolute(x + 15., bar_y + 23.),
            );
        }
        if let Some((text, tint, warn)) = pace {
            let badge_y = bar_y + if grid { 21. } else { 6. };
            if warn {
                card = card.child(
                    row()
                        .size(badge_w, 18.)
                        .absolute(x + w - badge_w, badge_y)
                        .clip_rounded(4.)
                        .center()
                        .fill(tint.alpha(0.12))
                        .child(label(text, 10.5, 580., tint)),
                );
            } else {
                card = card.child(
                    row()
                        .size(badge_w, 18.)
                        .absolute(x + w - badge_w, badge_y)
                        .center_y()
                        .justify_end()
                        .child(label(text, 11., 460., t.muted)),
                );
            }
        }
        if !grid {
            y = bar_y + 36.;
        }
    }
    card
}
pub(super) fn usage(s: &State, t: Theme, mut panel: El, height: f32) -> El {
    let u = &s.shell.usage;
    let stamp = if u.loading {
        "Refreshing…".into()
    } else if u.failed {
        "Refresh failed".into()
    } else if let Some(time) = &u.updated {
        format!("Updated {time}")
    } else {
        "No readings".into()
    };
    panel = panel
        .child(
            label("AI Usage", 15.5, 620., t.fg)
                .role("heading")
                .absolute(16., 11.),
        )
        .child(label(stamp, 11., 450., t.muted).absolute(16., 32.))
        .child(segment(s, t, ["Used", "Left"], 164., 90., false))
        .child(segment(s, t, ["Rings", "%"], 260., 86., true))
        .child(
            fluent(t, "usage-refresh", "Refresh")
                .help("Refresh usage")
                .size(28., 28.)
                .radius(6.)
                .absolute(352., 15.)
                .disabled(u.loading)
                .child(glyph('\u{e72c}', 13., t.fg))
                .on_press(|s: &mut State| s.shell.usage.refresh()),
        );
    if u.providers.is_empty() {
        return panel.child(
            label(
                if u.loading {
                    "Reading usage…"
                } else {
                    "No provider data available"
                },
                13.,
                480.,
                t.muted,
            )
            .absolute(16., 72.),
        );
    }
    let h = (height - TOP - 12.).max(1.);
    let mut list = col()
        .key("usage-list")
        .size(WIDTH, h)
        .absolute(16., TOP)
        .scroll(ScrollSpec::default())
        .gap(GAP);

    for p in &u.providers {
        list = list.child(card(s, t, p, u.elapsed(p)));
    }
    let overlay = &s.shell.right.scrollbar;
    panel
        .child(overlay.watch(list))
        .child(overlay.view(t, "usage-list", h).absolute(384., TOP))
}

#[test]
fn usage_layout_keeps_models_stacked_and_respects_work_area() {
    let mut s = State::new(Prefs::default(), true);
    let providers = &s.shell.usage.providers;
    assert!(grid(&providers[0]));
    assert!(!grid(&providers[1]));
    assert_eq!(card_height(providers.last().unwrap()), 40.);
    assert_eq!(usage_height(&s, 1080.), 540.);
    assert_eq!(usage_height(&s, 500.), 404.);
    s.shell.usage.providers.truncate(1);
    assert_eq!(usage_height(&s, 1080.), TOP + 112. + 12.);
    s.shell.usage.providers.clear();
    assert_eq!(usage_height(&s, 1080.), TOP + 58. + 12.);
    let name = "Gemini 3 Pro / very-long-model-identifier".repeat(4);
    assert!(lines(&name).len() > 1);
    assert_eq!(lines(&name).concat(), name);
}
