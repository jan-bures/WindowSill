use super::*;
use crate::adapters::weather::{DayForecast, Forecast, HourForecast};
use weather_art::{droplet_icon, hourly_curve, sky_backdrop, temp_range_bar, weather_icon};

const TOP: f32 = 46.;
const FOOTER: f32 = 26.;
const GAP: f32 = 10.;
const WIDTH: f32 = 348.;
const PANEL_W: f32 = 380.;
const PAD: f32 = 16.;

fn glass_card_fill() -> Color {
    Color::srgba_u8(9, 18, 36, 68)
}

fn glass_card_border() -> Color {
    Color::srgba_u8(255, 255, 255, 42)
}

fn has_detail_grid(f: &Forecast) -> bool {
    f.humidity.is_some()
        || f.wind.is_some()
        || f.uv_index.is_some()
        || (f.sunrise.is_some() && f.sunset.is_some())
}

fn detail_tile_count(f: &Forecast) -> usize {
    let mut n = 0;
    if f.humidity.is_some() {
        n += 1;
    }
    if f.wind.is_some() {
        n += 1;
    }
    if f.uv_index.is_some() {
        n += 1;
    }
    if f.sunrise.is_some() && f.sunset.is_some() {
        n += 1;
    }
    n
}

fn detail_grid_height(f: &Forecast) -> f32 {
    let rows = detail_tile_count(f).div_ceil(2);
    if rows == 0 {
        0.
    } else {
        rows as f32 * 64. + (rows.saturating_sub(1) as f32) * 8.
    }
}

fn hourly_count(f: &Forecast) -> usize {
    if !f.hourly_detail.is_empty() {
        f.hourly_detail.len()
    } else {
        f.hours.len()
    }
}

fn daily_card_height(days: usize) -> f32 {
    38. + days as f32 * 34. + 6.
}

pub(in crate::ui::taskbar) fn weather_height(s: &State, work: f32) -> f32 {
    let Some((_, v)) = source(s, Weather) else {
        return 176.;
    };
    let LivePayload::Weather(f) = &v.payload else {
        return 176.;
    };
    let mut body = 114.; // Open-sky hero
    if hourly_count(f) > 0 {
        body += GAP + 178.;
    }
    if f.days.len() > 1 {
        body += GAP + daily_card_height(f.days.len());
    }
    if has_detail_grid(f) {
        body += GAP + detail_grid_height(f);
    }
    (TOP + body + FOOTER + 12.)
        .min(568.)
        .min((work - 96.).max(1.))
}

fn uv_label(uv: u32) -> (&'static str, Color) {
    match uv {
        0..=2 => ("Low", rgb(0x86efac)),
        3..=5 => ("Moderate", rgb(0xfde047)),
        6..=7 => ("High", rgb(0xfdba74)),
        8..=10 => ("Very high", rgb(0xfca5a5)),
        _ => ("Extreme", rgb(0xd8b4fe)),
    }
}

fn forecast_summary(f: &Forecast, slots: &[HourForecast]) -> String {
    if let Some(wet) = slots
        .iter()
        .find(|h| h.precip_prob.is_some_and(|p| p >= 50))
    {
        let kind = if matches!(wet.weather_code, 71..=77 | 85 | 86) {
            "Snow"
        } else if matches!(wet.weather_code, 95..=99) {
            "Storms"
        } else {
            "Rain"
        };
        return format!(
            "{kind} likely around {} ({}%). {}.",
            wet.time,
            wet.precip_prob.unwrap_or(50),
            f.range.replace("   ", ", ")
        );
    }
    if let Some(today) = f.days.first() {
        format!(
            "{}. Highs near {} and lows around {}.",
            f.condition, today.high, today.low
        )
    } else {
        format!("{}. {}.", f.condition, f.range.replace("   ", ", "))
    }
}

fn compact_temp(temp: &str) -> String {
    temp.trim_end_matches(['C', 'F']).trim().to_owned()
}

fn hero_section(t: Theme, f: &Forecast) -> El {
    let white = Color::WHITE;
    let soft = Color::WHITE.alpha(0.84);
    let icon = weather_icon(f.weather_code, f.is_day, 56., t.scale);
    let big_temp = compact_temp(&f.temp);

    let mut sub_bits = Vec::new();
    if let Some(today) = f.days.first() {
        sub_bits.push(format!("\u{2191} {}  \u{2193} {}", today.high, today.low));
    } else {
        sub_bits.push(f.range.replace("   ", "  "));
    }
    if let Some(feels) = &f.feels_like {
        sub_bits.push(format!("Feels like {feels}"));
    }

    el().key("weather-hero")
        .size(WIDTH, 114.)
        .min_h(114.)
        .inert()
        .child(label(big_temp, 52., 300., white).absolute(4., 6.))
        .child(
            col()
                .size(210., 40.)
                .absolute(6., 70.)
                .gap(2.)
                .child(label(sub_bits[0].clone(), 12.5, 500., soft))
                .child(label(
                    sub_bits.get(1).cloned().unwrap_or_default(),
                    12.,
                    400.,
                    Color::WHITE.alpha(0.74),
                )),
        )
        .child(
            col()
                .size(134., 98.)
                .absolute(WIDTH - 134., 8.)
                .items_end()
                .justify_center()
                .gap(4.)
                .child(el().size(56., 56.).pixels(&icon))
                .child(label(f.condition, 14., 600., white).max_w(134.).truncate()),
        )
}

fn hourly_card(t: Theme, f: &Forecast) -> El {
    let white = Color::WHITE;
    let muted = Color::WHITE.alpha(0.74);

    let fallback: Vec<HourForecast>;
    let slots: &[HourForecast] = if !f.hourly_detail.is_empty() {
        &f.hourly_detail
    } else {
        fallback = f
            .hours
            .iter()
            .map(|(time, temp)| {
                let parsed = temp
                    .trim_end_matches(['°', 'C', 'F'])
                    .trim()
                    .parse::<f32>()
                    .unwrap_or(f.temp_val);
                HourForecast {
                    time: time.clone(),
                    temp: temp.clone(),
                    temp_val: parsed,
                    weather_code: f.weather_code,
                    precip_prob: None,
                    is_day: f.is_day,
                }
            })
            .collect();
        &fallback
    };

    let summary = forecast_summary(f, slots);
    let gap = 2.;
    let slot_w = if slots.len() <= 6 {
        ((WIDTH - 20. - gap * slots.len().saturating_sub(1) as f32) / slots.len().max(1) as f32)
            .max(50.)
    } else {
        56.
    };
    let total_w =
        (slots.len() as f32 * slot_w + slots.len().saturating_sub(1) as f32 * gap).max(WIDTH - 20.);
    let temps: Vec<f32> = slots.iter().map(|h| h.temp_val).collect();
    let curve = hourly_curve(&temps, slot_w, gap, 32., t.scale);

    let mut top_row = row().size(total_w, 66.).absolute(0., 2.).gap(gap);
    let mut bot_row = row().size(total_w, 20.).absolute(0., 102.).gap(gap);
    for h in slots {
        let icon = weather_icon(h.weather_code, h.is_day, 24., t.scale);
        top_row = top_row.child(
            col()
                .size(slot_w, 66.)
                .min_w(slot_w)
                .center()
                .gap(4.)
                .child(label(&h.time, 11., 450., muted))
                .child(el().size(24., 24.).pixels(&icon).inert())
                .child(label(&h.temp, 13.5, 650., white)),
        );
        let pct = h.precip_prob.unwrap_or(0);
        let drop = droplet_icon(pct, 11., t.scale);
        let pct_ink = if pct >= 30 {
            rgb(0x93c5fd)
        } else {
            Color::WHITE.alpha(0.68)
        };
        bot_row = bot_row.child(
            row()
                .size(slot_w, 20.)
                .min_w(slot_w)
                .center()
                .gap(2.)
                .child(el().size(11., 11.).pixels(&drop).inert())
                .child(label(format!("{pct}%"), 10.5, 500., pct_ink)),
        );
    }

    let canvas = el()
        .size(total_w, 124.)
        .min_w(total_w)
        .child(top_row)
        .child(
            el().size(total_w, 32.)
                .absolute(0., 68.)
                .pixels(&curve)
                .inert(),
        )
        .child(bot_row);

    let strip = row()
        .key("weather-hourly-strip")
        .size(WIDTH - 20., 126.)
        .absolute(10., 46.)
        .scroll_x()
        .child(canvas);

    el().key("weather-hourly")
        .size(WIDTH, 178.)
        .min_h(178.)
        .radius(12.)
        .fill(glass_card_fill())
        .border(1. / t.scale, glass_card_border())
        .child(
            label(summary, 12., 500., Color::WHITE.alpha(0.92))
                .w(WIDTH - 28.)
                .truncate()
                .absolute(14., 12.)
                .inert(),
        )
        .child(
            el().absolute(14., 36.)
                .size(WIDTH - 28., 1. / t.scale)
                .fill(Color::WHITE.alpha(0.14))
                .inert(),
        )
        .child(strip)
}

fn daily_card(t: Theme, f: &Forecast, days: &[DayForecast]) -> El {
    let h = daily_card_height(days.len());
    let white = Color::WHITE;
    let muted = Color::WHITE.alpha(0.72);
    let week_min = days.iter().map(|d| d.low_val).fold(f32::INFINITY, f32::min);
    let week_max = days
        .iter()
        .map(|d| d.high_val)
        .fold(f32::NEG_INFINITY, f32::max);
    let bar_w = 114.;

    let mut card = el()
        .key("weather-daily")
        .size(WIDTH, h)
        .min_h(h)
        .radius(12.)
        .fill(glass_card_fill())
        .border(1. / t.scale, glass_card_border())
        .child(
            row()
                .absolute(14., 11.)
                .center_y()
                .gap(6.)
                .inert()
                .child(glyph('\u{e787}', 11., Color::WHITE.alpha(0.72)))
                .child(label(
                    format!("{}-Day Forecast", days.len()),
                    11.5,
                    600.,
                    Color::WHITE.alpha(0.78),
                )),
        )
        .child(
            el().absolute(14., 33.)
                .size(WIDTH - 28., 1. / t.scale)
                .fill(Color::WHITE.alpha(0.14))
                .inert(),
        );

    for (i, d) in days.iter().enumerate() {
        let y = 37. + i as f32 * 34.;
        if i > 0 {
            card = card.child(
                el().absolute(14., y)
                    .size(WIDTH - 28., 1. / t.scale)
                    .fill(Color::WHITE.alpha(0.10))
                    .inert(),
            );
        }
        let icon = weather_icon(d.weather_code, true, 22., t.scale);
        let bar = temp_range_bar(
            d.low_val,
            d.high_val,
            week_min,
            week_max,
            (i == 0).then_some(f.temp_val),
            f.fahrenheit,
            bar_w,
            t.scale,
        );

        card = card
            .child(
                label(&d.label, 12.5, if i == 0 { 650. } else { 500. }, white)
                    .absolute(14., y + 8.)
                    .inert(),
            )
            .child(
                el().size(22., 22.)
                    .absolute(70., y + 6.)
                    .pixels(&icon)
                    .inert(),
            );

        if let Some(p) = d.precip_prob.filter(|&p| p >= 15) {
            card = card.child(
                row()
                    .size(30., 16.)
                    .absolute(94., y + 9.)
                    .justify_end()
                    .inert()
                    .child(label(format!("{p}%"), 10.5, 650., rgb(0x7dd3fc))),
            );
        }

        card = card
            .child(
                row()
                    .size(34., 16.)
                    .absolute(130., y + 8.)
                    .justify_end()
                    .inert()
                    .child(label(&d.low, 12.5, 500., muted)),
            )
            .child(
                el().size(bar_w, 12.)
                    .absolute(172., y + 11.)
                    .pixels(&bar)
                    .inert(),
            )
            .child(
                row()
                    .size(34., 16.)
                    .absolute(WIDTH - 48., y + 8.)
                    .justify_end()
                    .inert()
                    .child(label(&d.high, 12.5, 650., white)),
            );
    }
    card
}

fn detail_grid(s: &State, t: Theme, f: &Forecast) -> El {
    let white = Color::WHITE;
    let muted = Color::WHITE.alpha(0.72);
    let tile_w = (WIDTH - 8.) * 0.5;
    let mut tiles: Vec<El> = Vec::new();

    if let Some(h) = f.humidity {
        let drop = droplet_icon(h, 13., t.scale);
        let fill_w = ((tile_w - 24.) * (h.min(100) as f32 / 100.)).max(4.);
        tiles.push(tip(
            s,
            el().size(tile_w, 64.)
                .radius(12.)
                .fill(glass_card_fill())
                .border(1. / t.scale, glass_card_border())
                .child(
                    row()
                        .absolute(12., 10.)
                        .center_y()
                        .gap(5.)
                        .inert()
                        .child(el().size(13., 13.).pixels(&drop))
                        .child(label("Humidity", 11., 600., muted)),
                )
                .child(
                    label(format!("{h}%"), 18., 600., white)
                        .absolute(12., 28.)
                        .inert(),
                )
                .child(
                    el().size(tile_w - 24., 3.5)
                        .absolute(12., 53.)
                        .radius(2.)
                        .fill(Color::WHITE.alpha(0.18))
                        .inert()
                        .child(el().size(fill_w, 3.5).radius(2.).fill(rgb(0x7dd3fc))),
                ),
            format!("Relative humidity: {h}%"),
        ));
    }

    if let Some(w) = &f.wind {
        tiles.push(tip(
            s,
            el().size(tile_w, 64.)
                .radius(12.)
                .fill(glass_card_fill())
                .border(1. / t.scale, glass_card_border())
                .child(
                    row()
                        .absolute(12., 10.)
                        .center_y()
                        .gap(5.)
                        .inert()
                        .child(glyph('\u{e9ca}', 12., rgb(0x99f6e4)))
                        .child(label("Wind", 11., 600., muted)),
                )
                .child(
                    label(w, 16., 600., white)
                        .w(tile_w - 24.)
                        .truncate()
                        .absolute(12., 31.)
                        .inert(),
                ),
            format!("Wind speed and direction: {w}"),
        ));
    }

    if let Some(uv) = f.uv_index {
        let (lvl, badge_ink) = uv_label(uv);
        let fill_w = ((tile_w - 24.) * ((uv.min(11) as f32) / 11.)).max(6.);
        tiles.push(tip(
            s,
            el().size(tile_w, 64.)
                .radius(12.)
                .fill(glass_card_fill())
                .border(1. / t.scale, glass_card_border())
                .child(
                    row()
                        .absolute(12., 10.)
                        .center_y()
                        .gap(5.)
                        .inert()
                        .child(glyph('\u{e706}', 12., rgb(0xfde047)))
                        .child(label("UV Index", 11., 600., muted)),
                )
                .child(
                    row()
                        .absolute(12., 28.)
                        .center_y()
                        .gap(6.)
                        .inert()
                        .child(label(format!("{uv}"), 18., 600., white))
                        .child(label(lvl, 12.5, 600., badge_ink)),
                )
                .child(
                    el().size(tile_w - 24., 3.5)
                        .absolute(12., 53.)
                        .radius(2.)
                        .fill(Color::WHITE.alpha(0.18))
                        .inert()
                        .child(el().size(fill_w, 3.5).radius(2.).fill(badge_ink)),
                ),
            format!("Max UV index today: {uv} ({lvl})"),
        ));
    }

    if let (Some(sr), Some(ss)) = (&f.sunrise, &f.sunset) {
        tiles.push(tip(
            s,
            el().size(tile_w, 64.)
                .radius(12.)
                .fill(glass_card_fill())
                .border(1. / t.scale, glass_card_border())
                .child(
                    row()
                        .absolute(12., 10.)
                        .center_y()
                        .gap(5.)
                        .inert()
                        .child(glyph('\u{e706}', 12., rgb(0xfdba74)))
                        .child(label("Daylight", 11., 600., muted)),
                )
                .child(
                    row()
                        .size(tile_w - 24., 18.)
                        .absolute(12., 27.)
                        .justify_between()
                        .center_y()
                        .inert()
                        .child(label("Sunrise", 11.5, 450., muted))
                        .child(label(sr, 12.5, 600., white)),
                )
                .child(
                    row()
                        .size(tile_w - 24., 18.)
                        .absolute(12., 43.)
                        .justify_between()
                        .center_y()
                        .inert()
                        .child(label("Sunset", 11.5, 450., muted))
                        .child(label(ss, 12.5, 600., rgb(0xfed7aa))),
                ),
            format!("Sunrise {sr} · Sunset {ss}"),
        ));
    }

    let mut grid = col()
        .key("weather-metrics")
        .size(WIDTH, detail_grid_height(f))
        .min_h(detail_grid_height(f))
        .gap(8.);
    let mut iter = tiles.into_iter();
    while let Some(a) = iter.next() {
        let mut r = row().size(WIDTH, 64.).gap(8.).child(a);
        if let Some(b) = iter.next() {
            r = r.child(b);
        }
        grid = grid.child(r);
    }
    grid
}

fn sky_action_btn(key: &str, title: &str, icon: char, x: f32, t: Theme) -> El {
    btn(key, title, t)
        .size(28., 28.)
        .absolute(x, 9.)
        .radius(14.)
        .fill(Color::WHITE.alpha(0.14))
        .hover_fill(Color::WHITE.alpha(0.24))
        .border(1. / t.scale, Color::WHITE.alpha(0.22))
        .child(glyph(icon, 12., Color::WHITE))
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

    let (sky_code, sky_day) = match data {
        Some((_, v)) => match &v.payload {
            LivePayload::Weather(f) => (f.weather_code, f.is_day),
            _ => (1, true),
        },
        None => (1, true),
    };
    let sky = sky_backdrop(sky_code, sky_day, PANEL_W, height, t.scale);
    panel = panel.child(
        el().size(PANEL_W, height)
            .radius(8.)
            .clip_rounded(8.)
            .pixels(&sky)
            .inert(),
    );

    let open_btn = tip(
        s,
        sky_action_btn(
            "launch-Open Weather",
            "Open Weather",
            '\u{e8a7}',
            PANEL_W - PAD - 28.,
            t,
        )
        .disabled(app.is_none() && !has_data)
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
        sky_action_btn(
            "weather-refresh",
            "Refresh weather",
            '\u{e72c}',
            PANEL_W - PAD - 62.,
            t,
        )
        .disabled(binding_for_refresh.is_none())
        .on_press(move |s: &mut State| {
            if let Some(b) = &binding_for_refresh {
                s.live.invalidate(b);
            }
        }),
        "Refresh forecast",
    );

    let Some((_, v)) = data else {
        return panel
            .child(glyph('\u{e706}', 15., Color::WHITE).absolute(16., 15.))
            .child(
                label("Weather", 16.5, 650., Color::WHITE)
                    .role("heading")
                    .absolute(38., 12.),
            )
            .child(open_btn)
            .child(
                el().size(WIDTH, 92.)
                    .absolute(PAD, TOP)
                    .radius(12.)
                    .fill(glass_card_fill())
                    .border(1. / t.scale, glass_card_border())
                    .child(
                        label(
                            "Enable a live Weather tile in Start to see current conditions, hourly trends, and the 6-day forecast here.",
                            12.5,
                            450.,
                            Color::WHITE.alpha(0.88),
                        )
                        .w(WIDTH - 28.)
                        .absolute(14., 20.),
                    ),
            );
    };
    let LivePayload::Weather(f) = &v.payload else {
        return panel;
    };

    let footer_y = (height - FOOTER).max(TOP);
    panel = panel
        .child(glyph('\u{e707}', 14., Color::WHITE.alpha(0.92)).absolute(16., 16.))
        .child(
            label(&f.city, 16.5, 650., Color::WHITE)
                .role("heading")
                .w(PANEL_W - 122.)
                .truncate()
                .absolute(36., 12.),
        )
        .child(refresh_btn)
        .child(open_btn)
        .child(
            label("Open-Meteo", 10.5, 450., Color::WHITE.alpha(0.64)).absolute(PAD, footer_y + 6.),
        )
        .child(
            row()
                .size(160., 16.)
                .absolute(PANEL_W - PAD - 160., footer_y + 6.)
                .justify_end()
                .inert()
                .child(label(
                    if f.is_day { "Daytime" } else { "Night" },
                    10.5,
                    450.,
                    Color::WHITE.alpha(0.64),
                )),
        );

    let body_h = (height - TOP - FOOTER - 6.).max(1.);
    let mut list = col()
        .key("weather-list")
        .size(WIDTH, body_h)
        .absolute(PAD, TOP)
        .scroll(ScrollSpec::default())
        .gap(GAP)
        .child(hero_section(t, f));

    if hourly_count(f) > 0 {
        list = list.child(hourly_card(t, f));
    }
    if f.days.len() > 1 {
        list = list.child(daily_card(t, f, &f.days));
    }
    if has_detail_grid(f) {
        list = list.child(detail_grid(s, t, f));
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
    let s = State::new(Prefs::default(), true);
    assert_eq!(weather_height(&s, 1080.), 176.);
    assert_eq!(compact_temp("18°C"), "18°");
    assert_eq!(compact_temp("72°F"), "72°");
}
