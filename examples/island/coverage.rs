//! Check the exported PNGs, including roles the island does not happen to use.
use super::*;
use std::collections::HashSet;

fn check(dir: &Path, name: &str, cols: u32, height: u32, rows: u32, first: u32) -> usize {
    let image = image::open(dir.join(format!("{name}.png")))
        .unwrap()
        .into_rgba8();
    assert_eq!(image.dimensions(), (cols * 128, height * rows), "{name}");
    let mut distinct = HashSet::new();
    let mut heights = Vec::new();
    for index in first..rows * cols {
        let tile = imageops::crop_imm(
            &image,
            index % cols * 128,
            index / cols * height,
            128,
            height,
        )
        .to_image();
        let visible = tile.enumerate_pixels().filter(|(_x, _y, p)| p[3] > 100);
        let mut low = height;
        let mut high = 0;
        for (_, y, _) in visible {
            low = low.min(y);
            high = high.max(y);
        }
        assert!(high > low, "empty {name} cell {index}");
        if name.starts_with("mountains") {
            let span = high - low + 1;
            assert!(span >= 50, "flattened summit {name} cell {index}");
            heights.push(span);
        }
        if matches!(name, "mountains" | "mountains-snow") {
            // Exclude the outer ridge connectors and the added forest canopy.
            let base = imageops::crop_imm(&tile, 32, 66, 64, 22);
            let mut solid = 0;
            let mut fading = 0;
            for p in base.to_image().pixels() {
                match p[3] {
                    225..=255 => solid += 1,
                    30..=224 => fading += 1,
                    _ => (),
                }
            }
            assert!(
                solid > 2 * fading,
                "diffuse base {name} cell {index}: {solid} solid, {fading} fading"
            );
        }
        let mut tile = tile;
        for p in tile.pixels_mut().filter(|p| p[3] == 0) {
            *p = Rgba([0; 4]);
        }
        assert!(
            distinct.insert(tile.into_raw()),
            "duplicate {name} cell {index}"
        );
    }
    if name.starts_with("mountains") {
        let tallest = *heights.iter().max().unwrap();
        let shortest = *heights.iter().min().unwrap();
        assert!(
            tallest >= 74 && tallest - shortest >= 15,
            "{name} heights {heights:?}"
        );
    }
    distinct.len()
}

#[test]
fn full_pack() {
    for reference in [false, true] {
        check_pack(reference);
    }
}
fn check_pack(reference: bool) {
    let dir = std::env::temp_dir().join(format!("civcraft-island-art-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let icons = dir.join("Terrain/tnt.png");
    if reference {
        fs::create_dir(dir.join("Terrain")).unwrap();
        fs::write(&icons, b"legacy override").unwrap();
    }
    compile(&dir, reference);
    assert!(!icons.exists());
    let manifest = fs::read_to_string(dir.join("tileset.conf")).unwrap();
    let roles: HashSet<_> = manifest
        .lines()
        .map(|entry| entry.split_once(" = ").unwrap().0)
        .collect();
    for role in ["bonus-grassland", "goody-huts", "terrain-buildings"] {
        assert!(!roles.contains(role));
        assert!(!dir.join(format!("{role}.png")).exists());
    }
    assert_eq!(roles.len(), 34);
    for key in ["resources", "resource-shadows"] {
        assert!(roles.contains(key));
        let sheet = image::open(dir.join(format!("{key}.png")))
            .unwrap()
            .into_rgba8();
        assert_eq!(sheet.dimensions(), (300, 300));
        for index in 0..36 {
            let cell =
                imageops::crop_imm(&sheet, index % 6 * 50, index / 6 * 50, 50, 50).to_image();
            assert_eq!(
                cell.pixels().any(|p| p[3] > 32),
                index < 26,
                "{key} {index}"
            );
            for (x, y, p) in cell.enumerate_pixels() {
                if x == 0 || y == 0 || x == 49 || y == 49 {
                    assert_eq!(p[3], 0, "{key} {index}");
                }
            }
        }
    }
    let mut count = 0;
    for role in roles {
        let (cols, height, rows, first) = match role {
            "resources" | "resource-shadows" => continue,
            "river-delta" | "river-mountain" | "floodplains" => (4, 64, 4, 1),
            "polar" => (8, 64, 4, 0),
            "marsh" => (6, 88, 4, 0),
            s if s.starts_with("vegetation") => (6, 88, 10, 0),
            s if s.starts_with("irrigation") => (4, 64, 4, 0),
            s if s.starts_with("hills") => (4, 72, 4, 0),
            s if s.starts_with("mountains") || s.starts_with("volcano") => (4, 88, 4, 0),
            _ => (9, 64, 9, 0),
        };
        count += check(&dir, role, cols, height, rows, first);
    }
    assert_eq!(count, 1250);
    // The painter pairs rows 0/2 at the poles and 1/3 on the ocean side.
    let polar = image::open(dir.join("polar.png")).unwrap().into_rgba8();
    for x in 0..1024 {
        for north in 0..128 {
            let south = 128 + north / 64 * 64 + 63 - north % 64;
            assert_eq!(
                polar.get_pixel(x, north)[3],
                polar.get_pixel(x, south)[3],
                "polar coverage mismatch at ({x}, {south})"
            );
        }
        assert_eq!(polar.get_pixel(x, 160)[3], 255);
        assert_eq!(polar.get_pixel(x, 192)[3], 0);
    }
    // Check every pair of staggered variants. Match PolarCap::paint's
    // sampling clamp at the diamond rim, where x changes between scanlines.
    for outer in 0..8 {
        for inner in 0..8 {
            for x in 0_u32..128 {
                let mut water = false;
                for depth in 32_u32..64 {
                    let outside = x.min(127 - x) < 2 * (depth - 32) + 1;
                    let (col, u, v, row) = if outside {
                        (inner, (x + 64) % 128, depth - 32, 1)
                    } else {
                        (outer, x, depth, 0)
                    };
                    let v = v.clamp(1, 62);
                    let half = 2 * v.min(63 - v) + 1;
                    let u = u.clamp(64 - half, 63 + half);
                    let ice = polar.get_pixel(col * 128 + u, row * 64 + v)[3] > 0;
                    assert!(
                        !(water && ice),
                        "double polar edge at {outer}/{inner} x={x} depth={depth}"
                    );
                    water |= !ice;
                }
                assert!(water);
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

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
            let sample = |d, rim| reference::coast(land, water, (x, y), d, rim, 1., bend);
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
