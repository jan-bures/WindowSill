use super::*;
use std::{cell::RefCell, collections::HashMap, f32::consts::TAU};

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum Mark {
    Claude,
    Codex,
    Prism,
    Go,
    Devin,
    Generic,
}
fn mark(name: &str) -> Mark {
    match name {
        "Claude" => Mark::Claude,
        "Codex" => Mark::Codex,
        "Antigravity" => Mark::Prism,
        "OpenCode Go" => Mark::Go,
        "Devin" => Mark::Devin,
        _ => Mark::Generic,
    }
}

fn logo(mark: Mark, dark: bool) -> Option<&'static image::RgbaImage> {
    macro_rules! png {
        ($name:literal) => {{
            static IMAGE: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
            IMAGE.get_or_init(|| {
                image::load_from_memory_with_format(
                    include_bytes!(concat!("../../../../assets/ai/", $name, ".png")),
                    image::ImageFormat::Png,
                )
                .expect("bundled AI icon")
                .to_rgba8()
            })
        }};
    }
    Some(match mark {
        Mark::Claude => png!("claude"),
        Mark::Codex => png!("codex"),
        Mark::Prism => png!("antigravity"),
        Mark::Go if dark => png!("opencode_dark"),
        Mark::Go => png!("opencode_light"),
        Mark::Devin => png!("devin"),
        Mark::Generic => return None,
    })
}

// Accumulate premultiplied samples across both the bilinear filter and
// the subpixel grid. Rune takes straight RGBA, so divide only once.
fn add(sum: &mut [f32; 4], rgb: u32, a: f32) {
    for (v, shift) in sum.iter_mut().zip([16, 8, 0]) {
        *v += ((rgb >> shift) & 255u32) as f32 * a;
    }
    sum[3] += a;
}
fn sample_logo(
    sum: &mut [f32; 4],
    src: Option<&image::RgbaImage>,
    tint: Option<u32>,
    x: f32,
    y: f32,
) {
    let Some(src) = src else {
        if x.abs().sqrt() + y.abs().sqrt() < 1. {
            add(sum, tint.unwrap(), 255.);
        }
        return;
    };
    if x.abs() > 1. || y.abs() > 1. {
        return;
    }
    let axis = |v: f32| {
        let f = ((v + 1.) * 64. - 0.5).clamp(0., 127.);
        [
            (f as u32, 1. - f.fract()),
            ((f as u32 + 1).min(127), f.fract()),
        ]
    };
    for (i, u) in axis(x) {
        for (j, v) in axis(y) {
            let [r, g, b, a] = src.get_pixel(i, j).0;
            add(
                sum,
                tint.unwrap_or(u32::from_be_bytes([0, r, g, b])),
                a as f32 * u * v,
            );
        }
    }
}
pub(super) fn color(used: u32, dark: bool) -> u32 {
    match (ai_usage::tier(used), dark) {
        (2, true) => 0xff6b6b,
        (2, false) => 0xe03e3e,
        (1, true) => 0xfbbf24,
        (1, false) => 0xf29500,
        (_, true) => 0x34d399,
        (_, false) => 0x0fa968,
    }
}
type Key = (Mark, Option<(u32, bool)>, bool, u32);
fn arc_distance(x: f32, y: f32, r: f32, sweep: f32, end_x: f32, end_y: f32) -> f32 {
    let d = x.hypot(y);
    if sweep >= TAU - 1e-4 {
        return (d - r).abs();
    }
    let theta = x.atan2(-y).rem_euclid(TAU);
    if theta <= sweep {
        (d - r).abs()
    } else {
        x.hypot(y + r).min((x - end_x).hypot(y - end_y))
    }
}
fn raster((mark, ring, dark, n): Key) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((4 * n * n) as usize);
    let r = 0.89f32;
    let half_w = 0.058f32;
    let sweep = ring.map_or(0., |(pct, _)| pct.min(100) as f32 * TAU / 100.);
    let (end_x, end_y) = (r * sweep.sin(), -r * sweep.cos());
    let px = 2. / n as f32;
    let src = logo(mark, dark);
    let tint = matches!(mark, Mark::Codex | Mark::Devin | Mark::Generic).then_some(if dark {
        0xf5f5f5
    } else {
        0x1a1a1a
    });
    let track_rgb = if dark { 0xf5f5f5 } else { 0x1a1a1a };
    let track_alpha = if dark { 52. } else { 36. };
    let logo_scale = if ring.is_some() { 0.62 } else { 1. };
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0f32; 4];
            if let Some((pct, left)) = ring {
                let cx = (x as f32 + 0.5) * px - 1.;
                let cy = (y as f32 + 0.5) * px - 1.;
                let d = cx.hypot(cy);
                let track_cov = ((half_w - (d - r).abs()) / px + 0.5).clamp(0., 1.);
                let arc_cov = if pct > 0 {
                    let dist = arc_distance(cx, cy, r, sweep, end_x, end_y);
                    ((half_w - dist) / px + 0.5).clamp(0., 1.)
                } else {
                    0.
                };
                let mut ring_sum = [0f32; 4];
                if arc_cov > 0. {
                    let arc_rgb = color(if left { 100 - pct } else { pct }, dark);
                    add(&mut ring_sum, arc_rgb, 255. * arc_cov);
                }
                let rem_track = (track_cov - arc_cov).max(0.);
                if rem_track > 0. {
                    add(&mut ring_sum, track_rgb, track_alpha * rem_track);
                }
                if ring_sum[3] > 0. {
                    for (dst, src_c) in sum.iter_mut().zip(ring_sum) {
                        *dst += src_c * 9.;
                    }
                }
                if d < r - half_w + px {
                    for i in 0..9 {
                        let pos = |a: u32, b: u32| (a as f32 + (b as f32 + 0.5) / 3.) * px - 1.;
                        sample_logo(
                            &mut sum,
                            src,
                            tint,
                            pos(x, i % 3) / logo_scale,
                            pos(y, i / 3) / logo_scale,
                        );
                    }
                }
            } else {
                for i in 0..9 {
                    let pos = |a: u32, b: u32| (a as f32 + (b as f32 + 0.5) / 3.) * px - 1.;
                    sample_logo(&mut sum, src, tint, pos(x, i % 3), pos(y, i / 3));
                }
            }
            if sum[3] > 0. {
                for channel in &sum[..3] {
                    rgba.push((channel / sum[3]).clamp(0., 255.).round() as u8);
                }
                rgba.push((sum[3] / 9.).clamp(0., 255.).round() as u8);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    rgba
}
pub(super) fn icon(name: &str, ring: Option<(u32, bool)>, dark: bool, size: f32, scale: f32) -> El {
    thread_local! { static CACHE:RefCell<HashMap<Key,Pixels>>=RefCell::new(HashMap::new()); }
    let n = (size * scale.max(2.)).ceil() as u32;
    let key = (mark(name), ring, dark, n);
    CACHE.with_borrow_mut(|cache| {
        if cache.len() >= 160 && !cache.contains_key(&key) {
            cache.clear();
        }
        let image = cache
            .entry(key)
            .or_insert_with(|| Pixels::from_rgba(n, n, raster(key)));
        el().size(size, size).min_w(size).pixels(image).inert()
    })
}
#[test]
fn deterministic_antialiased_rings_and_distinct_icons() {
    let mut seen = std::collections::HashSet::new();
    for name in ["Claude", "Codex", "Antigravity", "OpenCode Go", "Devin"] {
        let key = (mark(name), Some((58, false)), false, 52);
        let pixels = raster(key);
        assert_eq!(pixels, raster(key));
        assert!(pixels.chunks_exact(4).any(|p| p[3] == 255));
        assert!(pixels.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255));
        assert_ne!(pixels, raster((key.0, Some((0, false)), false, 52)));
        assert!(seen.insert(pixels));
    }
}

#[test]
fn official_sources_and_theme_colors() {
    let mut seen = std::collections::HashSet::new();
    for m in [
        Mark::Claude,
        Mark::Codex,
        Mark::Prism,
        Mark::Go,
        Mark::Devin,
    ] {
        let mut themes = vec![];
        for dark in [false, true] {
            let src = logo(m, dark).unwrap();
            assert_eq!(src.dimensions(), (128, 128));
            assert!(std::ptr::eq(src, logo(m, dark).unwrap()));
            let pixels = raster((m, None, dark, 31));
            assert!(pixels.chunks_exact(4).any(|p| (1..255).contains(&p[3])));
            if matches!(m, Mark::Codex | Mark::Devin) {
                let ink = if dark { [245; 3] } else { [26; 3] };
                assert!(
                    pixels
                        .chunks_exact(4)
                        .filter(|p| p[3] > 0)
                        .all(|p| p[..3] == ink)
                );
            }
            themes.push(pixels);
        }
        assert_eq!(
            themes[0] == themes[1],
            matches!(m, Mark::Claude | Mark::Prism)
        );
        assert!(seen.insert(themes.remove(0)));
    }
}
