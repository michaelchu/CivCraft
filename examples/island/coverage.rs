//! Check the exported PNGs, including roles the island does not happen to use.
use super::*;
use std::collections::HashSet;

#[test]
fn meanders_match_the_river_exits() {
    for mask in [3, 5, 6, 9, 10, 12] {
        for sign in [-1., 1.] {
            let mut exits = 0;
            for t in [-1., 1.] {
                let (x, y) = reference::channel(mask, sign, t);
                assert_eq!((x.abs(), y.abs()), (32., 16.));
                exits |= 1 << (u32::from(x > 0.) + 2 * u32::from(y > 0.));
                let (u, v) = reference::channel(mask, sign, t * 0.999);
                assert!(((u - x) * y - (v - y) * x).abs() < 0.02);
            }
            assert_eq!(exits, mask);
            for i in -99..=99 {
                let (x, y) = reference::channel(mask, sign, i as f32 / 100.);
                assert!(x.abs() + 2. * y.abs() < 64.);
            }
        }
    }
}

#[test]
fn river_width_varies_inside_fixed_joins() {
    for mask in [3, 5, 6, 9, 10, 12] {
        for sign in [-1., 1.] {
            let width = |t| reference::radius(mask, sign, t);
            assert_eq!([width(-1.), width(1.)], [reference::JOIN; 2]);
            let mut min = reference::JOIN;
            let mut max = reference::JOIN;
            for i in -24..=24 {
                let t = i as f32 / 24.;
                let (x, y) = reference::channel(mask, sign, t);
                let (d, s) = reference::river_sample(mask, sign, x, y);
                assert!(d < 0.001 && (s - t).abs() < 0.001);
                let r = width(s);
                min = min.min(r);
                max = max.max(r);
                assert_eq!(reference::river_pixel(7, 3, d, r)[3], 255);
                assert!((1..255).contains(&reference::river_pixel(7, 3, r + 2., r)[3]));
                assert_eq!(reference::river_pixel(7, 3, r + 12., r)[3], 0);
            }
            assert!(max - min > 0.9);
        }
    }
}

#[test]
fn linked_hills_share_saddle_pixels() {
    let sheet = sprites::Art::load().sheet("hills", true);
    // A broad translucent band makes overlapping grass look hazy.
    let translucent = sheet.pixels().filter(|p| (1..255).contains(&p[3])).count();
    let solid = sheet.pixels().filter(|p| p[3] == 255).count();
    assert!(translucent * 2 < solid, "hill perimeter too diffuse");
    let sample = |mask: u32, x: u32, y: u32| sheet.get_pixel(mask % 4 * 128 + x, mask / 4 * 72 + y);
    for mask in 0..16 {
        for (bit, x) in [(1, 32), (2, 96)] {
            if mask & bit == 0 {
                continue;
            }
            for neighbor in 0..16 {
                if neighbor & (8 / bit) == 0 {
                    continue;
                }
                for i in 0..=8 {
                    for j in 0..=4 {
                        let a = sample(mask, x + i - 4, 16 + j);
                        let b = sample(neighbor, 128 - x + i - 4, 48 + j);
                        assert_eq!(a[3], 255);
                        assert_eq!(a, b);
                    }
                }
            }
        }
    }
}

#[test]
fn straight_shores_bend_without_moving_shared_endpoints() {
    for seed in 81..486 {
        assert_eq!(reference::shore_bend(0., seed), 0.);
        assert_eq!(reference::shore_bend(1., seed), 0.);
        let peak = (1..32)
            .map(|i| reference::shore_bend(i as f32 / 32., seed).abs())
            .fold(0_f32, f32::max);
        assert!((0.08..0.36).contains(&peak));
    }
}

#[test]
fn shoreline_detail_stays_near_the_waterline() {
    let land = Rgba([109, 117, 49, 255]);
    let water = Rgba([32, 101, 144, 255]);
    let mut bays = 0;
    let mut points = 0;
    for x in 0..128 {
        for y in 0..64 {
            let bend = reference::shore_bend(x as f32 / 127., y);
            let sample = |d, rim| reference::coast(land, water, (x, y), d, rim, 1., (bend, 1.));
            assert_eq!(sample(-0.33, 1.), land);
            assert_eq!(sample(0.34, 1.), water);
            // At each shared rim the new displacement must disappear.
            assert!(sample(-0.04, 0.)[0] > 100);
            assert!(sample(0.04, 0.)[0] < 70);
            bays += usize::from(sample(-0.04, 1.)[0] < 70);
            points += usize::from(sample(0.04, 1.)[0] > 100);
        }
    }
    assert!(bays > 0 && points > 0);
}

#[test]
fn river_mouth_joins_channel_and_fades_before_the_seaward_edge() {
    for mask in [1, 2, 4, 8] {
        let dx = if mask & 5 != 0 { 32. } else { -32. };
        let dy = if mask & 3 != 0 { 16. } else { -16. };
        let sample = |t: f32| reference::mouth(mask, 64, 32, t * dx, t * dy);
        assert_eq!(
            sample(-1.),
            reference::river_pixel(64, 32, 0., reference::JOIN)
        );
        assert_eq!(sample(1.)[3], 0);
        for i in -32..=16 {
            assert!(sample(i as f32 / 32.)[3] > 230);
        }
        let left = sample(-0.001);
        let right = sample(0.001);
        for k in 0..4 {
            assert!(left[k].abs_diff(right[k]) <= 2);
        }
    }
}

#[test]
fn river_branches_stay_inside_junctions() {
    for mask in 1_u32..16 {
        if mask.is_power_of_two() {
            continue;
        }
        let mut visible = 0;
        for y in -32..32 {
            for x in -64..64 {
                let (u, v) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut p = Rgba([0; 4]);
                reference::flood_braid(&mut p, mask, u, v, 0.);
                if matches!(mask, 6 | 9) {
                    reference::backwater(&mut p, mask, u, v, 0.);
                }
                if u.abs() + 2. * v.abs() >= 64. {
                    assert_eq!(p[3], 0, "branch crosses rim of mask {mask}");
                }
                visible += usize::from(p[3] > 100);
            }
        }
        assert!(visible > 20, "missing channels for mask {mask}");
    }
}

#[test]
fn fork_exits_and_surface_shading() {
    for mask in [1_u32, 2, 4, 8, 7, 11, 13, 14, 15] {
        for sign in [-1., 1.] {
            for bit in 0..4 {
                let x = if bit % 2 == 0 { -32. } else { 32. };
                let y = if bit < 2 { -16. } else { 16. };
                let (d, r) = reference::fork(mask, sign, x, y);
                if mask & (1 << bit) != 0 {
                    assert!(d < 0.001 && (r - reference::JOIN).abs() < 0.001);
                } else {
                    assert!(d > r + 4.);
                }
            }
        }
    }
    // Patches cross the flow without a permanent light stripe on each side.
    let mut greens = HashSet::new();
    for x in 0..64 {
        let core = reference::river_pixel(x, 10, 0., 3.);
        let near = reference::river_pixel(x, 10, 1.4, 3.);
        assert_eq!(core, near);
        greens.insert(core[1]);
    }
    assert!(greens.len() > 16);
}

#[test]
fn inland_canopies_overlap_across_staggered_neighbors() {
    let art = sprites::Art::load();
    for (role, row, cols) in [
        ("vegetation", 4, 4),
        ("vegetation-plains", 4, 5),
        ("vegetation", 0, 4),
    ] {
        let sheet = art.sheet(role, true);
        let opaque = |slot: u32, x: u32, y: u32| {
            sheet.get_pixel(128 * (slot % cols) + x, 88 * (row + slot / cols) + y)[3] > 128
        };
        let count = cols * 2;
        for left in [true, false] {
            let mut pairs = 0;
            for a in 0..count {
                for b in 0..count {
                    let mut overlap = 0;
                    for x in 0..64 {
                        for y in 0..56 {
                            if opaque(a, x + if left { 0 } else { 64 }, y + 32)
                                && opaque(b, x + if left { 64 } else { 0 }, y)
                            {
                                overlap += 1;
                            }
                        }
                    }
                    if overlap >= 32 {
                        pairs += 1;
                    }
                }
            }
            assert!(
                pairs * 4 >= count * count * 3,
                "{role} row {row}, left {left}: {pairs} overlapping pairs"
            );
        }
    }
}

#[test]
fn taller_peaks_keep_feet_and_separate_cells() {
    let sheet = RgbaImage::from_fn(512, 352, |x, y| {
        Rgba([(x / 128) as u8, (y / 88) as u8, (y % 88) as u8, 255])
    });
    let raised = taller_peaks(&sheet);
    assert_eq!(raised.dimensions(), (512, 416));
    for (x, y, p) in raised.enumerate_pixels() {
        assert_eq!(p[0] as u32, x / 128);
        assert_eq!(p[1] as u32, y / 104);
        if y % 104 >= 72 {
            assert_eq!(p[2] as u32, y % 104 - 16);
        }
    }
}

#[test]
fn exposed_mountain_feet_fade_without_opening_saddles() {
    let rock = Rgba([70, 85, 44, 255]);
    let mut sheet = RgbaImage::from_pixel(512, 352, rock);
    blend_foothills(&mut sheet);
    for mask in 0..16 {
        let sample = |x: u32, y: u32| sheet.get_pixel(128 * (mask % 4) + x, 88 * (mask / 4) + y);
        for (x, bit) in [(32, 4), (96, 8)] {
            assert_eq!(*sample(x, 56), rock);
            let alpha = sample(x, 70)[3];
            if mask & bit != 0 {
                assert_eq!(alpha, 255);
            } else {
                assert!((1..255).contains(&alpha));
            }
            assert_eq!(sample(x, 87)[3], 0);
        }
    }
}

#[test]
fn raised_banks_face_the_viewer_and_preserve_tile_joins() {
    let land = Rgba([109, 117, 49, 255]);
    let water = Rgba([32, 101, 144, 255]);
    let mut shaded = 0;
    for x in 0..64 {
        for step in -20..=20 {
            let sample = |rim, facing| {
                reference::coast(
                    land,
                    water,
                    (x, 32),
                    step as f32 / 100.,
                    rim,
                    1.,
                    (0., facing),
                )
            };
            assert_eq!(sample(0., 1.), sample(0., -1.));
            assert_eq!(sample(1., -1.), sample(1., 0.));
            if sample(1., 1.)[1].saturating_add(30) < sample(1., 0.)[1] {
                shaded += 1;
            }
        }
    }
    assert!(shaded > 64);
}

#[test]
fn exposed_banks_retain_local_ground_color() {
    let mut samples = 0;
    for x in 0..64 {
        for step in -20..=20 {
            let water = Rgba([32, 101, 144, 255]);
            let sample = |land, facing| {
                reference::coast(
                    land,
                    water,
                    (x, 32),
                    step as f32 * 0.01,
                    1.,
                    1.,
                    (0., facing),
                )
            };
            let sand = Rgba([223, 185, 120, 255]);
            let grass = Rgba([96, 131, 54, 255]);
            let bank = sample(sand, 1.);
            if bank[0] > 115 && sample(sand, 0.)[0] > bank[0].saturating_add(15) {
                assert!(bank[0] > sample(grass, 1.)[0].saturating_add(30));
                samples += 1;
            }
        }
    }
    assert!(samples > 0);
}

#[test]
fn open_hill_variants_share_their_silhouette_and_clear_the_shore() {
    let sheet = image::open("data/tilesets/civcraft/hills.png")
        .unwrap()
        .into_rgba8();
    assert_eq!(sheet.dimensions(), (2048, 1152));
    let plains = image::open("data/tilesets/civcraft/hills-plains.png")
        .unwrap()
        .into_rgba8();
    assert_eq!(plains.dimensions(), sheet.dimensions());
    assert!(
        plains
            .pixels()
            .zip(sheet.pixels())
            .all(|(a, b)| a[3] == b[3])
    );
    assert!(plains.get_pixel(64, 40)[0] > sheet.get_pixel(64, 40)[0]);
    // Outside the actual slope, the tile must show through completely.
    assert_eq!(sheet.get_pixel(10, 40)[3], 0);
    for water in 0u32..16 {
        for links in 0u32..16 {
            let alpha = |x: u32, y: u32| {
                sheet.get_pixel(
                    (water % 4 * 4 + links % 4) * 128 + x,
                    (water / 4 * 4 + links / 4) * 72 + y,
                )[3]
            };
            if water & links != 0 {
                assert_eq!(alpha(64, 40), 0);
                continue;
            }
            assert_eq!(alpha(64, 40), 255);
            for (bit, x, y) in [(1, 32, 24), (2, 95, 24), (4, 32, 55), (8, 95, 55)] {
                if water & bit != 0 {
                    assert_eq!(alpha(x, y), 0);
                } else if links & bit != 0 {
                    assert!(alpha(x, y) > 0, "missing saddle {bit} for {links}");
                }
            }
        }
    }
}
