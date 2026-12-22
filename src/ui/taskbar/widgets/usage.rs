use super::*;
use ai_usage::Provider;

const TOP: f32 = 56.;
const FOOTER: f32 = 48.;
const GAP: f32 = 8.;
const END: f32 = 12.;
const WIDTH: f32 = 364.;
const PAD: f32 = 16.;
/// Provider header, then one selectable row per limit inset by EDGE.
const HEAD: f32 = 44.;
const EDGE: f32 = 4.;
/// Row height for a one-line name, and the extra height per wrapped line.
const LIMIT: f32 = 60.;
const LINE: f32 = 20.;
const VIEW: &str = "usage-view";
const VIEW_W: f32 = 216.;
const VIEW_H: f32 = MENU_EDGE * 2. + MENU_ITEM * 5. + MENU_RULE + MENU_CAPTION;

// Wrap long model identifiers cleanly at word boundaries using realistic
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
        HEAD + 16. * p.reason.as_deref().map_or(0, |r| wrap_reason(r).len()) as f32
    } else {
        let rows: f32 = p
            .windows
            .iter()
            .map(|w| LIMIT + LINE * (lines(&w.name).len() - 1) as f32)
            .sum();
        HEAD + rows + EDGE
    }
}
pub(in crate::ui::taskbar) fn usage_height(s: &State, work: f32) -> f32 {
    let cards = &s.shell.usage.providers;
    let body =
        cards.iter().map(card_height).sum::<f32>() + GAP * cards.len().saturating_sub(1) as f32;
    // The View menu opens inside the flyout, so even one provider leaves room.
    (TOP + body + END + FOOTER)
        .max(TOP + VIEW_H + GAP)
        .min(640.)
        .min((work - 96.).max(1.))
}
/// File Explorer's View menu: one quiet button instead of tabs for settings
/// that are rarely changed.
fn view_menu(s: &State, t: Theme) -> El {
    let left = s.prefs.taskbar.ai_usage_show_left;
    let style = s.prefs.taskbar.ai_pill_style;
    let entries: [(&str, &str, bool, fn(&mut State)); 5] = [
        ("usage-Used", "Show used", !left, |s| {
            s.prefs.taskbar.ai_usage_show_left = false
        }),
        ("usage-Left", "Show left", left, |s| {
            s.prefs.taskbar.ai_usage_show_left = true
        }),
        (
            "usage-Rings",
            "Selected limit",
            style == AiPillStyle::Rings,
            |s| s.prefs.taskbar.ai_pill_style = AiPillStyle::Rings,
        ),
        (
            "usage-Multi",
            "All limits",
            style == AiPillStyle::ConcentricRings,
            |s| s.prefs.taskbar.ai_pill_style = AiPillStyle::ConcentricRings,
        ),
        (
            "usage-%",
            "Percentage",
            style == AiPillStyle::CompactText,
            |s| s.prefs.taskbar.ai_pill_style = AiPillStyle::CompactText,
        ),
    ];
    let mut menu = drop_menu(t, VIEW, VIEW_W, VIEW_H)
        .role("menu")
        .label("View");
    let mut y = MENU_EDGE;
    for (i, &(key, title, on, choose)) in entries.iter().enumerate() {
        if i == 2 {
            menu = menu
                .child(menu_rule(t, VIEW_W, y))
                .child(caption("On the taskbar", t.muted).absolute(16., y + MENU_RULE + 8.));
            y += MENU_RULE + MENU_CAPTION;
        }
        let up = entries[i.saturating_sub(1)].0;
        let down = entries[(i + 1).min(entries.len() - 1)].0;
        menu = menu.child(
            menu_item(
                t,
                key,
                title,
                Some(if on { '\u{e915}' } else { ' ' }),
                VIEW_W,
                y,
            )
            .role("menuitemradio")
            .checked(on)
            .on_key_preview(move |_: &mut State, e, tx| {
                match e.key {
                    Key::Up => tx.focus(up, true),
                    Key::Down => tx.focus(down, true),
                    _ => return false,
                }
                true
            })
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.shell.settings_choice = None;
                choose(s);
                s.save();
                tx.focus(VIEW, false);
                tx.instant()
            }),
        );
        y += MENU_ITEM;
    }
    menu
}
fn tier_color(t: Theme, used: u32, normal: Color) -> Color {
    match ai_usage::tier(used) {
        0 => normal,
        1 => t.caution,
        _ => t.critical,
    }
}
/// Only a pace that needs attention. The tick on the bar shows the rest.
fn pace_note(pace: &str, t: Theme) -> Option<(&str, Color)> {
    let p = pace.trim();
    Some(match p.to_ascii_lowercase().as_str() {
        "" | "unknown" | "lasts until reset" | "on track" | "on pace" | "ok" => return None,
        "runs out before reset" | "fast" | "fast pace" | "high" => ("Fast pace", t.caution),
        "exhausted" | "limit reached" => ("Exhausted", t.critical),
        _ => (p, t.muted),
    })
}
fn card(s: &State, t: Theme, p: &Provider, elapsed: u64) -> El {
    let h = card_height(p);
    let no_data = p.windows.is_empty();
    let stale = s.shell.usage.failed || p.status.eq_ignore_ascii_case("stale");
    let mut card = el()
        .key(format!("usage-card-{}", p.name))
        .size(WIDTH, h)
        .min_h(h)
        .radius(4.)
        .fill(t.card)
        .border(1. / t.scale, t.card_line)
        .child(gauges::icon(&p.name, &[], s.prefs.dark, 20., t.scale).absolute(PAD, 12.))
        .child(strong(&p.name, if no_data { t.muted } else { t.fg }).absolute(48., 12.));
    let right = |text: El, x: f32, y: f32, w: f32| {
        row()
            .size(w, 16.)
            .absolute(x, y)
            .justify_end()
            .inert()
            .child(text)
    };
    if no_data || stale {
        let (status, ink) = if no_data {
            match p.status.to_ascii_lowercase().as_str() {
                "sign in" => ("Sign in", t.caution),
                "update" => ("Update", t.caution),
                "not installed" => ("Not installed", t.muted),
                "no plan" => ("No plan", t.muted),
                "unavailable" if p.reason.is_some() => ("Unavailable", t.muted),
                _ => ("No data", t.muted),
            }
        } else {
            ("Stale", t.caution)
        };
        card = card.child(right(caption(status, ink), WIDTH - PAD - 120., 14., 120.));
        if no_data && let Some(reason) = p.reason.as_deref() {
            for (li, line) in wrap_reason(reason).into_iter().enumerate() {
                card = card.child(caption(line, t.muted).absolute(48., 34. + 16. * li as f32));
            }
        }
    }
    let left = s.prefs.taskbar.ai_usage_show_left;
    let concentric = s.prefs.taskbar.ai_pill_style == AiPillStyle::ConcentricRings;
    let mode = if left { "left" } else { "used" };
    // Rows are inset by EDGE, their contents by PAD.
    let row_w = WIDTH - EDGE * 2.;
    let (x, w) = (PAD, WIDTH - PAD * 2.);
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
    let mut top = HEAD;
    for (i, window) in p.windows.iter().enumerate() {
        let y = top + 6.;
        let pct = window.percent(left);
        let names = lines(&window.name);
        let bar_y = y + LINE * names.len() as f32 + 5.;
        let row_h = LIMIT + LINE * (names.len() - 1) as f32;
        let is_selected = multi && !concentric && i == selected_idx;
        let ring_tag = if multi && concentric {
            order
                .iter()
                .position(|&idx| idx == i)
                .map(|slot| match (order.len(), slot) {
                    (_, 0) => "Outer ring",
                    (3, 1) => "Middle ring",
                    _ => "Inner ring",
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
                "The taskbar shows all limits".into()
            } else if is_selected {
                "Shown on the taskbar".into()
            } else {
                "Show on the taskbar".into()
            };
            let tip_text = match &even_note {
                Some(note) => format!("{note}\n{action_tip}"),
                None => action_tip,
            };
            card = card.child(tip(
                s,
                btn(format!("usage-pick-{}-{i}", p.name), &window.name, t)
                    .size(row_w, row_h)
                    .absolute(EDGE, top)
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
            ));
        } else if let Some(note) = even_note {
            card = card.child(tip(
                s,
                el().size(row_w, row_h).absolute(EDGE, top).radius(4.),
                note,
            ));
        }
        for (j, name) in names.iter().enumerate() {
            let mut line = row()
                .h(LINE)
                .absolute(x, y + LINE * j as f32)
                .center_y()
                .gap(6.)
                .inert()
                .child(body(name, t.fg));
            if j == 0 && is_selected {
                line = line.child(glyph('\u{e840}', 12., t.accent));
            } else if j == 0
                && let Some(tag) = ring_tag
            {
                line = line.child(caption(tag, t.muted));
            }
            card = card.child(line);
        }
        card = card.child(
            row()
                .size(84., LINE)
                .absolute(x + w - 84., y)
                .items_end()
                .justify_end()
                .gap(4.)
                .inert()
                .child(strong(format!("{pct}%"), tier_color(t, window.used, t.fg)))
                .child(caption(mode, t.muted).pb(1.)),
        );
        // ProgressBar: a one-pixel track under a three-pixel indicator.
        card = card.child(
            el().size(w, 1.)
                .absolute(x, bar_y + 1.)
                .radius(0.5)
                .fill(t.strong)
                .inert(),
        );
        if pct > 0 {
            card = card.child(
                el().size((w * pct as f32 / 100.).max(3.), 3.)
                    .absolute(x, bar_y)
                    .radius(1.5)
                    .fill(tier_color(t, window.used, t.accent))
                    .inert(),
            );
        }
        if let Some(ep) = even_pace {
            let tick = (w * ep as f32 / 100.).clamp(1., w - 1.);
            card = card.child(
                el().size(2., 9.)
                    .absolute(x + tick - 1., bar_y - 3.)
                    .radius(1.)
                    .fill(t.fg.alpha(0.79))
                    .inert(),
            );
        }
        let note_y = bar_y + 7.;
        let pace = pace_note(&window.pace, t);
        let note_w = if pace.is_some() { 72. } else { 0. };
        card = card.child(
            caption(window.reset(elapsed), t.muted)
                .w(w - note_w)
                .truncate()
                .absolute(x, note_y)
                .inert(),
        );
        if let Some((text, ink)) = pace {
            card = card.child(right(caption(text, ink), x + w - note_w, note_y, note_w));
        }
        top += row_h;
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
    let footer_y = height - FOOTER;
    let open = s.shell.settings_choice.as_deref() == Some(VIEW);
    panel = panel
        .child(subtitle("AI Usage", t.fg).absolute(16., 14.))
        .child(
            btn(VIEW, "View", t)
                .size(76., 32.)
                .radius(4.)
                .absolute(304., 12.)
                .expanded(open)
                .has_popup(rune::HasPopup::Menu)
                .child(body("View", t.fg).absolute(12., 6.))
                .child(glyph('\u{e70d}', 12., t.muted).absolute(52., 10.))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.shell.settings_choice = Some(VIEW.into());
                    let left = s.prefs.taskbar.ai_usage_show_left;
                    tx.focus(if left { "usage-Left" } else { "usage-Used" }, false);
                    tx.instant()
                }),
        )
        .child(footer_band(t, 396., height, FOOTER))
        .child(caption(stamp, t.muted).absolute(16., footer_y + 16.))
        .child(tip(
            s,
            btn("usage-refresh", "Refresh", t)
                .size(32., 32.)
                .radius(4.)
                .absolute(348., footer_y + 8.)
                .disabled(u.loading)
                .child(glyph('\u{e72c}', 16., t.fg))
                .on_press(|s: &mut State| s.shell.usage.refresh()),
            "Refresh",
        ));
    if u.providers.is_empty() {
        panel = panel.child(
            body(
                if u.loading {
                    "Reading usage…"
                } else {
                    "No provider data available"
                },
                t.muted,
            )
            .absolute(16., TOP + 4.),
        );
    } else {
        let h = (height - TOP - FOOTER).max(1.);
        let mut list = col()
            .key("usage-list")
            .size(WIDTH, h)
            .absolute(16., TOP)
            .scroll(ScrollSpec::default())
            .pb(END)
            .gap(GAP);
        for p in &u.providers {
            list = list.child(card(s, t, p, u.elapsed(p)));
        }
        let overlay = &s.shell.right.scrollbar;
        panel = panel
            .child(overlay.watch(list))
            .child(overlay.view(t, "usage-list", h).absolute(384., TOP));
    }
    if open {
        panel = panel.child(view_menu(s, t));
    }
    panel
}

#[test]
fn usage_layout_keeps_models_stacked_and_respects_work_area() {
    let mut s = State::new(Prefs::default(), true);
    let providers = &s.shell.usage.providers;
    assert_eq!(card_height(&providers[0]), HEAD + LIMIT * 2. + EDGE);
    assert_eq!(card_height(providers.last().unwrap()), HEAD);
    assert_eq!(usage_height(&s, 1080.), 640.);
    assert_eq!(usage_height(&s, 500.), 404.);
    s.shell.usage.providers.truncate(1);
    assert_eq!(usage_height(&s, 1080.), TOP + 168. + END + FOOTER);
    s.shell.usage.providers.clear();
    assert_eq!(usage_height(&s, 1080.), TOP + VIEW_H + GAP);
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
    assert_eq!(card_height(&with_reason), 60.);
    let wrapped = wrap_reason(
        "Antigravity CLI not signed in — run `agy` to sign in with your Google AI subscription",
    );
    assert_eq!(wrapped.len(), 2);
}
