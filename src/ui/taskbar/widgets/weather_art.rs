use super::*;
use std::{cell::RefCell, collections::HashMap, f32::consts::PI};

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub enum SkyMood {
    ClearDay,
    PartlyCloudyDay,
    CloudyDay,
    FogDay,
    FogNight,
    RainDay,
    RainNight,
    SnowDay,
    SnowNight,
    Storm,
    ClearNight,
    CloudyNight,
}

pub fn mood_for(code: u64, is_day: bool) -> SkyMood {
    match code {
        95..=99 => SkyMood::Storm,
        71..=77 | 85 | 86 => {
            if is_day {
                SkyMood::SnowDay
            } else {
                SkyMood::SnowNight
            }
        }
        51..=67 | 80..=82 => {
            if is_day {
                SkyMood::RainDay
            } else {
                SkyMood::RainNight
            }
        }
        45 | 48 => {
            if is_day {
                SkyMood::FogDay
            } else {
                SkyMood::FogNight
            }
        }
        0 | 1 => {
            if is_day {
                SkyMood::ClearDay
            } else {
                SkyMood::ClearNight
            }
        }
        2 => {
            if is_day {
                SkyMood::PartlyCloudyDay
            } else {
                SkyMood::CloudyNight
            }
        }
        _ => {
            if is_day {
                SkyMood::CloudyDay
            } else {
                SkyMood::CloudyNight
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
enum IconKind {
    Sun,
    Moon,
    PartlyCloudyDay,
    PartlyCloudyNight,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

fn icon_kind(code: u64, is_day: bool) -> IconKind {
    match code {
        0 | 1 => {
            if is_day {
                IconKind::Sun
            } else {
                IconKind::Moon
            }
        }
        2 => {
            if is_day {
                IconKind::PartlyCloudyDay
            } else {
                IconKind::PartlyCloudyNight
            }
        }
        45 | 48 => IconKind::Fog,
        51..=67 | 80..=82 => IconKind::Rain,
        71..=77 | 85 | 86 => IconKind::Snow,
        95..=99 => IconKind::Storm,
        _ => IconKind::Cloudy,
    }
}

fn rgb_f(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.,
        ((hex >> 8) & 0xff) as f32 / 255.,
        (hex & 0xff) as f32 / 255.,
    ]
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0., 1.);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn blend_over(dst: &mut [f32; 4], src: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0., 1.);
    if a <= 0.0005 {
        return;
    }
    let out_a = a + dst[3] * (1. - a);
    if out_a <= 0.0005 {
        return;
    }
    for i in 0..3 {
        dst[i] = (src[i] * a + dst[i] * dst[3] * (1. - a)) / out_a;
    }
    dst[3] = out_a;
}

fn blend_add(dst: &mut [f32; 4], src: [f32; 3], strength: f32) {
    let s = strength.clamp(0., 1.);
    if s <= 0.0005 {
        return;
    }
    for i in 0..3 {
        dst[i] = (dst[i] + src[i] * s).min(1.);
    }
}

fn to_rgba_u8(px: [f32; 4]) -> [u8; 4] {
    [
        (px[0].clamp(0., 1.) * 255.).round() as u8,
        (px[1].clamp(0., 1.) * 255.).round() as u8,
        (px[2].clamp(0., 1.) * 255.).round() as u8,
        (px[3].clamp(0., 1.) * 255.).round() as u8,
    ]
}

// Signed distance to a rounded box centered at (cx, cy) with half-size (hx, hy).
fn sd_round_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r).max(0.);
    let qy = (py - cy).abs() - (hy - r).max(0.);
    qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - r
}

// Signed distance to a line segment AB.
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0., 1.);
    (pax - bax * h).hypot(pay - bay * h)
}

// Soft cloud silhouette SDF in normalized coordinates (center ~0, width ~1.4, height ~0.8).
fn sd_cloud(x: f32, y: f32, cx: f32, cy: f32, s: f32) -> f32 {
    let lx = (x - cx) / s;
    let ly = (y - cy) / s;
    let base = sd_round_box(lx, ly, 0.0, 0.16, 0.62, 0.24, 0.24);
    let left = (lx + 0.30).hypot(ly - 0.02) - 0.30;
    let mid = (lx - 0.02).hypot(ly + 0.14) - 0.37;
    let right = (lx - 0.34).hypot(ly - 0.04) - 0.27;
    base.min(left).min(mid).min(right) * s
}

fn temp_scale_color(celsius: f32) -> [f32; 3] {
    const STOPS: [(f32, u32); 6] = [
        (-8., 0x38bdf8), // Icy cyan-blue
        (2., 0x60a5fa),  // Cool sky blue
        (11., 0x34d399), // Fresh mint-emerald
        (20., 0xfacc15), // Warm sunlit gold
        (28., 0xfb923c), // Vibrant tangerine
        (36., 0xf87171), // Hot coral-red
    ];
    if celsius <= STOPS[0].0 {
        return rgb_f(STOPS[0].1);
    }
    for win in STOPS.windows(2) {
        let (t0, c0) = win[0];
        let (t1, c1) = win[1];
        if celsius <= t1 {
            return lerp3(rgb_f(c0), rgb_f(c1), (celsius - t0) / (t1 - t0));
        }
    }
    rgb_f(STOPS[STOPS.len() - 1].1)
}

pub fn sky_backdrop(code: u64, is_day: bool, width: f32, height: f32, scale: f32) -> Pixels {
    let mood = mood_for(code, is_day);
    let pw = (width * scale).round().clamp(16., 1024.) as u32;
    let ph = (height * scale).round().clamp(16., 1536.) as u32;
    thread_local! {
        static CACHE: RefCell<HashMap<(SkyMood, u32, u32), Pixels>> = RefCell::new(HashMap::new());
    }
    CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(px) = map.get(&(mood, pw, ph)) {
            return px.clone();
        }
        if map.len() >= 12 {
            map.clear();
        }
        let px = render_sky(mood, pw, ph);
        map.insert((mood, pw, ph), px.clone());
        px
    })
}

fn sky_stops(mood: SkyMood) -> ([f32; 3], [f32; 3], [f32; 3], [f32; 3]) {
    match mood {
        SkyMood::ClearDay => (
            rgb_f(0x1668d4),
            rgb_f(0x2d8bf0),
            rgb_f(0x52adf2),
            rgb_f(0x246cc4),
        ),
        SkyMood::PartlyCloudyDay => (
            rgb_f(0x1e63bf),
            rgb_f(0x3f88dc),
            rgb_f(0x63a3df),
            rgb_f(0x2e6eb8),
        ),
        SkyMood::CloudyDay => (
            rgb_f(0x4a5f8f),
            rgb_f(0x6177a8),
            rgb_f(0x7388b5),
            rgb_f(0x4c608d),
        ),
        SkyMood::FogDay => (
            rgb_f(0x415f70),
            rgb_f(0x5d7c8d),
            rgb_f(0x7290a0),
            rgb_f(0x456272),
        ),
        SkyMood::FogNight => (
            rgb_f(0x162433),
            rgb_f(0x25384a),
            rgb_f(0x30475c),
            rgb_f(0x182736),
        ),
        SkyMood::RainDay => (
            rgb_f(0x223d5a),
            rgb_f(0x325678),
            rgb_f(0x3d678b),
            rgb_f(0x223c57),
        ),
        SkyMood::RainNight => (
            rgb_f(0x0f1d30),
            rgb_f(0x19304a),
            rgb_f(0x223e5e),
            rgb_f(0x101f33),
        ),
        SkyMood::SnowDay => (
            rgb_f(0x346194),
            rgb_f(0x5282b5),
            rgb_f(0x6f9dcb),
            rgb_f(0x3b6899),
        ),
        SkyMood::SnowNight => (
            rgb_f(0x14243e),
            rgb_f(0x223b61),
            rgb_f(0x2f4f7d),
            rgb_f(0x162742),
        ),
        SkyMood::Storm => (
            rgb_f(0x1c2142),
            rgb_f(0x2f3563),
            rgb_f(0x3f4375),
            rgb_f(0x1d2240),
        ),
        SkyMood::ClearNight => (
            rgb_f(0x0a1430),
            rgb_f(0x142756),
            rgb_f(0x1f3975),
            rgb_f(0x0d1a3b),
        ),
        SkyMood::CloudyNight => (
            rgb_f(0x141f3b),
            rgb_f(0x233459),
            rgb_f(0x2f446e),
            rgb_f(0x16223e),
        ),
    }
}

fn render_sky(mood: SkyMood, w: u32, h: u32) -> Pixels {
    let (c0, c1, c2, c3) = sky_stops(mood);
    let wf = w as f32;
    let hf = h as f32;
    let mut data = vec![0u8; (w * h * 4) as usize];

    // Precompute deterministic stars, snow bokeh, or rain streaks.
    let mut stars: Vec<(f32, f32, f32, f32)> = Vec::new();
    if matches!(
        mood,
        SkyMood::ClearNight | SkyMood::CloudyNight | SkyMood::SnowNight
    ) {
        let count = if mood == SkyMood::ClearNight { 34 } else { 18 };
        let mut seed = 0x51a7_9b23u32;
        for _ in 0..count {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let sx = ((seed >> 16) as f32 / 65535.) * 0.94 + 0.03;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let sy = ((seed >> 16) as f32 / 65535.) * 0.42 + 0.02;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let sr = 0.0022 + ((seed >> 16) as f32 / 65535.) * 0.0032;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let sa = 0.25 + ((seed >> 16) as f32 / 65535.) * 0.65;
            stars.push((sx, sy, sr, sa));
        }
    }

    let mut flakes: Vec<(f32, f32, f32, f32)> = Vec::new();
    if matches!(mood, SkyMood::SnowDay | SkyMood::SnowNight) {
        let mut seed = 0x9e37_79b9u32;
        for _ in 0..42 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let fx = ((seed >> 16) as f32 / 65535.) * 0.96 + 0.02;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let fy = ((seed >> 16) as f32 / 65535.) * 0.72 + 0.02;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let fr = 0.004 + ((seed >> 16) as f32 / 65535.) * 0.011;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let fa = 0.16 + ((seed >> 16) as f32 / 65535.) * 0.34;
            flakes.push((fx, fy, fr, fa));
        }
    }

    let mut drops: Vec<(f32, f32, f32, f32)> = Vec::new();
    if matches!(mood, SkyMood::RainDay | SkyMood::RainNight | SkyMood::Storm) {
        let mut seed = 0x243f_6a88u32;
        for _ in 0..30 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let rx = ((seed >> 16) as f32 / 65535.) * 1.05;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let ry = ((seed >> 16) as f32 / 65535.) * 0.62;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let len = 0.045 + ((seed >> 16) as f32 / 65535.) * 0.055;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let alpha = 0.09 + ((seed >> 16) as f32 / 65535.) * 0.16;
            drops.push((rx, ry, len, alpha));
        }
    }

    let aspect = wf / hf.max(1.);
    for y in 0..h {
        let v = (y as f32 + 0.5) / hf;
        let base_rgb = if v < 0.32 {
            lerp3(c0, c1, v / 0.32)
        } else if v < 0.62 {
            lerp3(c1, c2, (v - 0.32) / 0.30)
        } else {
            lerp3(c2, c3, (v - 0.62) / 0.38)
        };

        for x in 0..w {
            let u = (x as f32 + 0.5) / wf;
            let mut px = [base_rgb[0], base_rgb[1], base_rgb[2], 0.94];

            // Subtle radial depth vignette so the top/bottom feel cinematic.
            let dx_c = (u - 0.5) * 1.15;
            let dy_c = (v - 0.32) * 0.9;
            let vig = (dx_c * dx_c + dy_c * dy_c).sqrt();
            if vig > 0.35 {
                let dark = ((vig - 0.35) * 0.14).clamp(0., 0.16);
                for ch in px.iter_mut().take(3) {
                    *ch *= 1. - dark;
                }
            }

            // Celestial glow & atmosphere per mood.
            match mood {
                SkyMood::ClearDay => {
                    let sx = 0.78;
                    let sy = 0.14;
                    let dx = (u - sx) * aspect;
                    let dy = v - sy;
                    let d = dx.hypot(dy);
                    // Sunburst rays + soft radial bloom.
                    let angle = dy.atan2(dx);
                    let rays = (angle * 8.).cos().max(0.).powf(4.) * 0.55
                        + (angle * 5. + 0.8).cos().max(0.).powf(6.) * 0.45;
                    let bloom = (-d * 3.1).exp() * 0.46 + (-d * 8.5).exp() * 0.48;
                    let ray_glow = rays * (-d * 3.8).exp() * 0.18;
                    blend_add(&mut px, [1.0, 0.97, 0.85], bloom + ray_glow);
                    // Crisp glowing sun disc.
                    let disc = 1. - smoothstep(0.036, 0.056, d);
                    blend_over(&mut px, [1.0, 0.99, 0.92], disc * 0.82);
                    // Subtle warm coastal horizon haze below hero.
                    let hz = (-((v - 0.34) / 0.075).powi(2)).exp() * 0.14;
                    blend_add(&mut px, [0.75, 0.92, 1.0], hz);
                }
                SkyMood::PartlyCloudyDay => {
                    let sx = 0.78;
                    let sy = 0.13;
                    let d = ((u - sx) * aspect).hypot(v - sy);
                    let bloom = (-d * 3.4).exp() * 0.38 + (-d * 9.0).exp() * 0.36;
                    blend_add(&mut px, [1.0, 0.95, 0.80], bloom);
                    // Volumetric sunlit clouds drifting across upper sky.
                    let c_a = sd_cloud(u * aspect, v, 0.78 * aspect, 0.21, 0.22);
                    let c_b = sd_cloud(u * aspect, v, 0.20 * aspect, 0.18, 0.19);
                    let c_c = sd_cloud(u * aspect, v, 0.52 * aspect, 0.08, 0.16);
                    for (cd, op) in [(c_c, 0.20), (c_b, 0.26), (c_a, 0.34)] {
                        let a = (1. - smoothstep(-0.025, 0.045, cd)) * op;
                        let shade =
                            lerp3([0.84, 0.90, 0.98], [1.0, 1.0, 1.0], 1. - (v * 2.8).min(1.));
                        blend_over(&mut px, shade, a);
                    }
                }
                SkyMood::CloudyDay => {
                    for (cx, cy, cs, op) in [
                        (0.22, 0.12, 0.26, 0.24),
                        (0.76, 0.17, 0.30, 0.28),
                        (0.50, 0.24, 0.24, 0.18),
                    ] {
                        let cd = sd_cloud(u * aspect, v, cx * aspect, cy, cs);
                        let a = (1. - smoothstep(-0.02, 0.06, cd)) * op;
                        let lit = lerp3(
                            [0.74, 0.81, 0.92],
                            [0.95, 0.97, 1.0],
                            1. - (v * 2.6).min(1.),
                        );
                        blend_over(&mut px, lit, a);
                    }
                }
                SkyMood::FogDay | SkyMood::FogNight => {
                    let mist_col = if mood == SkyMood::FogDay {
                        [0.88, 0.94, 0.97]
                    } else {
                        [0.52, 0.64, 0.74]
                    };
                    for (by, bw, op) in
                        [(0.14, 0.045, 0.20), (0.24, 0.055, 0.18), (0.35, 0.06, 0.14)]
                    {
                        let wave = (u * PI * 2.2 + by * 9.).sin() * 0.015;
                        let g = (-((v - (by + wave)) / bw).powi(2)).exp();
                        blend_over(&mut px, mist_col, g * op);
                    }
                }
                SkyMood::RainDay | SkyMood::RainNight => {
                    for (cx, cy, cs, op) in [(0.26, 0.10, 0.28, 0.20), (0.76, 0.14, 0.32, 0.24)] {
                        let cd = sd_cloud(u * aspect, v, cx * aspect, cy, cs);
                        let a = (1. - smoothstep(-0.02, 0.065, cd)) * op;
                        blend_over(&mut px, [0.58, 0.70, 0.82], a);
                    }
                }
                SkyMood::Storm => {
                    // Warm backlit thunderhead glow.
                    let lx = 0.74;
                    let ly = 0.18;
                    let ld = ((u - lx) * aspect).hypot(v - ly);
                    blend_add(&mut px, [0.85, 0.74, 1.0], (-ld * 3.8).exp() * 0.22);
                    blend_add(&mut px, [1.0, 0.86, 0.45], (-ld * 7.5).exp() * 0.20);
                    for (cx, cy, cs, op) in [(0.24, 0.11, 0.28, 0.22), (0.76, 0.15, 0.30, 0.26)] {
                        let cd = sd_cloud(u * aspect, v, cx * aspect, cy, cs);
                        let a = (1. - smoothstep(-0.02, 0.06, cd)) * op;
                        blend_over(&mut px, [0.44, 0.48, 0.68], a);
                    }
                }
                SkyMood::ClearNight | SkyMood::CloudyNight => {
                    let mx = 0.78;
                    let my = 0.14;
                    let d = ((u - mx) * aspect).hypot(v - my);
                    blend_add(&mut px, [0.68, 0.80, 1.0], (-d * 3.8).exp() * 0.26);
                    // Crescent moon.
                    let moon_outer = d - 0.044;
                    let moon_cut = ((u - (mx + 0.022)) * aspect).hypot(v - (my - 0.014)) - 0.039;
                    let crescent = moon_outer.max(-moon_cut);
                    let ma = 1. - smoothstep(-0.004, 0.006, crescent);
                    blend_over(&mut px, [0.99, 0.96, 0.82], ma * 0.92);
                    if mood == SkyMood::CloudyNight {
                        let cd = sd_cloud(u * aspect, v, 0.66 * aspect, 0.21, 0.23);
                        let a = (1. - smoothstep(-0.02, 0.06, cd)) * 0.24;
                        blend_over(&mut px, [0.36, 0.48, 0.68], a);
                    }
                }
                SkyMood::SnowDay | SkyMood::SnowNight => {
                    let c_a = sd_cloud(u * aspect, v, 0.75 * aspect, 0.13, 0.26);
                    let a = (1. - smoothstep(-0.02, 0.065, c_a)) * 0.24;
                    blend_over(&mut px, [0.90, 0.96, 1.0], a);
                }
            }

            // Stars for night moods.
            if !stars.is_empty() && v < 0.48 {
                for &(sx, sy, sr, sa) in &stars {
                    let d = ((u - sx) * aspect).hypot(v - sy);
                    if d < sr * 2.5 {
                        let glow = (1. - smoothstep(0., sr * 2.2, d)) * sa;
                        blend_add(&mut px, [0.94, 0.97, 1.0], glow);
                    }
                }
            }

            // Soft snow bokeh flurries.
            if !flakes.is_empty() && v < 0.78 {
                for &(fx, fy, fr, fa) in &flakes {
                    let d = ((u - fx) * aspect).hypot(v - fy);
                    if d < fr * 1.4 {
                        let a = (1. - smoothstep(fr * 0.35, fr * 1.35, d)) * fa;
                        blend_over(&mut px, [0.96, 0.99, 1.0], a);
                    }
                }
            }

            // Diagonal shimmering rain streaks.
            if !drops.is_empty() && v < 0.72 {
                for &(rx, ry, len, alpha) in &drops {
                    let ax = rx * aspect;
                    let ay = ry;
                    let bx = ax - len * 0.28;
                    let by = ay + len;
                    let d = sd_segment(u * aspect, v, ax, ay, bx, by);
                    if d < 0.0045 {
                        let a = (1. - smoothstep(0.0008, 0.0042, d)) * alpha;
                        blend_add(&mut px, [0.76, 0.90, 1.0], a);
                    }
                }
            }

            // Soft rolling horizon silhouette glow near bottom of hero band (v ~ 0.34..0.44).
            if matches!(mood, SkyMood::ClearDay | SkyMood::PartlyCloudyDay) {
                let hill = 0.39 + (u * PI * 1.4 + 0.6).sin() * 0.018;
                if v > hill - 0.04 && v < hill + 0.14 {
                    let fade_top = smoothstep(hill - 0.03, hill + 0.02, v);
                    let fade_bot = 1. - smoothstep(hill + 0.02, hill + 0.14, v);
                    blend_over(&mut px, [0.16, 0.54, 0.62], fade_top * fade_bot * 0.18);
                }
            }

            let idx = ((y * w + x) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&to_rgba_u8(px));
        }
    }

    Pixels::from_rgba(w, h, data)
}

pub fn weather_icon(code: u64, is_day: bool, size_dip: f32, scale: f32) -> Pixels {
    let kind = icon_kind(code, is_day);
    let px_size = (size_dip * scale).round().clamp(16., 192.) as u32;
    thread_local! {
        static CACHE: RefCell<HashMap<(IconKind, u32), Pixels>> = RefCell::new(HashMap::new());
    }
    CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(px) = map.get(&(kind, px_size)) {
            return px.clone();
        }
        if map.len() >= 48 {
            map.clear();
        }
        let px = render_icon(kind, px_size);
        map.insert((kind, px_size), px.clone());
        px
    })
}

fn draw_sun(px: &mut [f32; 4], x: f32, y: f32, cx: f32, cy: f32, r: f32, aa: f32) {
    let dx = x - cx;
    let dy = y - cy;
    let d = dx.hypot(dy);
    // Warm outer halo.
    let aura = (-((d - r * 0.8).max(0.) / (r * 0.65)).powi(2)).exp() * 0.34;
    blend_over(px, [1.0, 0.84, 0.28], aura);
    // Plump sunlit sphere with soft 3D top-left highlight.
    let a = 1. - smoothstep(r - aa, r + aa, d);
    if a > 0. {
        let hi_d = (dx + r * 0.30).hypot(dy + r * 0.30) / (r * 1.45);
        let core = lerp3(rgb_f(0xfff176), rgb_f(0xffb703), hi_d.clamp(0., 1.));
        let rim = lerp3(core, rgb_f(0xf97316), smoothstep(r * 0.55, r, d) * 0.62);
        blend_over(px, rim, a);
    }
}

fn draw_moon(px: &mut [f32; 4], x: f32, y: f32, cx: f32, cy: f32, r: f32, aa: f32) {
    let d_outer = (x - cx).hypot(y - cy);
    let d_cut = (x - (cx + r * 0.42)).hypot(y - (cy - r * 0.28));
    let aura = (-((d_outer - r * 0.7).max(0.) / (r * 0.75)).powi(2)).exp() * 0.25;
    blend_over(px, [0.95, 0.90, 0.65], aura);
    let sd = (d_outer - r).max(-(d_cut - r * 0.86));
    let a = 1. - smoothstep(-aa, aa, sd);
    if a > 0. {
        let t = ((x - (cx - r)) / (2. * r)).clamp(0., 1.);
        let col = lerp3(rgb_f(0xfff7cc), rgb_f(0xfacc15), t * 0.65);
        blend_over(px, col, a);
    }
}

fn draw_cloud(
    px: &mut [f32; 4],
    x: f32,
    y: f32,
    cx: f32,
    cy: f32,
    s: f32,
    top_rgb: [f32; 3],
    bot_rgb: [f32; 3],
    aa: f32,
) {
    let d = sd_cloud(x, y, cx, cy, s);
    // Soft ambient shadow right underneath.
    let shadow = sd_cloud(x, y - 0.04 * s, cx, cy, s);
    let sh_a = (1. - smoothstep(-0.02, 0.08, shadow)) * 0.16;
    blend_over(px, [0.05, 0.10, 0.22], sh_a);
    let a = 1. - smoothstep(-aa, aa, d);
    if a > 0. {
        let grad = ((y - (cy - 0.45 * s)) / (0.85 * s)).clamp(0., 1.);
        let mut col = lerp3(top_rgb, bot_rgb, grad);
        // Subtle sunlit upper rim.
        let rim = (1. - smoothstep(-0.08 * s, 0., d)) * (1. - grad) * 0.14;
        for ch in &mut col {
            *ch = (*ch + rim).min(1.);
        }
        blend_over(px, col, a);
    }
}

fn draw_raindrop(px: &mut [f32; 4], x: f32, y: f32, cx: f32, cy: f32, len: f32, aa: f32) {
    let d = sd_segment(
        x,
        y,
        cx + len * 0.18,
        cy - len * 0.45,
        cx - len * 0.18,
        cy + len * 0.45,
    ) - len * 0.24;
    let a = 1. - smoothstep(-aa, aa, d);
    if a > 0. {
        let t = ((y - (cy - len * 0.5)) / len).clamp(0., 1.);
        let col = lerp3(rgb_f(0x7dd3fc), rgb_f(0x38bdf8), t);
        blend_over(px, col, a);
    }
}

fn render_icon(kind: IconKind, size: u32) -> Pixels {
    let sf = size as f32;
    let aa = 1.5 / sf;
    let mut data = vec![0u8; (size * size * 4) as usize];

    for py in 0..size {
        let y = (py as f32 + 0.5) / sf * 2. - 1.;
        for px_i in 0..size {
            let x = (px_i as f32 + 0.5) / sf * 2. - 1.;
            let mut out = [0.0f32; 4];

            match kind {
                IconKind::Sun => {
                    draw_sun(&mut out, x, y, 0.0, 0.0, 0.58, aa);
                }
                IconKind::Moon => {
                    draw_moon(&mut out, x, y, -0.06, 0.04, 0.54, aa);
                    for (sx, sy, sr) in [(0.44, -0.44, 0.09), (0.58, -0.10, 0.06)] {
                        let d = (x - sx).abs() + (y - sy).abs() - sr;
                        let a = 1. - smoothstep(-aa, aa, d);
                        blend_over(&mut out, [1.0, 0.98, 0.85], a * 0.9);
                    }
                }
                IconKind::PartlyCloudyDay => {
                    draw_sun(&mut out, x, y, 0.26, -0.22, 0.40, aa);
                    draw_cloud(
                        &mut out,
                        x,
                        y,
                        -0.08,
                        0.18,
                        0.88,
                        rgb_f(0xffffff),
                        rgb_f(0xd8e5f5),
                        aa,
                    );
                }
                IconKind::PartlyCloudyNight => {
                    draw_moon(&mut out, x, y, 0.26, -0.24, 0.36, aa);
                    draw_cloud(
                        &mut out,
                        x,
                        y,
                        -0.08,
                        0.18,
                        0.86,
                        rgb_f(0xeef4fc),
                        rgb_f(0x9fb5d1),
                        aa,
                    );
                }
                IconKind::Cloudy => {
                    draw_cloud(
                        &mut out,
                        x,
                        y,
                        0.18,
                        -0.12,
                        0.72,
                        rgb_f(0xe2ecf8),
                        rgb_f(0xb4c7de),
                        aa,
                    );
                    draw_cloud(
                        &mut out,
                        x,
                        y,
                        -0.08,
                        0.16,
                        0.90,
                        rgb_f(0xffffff),
                        rgb_f(0xd2e0f0),
                        aa,
                    );
                }
                IconKind::Fog => {
                    draw_cloud(
                        &mut out,
                        x,
                        y,
                        0.0,
                        -0.16,
                        0.82,
                        rgb_f(0xf1f5f9),
                        rgb_f(0xcbd5e1),
                        aa,
                    );
                    for (by, bw, op) in [(0.34, 0.56, 0.90), (0.56, 0.46, 0.72), (0.76, 0.36, 0.55)]
                    {
                        let d = sd_round_box(x, y, 0.0, by, bw, 0.06, 0.06);
                        let a = (1. - smoothstep(-aa, aa, d)) * op;
                        blend_over(&mut out, rgb_f(0xe2e8f0), a);
                    }
                }
                IconKind::Rain => {
                    draw_cloud(
                        &mut out,
                        x,
                        y,
                        0.0,
                        -0.14,
                        0.86,
                        rgb_f(0xf1f5fa),
                        rgb_f(0xaac0d8),
                        aa,
                    );
                    draw_raindrop(&mut out, x, y, -0.34, 0.54, 0.32, aa);
                    draw_raindrop(&mut out, x, y, 0.02, 0.64, 0.34, aa);
                    draw_raindrop(&mut out, x, y, 0.36, 0.52, 0.30, aa);
                }
                IconKind::Snow => {
                    draw_cloud(
                        &mut out,
                        x,
                        y,
                        0.0,
                        -0.14,
                        0.86,
                        rgb_f(0xf8fbff),
                        rgb_f(0xc6dcf2),
                        aa,
                    );
                    for (fx, fy, fr) in
                        [(-0.34, 0.54, 0.10), (0.02, 0.68, 0.11), (0.36, 0.54, 0.10)]
                    {
                        let d = (x - fx).hypot(y - fy) - fr;
                        let a = 1. - smoothstep(-aa, aa, d);
                        blend_over(&mut out, rgb_f(0xe0f2fe), a * 0.95);
                    }
                }
                IconKind::Storm => {
                    draw_cloud(
                        &mut out,
                        x,
                        y,
                        0.0,
                        -0.18,
                        0.86,
                        rgb_f(0xdbe4f0),
                        rgb_f(0x7c90ab),
                        aa,
                    );
                    // Glowing golden lightning bolt.
                    let s1 = sd_segment(x, y, 0.06, 0.12, -0.14, 0.48) - 0.075;
                    let s2 = sd_segment(x, y, -0.14, 0.48, 0.10, 0.48) - 0.068;
                    let s3 = sd_segment(x, y, 0.10, 0.48, -0.08, 0.84) - 0.062;
                    let bolt = s1.min(s2).min(s3);
                    let glow = (-bolt.max(0.) * 9.).exp() * 0.35;
                    blend_over(&mut out, rgb_f(0xfde047), glow);
                    let ba = 1. - smoothstep(-aa, aa, bolt);
                    let bcol = lerp3(
                        rgb_f(0xfef08a),
                        rgb_f(0xf59e0b),
                        ((y - 0.1) / 0.75).clamp(0., 1.),
                    );
                    blend_over(&mut out, bcol, ba);
                    draw_raindrop(&mut out, x, y, -0.44, 0.56, 0.26, aa);
                    draw_raindrop(&mut out, x, y, 0.42, 0.56, 0.26, aa);
                }
            }

            let idx = ((py * size + px_i) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&to_rgba_u8(out));
        }
    }

    Pixels::from_rgba(size, size, data)
}

pub fn droplet_icon(percent: u32, size_dip: f32, scale: f32) -> Pixels {
    let bucket = (percent.min(100) + 5) / 10 * 10;
    let px_size = (size_dip * scale).round().clamp(10., 64.) as u32;
    thread_local! {
        static CACHE: RefCell<HashMap<(u32, u32), Pixels>> = RefCell::new(HashMap::new());
    }
    CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(px) = map.get(&(bucket, px_size)) {
            return px.clone();
        }
        if map.len() >= 32 {
            map.clear();
        }
        let sf = px_size as f32;
        let aa = 1.6 / sf;
        let fill_level = 0.72 - (bucket as f32 / 100.) * 1.44;
        let mut data = vec![0u8; (px_size * px_size * 4) as usize];
        for py in 0..px_size {
            let y = (py as f32 + 0.5) / sf * 2. - 1.;
            for px_i in 0..px_size {
                let x = (px_i as f32 + 0.5) / sf * 2. - 1.;
                // Teardrop silhouette: round bottom + smooth tapered tip at top.
                let r = if y >= 0.16 {
                    0.52
                } else {
                    (0.52 * ((y + 0.80) / 0.96).clamp(0., 1.).powf(0.82)).max(0.01)
                };
                let d = if y >= 0.16 {
                    x.hypot(y - 0.16) - 0.52
                } else if y < -0.80 {
                    x.hypot(y + 0.80)
                } else {
                    x.abs() - r
                };
                let a = 1. - smoothstep(-aa, aa, d);
                let mut out = [0.0f32; 4];
                if a > 0. {
                    let filled = y >= fill_level;
                    let col = if filled {
                        rgb_f(0x7dd3fc)
                    } else {
                        [1., 1., 1.]
                    };
                    let op = if filled { 0.95 } else { 0.34 };
                    blend_over(&mut out, col, a * op);
                }
                let idx = ((py * px_size + px_i) * 4) as usize;
                data[idx..idx + 4].copy_from_slice(&to_rgba_u8(out));
            }
        }
        let px = Pixels::from_rgba(px_size, px_size, data);
        map.insert((bucket, px_size), px.clone());
        px
    })
}

pub fn hourly_curve(temps: &[f32], slot_w: f32, gap: f32, height: f32, scale: f32) -> Pixels {
    let n = temps.len();
    let total_w = (n as f32 * slot_w + n.saturating_sub(1) as f32 * gap).max(1.);
    let key_temps: Vec<i16> = temps.iter().map(|t| (t * 10.).round() as i16).collect();
    let pw = (total_w * scale).round().clamp(16., 1600.) as u32;
    let ph = (height * scale).round().clamp(12., 160.) as u32;
    thread_local! {
        static CACHE: RefCell<HashMap<(Vec<i16>, u32, u32), Pixels>> = RefCell::new(HashMap::new());
    }
    CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(px) = map.get(&(key_temps.clone(), pw, ph)) {
            return px.clone();
        }
        if map.len() >= 16 {
            map.clear();
        }
        let px = render_hourly_curve(temps, slot_w, gap, pw, ph, scale);
        map.insert((key_temps, pw, ph), px.clone());
        px
    })
}

fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2. * p1)
        + (-p0 + p2) * t
        + (2. * p0 - 5. * p1 + 4. * p2 - p3) * t2
        + (-p0 + 3. * p1 - 3. * p2 + p3) * t3)
}

fn render_hourly_curve(
    temps: &[f32],
    slot_w: f32,
    gap: f32,
    pw: u32,
    ph: u32,
    scale: f32,
) -> Pixels {
    let mut data = vec![0u8; (pw * ph * 4) as usize];
    if temps.is_empty() {
        return Pixels::from_rgba(pw, ph, data);
    }
    let min_t = temps.iter().copied().fold(f32::INFINITY, f32::min);
    let max_t = temps.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (max_t - min_t).max(2.0);
    let pad_y = 6. * scale;
    let usable_h = (ph as f32 - 2. * pad_y).max(2.);

    let pts: Vec<(f32, f32)> = temps
        .iter()
        .enumerate()
        .map(|(i, &t)| {
            let x = (i as f32 * (slot_w + gap) + slot_w * 0.5) * scale;
            let norm = if max_t - min_t < 0.25 {
                0.5
            } else {
                ((t - min_t) / span).clamp(0., 1.)
            };
            let y = pad_y + (1. - norm) * usable_h;
            (x, y)
        })
        .collect();

    // Sample curve y(x) across every pixel column between first and last dot.
    let x_first = pts.first().unwrap().0;
    let x_last = pts.last().unwrap().0;
    let mut curve_y = vec![f32::NAN; pw as usize];
    if pts.len() >= 2 {
        let segs = pts.len() - 1;
        for (ix, slot) in curve_y.iter_mut().enumerate() {
            let x = ix as f32 + 0.5;
            if x < x_first - 0.5 || x > x_last + 0.5 {
                continue;
            }
            let pos = ((x - x_first) / ((slot_w + gap) * scale)).clamp(0., segs as f32);
            let i = (pos.floor() as usize).min(segs - 1);
            let frac = (pos - i as f32).clamp(0., 1.);
            let p0 = pts[i.saturating_sub(1)].1;
            let p1 = pts[i].1;
            let p2 = pts[i + 1].1;
            let p3 = pts[(i + 2).min(segs)].1;
            *slot = catmull_rom(p0, p1, p2, p3, frac).clamp(pad_y * 0.6, ph as f32 - pad_y * 0.6);
        }
    }

    let stroke_r = 1.15 * scale;
    let dot_r = 3.1 * scale;
    let aa = 1.1;

    for py in 0..ph {
        let y = py as f32 + 0.5;
        for px_i in 0..pw {
            let x = px_i as f32 + 0.5;
            let mut out = [0.0f32; 4];

            let cy = curve_y[px_i as usize];
            if cy.is_finite() {
                // Soft translucent fill underneath the curve.
                if y > cy {
                    let fade = (1. - ((y - cy) / (ph as f32 * 0.85)).clamp(0., 1.)).powf(1.5);
                    blend_over(&mut out, [1.0, 0.96, 0.84], fade * 0.14);
                }
                // Estimate perpendicular distance using local slope.
                let left_y = if px_i > 0 && curve_y[px_i as usize - 1].is_finite() {
                    curve_y[px_i as usize - 1]
                } else {
                    cy
                };
                let right_y = if (px_i as usize + 1) < pw as usize
                    && curve_y[px_i as usize + 1].is_finite()
                {
                    curve_y[px_i as usize + 1]
                } else {
                    cy
                };
                let slope = (right_y - left_y) * 0.5;
                let dist = (y - cy).abs() / (1. + slope * slope).sqrt();
                let line_a = 1. - smoothstep(stroke_r - aa * 0.5, stroke_r + aa * 0.7, dist);
                if line_a > 0. {
                    let warmth = 1. - ((cy - pad_y) / usable_h).clamp(0., 1.);
                    let col = lerp3([0.85, 0.94, 1.0], [1.0, 0.92, 0.62], warmth);
                    blend_over(&mut out, col, line_a * 0.92);
                }
            }

            // Crisp white node dots at every hour column.
            for &(dx, dy) in &pts {
                if (x - dx).abs() > dot_r + 3. * scale {
                    continue;
                }
                let d = (x - dx).hypot(y - dy);
                if d < dot_r + 2.2 * scale {
                    let halo = (1. - smoothstep(dot_r * 0.8, dot_r + 2.0 * scale, d)) * 0.28;
                    blend_over(&mut out, [0.05, 0.12, 0.25], halo);
                    let dot_a = 1. - smoothstep(dot_r - aa * 0.6, dot_r + aa * 0.6, d);
                    blend_over(&mut out, [1., 1., 1.], dot_a);
                }
            }

            let idx = ((py * pw + px_i) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&to_rgba_u8(out));
        }
    }

    Pixels::from_rgba(pw, ph, data)
}

pub fn temp_range_bar(
    lo: f32,
    hi: f32,
    week_min: f32,
    week_max: f32,
    current_temp: Option<f32>,
    fahrenheit: bool,
    width: f32,
    scale: f32,
) -> Pixels {
    let key = (
        (lo * 10.).round() as i16,
        (hi * 10.).round() as i16,
        (week_min * 10.).round() as i16,
        (week_max * 10.).round() as i16,
        current_temp.map(|t| (t * 10.).round() as i16),
        fahrenheit,
        (width * scale).round() as u32,
    );
    thread_local! {
        static CACHE: RefCell<HashMap<(i16, i16, i16, i16, Option<i16>, bool, u32), Pixels>> =
            RefCell::new(HashMap::new());
    }
    CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(px) = map.get(&key) {
            return px.clone();
        }
        if map.len() >= 48 {
            map.clear();
        }
        let pw = (width * scale).round().clamp(24., 512.) as u32;
        let ph = (12. * scale).round().clamp(8., 48.) as u32;
        let px = render_temp_range_bar(
            lo,
            hi,
            week_min,
            week_max,
            current_temp,
            fahrenheit,
            pw,
            ph,
            scale,
        );
        map.insert(key, px.clone());
        px
    })
}

#[allow(clippy::too_many_arguments)]
fn render_temp_range_bar(
    lo: f32,
    hi: f32,
    week_min: f32,
    week_max: f32,
    current_temp: Option<f32>,
    fahrenheit: bool,
    pw: u32,
    ph: u32,
    scale: f32,
) -> Pixels {
    let mut data = vec![0u8; (pw * ph * 4) as usize];
    let wf = pw as f32;
    let hf = ph as f32;
    let cy = hf * 0.5;
    let bar_h = 4.5 * scale;
    let bar_r = bar_h * 0.5;
    let pad_x = 3. * scale;
    let track_w = (wf - 2. * pad_x).max(6.);
    let span = (week_max - week_min).max(1.);
    let s_frac = ((lo - week_min) / span).clamp(0., 1.);
    let e_frac = ((hi - week_min) / span).clamp(0., 1.);
    let seg_x0 = (pad_x + s_frac * track_w).min(pad_x + track_w - bar_h);
    let seg_x1 = (pad_x + e_frac * track_w)
        .max(seg_x0 + bar_h)
        .min(pad_x + track_w);
    let dot_x = current_temp.map(|t| {
        let frac = ((t - week_min) / span).clamp(0., 1.);
        (pad_x + frac * track_w).clamp(pad_x + bar_r, pad_x + track_w - bar_r)
    });
    let dot_r = 3.4 * scale;
    let ring_r = dot_r + 1.4 * scale;
    let aa = 1.0;

    for py in 0..ph {
        let y = py as f32 + 0.5;
        for px_i in 0..pw {
            let x = px_i as f32 + 0.5;
            let mut out = [0.0f32; 4];

            // Background translucent track.
            let d_track = sd_round_box(x, y, wf * 0.5, cy, track_w * 0.5, bar_r, bar_r);
            let track_a = 1. - smoothstep(-aa * 0.5, aa * 0.5, d_track);
            blend_over(&mut out, [0.08, 0.14, 0.26], track_a * 0.34);

            // Multi-color temperature-scale range pill.
            let seg_cx = (seg_x0 + seg_x1) * 0.5;
            let seg_hx = ((seg_x1 - seg_x0) * 0.5).max(bar_r);
            let d_seg = sd_round_box(x, y, seg_cx, cy, seg_hx, bar_r, bar_r);
            let seg_a = 1. - smoothstep(-aa * 0.5, aa * 0.5, d_seg);
            if seg_a > 0. {
                let frac = ((x - pad_x) / track_w).clamp(0., 1.);
                let temp_here = week_min + frac * span;
                let c = if fahrenheit {
                    (temp_here - 32.) * 5. / 9.
                } else {
                    temp_here
                };
                blend_over(&mut out, temp_scale_color(c), seg_a);
            }

            // Current-temperature white dot with subtle dark ring on Today.
            if let Some(dx) = dot_x {
                let d = (x - dx).hypot(y - cy);
                if d < ring_r + aa {
                    let ring_a = 1. - smoothstep(ring_r - aa * 0.6, ring_r + aa * 0.6, d);
                    blend_over(&mut out, [0.08, 0.15, 0.28], ring_a * 0.72);
                    let dot_a = 1. - smoothstep(dot_r - aa * 0.6, dot_r + aa * 0.6, d);
                    blend_over(&mut out, [1., 1., 1.], dot_a);
                }
            }

            let idx = ((py * pw + px_i) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&to_rgba_u8(out));
        }
    }

    Pixels::from_rgba(pw, ph, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_weather_art_renders_nonempty_at_each_mood() {
        for (code, day) in [
            (0, true),
            (0, false),
            (2, true),
            (3, true),
            (61, true),
            (73, true),
            (95, true),
        ] {
            let _sky = sky_backdrop(code, day, 120., 160., 1.);
            let _icon = weather_icon(code, day, 32., 1.);
        }
        let _drop = droplet_icon(65, 12., 1.);
        let _curve = hourly_curve(&[4., 5., 7., 6., 4.], 52., 2., 34., 1.);
        let _bar = temp_range_bar(2., 8., 0., 12., Some(5.), false, 116., 1.);
        assert_ne!(sky_stops(SkyMood::ClearDay), sky_stops(SkyMood::ClearNight));
        assert_ne!(sky_stops(SkyMood::RainDay), sky_stops(SkyMood::Storm));
        assert_ne!(temp_scale_color(-4.), temp_scale_color(30.));
    }
}
