//! Optional cooler palette and landscape details for the reference scene.
use super::{Rgba, RgbaImage, hash, mix};

pub fn tint(key: &str, sheet: &mut RgbaImage) {
    for (x, y, p) in sheet.enumerate_pixels_mut().filter(|(_, _, p)| p[3] > 0) {
        let [r, g, b, a] = p.0;
        let l = r as f32 * 0.34 + g as f32 * 0.55 + b as f32 * 0.11;

        // Retain the warm vent and lava while matching neighboring rock.
        let volcanic = key.starts_with("volcano");
        if volcanic && r.saturating_sub(g) > 32 {
            continue;
        }
        let tone = if key.starts_with("mountains") || volcanic {
            // Preserve shaded limestone below the broken snow line.
            // Olive grass has more red than green in sunlight. Use the blue
            // deficit too, so the painted gullies survive the stone tint.
            let olive = (g as f32 - b as f32 - 23.) / 32.;
            let turf = ((g as f32 - r as f32) / 18.).max(olive).clamp(0., 1.);
            let stone = if key == "mountains-snow" && l > 150. {
                150. + (l - 150.) * 0.44
            } else {
                l
            };
            let rock = [stone * 1.09 + 10., stone * 1.08 + 11., stone * 0.97 + 6.];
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

// Short runs, cutbacks and pools in local diamond coordinates. The first
// and last runs meet the edge at the same angle on either river sheet.
pub const JOIN: f32 = 1.65;
type Point = (f32, f32);

fn bend(points: &[Point], t: f32) -> Point {
    let last = points.len() - 1;
    let pos = t.clamp(0., 1.) * last as f32;
    let i = (pos as usize).min(last - 1);
    let f = pos - i as f32;
    let (p, q) = (points[i], points[i + 1]);
    let interp = |a: f32, b: f32, c: f32, d: f32| {
        let m = if i == 0 { c - b } else { (c - a) * 0.4 };
        let n = if i + 1 == last { c - b } else { (d - b) * 0.4 };
        b + (c - b) * f * f * (3. - 2. * f) + f * (1. - f) * (m * (1. - f) - n * f)
    };
    let (a, b) = (points[i.saturating_sub(1)], points[(i + 2).min(last)]);
    (interp(a.0, p.0, q.0, b.0), interp(a.1, p.1, q.1, b.1))
}

pub fn channel(mask: u32, sign: f32, t: f32) -> Point {
    let low = sign > 0.;
    let points: &[Point] = match (mask, low) {
        (3, true) => &[
            (-32., -16.),
            (-26., -13.),
            (-18., -14.),
            (-12., -10.),
            (-15., -5.),
            (-6., -4.),
            (2., -8.),
            (13., -6.),
            (18., -12.),
            (26., -13.),
            (32., -16.),
        ],
        (3, false) => &[
            (-32., -16.),
            (-26., -13.),
            (-25., -7.),
            (-14., -4.),
            (-9., -8.),
            (-2., -6.),
            (-4., -1.),
            (6., 2.),
            (16., -2.),
            (12., -9.),
            (26., -13.),
            (32., -16.),
        ],
        (12, true) => &[
            (-32., 16.),
            (-26., 13.),
            (-23., 6.),
            (-14., 5.),
            (-8., 10.),
            (1., 9.),
            (3., 3.),
            (13., 0.),
            (18., 4.),
            (16., 10.),
            (26., 13.),
            (32., 16.),
        ],
        (12, false) => &[
            (-32., 16.),
            (-26., 13.),
            (-17., 14.),
            (-14., 8.),
            (-20., 3.),
            (-10., 0.),
            (2., 4.),
            (6., 11.),
            (17., 8.),
            (26., 13.),
            (32., 16.),
        ],
        (5, true) => &[
            (-32., -16.),
            (-26., -13.),
            (-13., -11.),
            (-8., -6.),
            (-19., -2.),
            (-17., 2.),
            (-6., 4.),
            (-9., 10.),
            (-26., 13.),
            (-32., 16.),
        ],
        (5, false) => &[
            (-32., -16.),
            (-26., -13.),
            (-29., -8.),
            (-19., -6.),
            (-10., -9.),
            (-4., -3.),
            (-7., 2.),
            (-21., 4.),
            (-26., 13.),
            (-32., 16.),
        ],
        (10, true) => &[
            (32., -16.),
            (26., -13.),
            (17., -14.),
            (13., -9.),
            (20., -5.),
            (17., -1.),
            (7., 0.),
            (5., 6.),
            (14., 10.),
            (26., 13.),
            (32., 16.),
        ],
        (10, false) => &[
            (32., -16.),
            (26., -13.),
            (22., -6.),
            (10., -7.),
            (5., -3.),
            (11., 2.),
            (21., 2.),
            (17., 9.),
            (26., 13.),
            (32., 16.),
        ],
        (6, true) => &[
            (-32., 16.),
            (-26., 13.),
            (-24., 7.),
            (-13., 8.),
            (-6., 4.),
            (-13., -1.),
            (-6., -5.),
            (4., 0.),
            (13., -2.),
            (10., -10.),
            (18., -12.),
            (26., -13.),
            (32., -16.),
        ],
        (6, false) => &[
            (-32., 16.),
            (-26., 13.),
            (-17., 14.),
            (-10., 10.),
            (-14., 5.),
            (-3., 2.),
            (5., 5.),
            (9., 1.),
            (-1., -6.),
            (8., -9.),
            (17., -6.),
            (26., -13.),
            (32., -16.),
        ],
        (9, true) => &[
            (-32., -16.),
            (-26., -13.),
            (-20., -7.),
            (-11., -8.),
            (-8., -2.),
            (2., 1.),
            (9., -2.),
            (15., 2.),
            (10., 8.),
            (16., 12.),
            (26., 13.),
            (32., 16.),
        ],
        (9, false) => &[
            (-32., -16.),
            (-26., -13.),
            (-13., -13.),
            (-7., -8.),
            (-16., -3.),
            (-11., 1.),
            (-1., -1.),
            (5., 5.),
            (2., 10.),
            (13., 13.),
            (20., 9.),
            (26., 13.),
            (32., 16.),
        ],
        _ => unreachable!("two-arm junction"),
    };
    bend(points, (t + 1.) * 0.5)
}

// Stagger the confluence upstream of the tile center. Avoid the regular
// four-spoked junctions produced by straight radial segments.
pub fn fork(mask: u32, sign: f32, u: f32, v: f32) -> (f32, f32) {
    let mut nearest = (100., JOIN);
    let head = mask.is_power_of_two();
    for i in 0..4 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let sx = if i % 2 == 0 { -1. } else { 1. };
        let sy = if i < 2 { -1. } else { 1. };
        let offset = if head { 0. } else { sign * 3. };
        let points = &[
            (offset * sx, 0.),
            (8., 3.),
            (15., 2.),
            (19., 7.),
            (16., 11.),
            (26., 13.),
            (32., 16.),
        ];
        let other = &[
            (offset * sx, 0.),
            (6., -1.),
            (11., 5.),
            (9., 9.),
            (20., 9.),
            (26., 13.),
            (32., 16.),
        ];
        let path = match (mask + i + 2 * u32::from(sign > 0.)) % 4 {
            0 => points,
            1 => other,
            2 => &[
                (offset * sx, 0.),
                (4., 4.),
                (3., 7.),
                (13., 8.),
                (21., 5.),
                (26., 13.),
                (32., 16.),
            ],
            _ => &[
                (offset * sx, 0.),
                (9., 2.),
                (10., 7.),
                (16., 9.),
                (20., 14.),
                (26., 13.),
                (32., 16.),
            ],
        };
        let mut a = path[0];
        for step in 1..=24 {
            let b = bend(path, step as f32 / 24.);
            let (d, t) = segment_distance(a, b, (sx * u, sy * v));
            if d < nearest.0 {
                let f = (step as f32 - 1. + t) / 24.;
                let r = if head {
                    JOIN - 1.1 * (1. - f)
                } else {
                    JOIN + 0.55 * (1. - f)
                };
                nearest = (d, r + 0.45 * (f * 13.).sin() * (1. - f));
            }
            a = b;
        }
    }
    nearest
}

fn segment_distance(a: Point, b: Point, p: Point) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (x, y) = (p.0 - a.0, p.1 - a.1);
    let t = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
    ((x - t * dx).hypot(y - t * dy), t)
}

// Nearest point on the sampled curve keeps water thickness consistent
// even where a tight bend turns back on itself.
pub fn river_sample(mask: u32, sign: f32, u: f32, v: f32) -> (f32, f32) {
    let mut along = 0.;
    let mut best = f32::INFINITY;
    let mut a = channel(mask, sign, -1.);
    for i in 1..=48 {
        let b = channel(mask, sign, i as f32 / 24. - 1.);
        let (d, t) = segment_distance(a, b, (u, v));
        if d < best {
            best = d;
            along = (i as f32 - 1. + t) / 24. - 1.;
        }
        a = b;
    }
    (best, along)
}

// The same half-width and zero width derivative at both sprite boundaries
// let a pool feed into a narrow reach on any neighboring sheet.
pub fn radius(mask: u32, sign: f32, t: f32) -> f32 {
    let phase = mask as f32 * 1.97 + sign * 1.3;
    let wave = (t * 3.6 + phase).sin() + 0.16 * (t * 7. + phase * 0.6).sin();
    let fade = (1. - t * t).powi(2);
    (JOIN + fade * (0.2 + 1.02 * wave)).clamp(0.95, 3.2)
}

// Let patches of silt, reflected sky and ripples cross the flow. A
// symmetric gradient across the channel gives a raised, tubular appearance.
pub fn river_pixel(x: u32, y: u32, distance: f32, radius: f32) -> Rgba<u8> {
    let grain = hash(x, y);
    let patch = hash(x / 3, y / 2);
    let edge = distance - radius + (grain - 0.5) * 0.85 + (patch - 0.5) * 0.85;
    let ripple = hash(x / 3, y);
    let shade =
        (patch * 0.4 + grain * 0.36 + ripple * 0.46 - 0.12 + (radius - 1.65) * 0.08).clamp(0., 1.);
    let mut water = mix(Rgba([28, 90, 147, 255]), Rgba([95, 183, 201, 255]), shade);
    if ripple > 0.85 && grain > 0.45 {
        water = mix(water, Rgba([166, 205, 211, 255]), 0.55);
    }
    water[3] = (255. * (0.72 - edge).clamp(0., 1.)) as u8;
    let soil = hash(x / 2, y / 3);
    let mut bank = mix(
        Rgba([74, 94, 44, 255]),
        Rgba([176, 171, 65, 255]),
        0.55 * grain + 0.45 * soil,
    );
    let fade = (1. - edge.max(0.) / (3. + patch * 5.)).clamp(0., 1.);
    bank[3] = ((65. + grain * 150.) * fade * fade) as u8;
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

// Put the deepest part of a bay or the tip of a spit off center.
// The profile meets both neighboring sprites with zero displacement
// and slope. Keep its reach independent of the fine beach texture.
pub fn shore_bend(t: f32, seed: u32) -> f32 {
    let tip = 0.24 + 0.52 * hash(seed, 17);
    let f = if t < tip {
        t / tip
    } else {
        (1. - t) / (1. - tip)
    };
    // Break up the rounded arc with a short ledge or a recessed shoulder.
    // Fade it out before the sprite joins, leaving the shared tangent intact.
    let shoulder = 0.22 + 0.56 * hash(seed, 37);
    let span = 0.09 + 0.15 * hash(seed, 41);
    let ledge = (1. - (t - shoulder).abs() / span).max(0.);
    let sign = if hash(seed, 31) < 0.5 { -1. } else { 1. };
    let reach = (0.13 + 0.075 * hash(seed, 51)) * (1. + ledge * (hash(seed, 53) - 0.5) * 1.5);
    sign * reach * f * f * (3. - 2. * f)
}

pub fn coast(
    land: Rgba<u8>,
    water: Rgba<u8>,
    (x, y): (u32, u32),
    d: f32,
    rim: f32,
    width: f32,
    (bend, facing): (f32, f32),
) -> Rgba<u8> {
    let point = shore_noise(x, y, 29);
    // Shear the smaller contours so cuts cross the broad bays at an angle.
    let inlet = shore_noise(x + y, y, 14);
    let cove = shore_noise(x, y + x / 4, 7);
    let detail = shore_noise(x, y, 3);
    let grain = hash(x, y) - 0.5;
    // Give each reach a broad asymmetric contour. Small notches are
    // strongest on exposed points, while sheltered beaches stay smooth.
    let band = ((0.33 - d.abs()) / 0.17).clamp(0., 1.);
    let exposure = (0.94 - point * 0.38).clamp(0.62, 1.18);
    let rough = exposure * (0.13 * inlet + 0.067 * cove + 0.019 * detail + grain * 0.005);
    let d = d + rim * band * (bend + 0.083 * point + rough);
    let beach =
        (0.18 * width + rim * (0.071 * point - 0.039 * inlet + 0.018 * detail)).clamp(0.062, 0.28);
    let sand = mix(
        Rgba([183, 151, 88, 255]),
        Rgba([250, 230, 174, 255]),
        0.63 + grain * 0.34 + detail * 0.23,
    );
    // Retain the local soil colour beneath the sand. Broad beaches
    // expose more sand than narrow banks.
    let shore = mix(land, sand, 0.52 * width);
    let dry = mix(land, shore, (d + beach) / beach + 0.08 * grain);
    let smooth = |t: f32| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let shade = |mut p: Rgba<u8>, light: f32| {
        for c in &mut p.0[..3] {
            *c = (*c as f32 * light) as u8;
        }
        p
    };
    let wet = shade(dry, 1. - 0.19 * smooth(1. - (d + 0.012).abs() * 18.));
    let shallow = mix(
        water,
        Rgba([47, 188, 184, 255]),
        (0.19 - d) * 3.75 * (1. + 0.2 * detail + 0.2 * grain),
    );
    // Feather both sides of the waterline over roughly two pixels.
    let edge = smooth(0.5 + d * 17.);
    let face = facing.clamp(0., 1.5);
    let height = face * (2.6 + 0.65 * cove + 0.4 * detail) / (64. * width);
    let strength = smooth(rim * 3.) * smooth(face * 1.6) / width;
    let lip = smooth(1. - (d + height + 0.018).abs() * 27.);
    let bank = smooth(0.5 + (d + height) * 19.);
    let sun = mix(wet, sand, strength * lip * 0.36);
    let rock = shade(mix(land, dry, 0.32), 0.76 + 0.08 * detail);
    let ledge = mix(sun, rock, strength * bank);
    let shadow = smooth(1. - d.abs() / (height + 0.042));
    let sea = shade(shallow, 1. - strength * shadow * 0.46);
    let foam = smooth(1. - (d - 0.018).abs() * 28.);
    mix(
        mix(ledge, sea, edge),
        Rgba([210, 244, 219, 255]),
        foam * (0.23 + grain * 0.16 + inlet * 0.16) * (1. - 0.8 * strength),
    )
}

// Small distributaries belong to the art only. Each polyline starts in
// existing water and thins out before reaching another junction.
fn rill(pixel: &mut Rgba<u8>, u: f32, v: f32, path: &[(f32, f32)], width: f32, noise: f32) {
    let mut edge = f32::INFINITY;
    let mut progress = 0.;
    for (i, segment) in path.windows(2).enumerate() {
        let (a, b) = segment[0];
        let (x, y) = segment[1];
        let (dx, dy) = (x - a, y - b);
        let t = (((u - a) * dx + (v - b) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        let along = (i as f32 + t) / (path.len() - 1) as f32;
        let d = (u - a - dx * t).hypot(v - b - dy * t) - width * (1. - 0.74 * along);
        if d < edge {
            edge = d;
            progress = along;
        }
    }
    // Wet sedges follow each branch in broken patches. Keep the bank
    // translucent enough for the underlying desert or grass to show.
    let wet = (1. - progress.powi(4)) * (1. + noise * 0.22);
    let fringe = (1. - edge.max(0.) / (4. + noise * 3.)).clamp(0., 1.);
    let mut sedge = mix(
        Rgba([65, 102, 38, 255]),
        Rgba([150, 166, 47, 255]),
        noise + 0.5,
    );
    sedge[3] = (wet * fringe * (142. + noise * 144.)) as u8;
    image::Pixel::blend(pixel, &sedge);
    let mut color = mix(
        Rgba([33, 103, 158, 255]),
        Rgba([85, 171, 189, 255]),
        progress * 0.6 + noise * 0.35,
    );
    color[3] = (230. * wet * (0.65 - edge + noise * 0.36).clamp(0., 1.)) as u8;
    image::Pixel::blend(pixel, &color);
}

// A secondary channel splits around a low bar and rejoins the river.
// Only the lowland diagonal sprites get this feature.
pub fn backwater(pixel: &mut Rgba<u8>, mask: u32, u: f32, v: f32, noise: f32) {
    let start = channel(mask, 1., -0.62);
    let end = channel(mask, 1., 0.66);
    let mut side = Rgba([0; 4]);
    if mask == 6 {
        rill(
            &mut side,
            u,
            v,
            &[
                start,
                (-14., 12.),
                (-7., 10.),
                (-3., 11.),
                (4., 6.),
                (12., 5.),
                (17., -2.),
                end,
            ],
            1.85,
            noise,
        );
        rill(
            &mut side,
            u,
            v,
            &[(4., 6.), (8., 9.), (15., 10.), (17., 14.), (23., 14.)],
            1.05,
            noise,
        );
    } else {
        rill(
            &mut side,
            u,
            v,
            &[
                start,
                (-14., -12.),
                (-8., -10.),
                (-1., -12.),
                (4., -7.),
                (14., -6.),
                (15., 1.),
                end,
            ],
            1.7,
            noise,
        );
        rill(
            &mut side,
            u,
            v,
            &[(-8., -10.), (-6., -15.), (-11., -19.), (-9., -22.)],
            1.14,
            noise,
        );
    }
    // Keep the return end wet even as the branch tapers.
    let join = if mask == 6 { (17., -2.) } else { (15., 1.) };
    rill(&mut side, u, v, &[end, join], 1.15, noise);
    image::Pixel::blend(&mut side, pixel);
    *pixel = side;
}

// On floodplains, trace a shallow braid across the inside of the bend.
// The river pass covers the roots and keeps the main channel continuous.
pub fn flood_braid(pixel: &mut Rgba<u8>, mask: u32, u: f32, v: f32, n: f32) {
    if mask.is_power_of_two() {
        return;
    }
    let (a, b) = if mask.count_ones() == 2 {
        channel(mask, 1., 0.)
    } else {
        (0., 0.)
    };
    let dx = if a > 0. || (a == 0. && mask & 1 != 0) {
        -1.
    } else {
        1.
    };
    let dy = if b > 0. || (b == 0. && mask & 2 != 0) {
        -1.
    } else {
        1.
    };
    let (x, y) = ((u - a) * dx, (v - b) * dy);
    let fade = ((64. - u.abs() - 2. * v.abs()) / 10.).clamp(0., 1.);
    let mut branches = Rgba([0; 4]);
    rill(
        &mut branches,
        x,
        y,
        &[
            (0., 0.),
            (2., 4.),
            (9., 5.),
            (12., 9.),
            (19., 8.),
            (23., 11.),
            (28., 10.),
        ],
        1.65,
        n,
    );
    rill(
        &mut branches,
        x,
        y,
        &[(10., 6.), (7., 10.), (1., 11.), (-2., 15.), (-7., 16.)],
        1.18,
        n,
    );
    rill(
        &mut branches,
        x,
        y,
        &[(18., 8.), (21., 5.), (26., 5.), (30., 2.)],
        1.,
        n,
    );
    branches[3] = (branches[3] as f32 * fade) as u8;
    image::Pixel::blend(pixel, &branches);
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
    let bend = (1. - t * t).powi(2) * (t * 4.3 + mask as f32).sin() * 1.4;
    let dist = (across - bend).abs();
    let spread = smooth((t + 0.64) / 1.48);
    let radius = JOIN + 2.1 * spread;
    let river = river_pixel(x, y, dist, radius);
    let grain = hash(x, y) - 0.5;
    let ripple = shore_noise(x, y, 5);
    let mut shallows = mix(
        Rgba([30, 106, 150, 255]),
        Rgba([46, 178, 178, 255]),
        0.5 + grain * 0.66 + ripple * 0.32,
    );
    shallows[3] = (255. * smooth((radius + 1.6 - dist + grain + ripple) / 3.2)) as u8;
    let mut pixel = mix(river, shallows, smooth((t + 0.4) / 1.05));
    // Split the banks asymmetrically before the channel meets the coast.
    let mut fan = Rgba([0; 4]);
    rill(
        &mut fan,
        a,
        b,
        &[
            (-17., -8.),
            (-11., -10.),
            (-4., -8.),
            (1., -10.),
            (7., -7.),
            (17., -7.),
            (23., -4.),
        ],
        1.8,
        grain,
    );
    rill(
        &mut fan,
        a,
        b,
        &[(-4., -8.), (-3., -13.), (4., -15.), (6., -18.), (13., -17.)],
        1.18,
        grain,
    );
    rill(
        &mut fan,
        a,
        b,
        &[
            (-10., -4.),
            (-12., 2.),
            (-8., 6.),
            (-10., 10.),
            (-5., 13.),
            (2., 13.),
            (8., 17.),
        ],
        1.6,
        grain,
    );
    rill(
        &mut fan,
        a,
        b,
        &[(-9., 8.), (-14., 10.), (-19., 8.), (-24., 10.)],
        1.,
        grain,
    );
    rill(
        &mut fan,
        a,
        b,
        &[(-5., 13.), (3., 9.), (12., 11.), (18., 8.), (23., 10.)],
        1.32,
        grain,
    );
    rill(
        &mut fan,
        a,
        b,
        &[
            (2., -10.),
            (9., -13.),
            (15., -11.),
            (21., -14.),
            (28., -11.),
        ],
        1.24,
        grain,
    );
    fan[3] = (fan[3] as f32
        * smooth((dist - radius + 1.) / 2.)
        * smooth((64. - u.abs() - 2. * v.abs()) / 9.)) as u8;
    image::Pixel::blend(&mut pixel, &fan);
    pixel[3] = (pixel[3] as f32 * smooth((1. - t) / (0.39 + 0.08 * ripple))) as u8;
    pixel
}
