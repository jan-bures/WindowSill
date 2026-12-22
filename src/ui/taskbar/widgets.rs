use super::*;
use crate::{
    adapters::{LivePayload, TileAction, TileSnapshot},
    board::AdapterBinding,
    taskbar::ai_usage,
};
use TileAction::*;
use Widget::*;

fn info(w: Widget) -> (&'static str, char, Surface) {
    match w {
        Weather => ("Weather", '\u{e706}', Surface::Weather),
        Phone => ("Phone Link", '\u{e8ea}', Surface::Phone),
        AiUsage => ("AI Usage", '\u{e734}', Surface::AiUsage),
        NowPlaying => ("Now Playing", '\u{e8d6}', Surface::NowPlaying),
        _ => unreachable!(),
    }
}
pub(super) fn source(s: &State, widget: Widget) -> Option<(&AdapterBinding, &TileSnapshot)> {
    if widget == NowPlaying {
        let tile_media = s.prefs.apps().find_map(|tile| {
            let v = s.live.widget(tile)?;
            matches!(
                &v.payload,
                LivePayload::Spotify { title, .. } if !title.trim().is_empty()
            )
            .then_some((&tile.adapter, v))
        });
        if let Some((b, v)) = s.live.now_playing() {
            // If NowPlaying is showing Spotify and a connected Spotify tile has
            // the same track, prefer the tile so OAuth Library Save stays enabled.
            if let (
                LivePayload::Spotify {
                    source: crate::adapters::MediaSource::Spotify,
                    title,
                    artist,
                    ..
                },
                Some((tb, tv)),
            ) = (&v.payload, tile_media)
                && let LivePayload::Spotify {
                    source: crate::adapters::MediaSource::Spotify,
                    title: t_title,
                    artist: t_artist,
                    ..
                } = &tv.payload
                && t_title == title
                && t_artist == artist
            {
                return Some((tb, tv));
            }
            return Some((b, v));
        }
        return tile_media;
    }
    s.prefs.apps().find_map(|tile| {
        let v = s.live.widget(tile)?;
        if match (widget, &v.payload) {
            (Weather, LivePayload::Weather(_)) => true,
            _ => false,
        } {
            Some((&tile.adapter, v))
        } else {
            None
        }
    })
}
fn phone_badge_count(s: &State) -> u32 {
    s.phone.card.as_ref().map_or(0, |c| c.notification_count())
}
fn phone_badge_extra(count: u32, size: TaskbarSize) -> f32 {
    if count == 0 {
        0.
    } else if count > 99 {
        size.pick(12., 10.)
    } else if count >= 10 {
        size.pick(9., 7.5)
    } else {
        size.pick(6., 5.)
    }
}
fn battery(s: &State) -> String {
    let raw = s
        .phone
        .card
        .as_ref()
        .and_then(|c| {
            c.status_items
                .iter()
                .filter_map(|b| b.text.as_deref())
                .find(|x| x.ends_with('%'))
        })
        .unwrap_or("—");
    if let Some(num) = raw.strip_suffix('%') {
        format!("{}%", num.trim())
    } else {
        raw.into()
    }
}
fn weather_text(s: &State) -> String {
    if let Some((_, v)) = source(s, Weather)
        && let LivePayload::Weather(f) = &v.payload
    {
        f.temp.trim_end_matches(['F', 'C']).trim().into()
    } else {
        "—".into()
    }
}
fn text_width(text: &str, font: f32) -> f32 {
    text.chars()
        .map(|ch| match ch {
            ' ' | '.' | ',' | ':' | '!' | 'i' | 'l' | 'I' | '1' => 0.34,
            '°' | '-' | '–' | '/' => 0.42,
            'm' | 'w' | 'M' | 'W' | '%' | '—' => 0.86,
            'A'..='Z' => 0.68,
            '0'..='9' => 0.58,
            _ => 0.55,
        })
        .sum::<f32>()
        * font
}
fn measure_width(value: &str, font: f32, weight: f32) -> f32 {
    let scale = if weight >= 580. { 1.08 } else { 1.02 };
    (text_width(value, font) * scale).ceil()
}
pub(crate) fn marquee_offset(elapsed: f32, full_w: f32, viewport_w: f32) -> Option<(f32, f32)> {
    if full_w <= viewport_w + 1. {
        return None;
    }
    const LEAD_PAUSE: f32 = 0.35;
    const LOOP_PAUSE: f32 = 0.65;
    const SPEED: f32 = 34.;
    const GAP: f32 = 36.;
    if elapsed < LEAD_PAUSE {
        return None;
    }
    let span = full_w + GAP + 6.;
    let scroll_dur = span / SPEED;
    let cycle = scroll_dur + LOOP_PAUSE;
    let t = (elapsed - LEAD_PAUSE) % cycle;
    Some(((t * SPEED).min(span), span))
}
fn marquee_line(
    value: &str,
    font_size: f32,
    weight: f32,
    line_h: f32,
    color: Color,
    viewport_w: f32,
    elapsed: Option<f32>,
) -> El {
    let f = style(font_size, weight).lh(line_h);
    let full_w = measure_width(value, font_size, weight);
    if let Some((offset, span)) = elapsed.and_then(|e| marquee_offset(e, full_w, viewport_w)) {
        let copy_w = full_w + 48.;
        el().size(viewport_w, line_h)
            .clip_rounded(0.)
            .inert()
            .child(
                text(value)
                    .font(f)
                    .color(color)
                    .w(copy_w)
                    .absolute(-offset, 0.),
            )
            .child(
                text(value)
                    .font(f)
                    .color(color)
                    .w(copy_w)
                    .absolute(span - offset, 0.),
            )
    } else {
        text(value)
            .font(f)
            .color(color)
            .size(viewport_w, line_h)
            .truncate()
            .inert()
    }
}
mod gauges;
use crate::taskbar::AiPillStyle;

fn step(size: TaskbarSize, style: AiPillStyle) -> f32 {
    match style {
        AiPillStyle::Rings => size.pick(32., 28.),
        AiPillStyle::ConcentricRings => size.pick(34., 30.),
        AiPillStyle::CompactText => size.pick(60., 54.),
    }
}
pub(super) fn usage_shrink(s: &State, width: f32, excess: f32) -> f32 {
    let prefs = &s.prefs.taskbar;
    let pitch = step(prefs.size, prefs.ai_pill_style);
    ((excess / pitch).ceil() * pitch).min((width - 8. - pitch).max(0.))
}
fn usage_face(s: &State, t: Theme, id: u64, center: f32, n: f32, face: El) -> El {
    let prefs = &s.prefs.taskbar;
    let left = prefs.ai_usage_show_left;
    let size = prefs.size;
    let style = prefs.ai_pill_style;
    let pitch = step(size, style);
    let mode = if left { "left" } else { "used" };
    let usage = &s.shell.usage;
    let mut help = vec![format!("AI Usage · {mode}")];
    let mut cells = row()
        .size(n - 8., size.metrics().pill_h - 8.)
        .center_y()
        .scroll_x();
    for p in usage.active() {
        let elapsed = usage.elapsed(p);
        let selected_idx = p
            .selected_window_index(prefs.ai_usage_selected.get(&p.name).map(String::as_str))
            .unwrap_or(0);
        let order = p.concentric_order();
        let format_win = |w: &ai_usage::Window, prefix: &str, suffix: &str| {
            let pct = w.percent(left);
            if let Some(even) = w.even_pace_percent(elapsed, left) {
                format!("{prefix}{} {pct}% (pace {even}%){suffix}", w.name)
            } else {
                format!("{prefix}{} {pct}%{suffix}", w.name)
            }
        };
        let summary = if style == AiPillStyle::ConcentricRings && order.len() > 1 {
            order
                .iter()
                .enumerate()
                .map(|(slot, &idx)| {
                    let ring = match (order.len(), slot) {
                        (_, 0) => " · outer",
                        (3, 1) => " · mid",
                        _ => " · inner",
                    };
                    format_win(&p.windows[idx], "", ring)
                })
                .collect::<Vec<_>>()
                .join(" · ")
        } else {
            p.windows
                .iter()
                .enumerate()
                .map(|(idx, w)| {
                    let mark = if idx == selected_idx && p.windows.len() > 1 {
                        "• "
                    } else {
                        ""
                    };
                    format_win(w, mark, "")
                })
                .collect::<Vec<_>>()
                .join(" · ")
        };
        help.push(format!("{}  {summary}", p.name));
        let sel = &p.windows[selected_idx];
        let pct = sel.percent(left);
        let mut cell = row()
            .size(pitch, size.metrics().pill_h - 8.)
            .center()
            .gap(4.);
        cell = match style {
            AiPillStyle::Rings => cell.child(gauges::icon(
                &p.name,
                &[gauges::Ring {
                    pct,
                    left,
                    target: sel.even_pace_percent(elapsed, left),
                }],
                s.prefs.dark,
                size.pick(26., 23.),
                t.scale,
            )),
            AiPillStyle::ConcentricRings => {
                let rings: Vec<gauges::Ring> = order
                    .iter()
                    .map(|&idx| {
                        let w = &p.windows[idx];
                        gauges::Ring {
                            pct: w.percent(left),
                            left,
                            target: w.even_pace_percent(elapsed, left),
                        }
                    })
                    .collect();
                cell.child(gauges::icon(
                    &p.name,
                    &rings,
                    s.prefs.dark,
                    size.pick(28., 24.),
                    t.scale,
                ))
            }
            AiPillStyle::CompactText => cell
                .child(gauges::icon(
                    &p.name,
                    &[],
                    s.prefs.dark,
                    size.pick(16., 14.),
                    t.scale,
                ))
                .child(label(format!("{pct}%"), size.pick(12.5, 11.5), 650., t.fg)),
        };
        cells = cells.child(cell.min_w(pitch).inert());
    }
    let face = if help.len() == 1 {
        let (title, details) = if usage.loading {
            ("AI …", "Reading usage…")
        } else {
            ("AI", "No provider data available")
        };
        help.push(details.into());
        face.child(label(title, 12.5, 600., t.fg))
    } else {
        face.child(cells)
    };
    let tooltip_lines = help.clone();
    let help = help.join("\n");
    face.label(&help)
        .on_hover_change(move |s: &mut State, on, tx| {
            if on {
                s.schedule_ai_tooltip(id, center, tooltip_lines.clone(), tx);
            } else {
                s.clear_ai_tooltip();
            }
        })
}
fn cover(v: &TileSnapshot, t: Theme, n: f32) -> El {
    let art = row()
        .size(n, n)
        .min_w(n)
        .center()
        .clip_rounded(n / 6.)
        .fill(t.hot);
    if let Some(im) = &v.artwork {
        art.pixels_fit(im, SurfaceFit::Fill)
    } else {
        art.child(glyph(info(NowPlaying).1, n * 0.52, t.accent))
    }
}
fn media_button(
    t: Theme,
    binding: &AdapterBinding,
    v: &TileSnapshot,
    action: TileAction,
    inline_size: Option<f32>,
) -> El {
    let (key, name, ch) = match action {
        SpotifyPlay => ("toggle", "Play", '\u{e768}'),
        SpotifyPause => ("toggle", "Pause", '\u{e769}'),
        SpotifyPrevious => ("prev", "Previous", '\u{e892}'),
        SpotifyNext => ("next", "Next", '\u{e893}'),
        SpotifyUnsave => ("heart", "Remove from Library", '\u{eb52}'),
        _ => ("heart", "Save to Library", '\u{eb51}'),
    };
    let LivePayload::Spotify { track, .. } = v.payload else {
        return el();
    };
    let binding = binding.clone();
    let generation = v.generation;
    let inline = inline_size.is_some();
    let n = inline_size.unwrap_or(38.);
    let enabled = v.actions.contains(&action);
    let primary = key == "toggle" && !inline;
    let mut button = btn(
        format!("{}-{key}", if inline { "mini" } else { "player" }),
        name,
        t,
    )
    .size(n, n)
    .radius(n / 2.)
    .disabled(!enabled)
    .child(glyph(
        ch,
        if inline { 13. } else { 17. },
        if !enabled {
            t.muted.alpha(0.45)
        } else if primary {
            t.on_accent
        } else if action == SpotifyUnsave {
            rgb(0x17b876)
        } else {
            t.fg
        },
    ))
    .on_press(move |s: &mut State| {
        s.live.media_action(&binding, generation, track, action);
    });
    if primary {
        button = button.fill(t.accent).hover_fill(t.accent.alpha(0.85));
    }
    button
}

pub(super) fn width(s: &State, w: Widget, mode: u8) -> f32 {
    let size = s.prefs.taskbar.size;
    let font = size.pick(12.5, 11.5);
    if w == NowPlaying && source(s, w).is_none() {
        return if s.shell.edit_mode {
            if mode == 2 {
                size.pick(36., 30.)
            } else {
                size.pick(78., 68.)
            }
        } else {
            0.
        };
    }
    if w == AiUsage {
        let count = s.shell.usage.active().count();
        return if count == 0 {
            54.
        } else {
            8. + count as f32 * step(size, s.prefs.taskbar.ai_pill_style)
        };
    }
    match (mode, w) {
        (2, _) => size.pick(36., 30.),
        (_, Weather) => {
            let text = weather_text(s);
            (size.pick(16., 12.)
                + size.pick(18., 16.)
                + size.pick(5., 4.)
                + text_width(&text, font))
            .ceil()
            .clamp(size.pick(46., 40.), size.pick(78., 68.))
        }
        (_, Phone) => {
            let text = battery(s);
            let badge_extra = phone_badge_extra(phone_badge_count(s), size);
            (size.pick(16., 12.)
                + size.pick(18., 16.)
                + badge_extra
                + size.pick(5., 4.)
                + text_width(&text, font))
            .ceil()
            .clamp(size.pick(46., 40.), size.pick(88., 76.))
        }
        (1, NowPlaying) => size.pick(72., 60.),
        (_, NowPlaying) => {
            let (title, artist) = source(s, NowPlaying)
                .and_then(|(_, v)| match &v.payload {
                    LivePayload::Spotify { title, artist, .. } => {
                        Some((title.as_str(), artist.as_str()))
                    }
                    _ => None,
                })
                .unwrap_or(("Music", ""));
            let title_font = size.pick(12., 11.);
            let artist_font = size.pick(10.5, 9.5);
            let text_w = measure_width(title, title_font, 600.).max(measure_width(
                artist,
                artist_font,
                450.,
            ));
            let controls = size.pick(28., 24.) * 2. + 4.;
            let face_w = (size.pick(16., 12.) + size.pick(26., 22.) + size.pick(7., 5.) + text_w)
                .ceil()
                .clamp(size.pick(84., 72.), size.pick(144., 124.));
            (face_w + controls + 4.).min(size.pick(208., 180.))
        }
        _ => unreachable!(),
    }
}
pub(super) fn item(s: &State, t: Theme, id: u64, widget: Widget, center: f32, n: f32) -> El {
    let size = s.prefs.taskbar.size;
    let h = metrics(s).pill_h;
    let media = source(s, NowPlaying).or_else(|| {
        let (b, v) = s.shell.motion.bars.get(&id)?.last_song.as_ref()?;
        Some((b, v))
    });
    let (name, mut icon, kind) = info(widget);
    let mut item = el()
        .size(n, h)
        .on_secondary_press(move |s: &mut State, _, tx| {
            s.show_surface(id, String::new(), center, Surface::Menu, tx)
        });
    let mut tint = t.accent;
    let mut title = String::new();
    let mut artist = String::new();
    let mut art = None;
    let mut controls = 0.;
    let mut badge_count = 0u32;
    match widget {
        Weather => {
            if let Some((_, v)) = source(s, Weather)
                && let LivePayload::Weather(f) = &v.payload
            {
                title = f.temp.trim_end_matches(['F', 'C']).trim().into();
                icon = tiles::sky(f.weather_code).2;
                if f.weather_code <= 2 {
                    tint = rgb(0xf49b15)
                }
            } else {
                title = "—".into()
            }
        }
        Phone => {
            tint = t.fg;
            title = battery(s);
            badge_count = phone_badge_count(s);
        }
        AiUsage => {}
        NowPlaying => {
            if let Some((binding, v)) = media
                && let LivePayload::Spotify {
                    playing,
                    title: track,
                    artist: track_artist,
                    ..
                } = &v.payload
            {
                art = Some(cover(v, t, size.pick(26., 22.)));
                if n >= size.pick(72., 60.) {
                    let button = size.pick(28., 24.);
                    let y = (h - button) / 2.;
                    controls = button * if n > 120. { 2. } else { 1. } + 4.;
                    item = item.child(
                        media_button(
                            t,
                            binding,
                            v,
                            if *playing { SpotifyPause } else { SpotifyPlay },
                            Some(button),
                        )
                        .absolute(n - controls, y),
                    );
                    if n > 120. {
                        title = track.clone();
                        artist = track_artist.trim().to_owned();
                        item = item.child(
                            media_button(t, binding, v, SpotifyNext, Some(button))
                                .absolute(n - button - 4., y),
                        );
                    }
                }
            } else {
                title = "Music".into()
            }
        }
        _ => unreachable!(),
    }
    let face_w = n - controls - 4.;
    let mut face = btn(format!("widget-{widget:?}"), name, t)
        .size(face_w, h - 6.)
        .absolute(2., 3.)
        .gap(size.pick(6., 4.))
        .radius(size.pick(9., 7.))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.show_surface(id, String::new(), center, kind, tx)
        });
    let face_h = h - 6.;
    if widget == AiUsage {
        face = usage_face(s, t, id, center, n, face);
    } else if widget == NowPlaying && n - controls >= size.pick(44., 38.) && !title.is_empty() {
        let art_s = size.pick(26., 22.);
        let pad_l = size.pick(6., 5.);
        let pad_r = size.pick(6., 5.);
        let gap = size.pick(7., 5.);
        let (cover_el, icon_w) = if let Some(a) = art {
            (a.absolute(pad_l, ((face_h - art_s) / 2.).round()), art_s)
        } else {
            let gs = size.pick(18., 16.);
            (
                glyph(icon, gs, tint).absolute(pad_l, ((face_h - gs) / 2.).round()),
                gs,
            )
        };
        let text_x = pad_l + icon_w + gap;
        let text_w = (face_w - text_x - pad_r).max(16.);
        let title_font = size.pick(12., 11.);
        let title_lh = size.pick(15., 13.5);
        let artist_font = size.pick(10.5, 9.5);
        let artist_lh = size.pick(13.5, 12.);
        let has_artist = !artist.is_empty();
        let overflows = measure_width(&title, title_font, 600.) > text_w + 1.
            || (has_artist && measure_width(&artist, artist_font, 450.) > text_w + 1.);
        let elapsed = s
            .shell
            .media_marquee
            .as_ref()
            .filter(|(m, _, track_key)| {
                *m == crate::taskbar::MediaMarquee::Pill(id) && track_key == &title
            })
            .map(|(_, started, _)| started.elapsed().as_secs_f32());
        let total_h = if has_artist {
            title_lh + artist_lh
        } else {
            title_lh
        };
        let text_y = ((face_h - total_h) / 2.).round();
        let mut stack = el()
            .size(text_w, total_h)
            .absolute(text_x, text_y)
            .inert()
            .child(marquee_line(
                &title, title_font, 600., title_lh, t.fg, text_w, elapsed,
            ));
        if has_artist {
            stack = stack.child(
                marquee_line(
                    &artist,
                    artist_font,
                    450.,
                    artist_lh,
                    t.muted,
                    text_w,
                    elapsed,
                )
                .absolute(0., title_lh),
            );
        }
        let hover_title = title.clone();
        face = face
            .child(cover_el)
            .child(stack)
            .on_hover_change(move |s: &mut State, on, tx| {
                let target = crate::taskbar::MediaMarquee::Pill(id);
                if on && overflows {
                    s.shell.media_marquee = Some((target, Instant::now(), hover_title.clone()));
                    s.poll_motion(tx);
                    tx.instant();
                } else if !on
                    && s.shell
                        .media_marquee
                        .as_ref()
                        .is_some_and(|(m, _, _)| *m == target)
                {
                    s.shell.media_marquee = None;
                    tx.instant();
                }
            });
    } else if badge_count > 0 {
        let icon_s = size.pick(17., 15.);
        let extra = phone_badge_extra(badge_count, size);
        let icon_w = icon_s + extra;
        let (badge, bw, _) = super::status_count_badge(s, "phone-badge", badge_count, 1.);
        face = face.child(
            el().size(icon_w, face_h)
                .min_w(icon_w)
                .child(glyph(icon, icon_s, tint).absolute(0., (face_h - icon_s) / 2.))
                .child(badge.absolute((icon_w - bw).max(0.), size.pick(3., 2.))),
        );
    } else {
        let icon_s = if widget == Phone {
            size.pick(17., 15.)
        } else {
            size.pick(18., 16.)
        };
        face = face.child(art.unwrap_or_else(|| glyph(icon, icon_s, tint)));
    }
    if widget != AiUsage && widget != NowPlaying && n - controls >= size.pick(44., 38.) {
        let (font_size, font_weight) = if widget == Phone {
            (size.pick(12., 11.), 500.)
        } else {
            (size.pick(12.5, 11.5), 600.)
        };
        face = face.child(
            label(title, font_size, font_weight, t.fg)
                .min_w(0.)
                .truncate(),
        );
    }
    if s.shell
        .popup
        .as_ref()
        .is_some_and(|p| p.monitor == id && p.kind == kind)
    {
        face = face.fill(t.hover)
    }
    item.child(face)
}

pub(super) fn panel(s: &State, t: Theme, kind: Surface, panel: El, height: f32) -> El {
    match kind {
        Surface::AiUsage => usage(s, t, panel, height),
        Surface::Weather => forecast(s, t, panel, height),
        Surface::Phone => phone(s, t, panel, height),
        Surface::NowPlaying => player(s, t, panel),
        _ => panel,
    }
}
fn heading(t: Theme, text: &str) -> El {
    subtitle(text, t.fg).absolute(16., 12.)
}
mod usage;
use usage::usage;
pub(super) use usage::usage_height;
mod weather;
mod weather_art;
use weather::forecast;
pub(super) use weather::weather_height;
const PHONE_LIST: f32 = 184.;
const PHONE_FOOT: f32 = 48.;
const NOTIFICATION: f32 = 56.;
/// Up to three notifications are visible before the list scrolls.
pub(super) fn phone_height(s: &State) -> f32 {
    let count = s
        .phone
        .card
        .iter()
        .flat_map(|c| &c.recent)
        .filter(|r| r.preview.is_some())
        .count();
    PHONE_LIST + NOTIFICATION * count.clamp(1, 3) as f32 + 8. + PHONE_FOOT
}
fn phone(s: &State, t: Theme, mut panel: El, height: f32) -> El {
    use phone_card::Link;
    const W: f32 = 340.;
    let card = s.phone.card.as_ref();
    let mut status = row().absolute(16., 44.).size(308., 20.).center_y().gap(6.);
    if let Some(c) = card {
        for b in &c.status_items {
            if let Some(icon) = &b.icon {
                status = status.child(tip(
                    s,
                    super::super::companion::symbol(icon, s.prefs.dark, 16.),
                    &b.tooltip,
                ));
            }
            if let Some(text) = &b.text {
                status = status.child(caption(text, t.muted))
            }
        }
    } else {
        status = status.child(caption("No linked device available", t.muted))
    }
    panel = panel
        .child(
            subtitle(card.map_or("Phone Link", |c| c.device_title.as_str()), t.fg)
                .absolute(16., 14.)
                .w(308.)
                .truncate(),
        )
        .child(status)
        .child(footer_band(t, W, height, PHONE_FOOT))
        .child(
            btn("launch-Open Phone Link", "Open Phone Link", t)
                .size(W - 10., 36.)
                .radius(4.)
                .absolute(5., height - 42.)
                .child(body("Open Phone Link", t.fg).absolute(11., 8.))
                .on_press(|s: &mut State| {
                    s.shell.dismiss();
                    s.system(SystemAction::Phone(0))
                }),
        );
    for (i, (name, prefix, icon)) in [
        ("Messages", "ms-phone:messages", '\u{e8bd}'),
        ("Photos", "ms-phone:photos", '\u{eb9f}'),
        ("Send files", "ms-phone:filetransfer", '\u{e724}'),
    ]
    .into_iter()
    .enumerate()
    {
        let action = card.and_then(|c| c.actions.iter().position(|a| a.url.starts_with(prefix)));
        panel = panel.child(
            control(t, format!("mobile-{i}"), name, 97., 64.)
                .absolute(16. + i as f32 * 105.5, 76.)
                .child(
                    col()
                        .center()
                        .gap(6.)
                        .child(glyph(icon, 20., t.fg))
                        .child(caption(name, t.fg)),
                )
                .on_press(move |s: &mut State| {
                    s.shell.dismiss();
                    if let Some(index) = action {
                        s.open_phone(Link::Action(index))
                    } else {
                        s.system(SystemAction::Phone(i as i32))
                    }
                }),
        );
    }
    panel = panel.child(strong("Recent notifications", t.fg).absolute(16., 156.));
    let mut list = col()
        .size(W - 10., (height - PHONE_LIST - PHONE_FOOT - 4.).max(1.))
        .absolute(5., PHONE_LIST)
        .scroll(ScrollSpec::default());
    let mut count = 0;
    for (i, r) in card.into_iter().flat_map(|c| &c.recent).enumerate() {
        let Some(preview) = &r.preview else { continue };
        count += 1;
        list = list.child(
            btn(format!("notification-{i}"), &r.title, t)
                .size(W - 10., NOTIFICATION)
                .min_h(NOTIFICATION)
                .radius(4.)
                .child(
                    el().size(32., 32.)
                        .absolute(11., 12.)
                        .clip_rounded(4.)
                        .pixels(&r.icon),
                )
                .child(
                    body(&preview.heading, t.fg)
                        .w(190.)
                        .truncate()
                        .absolute(55., 9.),
                )
                .child(
                    row()
                        .size(68., 16.)
                        .absolute(251., 12.)
                        .justify_end()
                        .child(caption(&preview.time, t.muted)),
                )
                .child(
                    caption(&preview.body, t.muted)
                        .w(264.)
                        .truncate()
                        .absolute(55., 30.),
                )
                .on_press(move |s: &mut State| {
                    s.shell.dismiss();
                    s.open_phone(Link::Recent(i))
                }),
        );
    }
    if count == 0 {
        list = list.child(
            el().size(W - 10., 40.)
                .child(body("No recent notifications", t.muted).absolute(11., 8.)),
        )
    }
    panel.child(list)
}
fn player(s: &State, t: Theme, mut panel: El) -> El {
    let Some((binding, v)) = source(s, NowPlaying) else {
        return panel.child(heading(t, "Now Playing")).child(
            col()
                .size(320., 130.)
                .center()
                .gap(10.)
                .absolute(0., 48.)
                .child(glyph(info(NowPlaying).1, 33., t.accent))
                .child(label("Nothing playing", 14., 500., t.muted)),
        );
    };
    let LivePayload::Spotify {
        source: media_source,
        source_app,
        playing,
        title,
        artist,
        album,
        saved,
        can_seek,
        duration_ms,
        position_ms,
        track,
    } = &v.payload
    else {
        return panel;
    };
    use crate::adapters::MediaSource;
    let is_spotify = *media_source == MediaSource::Spotify;
    let badge_label = media_source.display_label(source_app);
    let badge_ink = match media_source {
        MediaSource::Spotify | MediaSource::Browser => t.accent,
        MediaSource::YouTubeMusic => rgb(if s.prefs.dark { 0xff4d6d } else { 0xd90429 }),
        MediaSource::YouTube => rgb(if s.prefs.dark { 0xff5247 } else { 0xcc0000 }),
    };
    let badge_w = (measure_width(badge_label, 11., 600.) + 18.).clamp(58., 136.);
    let jump_source = *media_source;
    let jump_app = source_app.clone();
    let jump_title = title.clone();
    let jump_artist = artist.clone();
    let jump_album = album.clone();
    let jump_playing = *playing;
    let flyout_overflows =
        measure_width(title, 17., 650.) > 171. || measure_width(artist, 13., 450.) > 186.;
    let flyout_elapsed = s
        .shell
        .media_marquee
        .as_ref()
        .filter(|(m, _, track_key)| {
            *m == crate::taskbar::MediaMarquee::Flyout && track_key == title
        })
        .map(|(_, started, _)| started.elapsed().as_secs_f32());
    let flyout_hover_title = title.clone();
    let header = btn("player-open", format!("Open {badge_label}"), t)
        .size(300., 96.)
        .absolute(10., 8.)
        .radius(8.)
        .child(cover(v, t, 80.).absolute(8., 8.))
        .child(marquee_line(title, 17., 650., 22., t.fg, 170., flyout_elapsed).absolute(103., 12.))
        .child(
            glyph('\u{e8a7}', 11., t.muted.alpha(0.75))
                .absolute(281., 14.)
                .inert(),
        )
        .child(
            marquee_line(artist, 13., 450., 18., t.muted, 185., flyout_elapsed).absolute(103., 37.),
        )
        .child(
            row()
                .size(badge_w, 20.)
                .absolute(103., 62.)
                .center()
                .radius(5.)
                .fill(badge_ink.alpha(0.12))
                .inert()
                .child(label(badge_label, 11., 600., badge_ink)),
        )
        .on_hover_change(move |s: &mut State, on, tx| {
            let target = crate::taskbar::MediaMarquee::Flyout;
            if on && flyout_overflows {
                s.shell.media_marquee = Some((target, Instant::now(), flyout_hover_title.clone()));
                s.poll_motion(tx);
                tx.instant();
            } else if !on
                && s.shell
                    .media_marquee
                    .as_ref()
                    .is_some_and(|(m, _, _)| *m == target)
            {
                s.shell.media_marquee = None;
                tx.instant();
            }
        })
        .on_press(move |s: &mut State| {
            s.focus_media_source(
                jump_source,
                &jump_app,
                &jump_title,
                &jump_artist,
                &jump_album,
                jump_playing,
            )
        });
    panel = panel.child(header);
    if !is_spotify {
        for (x, a) in [
            (92., SpotifyPrevious),
            (146., if *playing { SpotifyPause } else { SpotifyPlay }),
            (200., SpotifyNext),
        ] {
            panel = panel.child(media_button(t, binding, v, a, None).absolute(x, 154.));
        }
    } else {
        for (x, a) in [
            (87., SpotifyPrevious),
            (141., if *playing { SpotifyPause } else { SpotifyPlay }),
            (195., SpotifyNext),
            (
                263.,
                if *saved == Some(true) {
                    SpotifyUnsave
                } else {
                    SpotifySave
                },
            ),
        ] {
            panel = panel.child(media_button(t, binding, v, a, None).absolute(x, 154.));
        }
    }
    let elapsed = if *playing && !s.private_test {
        v.checked_at.elapsed().as_millis() as u64
    } else {
        0
    };
    let duration = *duration_ms;
    let ratio = s
        .shell
        .seek
        .filter(|(stamp, _)| stamp == track)
        .map_or_else(
            || (position_ms.saturating_add(elapsed) as f32 / duration.max(1) as f32).min(1.),
            |(_, r)| r,
        );
    let stamp = *track;
    let generation = v.generation;
    let key = binding.clone();
    let mut seek = el()
        .key("player-seek")
        .size(280., 20.)
        .absolute(20., 107.)
        .instant_changes()
        .child(
            el().absolute(0., 8.)
                .size(280., 4.)
                .radius(2.)
                .fill(t.muted.alpha(0.25))
                .inert(),
        )
        .child(
            el().absolute(0., 8.)
                .size(280. * ratio, 4.)
                .radius(2.)
                .fill(t.accent)
                .inert(),
        );
    if *can_seek && duration > 0 {
        seek = seek
            .child(
                el().size(12., 12.)
                    .absolute(280. * ratio - 6., 4.)
                    .radius(6.)
                    .fill(t.accent)
                    .border(2., t.field)
                    .inert(),
            )
            .label("Seek")
            .on_drag(move |s: &mut State, d, tx| {
                let ratio = (d.x / 280.).clamp(0., 1.);
                if d.cancelled() {
                    s.shell.seek = None
                } else if d.phase == rune::Phase::Down
                    || s.shell.seek.is_some_and(|(at, _)| at == stamp)
                {
                    if d.phase == rune::Phase::Up {
                        s.shell.seek = None;
                        s.live
                            .media_action(&key, generation, stamp, SpotifySeek(ratio));
                    } else {
                        s.shell.seek = Some((stamp, ratio))
                    }
                } else {
                    s.shell.seek = None
                }
                tx.instant();
            })
    }
    let time = |ms: u64| format!("{}:{:02}", ms / 60000, ms / 1000 % 60);
    panel
        .child(seek)
        .child(
            label(
                time((ratio * duration as f32).round() as u64),
                11.,
                500.,
                t.muted,
            )
            .absolute(20., 128.),
        )
        .child(label(time(duration), 11., 500., t.muted).absolute(266., 128.))
}

pub(super) fn preview_actions(s: &State, t: Theme, p: &crate::taskbar::Popup, width: f32) -> El {
    let mut actions = row().size(width, 30.).gap(6.).center().absolute(0., 172.);
    let spotify = p.spotify_tile || p.media & 32 != 0;
    let tile = spotify.then(|| source(s, NowPlaying)).flatten();
    let playing = if p.media != 0 {
        p.media & 16 != 0
    } else {
        tile.is_some_and(|(_, v)| matches!(v.payload, LivePayload::Spotify { playing: true, .. }))
    };
    for (key, name, ch, op, action) in [
        ("heart", "Save to Library", '\u{eb51}', 0, SpotifySave),
        ("prev", "Previous", '\u{e892}', 4, SpotifyPrevious),
        if playing {
            ("toggle", "Pause", '\u{e769}', 2, SpotifyPause)
        } else {
            ("toggle", "Play", '\u{e768}', 1, SpotifyPlay)
        },
        ("next", "Next", '\u{e893}', 8, SpotifyNext),
    ] {
        if op == 0 && !spotify {
            continue;
        }
        let liked = op == 0
            && tile.is_some_and(|(_, v)| {
                matches!(
                    v.payload,
                    LivePayload::Spotify {
                        saved: Some(true),
                        ..
                    }
                )
            });
        let action = if liked { SpotifyUnsave } else { action };
        let mut b = fluent(
            t,
            format!("preview-{key}"),
            if liked { "Remove from Library" } else { name },
        )
        .size(34., 30.)
        .focus_ring(0., 0., t.accent)
        .child(glyph(
            if liked { '\u{eb52}' } else { ch },
            14.,
            if liked { rgb(0x16b565) } else { t.fg },
        ));
        if op != 0 && p.media != 0 {
            b = b
                .disabled(p.media & op == 0)
                .on_press(move |s: &mut State| s.transport(op));
        } else if let Some((binding, v)) = tile
            && let LivePayload::Spotify { track, .. } = v.payload
        {
            let binding = binding.clone();
            let generation = v.generation;
            b = b
                .disabled(!v.actions.contains(&action))
                .on_press(move |s: &mut State| {
                    s.live.media_action(&binding, generation, track, action);
                });
        } else {
            b = tip(
                s,
                b.disabled(true),
                "Connect the Spotify live tile to use Library",
            );
        }
        actions = actions.child(b);
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marquee_waits_for_lead_pause_and_loops_smoothly() {
        assert_eq!(marquee_offset(1.0, 90., 100.), None);
        assert_eq!(marquee_offset(0.1, 180., 100.), None);
        let (off1, span) = marquee_offset(1.35, 180., 100.).unwrap();
        assert!((off1 - 34.).abs() < 0.01);
        assert!((span - 222.).abs() < 0.01);
        let (off_end, _) = marquee_offset(0.35 + span / 34. + 0.2, 180., 100.).unwrap();
        assert!((off_end - span).abs() < 0.01);
    }
}
