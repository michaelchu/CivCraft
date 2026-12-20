use super::shelves::{near_land, sea_buffer};
use super::*;
use crate::{Landform, MapSize};

fn grid() -> Generator {
    Generator {
        wrap: MapSize::Custom(60, 60).topology().unwrap(),
        civilization_count: 4,
    }
}

#[test]
fn offshore_growth_preserves_land_and_open_water_across_wrap() {
    let g = grid();
    let mut land: Vec<_> = (0..g.wrap.tile_count())
        .map(|i| (14..43).contains(&g.wrap.position(i).0) && !g.is_polar_cap_tile(i))
        .collect();
    let peak = g.index(0, 30);
    land[peak] = true;
    let count = land.iter().filter(|&&b| b).count();
    let mut relief = vec![0.; land.len()];
    let west = g.index(g.wrap.width() - 1, 31);
    relief[west] = 0.1;
    islands::redistribute(&g, &mut land, &relief);
    assert!(land[peak] && land[west]);
    assert_eq!(count, land.iter().filter(|&&b| b).count());
    assert_eq!(g.connected_regions(|i| !land[i]).len(), 1);
    let regions = g.connected_regions(|i| land[i]);
    assert!(
        regions
            .iter()
            .any(|r| r.contains(&peak) && (4..=11).contains(&r.len()))
    );
    assert!(regions.iter().flatten().all(|&i| !g.is_polar_cap_tile(i)));
}

#[test]
fn offshore_growth_leaves_inland_lake_islands_alone() {
    let g = grid();
    let center = g.index(30, 30);
    let mut land = vec![false; g.wrap.tile_count()];
    for i in g.within(center, 10) {
        land[i] = true;
    }
    for i in g.within(center, 5) {
        land[i] = false;
    }
    land[center] = true;
    let original = land.clone();
    islands::redistribute(&g, &mut land, &vec![0.; original.len()]);
    assert_eq!(land, original);
}

#[test]
fn fractal_detail_is_seeded_and_spares_narrow_and_deep_terrain() {
    let g = grid();
    let mut z = vec![-0.08; g.wrap.tile_count()];
    let island = g.index(0, 20);
    let deep = g.index(5, 20);
    z[island] = 0.01;
    z[deep] = -0.5;
    let a = coastal_relief(&g, 13, &z);
    let b = coastal_relief(&g, 81, &z);
    assert_eq!(a, coastal_relief(&g, 13, &z));
    for i in [island, deep, g.index(1, 0)] {
        assert_eq!(a[i], z[i]);
        assert_eq!(b[i], z[i]);
    }
    assert!(a.iter().zip(b).any(|(&x, y)| (x - y).abs() > 0.01));
}

#[test]
fn trimming_a_remaining_bank_follows_relief_across_the_seam() {
    let g = grid();
    let mut land = vec![false; g.wrap.tile_count()];
    for x in -5_i32..=5 {
        for y in 10..=20 {
            land[g.index(x.rem_euclid(g.wrap.width()), y)] = true;
        }
    }
    let cut = g.index(g.wrap.width() - 2, 20);
    let fill = g.index(2, 21);
    let mut z = vec![0.; land.len()];
    z[cut] = -0.1;
    z[fill] = 0.1;
    let area = land.iter().filter(|&&l| l).count();
    trim_banks(&g, &mut land, &z);
    assert!(!land[cut] && land[fill]);
    assert_eq!(area, land.iter().filter(|&&l| l).count());
}

#[test]
fn staggered_banks_bend_in_both_axes_without_changing_land_area() {
    let g = grid();
    for (along, across) in [(2, 1), (2, 3), (4, 3), (4, 5)] {
        let mut land = vec![false; g.wrap.tile_count()];
        let mut i = g.index(g.wrap.width() - 5, 20);
        let mut rim = Vec::new();
        for _ in 0..12 {
            rim.push(i);
            let mut j = i;
            for _ in 0..6 {
                land[j] = true;
                j = step(&g, j, (across + 4) % 8).unwrap();
            }
            i = step(&g, i, along).unwrap();
        }
        assert!(
            axis_runs(&g, &land, 12)
                .iter()
                .any(|(d, r)| *d == across && r[0][0] == rim[0])
        );
        let before = land.clone();
        let z = vec![0.; land.len()];
        round_banks(&g, &mut land, &z);
        assert!(rim.iter().any(|&j| !land[j]));
        assert_eq!(
            land.iter().filter(|&&t| t).count(),
            before.iter().filter(|&&t| t).count()
        );
    }
}

#[test]
fn parallel_staggered_shelves_bend_near_land_and_keep_the_buffer() {
    use Terrain::{Coast, Grassland, Ocean, Sea};
    let g = grid();
    let mut terrain = vec![Ocean; g.wrap.tile_count()];
    for x in 10..30 {
        for y in 16..=24 {
            terrain[g.index(x, y)] = match y {
                16..=20 => Grassland,
                21 | 22 => Coast,
                _ => Sea,
            };
        }
    }
    let before = terrain.clone();
    let z = vec![0.; terrain.len()];
    vary_shelves(&g, &mut terrain, &z);
    assert!((12..28).any(|x| terrain[g.index(x, 23)] == Coast));
    assert!((12..28).any(|x| terrain[g.index(x, 25)] == Sea));
    for (i, &t) in terrain.iter().enumerate() {
        if t != before[i] {
            assert!(t.is_water() && before[i].is_water());
            assert!(near_land(&g, &terrain, i, if t == Coast { 10 } else { 26 }));
            if t == Coast {
                assert!(g.neighbors(i).all(|j| terrain[j] != Ocean));
            }
        }
    }
}

#[test]
fn shelf_bends_across_wrap_keep_a_sea_buffer_and_leave_land_intact() {
    use Terrain::{Coast, Grassland, Ocean, Sea};
    let g = grid();
    let n = g.wrap.tile_count();
    let mut terrain = vec![Ocean; n];
    // Parallel bands crossing column zero, with the shallowest
    // part of the sea floor at the center of the run.
    let tile = |along: i32, offshore: i32| {
        let x = (along + offshore).div_euclid(2).rem_euclid(g.wrap.width());
        g.index(x, 30 - along + offshore)
    };
    for along in -6..=6 {
        terrain[tile(along, -2)] = Grassland;
        terrain[tile(along, -1)] = Coast;
        terrain[tile(along, 0)] = Sea;
    }
    let mut z = vec![-0.5; n];
    z[tile(0, 0)] = -0.05;
    z[tile(-1, 0)] = -0.06;
    let before = terrain.clone();
    vary_shelves(&g, &mut terrain, &z);
    assert_eq!(terrain[tile(0, 0)], Coast);
    assert_eq!(terrain[tile(-1, 0)], Sea);
    assert_eq!(terrain[tile(0, 1)], Sea);
    for (i, &t) in terrain.iter().enumerate() {
        assert_eq!(t.is_water(), before[i].is_water());
        if g.is_polar_cap_tile(i) {
            assert_eq!(t, Ocean);
        }
        if t == Coast && before[i] == Sea {
            assert!(g.neighbors(i).all(|j| terrain[j] != Ocean));
        }
    }
}

#[test]
fn wide_shelves_do_not_push_the_ridge_away_from_land() {
    use Terrain::{Coast, Grassland, Ocean, Sea};
    let g = grid();
    let mut terrain = vec![Ocean; g.wrap.tile_count()];
    // An existing two-tile shelf and two-tile sea, crossing the seam.
    // Neither straight boundary should move farther from the same land.
    for (i, t) in terrain.iter_mut().enumerate() {
        let (x, y) = g.wrap.position(i);
        let offshore = (x + (y + 1) / 2 - 15).rem_euclid(g.wrap.width());
        *t = match offshore.min(g.wrap.width() - offshore) {
            0 => Grassland,
            1 | 2 => Coast,
            3 | 4 => Sea,
            _ => Ocean,
        };
    }
    let before = terrain.clone();
    let z = vec![-0.1; terrain.len()];
    vary_shelves(&g, &mut terrain, &z);
    assert_eq!(terrain, before);
}

#[test]
fn a_rejected_buffer_leaves_the_deep_channel_intact() {
    let g = grid();
    let mut terrain = vec![Terrain::Sea; g.wrap.tile_count()];
    let center = g.index(0, 30);
    let mut ocean = vec![false; terrain.len()];
    for i in [g.index(0, 28), g.index(0, 26), g.index(0, 32)] {
        terrain[i] = Terrain::Ocean;
        ocean[i] = true;
    }
    let old = (terrain.clone(), ocean.clone());
    assert!(!sea_buffer(&g, &mut terrain, &mut ocean, center));
    assert_eq!((terrain, ocean), old);
}

#[test]
fn a_single_tile_bridge_or_strait_is_not_a_movable_bank() {
    let g = grid();
    let i = g.index(0, 20);
    let mut land = vec![false; g.wrap.tile_count()];
    // Opposite neighbors across the horizontal wrap.
    for d in [7, 3] {
        let (x, y) = g.wrap.eight_way_neighbor(0, 20, d).unwrap();
        land[g.index(x, y)] = true;
    }
    assert!(!bank(&g, &land, i));
    land[i] = true;
    assert!(!bank(&g, &land, i));
    assert!(!bank(&g, &land, g.index(0, 1)));
}

#[test]
fn a_jogging_bank_across_wrap_gets_a_bay_and_a_point() {
    let g = grid();
    let mut land = vec![false; g.wrap.tile_count()];
    let tile = |along: i32, inland: i32| {
        let x = (along - inland).div_euclid(2).rem_euclid(g.wrap.width());
        g.index(x, 30 - along - inland)
    };
    for j in -3..=3 {
        for k in 1..=3 {
            land[tile(j, k)] = true;
        }
        land[tile(j, 0)] = j >= 0;
    }
    let cut = tile(-1, 1);
    let fill = tile(1, -1);
    let mut z: Vec<_> = land.iter().map(|&l| if l { 0.4 } else { -0.4 }).collect();
    z[cut] = 0.01;
    z[fill] = -0.01;
    let mut expected = land.clone();
    expected.swap(cut, fill);
    shape_bays(&g, &mut land, &z);
    assert_eq!(land, expected);
}

#[test]
fn bend_moves_a_low_bank_to_the_shallow_flank_across_wrap() {
    let g = grid();
    let n = g.wrap.tile_count();
    let mut land = vec![false; n];
    // A five-edge bank running NE through column zero.
    let tile = |along: i32, inland: i32| {
        let x = (along - inland).div_euclid(2).rem_euclid(g.wrap.width());
        g.index(x, 30 - along - inland)
    };
    for along in -2_i32..=2 {
        for inland in 0..=2 - along.abs() {
            land[tile(along, inland)] = true;
        }
    }
    let center = tile(0, 0);
    let shallow = tile(-2, -1);
    let mut z = vec![-0.5; n];
    z[shallow] = -0.01;
    assert!(straight(&g, &land, center));
    let mut expected = land.clone();
    expected.swap(center, shallow);
    bend_banks(&g, &mut land, &z);
    assert_eq!(land, expected);
}

#[test]
fn lakes_follow_the_low_adjacent_bank_and_preserve_water_budget() {
    let g = grid();
    let n = g.wrap.tile_count();
    let land: Vec<_> = (0..n)
        .map(|i| (10..50).contains(&g.wrap.position(i).1))
        .collect();
    let mut surface = Surface {
        depth: vec![0.; n],
        elevation: land.iter().map(|&l| if l { 0.5 } else { -0.1 }).collect(),
    };
    let i = g.index(0, 28);
    let j = edge_neighbors(&g, i).next().unwrap();
    surface.depth[i] = 0.1;
    surface.elevation[i] = 0.04;
    surface.elevation[j] = 0.06;
    refine(
        &g,
        42,
        WorldSettings {
            landform: Landform::Pangaea,
            ..Default::default()
        },
        &land,
        &mut surface,
    );
    assert!(surface.elevation[i] < 0. && surface.elevation[j] < 0.);
    assert_eq!(
        surface.elevation.iter().filter(|&&z| z > 0.).count(),
        land.iter().filter(|&&l| l).count()
    );
}
