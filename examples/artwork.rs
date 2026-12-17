//! Regenerate the original fixture prints. No external images or services.
use image::{Rgb, RgbImage};
type Ink = [f32; 3];
fn mix(a: Ink, b: Ink, t: f32) -> Ink {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}
fn grain(x: u32, y: u32) -> f32 {
    let mut z = x.wrapping_mul(2654435761) ^ y.wrapping_mul(2246822519);
    z = (z ^ (z >> 16)).wrapping_mul(0x7feb352d);
    ((z ^ (z >> 15)) % 65536) as f32 / 65536. - 0.5
}
fn terrain(x: f32, seed: u32) -> f32 {
    (0..9)
        .map(|i| {
            let frequency = 2_f32.powi(i);
            let u = x * frequency * 5.;
            let left = u.floor() as u32;
            let v = grain(left, seed + i as u32);
            (v + (grain(left + 1, seed + i as u32) - v) * u.fract()) / frequency.powf(0.78)
        })
        .sum()
}
fn lake(x: f32, y: f32) -> Ink {
    let mut c = mix([39., 81., 150.], [255., 166., 133.], y * 1.93);
    let r = ((x - 0.66) * 1.6).hypot(y - 0.42);
    c = mix(c, [255., 195., 111.], 0.7 - r * 1.7);
    if r < 0.124 {
        c = [255., 241., 188.]
    }
    let water = y > 0.72;
    let h = if water {
        1.44 - y + 0.013 * (900. * y).sin() + 0.004 * (180. * x + 430. * y).sin()
    } else {
        y
    };
    for k in 0..6 {
        let f = k as f32;
        let ridge = 0.56 + f * 0.058 + terrain(x, 10 + k * 27) * 0.14
            - (x - 0.56).abs() * (0.15 + f * 0.09);
        if h > ridge {
            c = mix([174., 104., 132.], [11., 27., 65.], f * 0.20);
            c = mix(c, [255., 166., 153.], (h - ridge) * (0.9 - f * 0.16));
        }
    }
    if water {
        c = mix(c, [14., 36., 77.], 0.39 + (y - 0.72) * 1.9);
        c = mix(
            c,
            [255., 190., 129.],
            (1. - (x - 0.66).abs() * 6.) * (0.62 + 0.24 * (870. * y).sin()),
        );
    }
    for i in 0..2 {
        let u = if i == 0 { x } else { 1. - x };
        let bank = 0.74 + 0.8 * u + terrain(u, 311 + i) * 0.047;
        let stem = (u * 110.).floor() as u32;
        let height = (grain(stem, 77 + i) + 0.55) * (0.26 - u * 0.85);
        let branch = ((u * 110.).fract() - 0.5).abs() * (1.3 + 0.28 * (510. * y).sin());
        if y > bank || (height > 0. && y > bank - height * (1. - branch)) {
            c = [9., 19., 42.]
        }
    }
    c
}
fn pulse(x: f32, y: f32) -> Ink {
    let mut c = mix([255., 122., 36.], [230., 13., 94.], x * 0.55 + y * 0.9);
    let r = (x - 0.55).hypot(y - 0.44);
    if r < 0.322 {
        c = mix([255., 237., 154.], [255., 78., 40.], y * 1.4)
    }
    for k in 0..115 {
        let f = k as f32 / 115.;
        let h = 0.38
            + f * 0.74
            + 0.137 * (x * 6.4 - 0.6 + f * 5.3).sin()
            + 0.065 * (x * 9.5 + f * 11.).cos();
        if y > h {
            c = mix(
                [195., 16., 101.],
                [23., 5., 49.],
                f * 1.6 + 0.18 * (x * 9. + f * 12.).cos(),
            );
            if y < h + 0.0019 {
                c = mix(
                    c,
                    [255., 143., 95.],
                    0.25 + 0.65 * (x * 5. + f * 8.).sin().abs(),
                )
            }
        }
    }
    c
}
fn silk(x: f32, y: f32) -> Ink {
    let mut c = mix([15., 47., 81.], [45., 30., 89.], x + y * 0.3);
    for (i, col) in [
        [36., 107., 255.],
        [123., 82., 249.],
        [77., 198., 255.],
        [75., 111., 234.],
    ]
    .iter()
    .enumerate()
    {
        let f = i as f32;
        let h = 0.12 + 0.26 * f + 0.29 * (x * 4.2 + f * 1.2).sin() - 0.27 * x;
        let d = y - h;
        c = mix(
            c,
            *col,
            if d > 0. {
                0.81 * (-5. * d).exp()
            } else {
                0.32 * (8. * d).exp()
            },
        );
        c = mix(c, [180., 233., 255.], 0.26 * (-110. * d.abs()).exp());
    }
    c
}
fn main() {
    for (name, w, h, paint, noise) in [
        ("lake", 960, 600, lake as fn(f32, f32) -> Ink, 10.),
        ("pulse", 900, 900, pulse, 15.),
        ("silk", 1280, 800, silk, 2.),
    ] {
        RgbImage::from_fn(w, h, |x, y| {
            let ink = paint(x as f32 / w as f32, y as f32 / h as f32);
            Rgb(ink.map(|v| (v + noise * grain(x, y)) as u8))
        })
        .save(format!("assets/{name}.png"))
        .unwrap();
    }
}
