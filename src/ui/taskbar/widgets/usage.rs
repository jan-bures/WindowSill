use super::*;
use ai_usage::Provider;

const TOP: f32 = 48.;
const FOOTER: f32 = 34.;
const GAP: f32 = 6.;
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
// Wrap long model identifiers cleanly at word boundaries using realistic 12px
// glyph widths, falling back to mid-token splits only for unbroken strings.
fn lines(name: &str) -> Vec<String> {
    let char_w = |c: char| -> f32 {
        match c {
            'i' | 'l' | 'I' | '!' | '.' | ',' | ':' | ';' | '|' | '\'' => 3.5,
            ' ' | '(' | ')' | '[' | ']' | '-' | '/' | 't' | 'f' | 'r' | 'j' => 4.5,
            'm' | 'w' | 'M' | 'W' => 10.0,
            'A'..='Z' => 8.2,
            '0'..='9' => 6.6,
            'a'..='z' => 6.2,
            _ => 8.5,
        }
    };
    const MAX_W: f32 = 212.;
    let mut result = vec![];
    let mut line = String::new();
    let mut width = 0f32;
    let mut last_break: Option<usize> = None;
    for c in name.chars() {
        let cw = char_w(c);
        if width + cw > MAX_W && !line.is_empty() {
            if let Some(split) = last_break.filter(|&i| i > 0) {
                let tail = line.split_off(split);
                result.push(std::mem::take(&mut line));
                line = tail;
                width = line.chars().map(char_w).sum();
                last_break = None;
            } else {
                result.push(std::mem::take(&mut line));
                width = 0.;
            }
        }
        line.push(c);
        width += cw;
        if matches!(c, ' ' | '/' | '-') {
            last_break = Some(line.len());
        }
    }
    result.push(line);
    result
}
fn wrap_reason(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let max_chars = 44;
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > max_chars {
            out.push(std::mem::take(&mut cur));
            if out.len() >= 2 {
                break;
            }
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() && out.len() < 2 {
        out.push(cur);
    }
    out
}
fn card_height(p: &Provider) -> f32 {
    if p.windows.is_empty() {
        if let Some(reason) = p.reason.as_deref() {
            let n = wrap_reason(reason).len().max(1);
            42. + 15. * n as f32
        } else {
            40.
        }
    } else if grid(p) {
        104.
    } else {
        let rows: f32 = p
            .windows
            .iter()
            .map(|w| 49. + 16. * (lines(&w.name).len() - 1) as f32)
            .sum();
        38. + rows + 4. * p.windows.len().saturating_sub(1) as f32 + 6.
    }
}
pub(in crate::ui::taskbar) fn usage_height(s: &State, work: f32) -> f32 {
    let cards = &s.shell.usage.providers;
    let body =
        cards.iter().map(card_height).sum::<f32>() + GAP * cards.len().saturating_sub(1) as f32;
    (TOP + body.max(58.) + FOOTER + 8.)
        .min(540.)
        .min((work - 96.).max(1.))
}
fn mode_segment(s: &State, t: Theme, x: f32, y: f32, width: f32, height: f32) -> El {
    let selected = s.prefs.taskbar.ai_usage_show_left;
    let mut group = row()
        .size(width, height)
        .absolute(x, y)
        .radius(4.)
        .fill(t.fg.alpha(0.04))
        .border(1. / t.scale, t.fg.alpha(0.09));
    let w = (width - 4.) / 2.;
    let bh = height - 4.;
    for (i, name) in ["Used", "Left"].into_iter().enumerate() {
        let second = i == 1;
        let active = selected == second;
        let mut button = btn(format!("usage-{name}"), name, t)
            .size(w, bh)
            .absolute(2. + i as f32 * w, 2.)
            .radius(3.)
            .child(label(
                name,
                11.5,
                if active { 600. } else { 400. },
                if active { t.fg } else { t.muted },
            ))
            .on_press(move |s: &mut State| {
                s.prefs.taskbar.ai_usage_show_left = second;
                s.save();
            });
        if active {
            button = button
                .fill(t.field)
                .border(1. / t.scale, t.fg.alpha(0.10))
                .child(
                    el().size(14., 2.)
                        .radius(1.)
                        .absolute((w - 14.) / 2., bh - 3.)
                        .fill(t.accent)
                        .inert(),
                );
        }
        group = group.child(button);
    }
    group
}
fn style_segment(s: &State, t: Theme, x: f32, y: f32, width: f32, height: f32) -> El {
    let current = s.prefs.taskbar.ai_pill_style;
    let mut group = row()
        .size(width, height)
        .absolute(x, y)
        .radius(4.)
        .fill(t.fg.alpha(0.04))
        .border(1. / t.scale, t.fg.alpha(0.09));
    let items = [
        (
            "usage-Rings",
            "Ring",
            "Single ring (selected limit)",
            AiPillStyle::Rings,
        ),
        (
            "usage-Multi",
            "Multi",
            "Concentric rings (all limits)",
            AiPillStyle::ConcentricRings,
        ),
        (
            "usage-%",
            "%",
            "Compact percentage",
            AiPillStyle::CompactText,
        ),
    ];
    let w = (width - 4.) / items.len() as f32;
    let bh = height - 4.;
    for (i, (key, name, tip_text, style)) in items.into_iter().enumerate() {
        let active = current == style;
        let mut button = tip(
            s,
            btn(key, name, t)
                .size(w, bh)
                .absolute(2. + i as f32 * w, 2.)
                .radius(3.)
                .child(label(
                    name,
                    11.5,
                    if active { 600. } else { 400. },
                    if active { t.fg } else { t.muted },
                ))
                .on_press(move |s: &mut State| {
                    s.prefs.taskbar.ai_pill_style = style;
                    s.save();
                }),
            tip_text,
        );
        if active {
            button = button
                .fill(t.field)
                .border(1. / t.scale, t.fg.alpha(0.10))
                .child(
                    el().size(14., 2.)
                        .radius(1.)
                        .absolute((w - 14.) / 2., bh - 3.)
                        .fill(t.accent)
                        .inert(),
                );
        }
        group = group.child(button);
    }
    group
}
fn bar_color(t: Theme, used: u32, dark: bool) -> Color {
    match ai_usage::tier(used) {
        0 => t.accent,
        _ => rgb(gauges::color(used, dark)),
    }
}
fn value_color(t: Theme, used: u32, dark: bool) -> Color {
    match ai_usage::tier(used) {
        0 => t.fg,
        _ => rgb(gauges::color(used, dark)),
    }
}
fn pace_badge(pace: &str, dark: bool) -> Option<(&str, Color, bool)> {
    let p = pace.trim();
    if p.is_empty() || p.eq_ignore_ascii_case("unknown") {
        return None;
    }
    let (text, tint, warn) = match p.to_ascii_lowercase().as_str() {
        "lasts until reset" | "on track" | "on pace" | "ok" => (
            "On pace",
            rgb(if dark { 0xc5c5c5 } else { 0x5d5d5d }),
            false,
        ),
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
        .radius(6.)
        .fill(if no_data {
            t.field.alpha(0.55)
        } else {
            t.field
        })
        .border(1. / t.scale, t.fg.alpha(0.09))
        .child(gauges::icon(&p.name, &[], s.prefs.dark, 16., t.scale).absolute(PAD, 10.))
        .child(label(&p.name, 13., 600., if no_data { t.muted } else { t.fg }).absolute(38., 9.));
    if no_data || stale {
        let (status, pill_w, ink) = if no_data {
            match p.status.to_ascii_lowercase().as_str() {
                "sign in" => ("Sign in", 54., rgb(gauges::color(70, s.prefs.dark))),
                "update" => ("Update", 54., rgb(gauges::color(70, s.prefs.dark))),
                "not installed" => ("Not installed", 78., t.muted),
                "no plan" => ("No plan", 56., t.muted),
                "unavailable" if p.reason.is_some() => ("Unavailable", 72., t.muted),
                _ => ("No data", 54., t.muted),
            }
        } else {
            ("Stale", 54., rgb(gauges::color(70, s.prefs.dark)))
        };
        card = card.child(
            row()
                .size(pill_w, 18.)
                .absolute(WIDTH - PAD - pill_w, 9.)
                .center()
                .radius(4.)
                .fill(ink.alpha(0.10))
                .child(label(status, 11., 500., ink)),
        );
        if no_data && let Some(reason) = p.reason.as_deref() {
            for (li, line) in wrap_reason(reason).into_iter().enumerate() {
                card = card
                    .child(label(line, 11.5, 400., t.muted).absolute(38., 31. + 15. * li as f32));
            }
        }
    }
    if !no_data {
        card = card.child(
            el().absolute(PAD, 33.)
                .size(WIDTH - PAD * 2., 1. / t.scale)
                .fill(t.fg.alpha(0.06))
                .inert(),
        );
    }
    let left = s.prefs.taskbar.ai_usage_show_left;
    let concentric = s.prefs.taskbar.ai_pill_style == AiPillStyle::ConcentricRings;
    let mode = if left { "left" } else { "used" };
    let grid = grid(p);
    let inner_w = WIDTH - PAD * 2.;
    let w = if grid { (inner_w - 16.) / 2. } else { inner_w };
    let multi = p.windows.len() > 1;
    let longest_idx = p.longest_window_index().unwrap_or(0);
    let selected_idx = p
        .selected_window_index(
            s.prefs
                .taskbar
                .ai_usage_selected
                .get(&p.name)
                .map(String::as_str),
        )
        .unwrap_or(0);
    let order = p.concentric_order();
    let mut y = 39.;
    for (i, window) in p.windows.iter().enumerate() {
        if !grid && i > 0 {
            card = card.child(
                el().absolute(PAD, y - 4.)
                    .size(inner_w, 1. / t.scale)
                    .fill(t.fg.alpha(0.05))
                    .inert(),
            );
        }
        let x = PAD + if grid { i as f32 * (w + 16.) } else { 0. };
        let pct = window.percent(left);
        let fill = bar_color(t, window.used, s.prefs.dark);
        let ink = value_color(t, window.used, s.prefs.dark);
        let names = lines(&window.name);
        let bar_y = y + 20. + 16. * (names.len() - 1) as f32;
        let row_h = if grid { 58. } else { bar_y + 27. - y };
        let is_selected = multi && !concentric && i == selected_idx;
        let ring_tag = if multi && concentric {
            order
                .iter()
                .position(|&idx| idx == i)
                .map(|slot| match (order.len(), slot) {
                    (_, 0) => "Outer",
                    (3, 1) => "Mid",
                    _ => "Inner",
                })
        } else {
            None
        };
        let even_pace = window.even_pace_percent(elapsed, left);
        let even_note = even_pace.map(|ep| format!("Even pace: {ep}% {mode} by now"));
        if multi {
            let provider = p.name.clone();
            let chosen = window.name.clone();
            let is_longest = i == longest_idx;
            let action_tip = if concentric {
                format!("Click to show {} on taskbar in Ring/% mode", window.name)
            } else if is_selected {
                "Shown on taskbar · Click another limit to switch".into()
            } else {
                format!("Show {} on taskbar", window.name)
            };
            let tip_text = match &even_note {
                Some(note) => format!("{note}\n{action_tip}"),
                None => action_tip,
            };
            let mut hit = tip(
                s,
                btn(format!("usage-pick-{}-{i}", p.name), &window.name, t)
                    .size(w + 10., row_h)
                    .absolute(x - 5., y - 2.)
                    .radius(4.)
                    .on_press(move |s: &mut State| {
                        if is_longest {
                            s.prefs.taskbar.ai_usage_selected.remove(&provider);
                        } else {
                            s.prefs
                                .taskbar
                                .ai_usage_selected
                                .insert(provider.clone(), chosen.clone());
                        }
                        s.save();
                    }),
                tip_text,
            );
            if is_selected {
                hit = hit.fill(t.fg.alpha(0.035));
            }
            card = card.child(hit);
        } else if let Some(note) = even_note {
            card = card.child(tip(
                s,
                el().size(w + 10., row_h)
                    .absolute(x - 5., y - 2.)
                    .radius(4.),
                note,
            ));
        }
        let title_x = if is_selected { x + 10. } else { x };
        if is_selected {
            card = card.child(
                el().size(5., 5.)
                    .radius(2.5)
                    .absolute(x + 1., y + 7.)
                    .fill(t.accent)
                    .inert(),
            );
        }
        for (j, name) in names.iter().enumerate() {
            card = card.child(
                label(name, 12., if is_selected { 550. } else { 450. }, t.fg)
                    .absolute(if j == 0 { title_x } else { x }, y + 1. + 16. * j as f32)
                    .inert(),
            );
        }
        card = card.child(
            row()
                .size(84., 18.)
                .absolute(x + w - 84., y)
                .items_end()
                .justify_end()
                .gap(3.)
                .inert()
                .child(label(format!("{pct}%"), 12.5, 600., ink))
                .child(label(mode, 11., 400., t.muted).pb(0.5)),
        );
        let mut bar = el()
            .size(w, 3.)
            .absolute(x, bar_y)
            .radius(1.5)
            .fill(t.fg.alpha(0.12))
            .inert();
        if pct > 0 {
            bar = bar.child(
                el().size((w * pct as f32 / 100.).max(3.), 3.)
                    .radius(1.5)
                    .fill(fill),
            );
        }
        let even_tick = even_pace.map(|ep| {
            let tick_x = (w * ep as f32 / 100.).clamp(2., w - 2.);
            el().size(4., 9.)
                .absolute(x + tick_x - 2., bar_y - 3.)
                .fill(t.field.alpha(0.88))
                .inert()
                .child(
                    el().size(1.5, 9.)
                        .absolute(1.25, 0.)
                        .radius(0.75)
                        .fill(t.fg.alpha(0.85)),
                )
        });
        let reset = window.reset(elapsed);
        let (first, second) = if grid {
            reset.split_once(" · ").unwrap_or((&reset, ""))
        } else {
            (reset.as_str(), "")
        };
        let pace = pace_badge(&window.pace, s.prefs.dark);
        let badge_w = if grid { 62. } else { 68. };
        let reset_w = if !grid && pace.is_some() {
            (w - badge_w - 8.).max(60.)
        } else if grid && ring_tag.is_some() {
            (w - 38.).max(60.)
        } else {
            w
        };
        card = card.child(bar);
        if let Some(tick) = even_tick {
            card = card.child(tick);
        }
        card = card.child(
            label(first, 11., 400., t.muted)
                .w(reset_w)
                .truncate()
                .absolute(x, bar_y + 7.)
                .inert(),
        );
        if let Some(tag) = ring_tag {
            if grid {
                card = card.child(
                    row()
                        .size(36., 15.)
                        .absolute(x + w - 36., bar_y + 7.)
                        .center_y()
                        .justify_end()
                        .inert()
                        .child(label(tag, 10., 550., t.accent)),
                );
            } else {
                card = card.child(
                    row()
                        .size(36., 16.)
                        .absolute(x + w - 122., y + 1.)
                        .center()
                        .radius(3.)
                        .fill(t.accent.alpha(0.12))
                        .inert()
                        .child(label(tag, 10., 550., t.accent)),
                );
            }
        }
        if !second.is_empty() {
            let second_w = if pace.is_some() {
                (w - badge_w - 6.).max(40.)
            } else {
                w
            };
            card = card.child(
                label(second, 11., 400., t.muted)
                    .w(second_w)
                    .truncate()
                    .absolute(x, bar_y + 21.)
                    .inert(),
            );
        }
        if let Some((text, tint, warn)) = pace {
            let badge_y = bar_y + if grid { 20. } else { 5. };
            if warn {
                card = card.child(
                    row()
                        .size(badge_w, 18.)
                        .absolute(x + w - badge_w, badge_y)
                        .radius(4.)
                        .center()
                        .fill(tint.alpha(0.12))
                        .border(1. / t.scale, tint.alpha(0.22))
                        .inert()
                        .child(label(text, 10.5, 550., tint)),
                );
            } else {
                card = card.child(
                    row()
                        .size(badge_w, 18.)
                        .absolute(x + w - badge_w, badge_y)
                        .center_y()
                        .justify_end()
                        .inert()
                        .child(label(text, 11., 400., t.muted)),
                );
            }
        }
        if !grid {
            y = bar_y + 33.;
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
            label("AI Usage", 16., 600., t.fg)
                .role("heading")
                .absolute(16., 13.),
        )
        .child(mode_segment(s, t, 256., 10., 88., 28.))
        .child(tip(
            s,
            fluent(t, "usage-refresh", "Refresh")
                .size(28., 28.)
                .radius(4.)
                .absolute(352., 10.)
                .disabled(u.loading)
                .child(glyph('\u{e72c}', 13., t.fg))
                .on_press(|s: &mut State| s.shell.usage.refresh()),
            "Refresh usage",
        ));
    let footer_y = height - FOOTER;
    panel = panel
        .child(
            el().absolute(0., footer_y)
                .size(396., 1. / t.scale)
                .fill(t.fg.alpha(0.08))
                .inert(),
        )
        .child(label(stamp, 11.5, 400., t.muted).absolute(16., footer_y + 9.))
        .child(style_segment(s, t, 248., footer_y + 5., 132., 24.));
    if u.providers.is_empty() {
        return panel.child(
            label(
                if u.loading {
                    "Reading usage…"
                } else {
                    "No provider data available"
                },
                13.,
                400.,
                t.muted,
            )
            .absolute(16., 64.),
        );
    }
    let h = (height - TOP - FOOTER - 8.).max(1.);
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
    assert_eq!(usage_height(&s, 1080.), TOP + 104. + FOOTER + 8.);
    s.shell.usage.providers.clear();
    assert_eq!(usage_height(&s, 1080.), TOP + 58. + FOOTER + 8.);
    assert_eq!(lines("Claude and GPT models (weekly)").len(), 1);
    assert_eq!(lines("Claude and GPT models (5h)").len(), 1);
    let name = "Gemini 3 Pro / very-long-model-identifier".repeat(4);
    assert!(lines(&name).len() > 1);
    assert_eq!(lines(&name).concat(), name);

    let with_reason = Provider {
        name: "Claude".into(),
        status: "sign in".into(),
        reason: Some("Login expired — run `claude` to refresh".into()),
        windows: vec![],
    };
    assert_eq!(card_height(&with_reason), 57.);
    let wrapped = wrap_reason(
        "Antigravity CLI not signed in — run `agy` to sign in with your Google AI subscription",
    );
    assert_eq!(wrapped.len(), 2);
}
