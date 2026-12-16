//! Convert the generated paintings to the cell layouts selected by overlay_cell.
//! All composition is clipped to one cell before it enters the atlas.
use super::{FilterType, Pixel, Rgba, RgbaImage, hash, imageops};

fn paintings(name: &str) -> Vec<RgbaImage> {
    let sheet = image::open(format!("examples/island/{name}.png"))
        .unwrap()
        .into_rgba8();
    (0..16)
        .map(|i| {
            let (x, y) = (i % 4 * sheet.width() / 4, i / 4 * sheet.height() / 4);
            let (w, h) = (sheet.width() / 4, sheet.height() / 4);
            let mut cell = imageops::crop_imm(&sheet, x, y, w, h).to_image();
            let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
            for (x, y, p) in cell.enumerate_pixels_mut() {
                // Remove the translucent studio haze around the new relief.
                let floor = match name {
                    "granite" | "alpine" => 75,
                    "massifs" => 165,
                    _ => 0,
                };
                if floor > 0 {
                    p[3] = (255.
                        * (p[3].saturating_sub(floor) as f32 / (248 - floor) as f32).min(1.))
                        as u8;
                }
                let edge = x.min(w - 1 - x).min(y.min(h - 1 - y));
                p[3] = (p[3] as f32 * (edge as f32 / 7.).min(1.)) as u8;
                if p[3] < 24 {
                    *p = Rgba([0; 4]);
                }
                if p[3] > 100 {
                    l = l.min(x);
                    r = r.max(x);
                    t = t.min(y);
                    b = b.max(y);
                }
            }
            assert!(l < r && t < b, "empty {name} cell {i}");
            imageops::crop_imm(&cell, l, t, r - l + 1, b - t + 1).to_image()
        })
        .collect()
}

const SNOW_PROFILES: [usize; 16] = [0, 1, 6, 7, 8, 12, 11, 10, 4, 14, 3, 5, 13, 2, 15, 9];
const RISE: [u32; 16] = [
    85, 79, 73, 74, 68, 71, 69, 77, 65, 86, 70, 76, 68, 84, 74, 60,
];

pub(super) fn snowy_rise(mask: usize) -> u32 {
    RISE[SNOW_PROFILES[mask]]
}

pub struct Art {
    links: Vec<RgbaImage>,
    uplands: RgbaImage,
    peaks: Vec<RgbaImage>,
    tall: Vec<RgbaImage>,
    cones: Vec<RgbaImage>,
    hills: Vec<RgbaImage>,
    woods: Vec<RgbaImage>,
    wetlands: Vec<RgbaImage>,
    pools: Vec<RgbaImage>,
}

fn stamp(cell: &mut RgbaImage, src: &RgbaImage, x: i64, bottom: i64, w: u32, h: u32) {
    let scaled = imageops::resize(src, w, h, FilterType::Lanczos3);
    imageops::overlay(cell, &scaled, x - w as i64 / 2, bottom - h as i64);
}

// Restore relief lost when reducing the smoother granite paintings.
// Sample inside the cutout so transparent gutters never brighten the rim.
fn define_rock(rock: &mut RgbaImage) {
    let source = rock.clone();
    for (x, y, p) in rock.enumerate_pixels_mut().filter(|(_, _, p)| p[3] > 150) {
        let light = p[1] as f32;
        let contrast = |radius: i32| {
            let mut sum = 0.;
            let mut weight = 0.;
            for dy in [-radius, 0, radius] {
                for dx in [-radius, 0, radius] {
                    if let Some(q) = source
                        .get_pixel_checked(x.wrapping_add_signed(dx), y.wrapping_add_signed(dy))
                    {
                        sum += q[1] as f32 * q[3] as f32;
                        weight += q[3] as f32;
                    }
                }
            }
            light - sum / weight
        };
        let relief = (0.28 * contrast(1) + 0.31 * contrast(4) - 4.).clamp(-23., 14.);
        let amount = ((205. - light) / 60.).clamp(0., 1.);
        for c in &mut p.0[..3] {
            *c = (*c as f32 + relief * amount) as u8;
        }
    }
}

// Lift two uneven shelves on the low granite dome. Keep its toe fixed
// and leave the connecting flanks in their original coordinate space.
fn broken_crest(rock: &RgbaImage) -> RgbaImage {
    const LIFT: [f32; 17] = [
        0., 0., 1., 2., 4., 12., 11., 13., 6., 4., 9., 8., 3., 1., 0., 0., 0.,
    ];
    let pad = 13;
    RgbaImage::from_fn(rock.width(), rock.height() + pad, |x, y| {
        let u = x as f32 * 16. / rock.width() as f32;
        let i = u as usize;
        let lift = LIFT[i] + (LIFT[i + 1] - LIFT[i]) * u.fract();
        let depth = (rock.height() + pad - 1 - y) as f32;
        let sy = y as f32 - pad as f32 + lift * (depth / 48.).min(1.);
        if sy < 0. {
            Rgba([0; 4])
        } else {
            *rock.get_pixel(x, sy.round() as u32)
        }
    })
}

impl Art {
    pub fn load() -> Self {
        Self {
            links: paintings("links"),
            uplands: imageops::resize(
                &image::open("examples/island/uplands.png")
                    .unwrap()
                    .into_rgba8(),
                384,
                384,
                FilterType::Lanczos3,
            ),
            peaks: [paintings("granite"), paintings("alpine")].concat(),
            tall: [paintings("peaks"), paintings("massifs")].concat(),
            cones: paintings("cones"),
            hills: paintings("hummocks"),
            woods: [
                paintings("woods"),
                paintings("groves"),
                paintings("woodlands"),
                paintings("rainforest"),
            ]
            .concat(),
            wetlands: paintings("wetlands"),
            pools: paintings("features").split_off(14),
        }
    }

    // These crop centers follow natural crests in the continuous painting.
    // Each connected pair samples the same patch at their shared saddle.
    fn hill(&self, mask: u32, profile: usize) -> RgbaImage {
        let (cx, cy) = [
            (267, 132),
            (158, 87),
            (282, 56),
            (95, 56),
            (209, 182),
            (102, 205),
            (264, 226),
            (180, 240),
            (84, 151),
            (244, 271),
            (116, 333),
            (309, 317),
            (191, 311),
            (142, 156),
            (304, 83),
            (74, 285),
        ][profile];
        let smooth = |a: f32| {
            let t = a.clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        RgbaImage::from_fn(128, 72, |x, y| {
            let (u, v) = (x as i32 - 64, y as i32 - 34);
            let (dx, dy) = (u as f32, v as f32);
            let mut pixel = *self.uplands.get_pixel((cx + u) as u32, (cy + v) as u32);
            let mut extent = (dx / 57.).hypot(dy / 33.);
            for (bit, (sx, sy)) in [(-32, -16), (32, -16), (-32, 16), (32, 16)]
                .into_iter()
                .enumerate()
            {
                if mask & (1 << bit) == 0 {
                    continue;
                }
                let (a, b) = (u - sx, v - sy);
                let d = (a as f32 / 34.).hypot(b as f32 / 20.);
                // Keep a short, irregular shoulder on the uphill side.
                // Long grassy tips would project over the previous rock face.
                let shoulder = if sy < 0 {
                    let outward = a as f32 * (sx as f32).signum();
                    let reach = if outward > 0. { 20. } else { 44. };
                    let cross = b as f32 + outward * 0.24;
                    (outward / reach).hypot(cross / 14.)
                } else {
                    d
                };
                extent = extent.min(shoulder);
                let (mx, my) = if sx * sy > 0 { (215, 135) } else { (128, 243) };
                let saddle = *self.uplands.get_pixel((mx + a) as u32, (my + b) as u32);
                pixel = super::mix(pixel, saddle, smooth((0.97 - d) / 0.7));
            }
            // Where two upper links meet, carry the contour through the
            // center instead of leaving a notch of bare ground between them.
            if dy < 0. && mask & 3 == 3 {
                extent = extent.min((dx / 48.).hypot(dy / 44.));
            }
            // Keep the light and shadow of the folds readable at map zoom.
            let contrast = (pixel[1] as f32 - 108.) * 0.36;
            pixel[0] = (pixel[0] as f32 * 0.90 + contrast) as u8;
            pixel[1] = (pixel[1] as f32 * 1.09 + contrast) as u8;
            pixel[2] = (pixel[2] as f32 + contrast * 0.55) as u8;
            // Break the outline into small tufts of grass. Keep the slope
            // opaque until the last few pixels so the texture stays sharp.
            let seed = x + profile as u32 * 128;
            let grain = hash(seed, y) - 0.5;
            let tuft = hash(seed / 3, y / 2) - 0.5;
            let ragged = grain * 0.065
                + tuft * 0.095
                + 0.045 * (dx * 0.31 + dy * 0.22).sin()
                + 0.04 * (dy * 0.53 - dx * 0.09).sin();
            let rim = x.min(127 - x).min(y.min(71 - y));
            // The back edge projects beyond the tile onto lighter ground.
            // Break up the dark shadow there without changing the saddle
            // or the sharp foreground edge.
            let back = smooth((-dy - 8.) / 13.);
            let fringe = smooth((extent - 0.61) / 0.2);
            let shade = (112. - pixel[1] as f32).max(0.);
            for (k, gain) in [0.68, 0.67, 0.3].into_iter().enumerate() {
                pixel[k] = (pixel[k] as f32 + gain * shade * fringe) as u8;
            }
            let rough = ragged + back * (0.08 * tuft + 0.035 * grain);
            let exposed = back * smooth((extent - 0.31 - rough * 0.5) / 0.34);
            let light = (162. + 30. * grain + 18. * tuft - pixel[1] as f32).max(0.);
            for (k, gain) in [1.02, 0.98, 0.70].into_iter().enumerate() {
                pixel[k] = (pixel[k] as f32 + gain * light * exposed) as u8;
            }
            let top = smooth((15. - y as f32) / 9.);
            let side = smooth((dx.abs() - 12.) / 18.);
            let shoulder = if mask & 3 != 0 { top * side } else { 0. };
            let coverage = smooth(
                (0.86 - extent + rough - shoulder * 0.13) / (0.11 + back * 0.13 + shoulder * 0.24),
            );
            pixel[3] = (255. * coverage * smooth(rim as f32 / 3.)) as u8;
            if pixel[3] == 0 { Rgba([0; 4]) } else { pixel }
        })
    }

    // An uphill neighbor is 64 px sideways and 32 px higher.
    // Its foot sits at y=54 in this sprite. Paint the foreground flank
    // across that line before the central summit covers its inner edge.
    fn mountain_flanks(&self, cell: &mut RgbaImage, mask: u32, profile: usize) {
        for bit in 0..2 {
            if mask & (1 << bit) == 0 {
                continue;
            }
            let left = bit == 0;
            let choice = (profile + mask as usize + bit * 3) % 8;
            let rounded = !matches!(choice, 0 | 3 | 5);
            let src = if rounded {
                &self.peaks[choice]
            } else {
                &self.tall[16 + choice]
            };
            let height = (46 + ((profile * 7 + bit * 11) % 13) as u32).min(RISE[profile] - 20);
            let mut flank = imageops::resize(src, 68, height, FilterType::Lanczos3);
            if rounded {
                define_rock(&mut flank);
            }
            for (u, v, p) in flank.enumerate_pixels_mut() {
                let edge = if left { u } else { 67 - u };
                let z = v as f32 / height as f32;
                let contour = 7. + 38. * (z - 0.60).powi(2) + 3. * hash(u / 3, v / 2);
                let taper = ((edge as f32 - contour) / 6.).clamp(0., 1.);
                let foot = ((height - v) as f32 / 8.).min(1.);
                p[3] = (p[3] as f32 * taper * foot) as u8;
            }
            imageops::overlay(cell, &flank, if left { -7 } else { 67 }, 64 - height as i64);
        }
    }

    // Direction bits NW, NE, SW, SE. Neighboring tile centers differ by
    // (±64,±32), so the connecting shoulders meet at (±32,±16).
    fn relief(&self, role: &str, mask: u32, reference: bool) -> RgbaImage {
        let hills = role.starts_with("hills");
        let volcano = role.starts_with("volcano");
        let snow = role.ends_with("-snow");
        let forest = role.ends_with("-forest");
        let jungle = role.ends_with("-jungle");
        let height = if hills { 72 } else { 88 };

        let offset = if jungle {
            5
        } else if forest {
            3
        } else {
            0
        };
        let variant = ((mask * 5 + mask / 8 * 3 + offset) % 8) as usize;
        let index = variant + if snow { 8 } else { 0 };
        // Favor long crests on through-ridges and broken, recessed
        // summits where multiple shoulders converge.
        let profile = if hills || volcano {
            ((mask * 5 + offset + if snow { 7 } else { 0 }) % 16) as usize
        } else {
            let profiles = if snow {
                SNOW_PROFILES
            } else {
                [3, 5, 0, 15, 2, 9, 10, 4, 8, 12, 1, 13, 11, 7, 14, 6]
            };
            profiles[((mask + offset) % 16) as usize]
        };
        let mut cell = if hills {
            self.hill(mask, profile)
        } else {
            let mut cell = RgbaImage::new(128, height);
            // Restore selected high summits, but keep the lower, rounded
            // shoulder artwork for every connector. The older sheets each
            // have eight bare summits followed by eight snowy ones.
            let summit = match profile {
                0 => Some(0),
                1 => Some(16),
                5 => Some(6),
                7 => Some(20),
                9 => Some(3),
                10 => Some(22),
                13 if snow => Some(1),
                14 if !snow => Some(17),
                _ => None,
            }
            .filter(|_| !volcano);
            let main = if volcano {
                &self.cones[index]
            } else if let Some(high) = summit {
                &self.tall[high + if snow { 8 } else { 0 }]
            } else {
                &self.peaks[profile + if snow { 16 } else { 0 }]
            };
            let lean = match (mask & 5 != 0, mask & 10 != 0) {
                (true, false) => -6,
                (false, true) => 6,
                _ => 0,
            };
            if !volcano {
                self.mountain_flanks(&mut cell, mask, profile);
            } else {
                for bit in 0..4 {
                    if mask & (1 << bit) == 0 {
                        continue;
                    }
                    let left = bit % 2 == 0;
                    let north = bit < 2;
                    let choice = (variant + bit * 3) % 4;
                    let (src, w, h) = if north {
                        (&self.links[if snow { 12 } else { 8 } + choice], 82, 52)
                    } else {
                        (&self.links[if snow { 12 } else { 8 } + choice], 76, 40)
                    };
                    let bridge = imageops::resize(src, w, h, FilterType::Lanczos3);
                    let mid_x = if left { 32 } else { 96 };
                    let mid_y = height as i32 - 32 + if north { -13 } else { 13 };
                    let sign = if left == north { 1. } else { -1. };
                    let slope = 0.4;
                    for (x, y, p) in bridge.enumerate_pixels() {
                        let dx = x as i32 - w as i32 / 2;
                        let px = mid_x + dx;
                        let py = mid_y + y as i32 - h as i32
                            + 13
                            + (dx as f32 * sign * slope).round() as i32;
                        if !(0..128).contains(&px) || !(0..height as i32).contains(&py) {
                            continue;
                        }
                        let mut color = *p;
                        let fade = (px.min(127 - px) as f32 / 18.).min(1.)
                            * (py as f32 / 9.).min(1.)
                            * ((height as i32 - py) as f32 / 10.).min(1.);
                        color[3] = (p[3] as f32 * fade) as u8;
                        image::Pixel::blend(cell.get_pixel_mut(px as u32, py as u32), &color);
                    }
                }
            }
            // Anchor the base even when the summit drops.
            let rise = if volcano {
                [85, 79, 84, 76, 82, 85, 78, 83][variant]
            } else {
                RISE[profile]
            };
            let w = if volcano {
                if mask == 0 { 104 } else { 114 }
            } else {
                102 + (rise - 60) / 3
            } + (variant % 5) as u32;
            if !volcano && summit.is_none() {
                let mut rock = imageops::resize(main, w, rise, FilterType::Lanczos3);
                if profile == 15 && !snow {
                    rock = broken_crest(&rock);
                }
                define_rock(&mut rock);
                imageops::overlay(
                    &mut cell,
                    &rock,
                    64 + lean - w as i64 / 2,
                    86 - rock.height() as i64,
                );
            } else {
                stamp(&mut cell, main, 64 + lean, 86, w, rise);
            }
            if !volcano {
                // Let grassy spurs climb the sides of the massif. Retain
                // some of the underlying rock shading in the turf.
                for (x, y, p) in cell.enumerate_pixels_mut().filter(|(_, _, p)| p[3] > 0) {
                    let side = (x as f32 - 64.).abs();
                    let grass = self
                        .uplands
                        .get_pixel(x + profile as u32 * 14, y + profile as u32 * 17);
                    let uphill_bit = if x < 64 { 1 } else { 2 };
                    let linked = mask & uphill_bit != 0;
                    let flank = if linked { (side / 38.).min(1.) } else { 0. };
                    let line = 86. - rise as f32 * 0.56 - side * 0.54
                        + 22. * flank
                        + 5. * (x as f32 * 0.26 + profile as f32).sin()
                        + (grass[1] as f32 - 110.) * 0.11;
                    let foot = ((y as f32 - line) / 18.).clamp(0., 1.);
                    let shade = 0.61 + p[1] as f32 / 315.;
                    let turf = Rgba([
                        (grass[0] as f32 * 0.83 * shade) as u8,
                        (grass[1] as f32 * 1.09 * shade) as u8,
                        (grass[2] as f32 * shade) as u8,
                        p[3],
                    ]);
                    *p = super::mix(*p, turf, foot * 0.94);
                }
            }
            if volcano {
                // Emphasize the warm vent pixels after reduction to native scale.
                for p in cell.pixels_mut() {
                    if p[3] > 100 && p[0] > 133 && p[1] < 83 && p[2] < 65 {
                        *p = Rgba([255, p[1].saturating_add(24), 16, p[3]]);
                    }
                }
            }
            // Reveal the actual ground under the outer slopes. Preserve the
            // crest and the connected shoulders, especially on the north side.
            for (x, y, p) in cell.enumerate_pixels_mut() {
                let bottom = (height - y) as f32;
                if volcano {
                    p[3] = (p[3] as f32 * (bottom / 11.).min(1.)) as u8;
                    continue;
                }
                let dx = (x as f32 - 63.5).abs() / 61.;
                let depth = 17. + dx * 13.;
                if bottom >= depth || p[3] == 0 {
                    continue;
                }
                // Keep rock faces opaque down to a broken line of scree.
                // Vary that line at both pebble and grass-clump scales.
                let seed = x + profile as u32 * 128;
                let grit = (hash(seed, y) - 0.5) * 1.8;
                let tuft = (hash(seed / 3, y / 2) - 0.5) * 3.2;
                let spur = (seed as f32 * 0.19).sin() * 2.1 + (seed as f32 * 0.41).sin();
                let edge = bottom - depth * 0.43 + grit + tuft + spur;
                // Let grass climb into the scree in small patches, preserving
                // the rock's own highlights and shadows without fading it out.
                let grass = ((7. + tuft - edge) / 8.).clamp(0., 1.);
                for (channel, tint) in [0.85, 1.04, 0.54].into_iter().enumerate() {
                    p[channel] = (p[channel] as f32 * (1. + grass * (tint - 1.))) as u8;
                }
                let coverage = (0.5 + edge / 3.5).clamp(0., 1.);
                p[3] = (p[3] as f32 * coverage * coverage * (3. - 2. * coverage)) as u8;
            }
            cell
        };
        if reference && (forest || jungle) {
            // Wrap small groups around the foot and up exposed flanks.
            // Leave room along the links to the next ridge.
            let seed = profile as u32 + 16 * mask;
            let mut trees = Vec::new();
            for i in 0..24 {
                let x = 12. + hash(seed + 23, i) * 104.;
                let side = (x - 64.).abs();
                let bit = if x < 64. { 1 } else { 2 };
                let rise = hash(seed + 113, i) * if mask & bit == 0 { 0.48 } else { 0.16 };
                let y = height as f32 - 3. - side * (0.45 + rise) - hash(seed + 61, i) * 11.;
                let w = 14. + hash(seed + 83, i) * if jungle { 10. } else { 8. };
                let h = w * (0.79 + hash(seed + 173, i) * 0.24);
                let family = if jungle { 12 } else { 0 };
                trees.push((
                    y as i64,
                    x as i64,
                    w as u32,
                    h as u32,
                    Self::tree_index(family, (seed + 5 * i) % 16),
                ));
            }
            trees.sort_unstable();
            for (y, x, w, h, index) in trees {
                stamp(&mut cell, &self.woods[index], x, y, w, h);
            }
        } else if forest || jungle {
            for i in 0..5 {
                let tree = &self.woods
                    [if jungle { 12 } else { 0 } + (variant + i) % 4 + 16 * ((profile + i) % 2)];
                let y = height as i64 - [22, 12, 5, 13, 22][i];
                let size = if i == 2 {
                    16
                } else {
                    21 + ((variant + i) % 8) as u32
                };
                stamp(&mut cell, tree, 16 + 24 * i as i64, y, 33, size);
            }
        }
        cell
    }

    // Each family spans two older four-cluster sheets and eight newer paintings.
    fn tree_index(family: u32, slot: u32) -> usize {
        if slot < 8 {
            (family + slot % 4 + 16 * (slot / 4)) as usize
        } else {
            (32 + family * 2 + slot - 8) as usize
        }
    }

    // A stand grows around several overlapping groups of crowns. Vary
    // their axis and spread so neighboring tiles interleave across the
    // staggered 64 x 32 offsets. Keep the roots inside the sprite.
    fn woodland(&self, group: u32, biome: u32, small: bool, seed: u32) -> RgbaImage {
        let mut cell = RgbaImage::new(128, 88);
        let pine = group == 8;
        let jungle = group == 12;
        let sparse = pine || small;
        let rand = |i: u32, j: u32| hash(seed * 197 + i * 31 + 71, j + 139);
        let lobes = if pine {
            2 + seed % 3
        } else if small {
            2 + seed % 2
        } else {
            4 + seed % 3
        };
        let spread = if pine {
            41. + rand(1, 1) * 38.
        } else if small {
            if jungle { 60. } else { 21. + rand(3, 1) * 29. }
        } else {
            90.
        };
        let tilt = (rand(1, 2) - 0.5) * 0.69;
        let offset = if small { (rand(3, 2) - 0.5) * 19. } else { 0. };
        let mut clusters = Vec::new();
        for l in 0..lobes {
            let dx = spread * (l as f32 / (lobes - 1) as f32 - 0.5);
            let cx = 64. + offset + dx;
            let cy = 57. + tilt * dx + (rand(l, 3) - 0.5) * if sparse { 17. } else { 23. };
            let count = if pine {
                2 + (rand(l, 4) * 4.) as u32
            } else if small {
                5 + (rand(l, 4) * 4.) as u32
            } else {
                (if jungle { 9 } else { 6 }) + (rand(l, 4) * 6.) as u32
            };
            for j in 0..count {
                let i = l * 17 + j;
                let family = if biome == 2 && group == 0 && j % 2 == 0 {
                    8
                } else {
                    group
                };
                let slot = (seed * 7 + i * 5) % 16;
                let index = Self::tree_index(family, slot);
                // Spiral out from each clump, leaving occasional small
                // clearings and individual outliers along its perimeter.
                let angle = j as f32 * 2.4 + rand(l, 5) * std::f32::consts::TAU;
                let r = (j as f32 / count as f32).sqrt() * (0.72 + rand(i, 6) * 0.52);
                let w = if pine {
                    13. + rand(i, 7) * 10.
                } else if jungle {
                    22. + rand(i, 7) * 14.
                } else {
                    15. + rand(i, 7) * 13.
                };
                let h = w
                    * (if pine {
                        1.05
                    } else if group == 4 {
                        0.72
                    } else {
                        0.81
                    } + rand(i, 8) * 0.25);
                let x = cx + angle.cos() * r * if sparse { 16. } else { 22. };
                let y = cy + angle.sin() * r * if sparse { 14. } else { 27. };
                if x < w * 0.5 || x > 128. - w * 0.5 || y < h || y > 87. {
                    continue;
                }
                // The small rows border water or high ground. Pull roots
                // toward dry ground but allow crowns to overhang the bank.
                let side = (x - 64.).abs();
                let y = if sparse {
                    let room = (22. - side * 0.41).max(2.);
                    58. + room * ((y - 58.) / room).tanh()
                } else {
                    y
                };
                if sparse && side + w * 0.34 > 55. {
                    continue;
                }
                clusters.push((y as i64, x as i64, w as u32, h as u32, index, i));
            }
        }
        clusters.sort_unstable();
        for (y, x, w, h, index, i) in clusters {
            let mut cluster = imageops::resize(&self.woods[index], w, h, FilterType::Lanczos3);
            let tone = match (i * 3 + seed) % 5 {
                0 => [0.74, 1.03, 1.29],
                1 => [1.18, 0.93, 0.85],
                2 => [0.82, 0.96, 1.15],
                3 => [0.96, 1.08, 1.02],
                _ => [1., 1., 1.],
            };
            for p in cluster.pixels_mut() {
                for k in 0..3 {
                    p[k] = (p[k] as f32 * tone[k]) as u8;
                }
            }
            imageops::overlay(&mut cell, &cluster, x - w as i64 / 2, y - h as i64);
        }
        cell
    }

    fn wetland(&self, small: bool, seed: u32, pool: usize) -> RgbaImage {
        let mut cell = RgbaImage::new(128, 88);
        let w = if small { 84 } else { 122 };
        stamp(
            &mut cell,
            &self.wetlands[pool],
            64,
            if small { 78 } else { 85 },
            w,
            w / 2 + (seed % 4) * 2,
        );
        for i in 0..(2 + seed % 3) {
            let side = if i % 2 == 0 { -1. } else { 1. };
            let x = 64. + side * w as f32 * (0.12 + 0.21 * hash(seed, i));
            let y = if i < 2 { 53. } else { 74. } + 8. * hash(seed + 7, i);
            let width = 18 + (hash(seed + 15, i) * 15.) as u32;
            stamp(
                &mut cell,
                &self.wetlands[8 + ((seed + i * 3) % 8) as usize],
                x as i64,
                y as i64,
                width,
                width * 2 / 3,
            );
        }
        cell
    }

    fn grove(&self, role: &str, r: u32, c: u32, reference: bool) -> RgbaImage {
        let mut cell = RgbaImage::new(128, 88);
        let marsh = role == "marsh";
        let small = matches!(r, 2 | 3 | 6 | 7);
        let group = if marsh {
            8
        } else if r < 4 {
            12
        } else if r >= 8 {
            8
        } else if role == "vegetation-plains" {
            4
        } else {
            0
        };
        let source = if marsh { &self.hills } else { &self.woods };
        let biome = match role {
            "vegetation-plains" => 1,
            "vegetation-tundra" => 2,
            _ => 0,
        };
        let seed = r * 6 + c + biome * 67 + if marsh { 239 } else { 0 };
        if reference {
            return if marsh {
                self.wetland(small, seed, ((r * 4 + c) % 8) as usize)
            } else {
                self.woodland(group, biome, small, seed)
            };
        }
        let count = if small {
            2 + seed % 2
        } else if marsh {
            3 + seed % 2
        } else {
            4 + seed % 3
        };
        if marsh {
            // The broad pool lies below discontinuous clumps of reeds.
            let width = if small { 86 } else { 123 };
            let pool = &self.pools[(seed % 2) as usize];
            stamp(
                &mut cell,
                pool,
                64,
                if small { 77 } else { 85 },
                width,
                width / 2,
            );
        }
        let mut clusters = Vec::new();
        for i in 0..count {
            let frac = i as f32 / (count - 1) as f32;
            let x = 64. + (frac - 0.5) * if small { 45. } else { 71. };
            let t = hash(seed + 2, i + 8);
            let bottom = if i % 2 == 0 { 59. } else { 75. };
            let y = bottom - (x - 64.).abs() * 0.21 + t * 6.;
            let w = if small { 29. } else { 41. } + hash(seed + 13, i + 2) * 16.;
            let h = w * if marsh {
                0.53
            } else if group == 8 {
                0.90
            } else {
                0.72
            };
            let kind = if role == "vegetation-tundra" && (4..8).contains(&r) && i % 2 == 0 {
                8
            } else {
                group
            };
            let mut index = kind + (seed + i * 3 + i / 2) % 4;
            if !marsh && hash(seed + 38, i + 12) < 0.54 {
                index += 16;
            }
            let (x, y, h) = if marsh {
                (x, y, h)
            } else {
                let jitter = hash(seed + 97, i + 16) - 0.5;
                let x = (x + 9. * jitter).clamp(w / 2. + 1., 127. - w / 2.);
                let y = y + 10. * (hash(seed + 5, i + 88) - 0.5);
                (
                    x,
                    y,
                    (h * (0.78 + 0.32 * hash(seed + 8, i + 21))).min(y - 1.),
                )
            };
            clusters.push((y as i64, x as i64, w as u32, h as u32, index));
        }
        clusters.sort_unstable();
        for (y, x, w, h, index) in clusters {
            stamp(&mut cell, &source[index as usize], x, y, w, h);
        }
        // Pine silhouettes are shared across climates, with warmer plains
        // and cooler, less saturated polar foliage.
        for p in cell.pixels_mut().filter(|p| p[3] > 0) {
            if biome == 1 {
                p[0] = p[0].saturating_add(12);
                p[1] = p[1].saturating_sub(4);
            }
            if biome == 2 {
                p[2] = p[2].saturating_add(22);
                p[0] = (p[0] as f32 * 0.88) as u8;
            }
        }
        cell
    }

    pub fn sheet(&self, role: &str, reference: bool) -> RgbaImage {
        let trees = role.starts_with("vegetation");
        let cols = if trees || role == "marsh" { 6 } else { 4 };
        let height = if role.starts_with("hills") { 72 } else { 88 };
        let mut result = RgbaImage::new(128 * cols, height * if trees { 10 } else { 4 });
        for r in 0..result.height() / height {
            for c in 0..cols {
                let cell = if cols == 6 {
                    self.grove(role, r, c, reference)
                } else {
                    self.relief(role, r * 4 + c, reference)
                };
                imageops::replace(&mut result, &cell, (128 * c) as i64, (height * r) as i64);
            }
        }
        result
    }
}

// Render the food and shield clusters consumed by detail_row.
pub fn details() -> RgbaImage {
    let mut sheet = RgbaImage::new(384, 384);
    for (row, symbols) in ["ff", "ffs", "fs", "s", "f", "fff"].iter().enumerate() {
        for variant in 0..3 {
            for (i, symbol) in symbols.chars().enumerate() {
                let x = variant * 128
                    + 64
                    + (2 * i as i32 + 1 - symbols.len() as i32) * 7
                    + [-3, 0, 4][variant as usize];
                let y = row as i32 * 64 + 32 + [-3, 2, 0][(variant as usize + i) % 3];
                let icon = if symbol == 's' {
                    [".###.", "#bbb#", "#bbw#", ".#b#.", "..#.."]
                } else {
                    ["..g..", ".#g#.", "#ywg#", "#yyg#", ".###."]
                };
                for (dy, line) in icon.iter().enumerate() {
                    for (dx, key) in line.chars().enumerate() {
                        let color = match key {
                            '#' => [45, 55, 27],
                            'w' => [255, 252, 220],
                            'g' => [92, 170, 44],
                            'b' => [106, 198, 249],
                            'y' => [247, 214, 60],
                            _ => continue,
                        };
                        sheet.put_pixel(
                            (x + dx as i32 - 2) as u32,
                            (y + dy as i32 - 2) as u32,
                            Rgba([color[0], color[1], color[2], 255]),
                        );
                    }
                }
            }
        }
    }
    sheet
}

// Project field furrows and irrigation ditches into the tile diamond.
pub fn irrigation(biome: usize) -> RgbaImage {
    let crops: [Pixel; 4] = [
        Rgba([127, 165, 51, 206]),
        Rgba([188, 157, 60, 215]),
        Rgba([155, 177, 48, 220]),
        Rgba([129, 142, 86, 213]),
    ];
    RgbaImage::from_fn(512, 256, |x, y| {
        let mask = x / 128 + y / 64 * 4;
        let (dx, dy) = ((x % 128) as f32 - 63.5, ((y % 64) as f32 - 31.5) * 2.);
        let (a, b) = ((dx + dy) * 0.5, (dy - dx) * 0.5);
        let margins = [-a, -b, b, a];
        let noise = hash(x, y);
        if margins.iter().enumerate().any(|(i, &d)| {
            d > if mask & (1 << i) != 0 {
                32.
            } else {
                23. + noise * 3.
            }
        }) {
            return Rgba([0; 4]);
        }
        if a.abs() < 1.4 || b.abs() < 1.4 {
            return if a.abs().min(b.abs()) < 0.88 {
                Rgba([80, 175, 189, 240])
            } else {
                Rgba([98, 74, 37, 230])
            };
        }
        let stripe = if a * b < 0. { a } else { b };
        super::mix(
            crops[biome],
            Rgba([92, 61, 34, 170]),
            if stripe.rem_euclid(4.) < 1.4 {
                0.78
            } else {
                noise * 0.35
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rock_detail_preserves_silhouette_and_snow_highlights() {
        let mut rock = RgbaImage::from_pixel(11, 11, Rgba([120, 120, 120, 255]));
        rock.put_pixel(0, 0, Rgba([0; 4]));
        rock.put_pixel(5, 5, Rgba([100, 100, 100, 255]));
        rock.put_pixel(6, 5, Rgba([230, 235, 240, 255]));
        let before = rock.clone();
        define_rock(&mut rock);
        assert!(
            rock.pixels()
                .zip(before.pixels())
                .all(|(a, b)| a[3] == b[3])
        );
        assert_eq!(rock.get_pixel(6, 5), before.get_pixel(6, 5));
        assert!(rock.get_pixel(5, 5)[1] < 100);
    }

    #[test]
    fn foreground_flanks_cover_only_linked_rear_feet() {
        let art = Art::load();
        for mask in 0..4 {
            for profile in 0..16 {
                let mut cell = RgbaImage::new(128, 88);
                art.mountain_flanks(&mut cell, mask, profile);
                for (bit, x) in [(1, 12), (2, 92)] {
                    let overlap = imageops::crop_imm(&cell, x, 36, 24, 16).to_image();
                    let covered = overlap.pixels().filter(|p| p[3] > 170).count();
                    if mask & bit != 0 {
                        assert!(
                            covered > 160,
                            "mask {mask}, profile {profile}, bit {bit}: {covered}"
                        );
                    } else {
                        assert_eq!(covered, 0);
                    }
                }
            }
        }
    }
}
