//! Route directly on the graph drawn by the Civ III river junction sheets.
//! A junction is indexed by the tile WEST of the vertex, as in draw_river.
//! Going NE from one vertex to the next runs along the N tile's SE bank.
//! There is no centerline-to-edge conversion or stitching after routing.

use super::super::{GeneratedTile, Generator, MapWrap};
use super::drainage::Drainage;

fn step(wrap: MapWrap, i: usize, direction: usize) -> usize {
    let (x, y) = wrap.position(i);
    wrap.eight_way_neighbor(x, y, direction)
        .map_or(i, |(x, y)| wrap.index(x, y))
}

/// West, north, east and south tiles around the vertex.
fn banks(wrap: MapWrap, i: usize) -> [usize; 4] {
    [i, step(wrap, i, 1), step(wrap, i, 2), step(wrap, i, 3)]
}

/// NW, NE, SE and SW vertices. Edge k separates banks k and (k+1)%4.
fn vertices(wrap: MapWrap, i: usize) -> [usize; 4] {
    [7, 1, 3, 5].map(|d| step(wrap, i, d))
}

fn connect(wrap: MapWrap, tiles: &mut [GeneratedTile], i: usize, j: usize) -> [usize; 2] {
    let side = vertices(wrap, i).iter().position(|&v| v == j).unwrap();
    let around = banks(wrap, i);
    let a = around[side];
    let b = around[(side + 1) % 4];
    let direction = 2 * side + 1;
    debug_assert_eq!(step(wrap, a, direction), b);
    debug_assert!(!tiles[a].terrain.is_water() || !tiles[b].terrain.is_water());
    tiles[a].river_edges |= 1 << direction;
    tiles[b].river_edges |= 1 << ((direction + 4) % 8);
    for tile in [a, b] {
        tiles[tile].river = !tiles[tile].terrain.is_water();
    }
    [a, b]
}

/// Use the lower of a segment's two banks as its visible valley floor. A
/// conditioned spill can otherwise climb over the raw terrain. Lower one bank
/// of the next segment, keeping the opposing ridge. A tile can border several
/// reaches, so propagate the lowest constraint first, including around bends.
fn incise(tiles: &mut [GeneratedTile], downstream: &[Vec<usize>]) {
    let mut sources: Vec<_> = (0..tiles.len())
        .filter(|&i| !downstream[i].is_empty())
        .collect();
    sources.sort_unstable_by_key(|&i| tiles[i].altitude);
    let mut stack = Vec::new();
    for source in sources {
        let floor = tiles[source].altitude;
        stack.push(source);
        while let Some(i) = stack.pop() {
            for &j in &downstream[i] {
                if tiles[j].altitude > floor {
                    tiles[j].altitude = floor;
                    stack.push(j);
                }
            }
        }
    }
}

/// Give filled depressions a gentle grade. Count distance from the last
/// natural low point, carrying the lowest constraint through confluences.
/// Cap the extra cut at six elevation units and keep every bank above sea
/// level. Shared banks around bends are reconciled by incise afterwards.
fn grade(
    tiles: &mut [GeneratedTile],
    next: &[Option<usize>],
    lower_bank: &[Option<usize>],
    shore: i32,
) {
    let mut incoming = vec![0u8; tiles.len()];
    for &j in next.iter().flatten() {
        incoming[j] += 1;
    }
    let mut pending = Vec::new();
    let mut profile = vec![(i32::MAX, 0usize); tiles.len()];
    for (i, &bank) in lower_bank.iter().enumerate() {
        if let Some(b) = bank {
            profile[i].0 = tiles[b].altitude;
            if incoming[i] == 0 {
                pending.push(i);
            }
        }
    }
    while let Some(i) = pending.pop() {
        let (floor, distance) = profile[i];
        let bank = lower_bank[i].unwrap();
        let target = (floor - (distance / 3).min(6) as i32).max(shore + 1);
        tiles[bank].altitude = tiles[bank].altitude.min(target);
        let j = next[i].unwrap();
        if next[j].is_none() {
            continue;
        }
        let (z, length) = profile[j];
        if floor < z || (floor == z && distance + 1 > length) {
            profile[j] = (floor, distance + 1);
        }
        incoming[j] -= 1;
        if incoming[j] == 0 {
            pending.push(j);
        }
    }
}

/// Two channels entering the same shore vertex occupy adjacent sides
/// of a diamond. Route one around its inland corner so the last reach
/// has one channel feeding the delta. Never cross water or divert a
/// different stream. An occupied corner must already drain to this pair.
fn join_inland(
    wrap: MapWrap,
    mouth: usize,
    exit_side: usize,
    wet: &[bool],
    next: &mut [Option<usize>],
) {
    let neighbors = vertices(wrap, mouth);
    let mut incoming = neighbors.into_iter().filter(|&i| next[i] == Some(mouth));
    let (Some(a), Some(b)) = (incoming.next(), incoming.next()) else {
        return;
    };
    if wet[a] || wet[b] || incoming.next().is_some() {
        return;
    }
    let Some(corner) = vertices(wrap, a)
        .into_iter()
        .find(|&v| v != mouth && vertices(wrap, b).contains(&v))
    else {
        return;
    };
    if wet[corner] {
        return;
    }
    let trunk = match next[corner] {
        Some(j) if j == a || j == b => j,
        Some(_) => return,
        // Continue straight into the selected outlet when possible.
        None => neighbors[(exit_side + 2) % 4],
    };
    let branch = if trunk == a {
        b
    } else if trunk == b {
        a
    } else {
        return;
    };
    next[corner] = Some(trunk);
    next[branch] = Some(corner);
}

pub(super) fn route(
    generator: &Generator,
    tiles: &mut [GeneratedTile],
    runoff: &[f32],
    shore: i32,
    lakes: &[usize],
) {
    let wrap = generator.wrap;
    let mut height = vec![0; tiles.len()];
    let mut rain = vec![0.; tiles.len()];
    let mut lake = vec![false; tiles.len()];
    // Flood through the Coast pass's inland basins from the sea to find
    // their spill points. Keep lake interiors undrawn.
    for &i in lakes {
        lake[i] = true;
    }
    let mut wet = vec![false; tiles.len()];
    for i in 0..tiles.len() {
        let around = banks(wrap, i);
        wet[i] = around.iter().any(|&t| tiles[t].terrain.is_water());
        if wet[i] {
            if around
                .iter()
                .all(|&t| !tiles[t].terrain.is_water() || lake[t])
            {
                height[i] = 1;
            }
        } else {
            // Sum instead of mean preserves shallow slopes on the 0..1000 scale.
            height[i] = around
                .iter()
                .map(|&t| tiles[t].altitude - shore)
                .sum::<i32>()
                .max(1);
            rain[i] = around.iter().map(|&t| runoff[t]).sum::<f32>() * 0.25;
        }
    }
    let mut drainage = Drainage::flood(height, |i| vertices(wrap, i));
    if !lakes.is_empty() {
        drainage.pool_lakes(|i| {
            if !wet[i] {
                return [None; 4];
            }
            // Only cross edges touching a lake tile. Adjacent wet vertices
            // can also belong to different lakes across a narrow isthmus.
            let around = banks(wrap, i);
            let neighbors = vertices(wrap, i);
            std::array::from_fn(|d| {
                (lake[around[d]] || lake[around[(d + 1) % 4]]).then_some(neighbors[d])
            })
        });
    }
    drainage.vary_bends(|i| vertices(wrap, i), &wet);
    let (initial, _) = drainage.accumulate(rain.clone());
    drainage.converge(|i| vertices(wrap, i), &wet, &initial);
    let (flow, rank) = drainage.accumulate(rain);

    // Reserve a distinct, one-ended shoreline segment for each mouth. Give
    // priority to larger catchments if two rivers reach the same narrow bay.
    let spill = |i: usize| wet[i] && !wet[drainage.receiver(i)];
    let mut outlets: Vec<_> = (0..tiles.len())
        .filter(|&i| wet[i] && !spill(i) && flow[i] > 0.)
        .collect();
    outlets.sort_by(|&a, &b| flow[b].total_cmp(&flow[a]));
    let mut active = vec![false; tiles.len()];
    let mut tip = vec![false; tiles.len()];
    // Runoff is measured in normal-climate tile equivalents. Small islands
    // have less contributing area, so scale the catchment cutoff down there.
    let peak = outlets.first().map_or(0., |&i| flow[i]);
    let cutoff = (peak * 0.17).clamp(3.0, 10.0);
    let mut mouths = Vec::new();
    for i in outlets {
        if tip[i]
            || !vertices(wrap, i)
                .into_iter()
                .any(|v| !wet[v] && drainage.receiver(v) == i && flow[v] >= cutoff * 1.25)
        {
            continue;
        }
        let around = banks(wrap, i);
        let exit = vertices(wrap, i)
            .into_iter()
            .enumerate()
            .filter(|&(side, j)| {
                let a = around[side];
                let b = around[(side + 1) % 4];
                !tip[j]
                    && !active[j]
                    && !spill(j)
                    && tiles[a].terrain.is_water() != tiles[b].terrain.is_water()
                    && !generator.is_polar_cap_tile(a)
                    && !generator.is_polar_cap_tile(b)
            })
            // The fan opens on the two banks beyond the tip. Prefer
            // unobstructed water before breaking ties by competing flow.
            .min_by_key(|&(side, j)| {
                let far = banks(wrap, j);
                let land = [far[side], far[(side + 1) % 4]]
                    .into_iter()
                    .filter(|&t| !tiles[t].terrain.is_water())
                    .count();
                (land, flow[j].to_bits(), j)
            });
        if let Some((side, j)) = exit {
            active[i] = true;
            tip[j] = true;
            mouths.push((i, side));
            connect(wrap, tiles, i, j);
        }
    }
    // Expose small streams higher in a catchment. Use original relief,
    // before the flood raises depressions or the rivers cut their beds.
    let channel = |i: usize| {
        flow[i] >= cutoff
            || (rank[i] >= 2 && flow[i] >= cutoff * 0.65)
            || (!wet[i]
                && flow[i] >= cutoff * 0.60
                && banks(wrap, i)
                    .iter()
                    .any(|&b| tiles[b].altitude - shore >= (1000 - shore) / 3))
    };
    let mut next = vec![None; tiles.len()];
    for i in drainage.order() {
        let j = drainage.receiver(i);
        debug_assert!(drainage.level[i] >= drainage.level[j]);
        // Keep significant confluences even when each tributary is small.
        if active[j] && channel(i) && (!wet[i] || spill(i)) {
            active[i] = true;
            next[i] = Some(j);
        }
    }
    for (mouth, side) in mouths {
        join_inland(wrap, mouth, side, &wet, &mut next);
    }

    // A local detour can change the downstream order. Resolve every bank
    // before propagating valley floors through the final channel graph.
    let mut lower_bank = vec![None; tiles.len()];
    let mut reaches = Vec::new();
    for (i, target) in next.iter().copied().enumerate() {
        if let Some(j) = target {
            let [a, b] = connect(wrap, tiles, i, j);
            lower_bank[i] = Some(if tiles[a].altitude < tiles[b].altitude {
                a
            } else {
                b
            });
            reaches.push((a, b, j));
        }
    }
    let mut downstream = vec![Vec::new(); tiles.len()];
    for (a, b, j) in reaches {
        if let Some(lower) = lower_bank[j] {
            downstream[a].push(lower);
            downstream[b].push(lower);
        }
    }
    grade(tiles, &next, &lower_bank, shore);
    incise(tiles, &downstream);
}

#[cfg(test)]
pub(super) mod tests {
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
    pub(in super::super) fn validate(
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
        let lakes = g.finish_water(&mut ground, &mut super::super::MapRng::new(1));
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
}
