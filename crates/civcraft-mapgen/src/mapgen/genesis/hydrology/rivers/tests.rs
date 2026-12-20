use super::*;
use crate::world::{Terrain, TerrainBase};

#[test]
fn flat_valleys_gain_a_bounded_grade_above_sea_level() {
    let mut tiles = vec![
        GeneratedTile {
            terrain: Terrain::Grassland,
            base_terrain: TerrainBase::Grassland,
            altitude: 710,
            river: false,
            river_edges: 0,
            hut: false,
            resource: None,
        };
        24
    ];
    let mut next: Vec<_> = (1..=24).map(Some).collect();
    next[23] = None;
    let banks: Vec<_> = (0..24).map(|i| next[i].map(|_| i)).collect();
    grade(&mut tiles, &next, &banks, 700);
    assert_eq!(
        (tiles[0].altitude, tiles[3].altitude, tiles[22].altitude),
        (710, 709, 704)
    );
    for tile in &mut tiles {
        tile.altitude = 702;
    }
    grade(&mut tiles, &next, &banks, 700);
    assert_eq!(tiles[22].altitude, 701);
}

#[test]
fn coastal_fork_joins_inland_without_crossing_water_or_another_basin() {
    let wrap = MapWrap::with_dimensions(24, 24).unwrap();
    // As at Standard 42 (55,34), two southern tributaries and a NE exit.
    // Put the junction on the seam to exercise horizontal wrapping.
    let mouth = wrap.index(23, 11);
    let [_, _, east, west] = vertices(wrap, mouth);
    let corner = step(wrap, mouth, 4);
    let mut wet = vec![false; wrap.tile_count()];
    wet[mouth] = true;
    let mut initial = vec![None; wrap.tile_count()];
    initial[east] = Some(mouth);
    initial[west] = Some(mouth);
    for existing in [None, Some(east), Some(west)] {
        let mut next = initial.clone();
        next[corner] = existing;
        join_inland(wrap, mouth, 1, &wet, &mut next);
        let trunk = existing.unwrap_or(west);
        let branch = if trunk == west { east } else { west };
        assert_eq!(next[branch], Some(corner));
        assert_eq!(next[corner], Some(trunk));
        assert_eq!(next[trunk], Some(mouth));
    }
    let mut next = initial.clone();
    wet[corner] = true;
    join_inland(wrap, mouth, 1, &wet, &mut next);
    assert_eq!(next, initial);
    wet[corner] = false;
    initial[corner] = Some(vertices(wrap, corner)[2]);
    let mut next = initial.clone();
    join_inland(wrap, mouth, 1, &wet, &mut next);
    assert_eq!(next, initial);
}

/// Reconstruct the undirected graph from the masks the client consumes.
/// Cutting a bank can strand an entire tree even when the *tiles* touch.
pub(in crate::mapgen::genesis) fn validate(
    wrap: MapWrap,
    tiles: &[GeneratedTile],
) -> Result<usize, &'static str> {
    let mut seen = vec![false; tiles.len()];
    let mut mouths = 0;
    for (i, tile) in tiles.iter().enumerate() {
        if tile.river_edges & 0x55 != 0
            || tile.river != (!tile.terrain.is_water() && tile.river_edges != 0)
        {
            return Err("invalid tile flags");
        }
        for d in [1, 3, 5, 7] {
            if tile.river_edges & (1 << d) == 0 {
                continue;
            }
            let adjacent = &tiles[step(wrap, i, d)];
            if adjacent.river_edges & (1 << ((d + 4) % 8)) == 0 {
                return Err("missing reciprocal edge");
            }
            if tile.terrain.is_water() && adjacent.terrain.is_water() {
                return Err("offshore edge");
            }
        }
    }
    // Traverse upstream from the one-ended shoreline arms. The minimum
    // bank height should never decrease as we move away from the mouth.
    let exits = |v| {
        let [w, n, e, s] = banks(wrap, v);
        [(w, 1, n), (n, 3, e), (e, 5, s), (s, 7, w)]
            .into_iter()
            .zip(vertices(wrap, v))
            .filter(move |&((a, d, _), _)| tiles[a].river_edges & (1 << d) != 0)
            .map(move |((a, _, b), next)| {
                (
                    next,
                    tiles[a].altitude.min(tiles[b].altitude),
                    tiles[a].terrain.is_water() != tiles[b].terrain.is_water(),
                )
            })
    };
    for i in 0..tiles.len() {
        if seen[i] {
            continue;
        }
        let mut arms = exits(i);
        if !matches!(arms.next(), Some((_, _, true))) || arms.next().is_some() {
            continue;
        }
        let mut stack = vec![(i, i, 0)];
        let mut segments = 0;
        while let Some((v, parent, floor)) = stack.pop() {
            if seen[v] {
                return Err("river cycle");
            }
            seen[v] = true;
            for (next, altitude, shore) in exits(v) {
                if next == parent {
                    continue;
                }
                if shore && v != i {
                    return Err("multiple outlets");
                }
                if altitude < floor {
                    return Err("uphill river");
                }
                segments += 1;
                stack.push((next, v, altitude));
            }
        }
        if segments < 2 {
            return Err("isolated mouth");
        }
        mouths += 1;
    }
    if (0..tiles.len()).any(|i| !seen[i] && tiles[i].river_edges & 0b1010 != 0) {
        return Err("channel without a unique outlet");
    }
    Ok(mouths)
}

#[test]
fn a_valley_crosses_the_cylinder_seam_and_reaches_water() {
    let wrap = MapWrap::with_dimensions(24, 24).unwrap();
    let g = Generator {
        wrap,
        civilization_count: 4,
    };
    let mut tiles: Vec<_> = (0..wrap.tile_count())
        .map(|i| {
            let (x, y) = wrap.position(i);
            let distance = (x + 14) % 24;
            let land = (1..=19).contains(&distance) && (3..21).contains(&y);
            GeneratedTile {
                terrain: if land {
                    Terrain::Grassland
                } else {
                    Terrain::Coast
                },
                base_terrain: if land {
                    TerrainBase::Grassland
                } else {
                    TerrainBase::Coast
                },
                altitude: if land {
                    700 + (20 - distance) * 5
                        + (y - 12).abs() * 18
                        + (distance - 9).abs().min(3) * 12
                } else {
                    699
                },
                river: false,
                river_edges: 0,
                hut: false,
                resource: None,
            }
        })
        .collect();
    let mut lake_world = tiles.clone();
    let lake = wrap.index(21, 12);
    lake_world[lake].terrain = Terrain::Coast;
    lake_world[lake].base_terrain = TerrainBase::Coast;
    lake_world[lake].altitude = 699;
    let mut ground: Vec<_> = lake_world.iter().map(|t| t.terrain).collect();
    let lakes = g.finish_water(&mut ground);
    assert_eq!(lakes, [lake]);
    route(
        &g,
        &mut lake_world,
        &vec![1.; wrap.tile_count()],
        700,
        &lakes,
    );
    validate(wrap, &lake_world).unwrap();
    // A lake may receive a river and release it from another shore,
    // without drawing an edge across the water.
    assert_ne!(lake_world[lake].river_edges, 0);
    assert!((0..tiles.len()).any(|v| {
        let around = banks(wrap, v);
        if !around.contains(&lake) {
            return false;
        }
        // The outlet starts with exactly one land-to-land edge. An
        // incoming channel also has a shoreline arm at its mouth.
        let mut arms = (0..4)
            .filter(|&side| lake_world[around[side]].river_edges & (1 << (2 * side + 1)) != 0);
        let Some(side) = arms.next() else {
            return false;
        };
        arms.next().is_none() && around[side] != lake && around[(side + 1) % 4] != lake
    }));

    route(&g, &mut tiles, &vec![1.; wrap.tile_count()], 700, &[]);
    assert!(validate(wrap, &tiles).unwrap() > 0);
    assert!((3..21).any(|y| tiles[wrap.index(0, y)].river_edges & 0xa0 != 0));
    assert!((0..tiles.len()).any(|v| {
        let [w, n, e, s] = banks(wrap, v);
        [(w, 1), (n, 3), (e, 5), (s, 7)]
            .into_iter()
            .filter(|&(i, d)| tiles[i].river_edges & (1 << d) != 0)
            .count()
            >= 3
    }));
    // Drop the shoreline edge on both sides while retaining the interior.
    let i = tiles
        .iter()
        .position(|t| t.terrain.is_water() && t.river_edges != 0)
        .unwrap();
    let d = tiles[i].river_edges.trailing_zeros() as usize;
    let j = step(wrap, i, d);
    tiles[i].river_edges &= !(1 << d);
    tiles[j].river_edges &= !(1 << ((d + 4) % 8));
    tiles[j].river = tiles[j].river_edges != 0;
    assert_eq!(
        validate(wrap, &tiles),
        Err("channel without a unique outlet")
    );
}
