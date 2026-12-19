use super::*;
use crate::adapters::weather::{DayForecast, Forecast, HourForecast};

const TOP: f32 = 46.;
const FOOTER: f32 = 32.;
const GAP: f32 = 8.;
const WIDTH: f32 = 348.;
const PANEL_W: f32 = 380.;
const PAD: f32 = 16.;

fn has_metrics(f: &Forecast) -> bool {
    f.humidity.is_some() || f.wind.is_some() || f.uv_index.is_some()
}

fn hourly_count(f: &Forecast) -> usize {
    if !f.hourly_detail.is_empty() {
        f.hourly_detail.len()
    } else {
        f.hours.len()
    }
}

fn daily_card_height(days: usize) -> f32 {
    34. + days as f32 * 31. + 4.
}

pub(in crate::ui::taskbar) fn weather_height(s: &State, work: f32) -> f32 {
    let Some((_, v)) = source(s, Weather) else {
        return 168.;
    };
    let LivePayload::Weather(f) = &v.payload else {
        return 168.;
    };
    let mut body = 94.; // Hero card
    if has_metrics(f) {
        body += GAP + 54.;
    }
    if hourly_count(f) > 0 {
        body += GAP + 110.;
    }
    if f.days.len() > 1 {
        body += GAP + daily_card_height(f.days.len());
    }
    (TOP + body + FOOTER + 10.)
        .min(540.)
        .min((work - 96.).max(1.))
}

fn glyph_color(code: u64, is_day: bool, dark: bool) -> Color {
    match code {
        0 | 1 if !is_day => rgb(if dark { 0x93c5fd } else { 0x4f46e5 }),
        0 | 1 => rgb(if dark { 0xfbbf24 } else { 0xe69500 }),
        2 => rgb(if dark { 0xf5c451 } else { 0xd98a00 }),
        51..=67 | 80..=82 => rgb(if dark { 0x60a5fa } else { 0x0067c0 }),
        71..=77 | 85 | 86 => rgb(if dark { 0xbae6fd } else { 0x0284c7 }),
        95..=99 => rgb(if dark { 0xfbbf24 } else { 0xc2410c }),
        _ => rgb(if dark { 0x9ca3af } else { 0x6b7280 }),
    }
}

fn weather_glyph(code: u64, is_day: bool, size: f32, dark: bool) -> El {
    let ch = if code <= 1 && !is_day {
        '\u{e708}'
    } else {
        tiles::sky(code).2
    };
    let color = glyph_color(code, is_day, dark);
    let icon = if ch == '\u{2744}' {
        text(ch.to_string())
            .font(TextStyle::new(size, 400.).family(Family::Named("Segoe UI Symbol")))
            .color(color)
    } else {
        glyph(ch, size, color)
    };
    let mut area = el().size(size, size).child(icon).inert().a11y_hidden();
    if matches!(code, 45 | 48 | 51..=67 | 80..=82) && size >= 18. {
        for i in 0..3 {
            let (x, y, w, h) = if code <= 48 {
                (0.14, 0.86 + i as f32 * 0.09, 0.72, 0.045)
            } else {
                (0.24 + i as f32 * 0.23, 0.86, 0.06, 0.16)
            };
            area = area.child(
                el().absolute(x * size, y * size)
                    .size(w * size, h * size)
                    .radius(1.)
                    .fill(color.alpha(0.85))
                    .inert(),
            );
        }
    }
    area
}

fn uv_label(uv: u32, dark: bool, fallback: Color) -> (&'static str, Color) {
    match uv {
        0..=2 => ("Low", fallback),
        3..=5 => ("Moderate", rgb(if dark { 0xfbbf24 } else { 0xb45309 })),
        6..=7 => ("High", rgb(if dark { 0xfb923c } else { 0xc2410c })),
        8..=10 => ("Very high", rgb(if dark { 0xf87171 } else { 0xc42b1c })),
        _ => ("Extreme", rgb(if dark { 0xc084fc } else { 0x7e22ce })),
    }
}

fn temp_bar_color(mid_val: f32, fahrenheit: bool, dark: bool) -> Color {
    let c = if fahrenheit {
        (mid_val - 32.) * 5. / 9.
    } else {
        mid_val
    };
    if c <= 0. {
        rgb(if dark { 0x60a5fa } else { 0x0284c7 })
    } else if c <= 12. {
        rgb(if dark { 0x38bdf8 } else { 0x0078d4 })
    } else if c <= 22. {
        rgb(if dark { 0x34d399 } else { 0x0f9d58 })
    } else if c <= 30. {
        rgb(if dark { 0xfbbf24 } else { 0xd97706 })
    } else {
        rgb(if dark { 0xf87171 } else { 0xd13438 })
    }
}

fn range_bar_geometry(lo: f32, hi: f32, week_min: f32, week_max: f32, bar_w: f32) -> (f32, f32) {
    let span = (week_max - week_min).max(1.);
    let start = (((lo - week_min) / span).clamp(0., 1.) * bar_w).min(bar_w - 6.);
    let end = (((hi - week_min) / span).clamp(0., 1.) * bar_w).max(start + 6.);
    (start, (end - start).min(bar_w - start).max(6.))
}

fn hero_card(s: &State, t: Theme, f: &Forecast) -> El {
    let (sky_top, _, _) = tiles::sky(f.weather_code);
    let wash = rgb(sky_top).alpha(if s.prefs.dark { 0.14 } else { 0.08 });
    let mut card = el()
        .key("weather-hero")
        .size(WIDTH, 94.)
        .min_h(94.)
        .radius(8.)
        .fill(t.field)
        .border(1. / t.scale, t.fg.alpha(0.09))
        .child(el().size(WIDTH, 94.).radius(8.).fill(wash).inert())
        .child(weather_glyph(f.weather_code, f.is_day, 42., s.prefs.dark).absolute(16., 24.))
        .child(label(&f.temp, 34., 350., t.fg).absolute(70., 24.));

    let mut right = col()
        .size(152., 70.)
        .absolute(WIDTH - 166., 14.)
        .items_end()
        .justify_center()
        .gap(3.)
        .inert()
        .child(label(f.condition, 13.5, 600., t.fg).max_w(152.).truncate());
    if let Some(feels) = &f.feels_like {
        right = right.child(label(format!("Feels like {feels}"), 12., 400., t.muted));
    }
    right = right.child(label(f.range.replace("   ", " · "), 12., 450., t.muted));
    card = card.child(right);
    card
}

fn metrics_row(s: &State, t: Theme, f: &Forecast) -> El {
    let mut items: Vec<(&str, String, Color, String)> = Vec::new();
    if let Some(h) = f.humidity {
        items.push(("Humidity", format!("{h}%"), t.fg, format!("Humidity: {h}%")));
    }
    if let Some(w) = &f.wind {
        items.push(("Wind", w.clone(), t.fg, format!("Wind: {w}")));
    }
    if let Some(uv) = f.uv_index {
        let (lvl, ink) = uv_label(uv, s.prefs.dark, t.fg);
        items.push((
            "UV Index",
            format!("{uv} · {lvl}"),
            ink,
            format!("Max UV index today: {uv} ({lvl})"),
        ));
    }
    let count = items.len().max(1);
    let col_w = (WIDTH - 6. * (count - 1) as f32) / count as f32;
    let mut r = row()
        .key("weather-metrics")
        .size(WIDTH, 54.)
        .min_h(54.)
        .gap(6.);
    for (title, val, ink, tip_text) in items {
        let cell = tip(
            s,
            el().size(col_w, 54.)
                .radius(6.)
                .fill(t.field)
                .border(1. / t.scale, t.fg.alpha(0.09))
                .child(label(title, 11., 450., t.muted).absolute(11., 8.).inert())
                .child(
                    label(val, 13.5, 600., ink)
                        .w(col_w - 20.)
                        .truncate()
                        .absolute(11., 26.)
                        .inert(),
                ),
            tip_text,
        );
        r = r.child(cell);
    }
    r
}

fn hourly_card(s: &State, t: Theme, f: &Forecast) -> El {
    let precip_ink = rgb(if s.prefs.dark { 0x60a5fa } else { 0x0067c0 });
    let mut strip = row()
        .key("weather-hourly-strip")
        .size(WIDTH - 16., 74.)
        .absolute(8., 32.)
        .gap(2.)
        .scroll_x();

    let fallback: Vec<HourForecast>;
    let slots: &[HourForecast] = if !f.hourly_detail.is_empty() {
        &f.hourly_detail
    } else {
        fallback = f
            .hours
            .iter()
            .map(|(time, temp)| HourForecast {
                time: time.clone(),
                temp: temp.clone(),
                weather_code: f.weather_code,
                precip_prob: None,
                is_day: f.is_day,
            })
            .collect();
        &fallback
    };

    let slot_w = if slots.len() <= 6 {
        ((WIDTH - 16. - 2. * slots.len().saturating_sub(1) as f32) / slots.len().max(1) as f32)
            .max(48.)
    } else {
        54.
    };
    for h in slots {
        let mut cell = col()
            .size(slot_w, 72.)
            .min_w(slot_w)
            .center()
            .gap(3.)
            .radius(5.)
            .child(label(&h.time, 11., 450., t.muted))
            .child(weather_glyph(h.weather_code, h.is_day, 17., s.prefs.dark));
        if let Some(p) = h.precip_prob.filter(|&p| p >= 10) {
            cell = cell.child(label(format!("{p}%"), 10., 600., precip_ink));
        } else {
            cell = cell.child(el().size(1., 12.).inert());
        }
        cell = cell.child(label(&h.temp, 12.5, 600., t.fg));
        strip = strip.child(cell);
    }

    el().key("weather-hourly")
        .size(WIDTH, 110.)
        .min_h(110.)
        .radius(6.)
        .fill(t.field)
        .border(1. / t.scale, t.fg.alpha(0.09))
        .child(
            label("Hourly", 11.5, 600., t.muted)
                .absolute(14., 9.)
                .inert(),
        )
        .child(
            el().absolute(14., 28.)
                .size(WIDTH - 28., 1. / t.scale)
                .fill(t.fg.alpha(0.06))
                .inert(),
        )
        .child(strip)
}

fn daily_card(s: &State, t: Theme, f: &Forecast, days: &[DayForecast]) -> El {
    let h = daily_card_height(days.len());
    let precip_ink = rgb(if s.prefs.dark { 0x60a5fa } else { 0x0067c0 });
    let week_min = days.iter().map(|d| d.low_val).fold(f32::INFINITY, f32::min);
    let week_max = days
        .iter()
        .map(|d| d.high_val)
        .fold(f32::NEG_INFINITY, f32::max);
    let span = (week_max - week_min).max(1.);
    let bar_w = 128.;

    let mut card = el()
        .key("weather-daily")
        .size(WIDTH, h)
        .min_h(h)
        .radius(6.)
        .fill(t.field)
        .border(1. / t.scale, t.fg.alpha(0.09))
        .child(
            label("Forecast", 11.5, 600., t.muted)
                .absolute(14., 9.)
                .inert(),
        )
        .child(
            row()
                .size(80., 16.)
                .absolute(WIDTH - 94., 9.)
                .justify_end()
                .inert()
                .child(label(format!("{} days", days.len()), 11., 400., t.muted)),
        )
        .child(
            el().absolute(14., 28.)
                .size(WIDTH - 28., 1. / t.scale)
                .fill(t.fg.alpha(0.06))
                .inert(),
        );

    for (i, d) in days.iter().enumerate() {
        let y = 33. + i as f32 * 31.;
        if i > 0 {
            card = card.child(
                el().absolute(14., y)
                    .size(WIDTH - 28., 1. / t.scale)
                    .fill(t.fg.alpha(0.05))
                    .inert(),
            );
        }
        let (bar_start, bar_len) =
            range_bar_geometry(d.low_val, d.high_val, week_min, week_max, bar_w);
        let fill = temp_bar_color((d.low_val + d.high_val) * 0.5, f.fahrenheit, s.prefs.dark);
        let mut bar = el()
            .size(bar_w, 4.)
            .absolute(166., y + 13.)
            .radius(2.)
            .fill(t.fg.alpha(0.11))
            .inert()
            .child(
                el().size(bar_len, 4.)
                    .absolute(bar_start, 0.)
                    .radius(2.)
                    .fill(fill),
            );
        if i == 0 {
            let dot_x = (((f.temp_val - week_min) / span).clamp(0., 1.) * (bar_w - 6.))
                .clamp(0., bar_w - 6.);
            bar = bar.child(el().size(6., 6.).absolute(dot_x, -1.).radius(3.).fill(t.fg));
        }

        card = card
            .child(
                label(&d.label, 12., if i == 0 { 600. } else { 450. }, t.fg)
                    .absolute(14., y + 7.)
                    .inert(),
            )
            .child(weather_glyph(d.weather_code, true, 16., s.prefs.dark).absolute(68., y + 7.));

        if let Some(p) = d.precip_prob.filter(|&p| p >= 15) {
            card = card.child(
                row()
                    .size(30., 16.)
                    .absolute(90., y + 7.)
                    .justify_end()
                    .inert()
                    .child(label(format!("{p}%"), 10.5, 600., precip_ink)),
            );
        }

        card = card
            .child(
                row()
                    .size(32., 16.)
                    .absolute(126., y + 7.)
                    .justify_end()
                    .inert()
                    .child(label(&d.low, 12., 450., t.muted)),
            )
            .child(bar)
            .child(
                row()
                    .size(32., 16.)
                    .absolute(WIDTH - 46., y + 7.)
                    .justify_end()
                    .inert()
                    .child(label(&d.high, 12., 600., t.fg)),
            );
    }
    card
}

pub(super) fn forecast(s: &State, t: Theme, mut panel: El, height: f32) -> El {
    let app = s
        .apps
        .iter()
        .find(|a| adapters::supports(&a.source, "Weather"))
        .map(|a| a.source.clone());
    let data = source(s, Weather);
    let binding_for_refresh = data.map(|(b, _)| b.clone());
    let has_data = data.is_some();

    let open_btn = tip(
        s,
        btn("launch-Open Weather", "Open Weather", t)
            .size(28., 28.)
            .absolute(PANEL_W - PAD - 28., 9.)
            .radius(4.)
            .fill(t.field)
            .border(1. / t.scale, t.fg.alpha(0.10))
            .disabled(app.is_none() && !has_data)
            .child(glyph('\u{e8a7}', 12., t.fg))
            .on_press(move |s: &mut State| {
                s.shell.dismiss();
                if s.interactive && !s.private_test && !cfg!(test) && !s.live.locked {
                    if let (Some(a), Some(w)) = (&app, &s.workers) {
                        let _ = w.launch.send(Target::App(a.clone()));
                    } else if let Some((b, v)) = source(s, Weather) {
                        s.live.invoke(b, v.generation, v.checked_at, OpenForecast);
                    }
                }
            }),
        "Open Weather",
    );

    let refresh_btn = tip(
        s,
        btn("weather-refresh", "Refresh weather", t)
            .size(28., 28.)
            .absolute(PANEL_W - PAD - 62., 9.)
            .radius(4.)
            .fill(t.field)
            .border(1. / t.scale, t.fg.alpha(0.10))
            .disabled(binding_for_refresh.is_none())
            .child(glyph('\u{e72c}', 12., t.fg))
            .on_press(move |s: &mut State| {
                if let Some(b) = &binding_for_refresh {
                    s.live.invalidate(b);
                }
            }),
        "Refresh forecast",
    );

    let Some((_, v)) = data else {
        return panel
            .child(glyph('\u{e706}', 15., t.accent).absolute(16., 15.))
            .child(label("Weather", 16., 600., t.fg).role("heading").absolute(38., 12.))
            .child(open_btn)
            .child(
                el().size(WIDTH, 88.)
                    .absolute(PAD, TOP)
                    .radius(6.)
                    .fill(t.field)
                    .border(1. / t.scale, t.fg.alpha(0.09))
                    .child(
                        label(
                            "Enable a live Weather tile in Start to see current conditions, hourly updates, and the 6-day forecast here.",
                            12.5,
                            400.,
                            t.muted,
                        )
                        .w(WIDTH - 28.)
                        .absolute(14., 18.),
                    ),
            );
    };
    let LivePayload::Weather(f) = &v.payload else {
        return panel;
    };

    let footer_y = (height - FOOTER).max(TOP);
    panel = panel
        .child(glyph('\u{e707}', 14., t.accent).absolute(16., 16.))
        .child(
            label(&f.city, 16., 600., t.fg)
                .role("heading")
                .w(PANEL_W - 122.)
                .truncate()
                .absolute(36., 12.),
        )
        .child(refresh_btn)
        .child(open_btn)
        .child(
            el().absolute(0., footer_y)
                .size(PANEL_W, 1. / t.scale)
                .fill(t.fg.alpha(0.08))
                .inert(),
        )
        .child(label("Open-Meteo", 11., 400., t.muted).absolute(PAD, footer_y + 9.));

    if let (Some(sr), Some(ss)) = (&f.sunrise, &f.sunset) {
        panel = panel.child(
            row()
                .size(210., 16.)
                .absolute(PANEL_W - PAD - 210., footer_y + 9.)
                .justify_end()
                .inert()
                .child(label(
                    format!("Sunrise {sr} · Sunset {ss}"),
                    11.,
                    400.,
                    t.muted,
                )),
        );
    }

    let body_h = (height - TOP - FOOTER - 8.).max(1.);
    let mut list = col()
        .key("weather-list")
        .size(WIDTH, body_h)
        .absolute(PAD, TOP)
        .scroll(ScrollSpec::default())
        .gap(GAP)
        .child(hero_card(s, t, f));

    if has_metrics(f) {
        list = list.child(metrics_row(s, t, f));
    }
    if hourly_count(f) > 0 {
        list = list.child(hourly_card(s, t, f));
    }
    if f.days.len() > 1 {
        list = list.child(daily_card(s, t, f, &f.days));
    }

    let overlay = &s.shell.right.scrollbar;
    panel.child(overlay.watch(list)).child(
        overlay
            .view(t, "weather-list", body_h)
            .absolute(PANEL_W - 10., TOP),
    )
}

#[test]
fn weather_range_bar_and_height_behave_cleanly() {
    let (start, len) = range_bar_geometry(2., 8., 0., 10., 100.);
    assert!((start - 20.).abs() < 0.01);
    assert!((len - 60.).abs() < 0.01);
    // Degenerate zero-span range never panics and enforces minimum visible width.
    let (s0, l0) = range_bar_geometry(5., 5., 5., 5., 100.);
    assert!(s0 >= 0. && l0 >= 6.);
    let s = State::new(Prefs::default(), true);
    assert_eq!(weather_height(&s, 1080.), 168.);
}
