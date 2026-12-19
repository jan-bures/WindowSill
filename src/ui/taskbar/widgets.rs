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
            t.field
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
            let title = source(s, NowPlaying)
                .and_then(|(_, v)| match &v.payload {
                    LivePayload::Spotify { title, .. } => Some(title.as_str()),
                    _ => None,
                })
                .unwrap_or("Music");
            let controls = size.pick(28., 24.) * 2. + 4.;
            let face_w = (size.pick(16., 12.)
                + size.pick(24., 20.)
                + size.pick(6., 4.)
                + text_width(title, font))
            .ceil()
            .clamp(size.pick(84., 72.), size.pick(134., 116.));
            (face_w + controls + 4.).min(size.pick(198., 172.))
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
                    ..
                } = &v.payload
            {
                art = Some(cover(v, t, size.pick(24., 20.)));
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
    let mut face = btn(format!("widget-{widget:?}"), name, t)
        .size(n - controls - 4., h - 6.)
        .absolute(2., 3.)
        .gap(size.pick(6., 4.))
        .radius(size.pick(9., 7.))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.show_surface(id, String::new(), center, kind, tx)
        });
    let face_h = h - 6.;
    if widget == AiUsage {
        face = usage_face(s, t, id, center, n, face);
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
    if widget != AiUsage && n - controls >= size.pick(44., 38.) {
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
        Surface::Phone => phone(s, t, panel),
        Surface::NowPlaying => player(s, t, panel),
        _ => panel,
    }
}
fn heading(t: Theme, text: &str) -> El {
    label(text, 18., 650., t.fg)
        .role("heading")
        .absolute(18., 13.)
}
mod usage;
use usage::usage;
pub(super) use usage::usage_height;
mod weather;
mod weather_art;
use weather::forecast;
pub(super) use weather::weather_height;
fn launch(t: Theme, name: &str, y: f32) -> El {
    btn(format!("launch-{name}"), name, t)
        .size(268., 34.)
        .radius(7.)
        .absolute(16., y)
        .fill(t.field.alpha(0.7))
        .gap(9.)
        .child(label(name, 13., 550., t.fg))
        .child(glyph('\u{e8a7}', 12., t.accent))
}
fn phone(s: &State, t: Theme, mut panel: El) -> El {
    use phone_card::Link;
    let card = s.phone.card.as_ref();
    let mut status = row().absolute(18., 42.).size(264., 23.).center_y().gap(6.);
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
                status = status.child(label(text, 12., 500., t.muted))
            }
        }
    } else {
        status = status.child(label("No linked device available", 12., 450., t.muted))
    }
    panel = panel
        .child(
            heading(t, card.map_or("Phone Link", |c| c.device_title.as_str()))
                .w(264.)
                .truncate(),
        )
        .child(status)
        .child(
            launch(t, "Open Phone Link", 270.).on_press(|s: &mut State| {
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
            btn(format!("mobile-{i}"), name, t)
                .size(86., 50.)
                .absolute(16. + i as f32 * 91., 75.)
                .radius(8.)
                .fill(t.field.alpha(0.55))
                .child(
                    col()
                        .center()
                        .gap(3.)
                        .child(glyph(icon, 16., t.accent))
                        .child(label(name, 11.5, 500., t.fg)),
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
    panel = panel.child(label("Recent notifications", 12., 600., t.muted).absolute(18., 138.));
    let mut list = col()
        .size(270., 98.)
        .absolute(15., 159.)
        .scroll(ScrollSpec::default());
    let mut count = 0;
    for (i, r) in card.into_iter().flat_map(|c| &c.recent).enumerate() {
        let Some(preview) = &r.preview else { continue };
        count += 1;
        list = list.child(
            btn(format!("notification-{i}"), &r.title, t)
                .size(270., 48.)
                .min_h(48.)
                .radius(7.)
                .child(
                    el().size(30., 30.)
                        .absolute(4., 9.)
                        .clip_rounded(6.)
                        .pixels(&r.icon),
                )
                .child(
                    label(&preview.heading, 12.5, 600., t.fg)
                        .w(152.)
                        .truncate()
                        .absolute(44., 5.),
                )
                .child(
                    label(&preview.time, 11., 400., t.muted)
                        .w(65.)
                        .truncate()
                        .absolute(201., 6.),
                )
                .child(
                    label(&preview.body, 12., 400., t.muted)
                        .w(218.)
                        .truncate()
                        .absolute(44., 24.),
                )
                .on_press(move |s: &mut State| {
                    s.shell.dismiss();
                    s.open_phone(Link::Recent(i))
                }),
        );
    }
    if count == 0 {
        list = list.child(label("No recent notifications", 13., 450., t.muted))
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
    let is_ytm = *media_source == crate::adapters::MediaSource::YouTubeMusic;
    let badge_ink = if is_ytm {
        rgb(if s.prefs.dark { 0xff4d6d } else { 0xd90429 })
    } else {
        t.accent
    };
    let badge_w = if is_ytm { 98. } else { 64. };
    let jump_source = *media_source;
    let jump_app = source_app.clone();
    let jump_title = title.clone();
    let jump_artist = artist.clone();
    let jump_album = album.clone();
    let jump_playing = *playing;
    let header = btn("player-open", format!("Open {}", media_source.label()), t)
        .size(300., 96.)
        .absolute(10., 8.)
        .radius(8.)
        .child(cover(v, t, 80.).absolute(8., 8.))
        .child(
            label(title, 17., 650., t.fg)
                .w(170.)
                .truncate()
                .absolute(103., 12.)
                .inert(),
        )
        .child(
            glyph('\u{e8a7}', 11., t.muted.alpha(0.75))
                .absolute(281., 14.)
                .inert(),
        )
        .child(
            label(artist, 13., 450., t.muted)
                .w(185.)
                .truncate()
                .absolute(103., 37.)
                .inert(),
        )
        .child(
            row()
                .size(badge_w, 20.)
                .absolute(103., 62.)
                .center()
                .radius(5.)
                .fill(badge_ink.alpha(0.12))
                .inert()
                .child(label(media_source.label(), 11., 600., badge_ink)),
        )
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
    if is_ytm {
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
