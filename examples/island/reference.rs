//! Optional cooler palette and landscape details for the reference scene.
use super::{Rgba, RgbaImage, hash, mix};

pub fn tint(key: &str, sheet: &mut RgbaImage) {
    for (x, y, p) in sheet.enumerate_pixels_mut().filter(|(_, _, p)| p[3] > 0) {
        let [r, g, b, a] = p.0;
        let l = r as f32 * 0.34 + g as f32 * 0.55 + b as f32 * 0.11;

        let tone = if key.starts_with("mountains") {
            // Preserve shaded limestone below the broken snow line.
            let turf = ((g as f32 - r as f32) / 18.).clamp(0., 1.);
            let stone = if key == "mountains-snow" && l > 150. {
                150. + (l - 150.) * 0.44
            } else {
                l
            };
            let rock = [stone * 1.26 - 3., stone * 1.24 - 2., stone * 1.10 - 4.];
            let slope = [l * 0.9, l * 1.04, l * 0.50];
            let snow = [l * 0.64 + 116., l * 0.66 + 118., l * 0.68 + 126.];
            let cap = if key == "mountains-snow" {
                let mask = (x / 128 + 4 * (y / 88)) as usize;
                let rise = super::sprites::snowy_rise(mask) as f32;
                let snowline = 86. - rise * 0.81
                    + hash(x, y) * 7.
                    + 4. * (x as f32 * 0.23).sin()
                    + if b > r { 7. } else { 0. };
                // Low, warm granite shoulders should stay below the snow.
                let cold = ((b as f32 - r as f32 + 32.) / 25.).clamp(0., 1.);
                ((snowline - (y % 88) as f32) / 8. + 0.5).clamp(0., 1.) * cold
            } else {
                0.
            };
            std::array::from_fn(|k| {
                (rock[k] * (1. - turf) + slope[k] * turf) * (1. - cap) + snow[k] * cap
            })
        } else if key == "marsh" && b > r {
            [l * 0.53, l * 1.13, l * 1.65]
        } else if key == "vegetation" && y < 352 {
            [l * 0.64, l * 0.88, l * 0.55]
        } else if key == "vegetation-tundra" {
            [l * 0.89 + 15., l + 15., l * 0.89 + 18.]
        } else {
            [l * 0.87 + 9., l * 0.91 + 8., l * 0.55 + 7.]
        };
        let target = Rgba([tone[0] as u8, tone[1] as u8, tone[2] as u8, a]);
        *p = mix(
            *p,
            target,
            if key.starts_with("vegetation") || key == "marsh" {
                0.21
            } else if key.starts_with("mountains") {
                0.86
            } else {
                0.61
            },
        );
    }
}

// Subdivide a field into irregular cropped strips in the two map directions.
pub fn fields(biome: usize) -> RgbaImage {
    let greens = [
        [85, 124, 40],
        [147, 179, 58],
        [152, 192, 73],
        [72, 123, 78],
        [190, 200, 60],
    ];
    let gold = [
        [142, 119, 55],
        [186, 154, 62],
        [184, 161, 72],
        [142, 133, 61],
        [172, 155, 80],
    ];
    RgbaImage::from_fn(512, 256, |x, y| {
        let mask = x / 128 + 4 * (y / 64);
        let (u, v) = ((x % 128) as f32 - 63.5, ((y % 64) as f32 - 31.5) * 2.);
        let (a, b) = ((u + v) * 0.5, (v - u) * 0.5);
        let noise = hash(x, y);
        let mut edge = 32_f32;
        for (i, d) in [-a, -b, b, a].into_iter().enumerate() {
            edge = edge.min(
                if mask & (1 << i) != 0 {
                    32.
                } else {
                    27.5 + noise * 3.
                } - d,
            );
        }
        if edge < 0. {
            return Rgba([0; 4]);
        }
        let split = hash(mask, biome as u32) * 32. - 16.;
        if edge < 2. || (a - split).abs() < 0.9 || ((b + 7.).abs() < 0.8 && a < split) {
            return Rgba([48, 65, 30, 214]);
        }
        let block = u32::from(a > split) + 2 * u32::from(b > -7. && a < split);
        let id = (mask * 3 + block * 7 + mask / 4) % 5;
        let base = if biome == 0 || biome == 2 {
            greens
        } else {
            gold
        }[id as usize];
        let row = if (mask + block) % 2 == 0 { a } else { b };
        let shade = if row.rem_euclid(4.) < 1.6 { 0.79 } else { 1.1 } + noise * 0.55 - 0.27;
        let [r, g, b] = base.map(|n| (n as f32 * shade) as u8);
        Rgba([r, g, b, 236])
    })
}

// Work in the junction's local 128 × 64 coordinates. The squared
// envelope keeps both position and slope fixed at the four exits.
pub fn channel(mask: u32, sign: f32, t: f32) -> (f32, f32) {
    let edge = 1. - t * t;
    let wave = if sign > 0. {
        edge * edge * (3.1 * t + 0.8 * t * t + mask as f32 * 0.8).sin()
    } else {
        edge * edge * (5.4 * t - 1.3 * t * t - mask as f32 * 0.62).sin()
    };
    match mask {
        5 | 10 => {
            let side = if mask == 5 { -1. } else { 1. };
            (
                side * (32. - 16. * edge - (3. + 7. * sign * t) * edge * edge) + 2. * wave,
                16. * t + (7. * t + 2. * sign) * edge * edge,
            )
        }
        3 | 12 => {
            let side = if mask == 3 { -1. } else { 1. };
            (
                32. * t,
                side * (16. - 8. * edge - 6. * edge * edge) + 6.5 * wave,
            )
        }
        6 | 9 => {
            let slope = if mask == 6 { -1. } else { 1. };
            (32. * t - slope * 7. * wave, 16. * slope * t + 6. * wave)
        }
        _ => unreachable!("two-arm junction"),
    }
}

// Nearest point on the sampled curve keeps water thickness consistent
// even where a tight bend turns back on itself.
pub fn river_sample(mask: u32, sign: f32, u: f32, v: f32) -> (f32, f32) {
    let mut along = 0.;
    let mut best = f32::INFINITY;
    let mut a = channel(mask, sign, -1.);
    for i in 1..=48 {
        let b = channel(mask, sign, i as f32 / 24. - 1.);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (x, y) = (u - a.0, v - a.1);
        let t = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        let d = (x - t * dx).powi(2) + (y - t * dy).powi(2);
        if d < best {
            best = d;
            along = (i as f32 - 1. + t) / 24. - 1.;
        }
        a = b;
    }
    (best.sqrt(), along)
}

// The same half-width and zero width derivative at both sprite boundaries
// let a pool feed into a narrow reach on any neighboring sheet.
pub fn radius(mask: u32, sign: f32, t: f32) -> f32 {
    let phase = mask as f32 * 1.97 + sign * 1.3;
    let wave = (t * 3.6 + phase).sin() + 0.16 * (t * 7. + phase * 0.6).sin();
    let fade = (1. - t * t).powi(2);
    (2.8 + fade * (0.14 + 1.74 * wave)).clamp(1.5, 4.8)
}

pub fn river_pixel(x: u32, y: u32, distance: f32, radius: f32) -> Rgba<u8> {
    let grain = hash(x, y);
    let patch = hash(x / 3, y / 3);
    let edge = distance - radius + (grain - 0.5) * 0.96 + (patch - 0.5) * 0.72;
    let depth = ((radius - distance) / 4.).clamp(0., 1.);
    let mut water = mix(
        Rgba([61, 151, 161, 255]),
        Rgba([13, 78, 137, 255]),
        depth * 0.83 + 0.37 * grain,
    );
    water[3] = (255. * ((0.8 - edge) / 1.55).clamp(0., 1.)) as u8;
    // Thin damp earth at the waterline gives way to patchy translucent grass.
    let mut bank = mix(
        Rgba([66, 69, 32, 255]),
        Rgba([145, 149, 57, 255]),
        grain * 0.56 + edge * 0.12,
    );
    let fade = (1. - edge.max(0.) / (4. + patch * 7.)).clamp(0., 1.);
    bank[3] = ((95. + grain * 105.) * fade * fade) as u8;
    image::Pixel::blend(&mut bank, &water);
    bank
}

// Isometric value noise. Sample at several scales to give headlands
// smaller inlets without stamping objects along the waterline.
fn shore_noise(x: u32, y: u32, scale: u32) -> f32 {
    let y = y * 2;
    let (i, j) = (x / scale, y / scale);
    let lerp = |a: f32, b: f32, t: u32| {
        let f = (t % scale) as f32 / scale as f32;
        a + (b - a) * f * f * (3. - 2. * f)
    };
    let row = |j| lerp(hash(i, j), hash(i + 1, j), x);
    2. * lerp(row(j), row(j + 1), y) - 1.
}

pub fn coast(
    land: Rgba<u8>,
    water: Rgba<u8>,
    x: u32,
    y: u32,
    d: f32,
    rim: f32,
    width: f32,
) -> Rgba<u8> {
    let point = shore_noise(x, y, 19);
    let inlet = shore_noise(x, y, 8);
    let detail = shore_noise(x, y, 4);
    let grain = hash(x, y) - 0.5;
    // Leave deep water and inland texture untouched. The terrain blend
    // already adds a little pixel noise, so keep sand grain out of the contour.
    let band = ((0.33 - d.abs()) / 0.17).clamp(0., 1.);
    let d = d + rim * band * (0.112 * point + 0.056 * inlet + 0.025 * detail);
    let beach =
        (0.134 * width + rim * (0.036 * point - 0.039 * inlet + 0.02 * detail)).clamp(0.056, 0.213);
    let sand = mix(
        Rgba([183, 151, 88, 255]),
        Rgba([250, 230, 174, 255]),
        0.63 + grain * 0.65 + detail * 0.23,
    );
    let dry = mix(land, sand, ((d + beach) / beach + 0.15 * grain) * 0.89);
    let wet = mix(
        dry,
        Rgba([143, 124, 74, 255]),
        0.53 * (1. - (d + 0.012).abs() * 32.),
    );
    let shallow = mix(
        water,
        Rgba([47, 188, 184, 255]),
        (0.19 - d) * 3.75 * (1. + 0.29 * detail + 0.4 * grain),
    );
    let edge = mix(wet, shallow, (d + 0.015) * 33.);
    let foam = (1. - (d - 0.018).abs() * 42.).max(0.);
    mix(
        edge,
        Rgba([210, 244, 219, 255]),
        foam * (0.32 + grain * 0.37 + inlet * 0.24),
    )
}

// Use one continuous channel from the inland edge to the seaward edge.
// In the diamond's local axes t is -1 at the river and +1 at the sea.
pub fn mouth(mask: u32, x: u32, y: u32, u: f32, v: f32) -> Rgba<u8> {
    let a = if mask & 5 != 0 { u } else { -u };
    let b = if mask & 3 != 0 { v } else { -v };
    let t = (a + 2. * b) / 64.;
    let across = (b - 0.5 * a) / 1.25_f32.sqrt();
    let smooth = |f: f32| {
        let z = f.clamp(0., 1.);
        z * z * (3. - 2. * z)
    };
    let bend = (1. - t * t).powi(2) * (t * 4.3 + mask as f32).sin() * 2.3;
    let dist = (across - bend).abs();
    let spread = smooth((t + 0.64) / 1.48);
    let radius = 2.8 + 5.3 * spread;
    let river = river_pixel(x, y, dist, radius);
    let grain = hash(x, y) - 0.5;
    let ripple = shore_noise(x, y, 5);
    let mut shallows = mix(
        Rgba([30, 106, 150, 255]),
        Rgba([46, 178, 178, 255]),
        0.2 + 0.48 * dist / radius + grain * 0.36 + ripple * 0.15,
    );
    shallows[3] = (255. * smooth((radius + 1.6 - dist + grain + ripple) / 3.2)) as u8;
    let mut pixel = mix(river, shallows, smooth((t + 0.4) / 1.05));
    pixel[3] = (pixel[3] as f32 * smooth((1. - t) / (0.39 + 0.08 * ripple))) as u8;
    pixel
}
