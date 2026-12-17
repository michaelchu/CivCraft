//! Compile original texture and sprite paintings into a CivCraft terrain theme.
//! No installed game assets or map coordinates are inputs to this compiler.
use image::{
    Rgba, RgbaImage,
    imageops::{self, FilterType},
};
use std::{fs, path::Path};

type Pixel = Rgba<u8>;
fn mix(a: Pixel, b: Pixel, t: f32) -> Pixel {
    Rgba(std::array::from_fn(|i| {
        (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0., 1.)) as u8
    }))
}
fn hash(x: u32, y: u32) -> f32 {
    let a = x.wrapping_mul(36969) ^ y.wrapping_mul(453421);
    let b = (a ^ (a >> 13)).wrapping_mul(0x85ebca6b);
    (b >> 16) as f32 / 65535.
}
const GRASS: usize = 0;
const PLAINS: usize = 1;
const DESERT: usize = 2;
const TUNDRA: usize = 3;
const COAST: usize = 4;
const SEA: usize = 5;
const OCEAN: usize = 6;
const ICE: usize = 7;
struct Surfaces {
    reference: bool,
    terrain: RgbaImage,
    shore: RgbaImage,
    sand: RgbaImage,
}
impl Surfaces {
    fn sample(&self, k: usize, x: u32, y: u32) -> Pixel {
        let scale = match k {
            GRASS | TUNDRA => 4,
            COAST | SEA | OCEAN | PLAINS => 3,
            DESERT => 2,
            _ => 1,
        };
        let mut sum = [0u32; 3];
        for i in 0..scale {
            for j in 0..scale {
                let p = self.terrain.get_pixel(
                    k as u32 % 4 * 444 + 45 + (x * scale + i) % 340,
                    k as u32 / 4 * 444 + 45 + (y * scale + j) % 340,
                );
                for c in 0..3 {
                    sum[c] += p[c] as u32;
                }
            }
        }
        let mut color = Rgba([0, 0, 0, 255]);
        for c in 0..3 {
            color[c] = (sum[c] / (scale * scale)) as u8;
        }
        if self.reference {
            let (target, weight) = match k {
                OCEAN => ([3, 10, 99, 255], 0.94),
                SEA => ([28, 67, 119, 255], 0.9),
                COAST => ([32, 101, 144, 255], 0.92),
                ICE => ([209, 253, 255, 255], 0.65),
                DESERT => ([251, 236, 169, 255], 0.75),
                GRASS => ([109, 117, 49, 255], 0.65),
                PLAINS => ([163, 147, 86, 255], 0.67),
                TUNDRA => ([255, 255, 214, 255], 0.84),
                _ => unreachable!(),
            };
            let light = (color[1] as f32 - [130., 150., 173., 114., 193., 112., 57., 201.][k])
                * if (COAST..=OCEAN).contains(&k) {
                    0.26
                } else {
                    0.48
                };
            let mut p = mix(color, Rgba(target), weight);
            for ch in &mut p.0[..3] {
                *ch = (*ch as f32 + light).clamp(0., 255.) as u8;
            }
            return p;
        }
        let (tone, t) = match k {
            GRASS => ([126, 158, 48, 255], 0.38),
            COAST => ([119, 236, 209, 255], 0.38),
            SEA => ([12, 137, 141, 255], 0.33),
            OCEAN => ([4, 49, 74, 255], 0.32),
            _ => return color,
        };
        mix(color, Rgba(tone), t)
    }
    // Each junction takes a contiguous window from the sand painting.
    // Keep faint surface grain at the rim where unrelated windows meet.
    fn sand_patch(&self, seed: u32, x: u32, y: u32, rim: f32) -> Pixel {
        let left = (seed * 227 + 263) % (self.sand.width() - 134);
        let top = (seed * 139 + 178) % (self.sand.height() - 70);
        let sand = self.sand.get_pixel(left + x + 3, top + y + 3);
        // Suppress broad highlights that would repeat on the shared rim,
        // retaining the fine ridges and speckles of the original painting.
        let mut nearby = 0.;
        for (dx, dy) in [(0, 3), (6, 3), (3, 0), (3, 6)] {
            nearby += self.sand.get_pixel(left + x + dx, top + y + dy)[1] as f32;
        }
        let drift = (sand[1] as f32 - 197.).clamp(-21., 16.) * (0.15 + 0.58 * rim);
        let detail = sand[1] as f32 - nearby * 0.25;
        let grain = (hash(left + x, top + y) - 0.5) * 12.;
        let light = drift + detail * 0.6 + grain;
        Rgba([
            (249. + light) as u8,
            (224. + light) as u8,
            (170. + light) as u8,
            255,
        ])
    }

    fn ground(&self, codes: [usize; 3], sheet: u32) -> RgbaImage {
        // Inverse of SheetCell::lookup. The four ternary digits address
        // north/east/south/west. Taper large displacements at common rims.
        RgbaImage::from_fn(1152, 576, |px, py| {
            let (col, row) = (px / 128, py / 64);
            let digits = [col % 3, row % 3, row / 3, col / 3];
            let (x, y) = (px % 128, py % 64);
            let u = (x as f32 + 0.5) / 64. - 1.;
            let v = (y as f32 + 0.5) / 32. - 1.;
            if u.abs() + v.abs() > 1.04 {
                return Rgba([0; 4]);
            }
            let a = ((1. + u + v) * 0.5).clamp(0., 1.);
            let b = ((1. - u + v) * 0.5).clamp(0., 1.);
            let mut weights = [0.; 7];
            let mut wide = 0.;
            for (digit, w) in
                digits
                    .into_iter()
                    .zip([(1. - a) * (1. - b), a * (1. - b), a * b, (1. - a) * b])
            {
                weights[codes[digit as usize]] += w;
                if sheet == 5 && digit == 0 {
                    wide += w;
                }
            }
            let seed = col + row * 9 + sheet * 81;
            let sx = x + seed * 73;
            let sy = y + seed * 107;
            let n = hash(sx, sy) - 0.5;
            let phase = seed as f32 * 1.73;
            let rim = ((1. - u.abs() - v.abs()) * 4.).clamp(0., 1.);
            let ripple = n * 0.035
                + rim
                    * (0.05 * (u * 9. + v * 5. + phase).sin()
                        + 0.025 * (v * 21. - u * 14. + phase).cos());
            let sample = |k| {
                if self.reference && k == DESERT {
                    return self.sand_patch(seed, x, y, rim);
                }
                let base = self.sample(k, sx, sy);
                if k == DESERT || k == PLAINS {
                    let other = self.sample(k, 128 - x + seed * 37, y + seed * 111);
                    mix(base, other, 0.32 + 0.24 * (phase + u * 3. + v * 2.).sin())
                } else {
                    base
                }
            };
            let blend = |range: std::ops::Range<usize>| {
                let mut sum = 0.;
                let mut result = Rgba([0, 0, 0, 255]);
                for k in range {
                    if weights[k] > 0. {
                        let w = weights[k].powf(1.6)
                            * (1. + ripple * 5. * if k % 2 == 0 { 1. } else { -1. });
                        sum += w;
                        result = mix(result, sample(k), w / sum);
                    }
                }
                result
            };
            let water = blend(COAST..7);
            if sheet >= 6 {
                return water;
            }
            let land = blend(0..COAST);
            if weights[COAST] == 0. {
                return land;
            }
            // Wrap a strip of wet sand, foam and shallow water along the
            // interpolated coastline. Only vary the contours inside the rim.
            if self.reference {
                // Keep periodic texture ripples out of the coastline. A wide
                // beach moves the grass line inland more than the waterline.
                let d = weights[COAST] - 0.5 + wide * 0.045;
                if d < -0.33 {
                    return land;
                }
                if d > 0.34 {
                    return water;
                }
                // Two adjacent water corners produce a perfectly straight
                // contour. Bend it along the axis parallel to the shore.
                let sea = digits.map(|digit| codes[digit as usize] == COAST);
                let bend = match sea {
                    [n, e, s, w] if n == e && s == w && n != s => reference::shore_bend(a, seed),
                    [n, e, s, w] if n == w && e == s && n != e => reference::shore_bend(b, seed),
                    _ => 0.,
                };
                // Change in water coverage moving down the screen, in units
                // of 1/64 per pixel. Only foreground shores expose a bank.
                let [north, east, south, west] = sea.map(|wet| u8::from(wet) as f32);
                let facing = south - north + v * (north + south - east - west);
                return reference::coast(
                    land,
                    water,
                    (sx, sy),
                    d,
                    rim,
                    1. + wide * 1.1,
                    (bend, facing),
                );
            }
            let direction = digits.map(|code| i32::from(codes[code as usize] == COAST));
            let along = (direction[2] - direction[0]) * x as i32
                + (direction[3] - direction[1]) * y as i32 * 2;
            let wave = phase + along as f32 * 0.11;
            let d = weights[COAST] - 0.5
                + wide * 0.13
                + ripple * 0.78
                + rim * (0.049 * wave.sin() + 0.012 * (wave * 3.1).cos());
            if d < -0.33 {
                return land;
            }
            if d > 0.34 {
                return water;
            }
            let width =
                1. + rim * (0.34 * (phase + along as f32 * 0.065).sin() + 0.18 * wave.cos());
            let strip_x =
                (seed as i32 * 97 + along * 3).rem_euclid(self.shore.width() as i32) as u32;
            let strip_y = (0.5 + d * if d < 0. { 2.65 / width } else { 1.65 }).clamp(0., 1.);
            let beach = *self
                .shore
                .get_pixel(strip_x, (strip_y * (self.shore.height() - 1) as f32) as u32);
            let sand = mix(beach, Rgba([255, 235, 194, 255]), 0.30);
            let edge = mix(land, sand, (d / width + 0.196) * 8.);
            let foam = (1. - d.abs() * 23.).clamp(0., 1.);
            let breaker = (1. - (d - 0.12 - 0.023 * wave.cos()).abs() * 33.).max(0.);
            let wash = mix(beach, water, (d - 0.06) * 4.);
            let surf = mix(edge, wash, (d + 0.018) * 33.);
            mix(
                surf,
                Rgba([236, 255, 249, 255]),
                (foam * 0.94 + breaker * 0.59) * (0.80 + n * 0.35 + 0.17 * wave.sin()),
            )
        })
    }
    fn polar(&self) -> RgbaImage {
        RgbaImage::from_fn(1024, 256, |x, y| {
            let row = y / 64;
            // Both poles store the outer row first, then a row staggered
            // 32 pixels toward the equator. Mirror within each southern cell.
            let local = y % 64;
            let z = (row % 2) * 32 + if row < 2 { local } else { 63 - local };
            // Adjacent rows meet on a sloping diamond edge. Both must
            // cross it at the same depth, regardless of the chosen variant.
            let u = (x % 128) as f32 + 0.5;
            let seam = if row % 2 == 0 {
                64. - (u - 64.).abs() * 0.5
            } else {
                32. + (u - 64.).abs() * 0.5
            };
            let freedom = ((seam - 52.).abs() - 2.).max(0.) * 0.58;
            let relief = (x as f32 * 0.08).sin() * 5.
                + (hash(x / 4, 0) - 0.5) * 5.
                + (hash(x, 13) - 0.5) * 2.;
            let front = 52. + relief.clamp(-freedom, freedom);
            let mut p = self.sample(ICE, x, y);
            if z as f32 >= front {
                p[3] = 0;
            }
            p
        })
    }
    fn river(&self, role: &str) -> RgbaImage {
        RgbaImage::from_fn(512, 256, |x, y| {
            let mask = x / 128 + 4 * (y / 64);
            let u = (x % 128) as f32 + 0.5 - 64.;
            let v = (y % 64) as f32 + 0.5 - 32.;
            if u.abs() + 2. * v.abs() > 64. || mask == 0 {
                return Rgba([0; 4]);
            }
            let delta = role == "river-delta" && mask.is_power_of_two();
            if self.reference && delta {
                return reference::mouth(mask, x, y, u, v);
            }
            // Multi-arm cells are interchangeable inland. Vary the channel
            // between sheets and return to the same endpoints at each rim.
            let bend_sign = if role == "river-mountain" { -1. } else { 1. };
            let mut distance = 100_f32;
            let mut radius = 2.8;
            // A curve connects the two edge midpoints with matching tangents.
            if self.reference && mask.count_ones() == 2 {
                let (d, along) = reference::river_sample(mask, bend_sign, u, v);
                distance = d;
                radius = reference::radius(mask, bend_sign, along);
            } else if self.reference {
                (distance, radius) = reference::fork(mask, bend_sign, u, v);
            } else if matches!(mask, 3 | 12 | 6 | 9) {
                let t = (u / 32.).clamp(-1., 1.);
                let edge = 1. - t * t;
                let mid = match mask {
                    3 => -16. + edge * (8. + (5. + 3. * bend_sign * t) * edge),
                    12 => 16. - edge * (8. + (6. - 4. * bend_sign * t) * edge),
                    6 => -16. * t,
                    _ => 16. * t,
                };
                // Pin position and tangent where adjacent channels join.
                let meander = if matches!(mask, 6 | 9) {
                    (t * 4.8 + mask as f32).sin() * 4.
                } else {
                    1.5 * t
                };
                distance = (v - mid - bend_sign * meander * edge * edge).hypot(u - t * 32.);
            } else {
                for (i, (dx, dy)) in [(-32., -16.), (32., -16.), (-32., 16.), (32., 16.)]
                    .into_iter()
                    .enumerate()
                {
                    if mask & (1 << i) == 0 {
                        continue;
                    }
                    let t = ((u * dx + v * dy) / 1280.).clamp(0., 1.);
                    let bend = bend_sign * (t * std::f32::consts::TAU).sin() * 1.7;
                    let d = (u - t * dx).hypot(v - t * dy - bend);
                    distance = distance.min(d);
                }
            }
            if self.reference {
                let interior = (1. - u.abs() / 64. - v.abs() / 32.).max(0.);
                distance = (distance + interior * 0.48 * (u * 0.4 + v * 0.24).sin()).max(0.);
            }
            let n = hash(x, y);
            if role == "floodplains" {
                let mut p = mix(self.sample(GRASS, x, y), Rgba([80, 128, 17, 255]), n * 0.55);
                // A one-arm bank ends within its half-cell. Fade it out
                // toward the interior instead of carrying it across a mouth.
                let end = if mask.is_power_of_two() {
                    ((u.abs() + v.abs() - 27.) / 21.).clamp(0., 1.) * 0.58
                } else {
                    1.
                };
                let bank = 13. + 3. * (u * 0.18 + v * 0.12).sin() + 3. * (v * 0.33).sin();
                p[3] = (((bank + n * 6. - distance) * 28.).clamp(0., 255.) * end) as u8;
                if self.reference {
                    // Leave patches of the local soil visible at the outer fringe.
                    let fade = ((bank + 4. + n * 4. - distance + radius - reference::JOIN) / 13.)
                        .clamp(0., 1.);
                    p[3] = (end * fade * fade * (3. - 2. * fade) * (120. + n * 80.)) as u8;
                    reference::flood_braid(&mut p, mask, u, v, n - 0.5);
                }
                return p;
            }
            if delta {
                let sign = if mask & 5 != 0 { 1. } else { -1. };
                let slope = if mask & 9 != 0 { 0.5 } else { -0.5 };
                if u * sign > 0. {
                    let t = (u * sign / 32.).min(1.);
                    let d = (v - u * slope - (t * 6.).sin() * 2.).abs();
                    let mut p = mix(Rgba([37, 151, 186, 255]), self.sample(COAST, x, y), t);
                    p[3] = (((6. + t * 7. + n * 3. - d) * 68.).clamp(0., 255.)
                        * ((1.12 - t) * 4.).clamp(0., 1.)) as u8;
                    return p;
                }
            }
            if self.reference {
                let mut p = reference::river_pixel(x, y, distance, radius);
                if role == "river-delta" && matches!(mask, 6 | 9) {
                    reference::backwater(&mut p, mask, u, v, n - 0.5);
                }
                return p;
            }
            let width = if delta {
                2.8 + 3.8 * (1. - u.abs() / 32.).max(0.)
            } else {
                let interior = (1. - u.abs() / 32.).max(0.);
                2.8 + interior * (0.6 + (v * 0.31 + u * 0.09).sin() * 0.87) + (n - 0.5) * 0.46
            };
            let mut p = mix(
                Rgba([18, 99, 146, 255]),
                Rgba([53, 172, 203, 255]),
                n * 0.5 + distance * 0.12,
            );
            p = mix(p, Rgba([80, 78, 35, 255]), (distance - width + 0.6) * 1.5);
            p[3] = ((width + 1.5 - distance) * 220.).clamp(0., 255.) as u8;
            p
        })
    }
}

#[path = "island/sprites.rs"]
mod sprites;

#[path = "island/reference.rs"]
mod reference;

// Keep the bottom 32 pixels at native scale where the foothills join
// adjacent tiles. Resize each crown separately to avoid atlas bleed.
fn taller_peaks(sheet: &RgbaImage) -> RgbaImage {
    let mut out = RgbaImage::new(512, 4 * 104);
    for row in 0..4 {
        for col in 0..4 {
            let x = col * 128;
            let top = imageops::crop_imm(sheet, x, row * 88, 128, 56);
            let crown = imageops::resize(&*top, 128, 72, FilterType::Triangle);
            let foot = imageops::crop_imm(sheet, x, row * 88 + 56, 128, 32);
            let y = i64::from(row * 104);
            imageops::replace(&mut out, &crown, x.into(), y);
            imageops::replace(&mut out, &*foot, x.into(), y + 72);
        }
    }
    out
}

// Fade the assembled mountain and its grassy underlay together so the
// actual ground shows through. Keep saddles opaque toward linked hills.
fn blend_foothills(sheet: &mut RgbaImage) {
    for (x, y, p) in sheet.enumerate_pixels_mut() {
        let bottom = 88 - y % 88;
        if bottom >= 32 || p[3] == 0 {
            continue;
        }
        let mask = x / 128 + 4 * (y / 88);
        let dx = (x % 128) as f32 - 63.5;
        let side = (dx.abs() / 48.).min(1.);
        let linked = mask & if dx < 0. { 4 } else { 8 } != 0;
        let reach = if linked { -10. } else { 9. };
        let tuft = 3. * (hash(x / 3, y / 2) - 0.5) + 2. * (hash(x, y) - 0.5);
        let depth = 22. + reach * side;
        let t = ((bottom as f32 + tuft - 4.) / (depth - 4.)).clamp(0., 1.);
        p[3] = (p[3] as f32 * t * t * (3. - 2. * t)) as u8;
    }
}

// A four-by-four block of linked hills per shoreline mask. Water and
// relief cannot share an edge, so only 81 of the 256 cells are needed.
fn coastal_hills(hills: &RgbaImage, surfaces: &Surfaces, ground: usize) -> RgbaImage {
    RgbaImage::from_fn(2048, 1152, |x, y| {
        let water = x / 512 + 4 * (y / 288);
        let links = (x / 128) % 4 + 4 * ((y / 72) % 4);
        if water & links != 0 {
            return Rgba([0; 4]);
        }
        let mut hill = *hills.get_pixel(x % 512, y % 288);
        if hill[3] == 0 {
            return hill;
        }
        let u = (x % 128) as f32 - 63.5;
        let v = (y % 72) as f32 - 39.5;
        let (sx, sy) = (x % 512, y % 288);
        let noise = (hash(sx / 3, sy / 2) - 0.5) * 0.12 + (hash(sx, sy) - 0.5) * 0.1;
        // Keep the painted silhouette. Fade exposed slopes into the actual
        // tile underneath rather than laying a grass disc behind the hill.
        let mut exposed = 0.0_f32;
        let mut shore = 1.0_f32;
        for (bit, outward) in [-u - 2. * v, u - 2. * v, -u + 2. * v, u + 2. * v]
            .into_iter()
            .enumerate()
        {
            if links & (1 << bit) == 0 {
                exposed = exposed.max(outward);
            }
            if water & (1 << bit) != 0 {
                shore = shore.min(((50. + noise * 28. - outward) / 15.).clamp(0., 1.));
            }
        }
        let t = ((exposed - 31. + noise * 65.) / 36.).clamp(0., 1.);
        let fringe = t * t * (3. - 2. * t);
        let soil = surfaces.sample(ground, sx, sy);
        // Lift the shaded west face before the plains tint. Taper across
        // the crest, leaving sunlit pixels and the silhouette untouched.
        let west = ((22. - u) / 38.).clamp(0., 1.);
        let shadow = (122. - f32::from(hill[1])).max(0.) * west;
        for (channel, gain) in [0.32, 0.35, 0.18].into_iter().enumerate() {
            hill[channel] = hill[channel].saturating_add((shadow * gain).round() as u8);
        }
        if ground == PLAINS {
            // Warm the slopes without flattening the painted highlights.
            for (channel, lift) in [42, 19, 13].into_iter().enumerate() {
                hill[channel] = hill[channel].saturating_add(lift);
            }
        }
        let alpha = hill[3] as f32 * (1. - 0.85 * fringe) * shore * shore * (3. - 2. * shore);
        hill = mix(hill, soil, 0.65 * fringe);
        hill[3] = alpha.round() as u8;
        if hill[3] == 0 { Rgba([0; 4]) } else { hill }
    })
}

fn compile(dir: &Path, reference: bool) {
    fs::create_dir_all(dir).unwrap();
    let surfaces = Surfaces {
        reference,
        terrain: image::open("examples/island/surfaces.png")
            .unwrap()
            .into_rgba8(),
        sand: imageops::resize(
            &image::open("examples/island/sand.png")
                .unwrap()
                .into_rgba8(),
            768,
            512,
            FilterType::Lanczos3,
        ),
        shore: image::open("examples/island/shore.png")
            .unwrap()
            .into_rgba8(),
    };
    let art = sprites::Art::load();
    // Older builds left a fixed-path override that takes priority over
    // the installed food and shield icons even without a manifest entry.
    let legacy_icons = dir.join("Terrain/tnt.png");
    if legacy_icons.is_file() {
        fs::remove_file(legacy_icons).unwrap();
    }
    let mut manifest = String::new();
    let mut write = |role: &str, img: RgbaImage| {
        img.save(dir.join(format!("{role}.png"))).unwrap();
        manifest.push_str(&format!("{role} = {role}.png\n"));
    };
    for (i, (key, codes)) in [
        ("desert-grass-plains", [DESERT, GRASS, PLAINS]),
        ("desert-grass-coast", [DESERT, GRASS, COAST]),
        ("desert-plains-coast", [DESERT, PLAINS, COAST]),
        ("plains-grass-coast", [PLAINS, GRASS, COAST]),
        ("tundra-grass-coast", [TUNDRA, GRASS, COAST]),
        ("grass-coast", [GRASS, GRASS, COAST]),
        ("water", [COAST, SEA, OCEAN]),
        ("sea", [SEA; 3]),
        ("ocean", [OCEAN; 3]),
    ]
    .into_iter()
    .enumerate()
    {
        let sheet = surfaces.ground(codes, i as u32);
        write(key, sheet);
    }
    write("polar", surfaces.polar());
    for key in ["river-delta", "river-mountain", "floodplains"] {
        write(key, surfaces.river(key));
    }
    let mut passes = RgbaImage::new(512, 4 * 88);
    for key in [
        "vegetation",
        "vegetation-plains",
        "vegetation-tundra",
        "marsh",
        "hills",
        "hills-forest",
        "hills-jungle",
        "mountains",
        "mountains-forest",
        "mountains-jungle",
        "mountains-snow",
        "volcano",
        "volcano-forest",
        "volcano-jungle",
        "volcano-snow",
    ] {
        let mut sheet = art.sheet(key, reference);
        if reference {
            reference::tint(key, &mut sheet);
        }
        if key == "hills" {
            // Align the painted hill saddles to the feet of the 88px mountains.
            // Compose after tinting so the snow stays on the rock faces.
            for row in 0..4 {
                let strip = imageops::crop_imm(&sheet, 0, row * 72, sheet.width(), 72);
                imageops::replace(&mut passes, &*strip, 0, (row * 88 + 16).into());
            }
            if reference {
                // Replace only the open slope after saving the mountain bases.
                let mut hill = art.southeast_hill();
                reference::tint(key, &mut hill);
                imageops::replace(&mut sheet, &hill, 0, 2 * 72);
                write("hills-plains", coastal_hills(&sheet, &surfaces, PLAINS));
                sheet = coastal_hills(&sheet, &surfaces, GRASS);
            }
        } else if key.starts_with("mountains") {
            let mut base = passes.clone();
            imageops::overlay(&mut base, &sheet, 0, 0);
            sheet = base;
            if reference {
                blend_foothills(&mut sheet);
            }
        }
        if reference && (key.starts_with("mountains") || key.starts_with("volcano")) {
            sheet = taller_peaks(&sheet);
        }
        write(key, sheet);
    }
    for (biome, key) in [
        "irrigation",
        "irrigation-plains",
        "irrigation-desert",
        "irrigation-tundra",
    ]
    .into_iter()
    .enumerate()
    {
        write(
            key,
            if reference {
                reference::fields(biome)
            } else {
                sprites::irrigation(biome)
            },
        );
    }
    fs::write(dir.join("tileset.conf"), manifest).unwrap();
}

fn main() {
    if std::env::args().any(|arg| arg == "--package") {
        compile(Path::new("data/tilesets/civcraft"), true);
        return;
    }
    let reference = std::env::args().any(|arg| arg == "--reference");
    compile(
        Path::new(if reference {
            "target/reference-art"
        } else {
            "target/island-art"
        }),
        reference,
    );
}

#[cfg(test)]
#[path = "island/coverage.rs"]
mod coverage;
