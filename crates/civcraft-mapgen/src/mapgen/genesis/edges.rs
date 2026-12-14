//! Shape long exposed biome boundaries after all terrain passes, before
//! resources and starts. Preserve the drainage network and relief.
use super::{
    GeneratedTile, Generator, Terrain, TerrainBase, biomes::local_cover, climate::Weather,
};
use Terrain::*;

fn step(g: &Generator, i: usize, d: usize) -> Option<usize> {
    let (x, y) = g.wrap.position(i);
    g.wrap
        .eight_way_neighbor(x, y, d % 8)
        .map(|(x, y)| g.wrap.index(x, y))
}

// Across a horizontal or vertical line there are two edge-sharing
// neighbors. Along a diagonal there is just one. Ignore corner contacts.
fn flank(g: &Generator, i: usize, side: usize) -> impl Iterator<Item = usize> + '_ {
    let offset = 1 - side % 2;
    [
        Some(side + 8 - offset),
        (offset != 0).then_some(side + offset),
    ]
    .into_iter()
    .flatten()
    .filter_map(move |d| step(g, i, d))
}

fn ground(base: TerrainBase) -> Terrain {
    match base {
        TerrainBase::Plains => Plains,
        TerrainBase::Tundra => Tundra,
        _ => Grassland,
    }
}

// A positive score favors a lobe on the wetter or lower side of the
// boundary. Reject implausible changes even if that leaves a straight run.
fn candidate(
    g: &Generator,
    tiles: &[GeneratedTile],
    weather: &Weather,
    seed: u32,
    i: usize,
    j: usize,
) -> Option<(f32, Terrain)> {
    let a = &tiles[i];
    let b = &tiles[j];
    let rain = weather.rain[i];
    let warmth = weather.temperature[i];
    let slope = a.altitude - b.altitude;
    let moisture = local_cover(g, i, seed ^ 0x45444745) + (rain - 0.7).clamp(-0.5, 0.5)
        - (slope as f32 / 120.).clamp(-0.4, 0.4);
    let same = g
        .neighbors(i)
        .filter(|&k| tiles[k].terrain == a.terrain)
        .count();
    let wooded = matches!(a.terrain, Forest | Jungle);
    if wooded
        && g.neighbors(i)
            .any(|k| matches!(tiles[k].terrain, Mountains | Volcano))
    {
        return None;
    }
    if a.terrain == Marsh && g.neighbors(i).any(|k| tiles[k].terrain.is_water()) {
        return None;
    }
    let result = match (a.terrain, b.terrain) {
        (Forest | Jungle | Marsh, _) if !a.river && same >= 3 => {
            (-moisture, ground(a.base_terrain))
        }
        (Grassland | Plains | Tundra, Forest)
            if warmth > 126 && rain > 0.45 && slope.abs() < 90 =>
        {
            (moisture, Forest)
        }
        (Grassland, Jungle) if warmth > 700 && rain > 1.1 && slope.abs() < 70 => (moisture, Jungle),
        (Grassland, Marsh)
            if warmth > 310
                && rain > 1.15
                && slope.abs() < 15
                && !g.neighbors(i).any(|k| tiles[k].terrain.is_water()) =>
        {
            (moisture, Marsh)
        }
        // Scallop only the inland edge of the polar strip. A forest
        // on its cold side must keep its tundra base and pine artwork.
        (Tundra, Grassland | Plains | Forest)
            if !a.river
                && b.base_terrain != TerrainBase::Tundra
                && warmth >= 80
                && slope.abs() < 50
                && !g.neighbors(i).any(|k| tiles[k].terrain.is_water()) =>
        {
            (moisture, if rain > 0.72 { Grassland } else { Plains })
        }
        (Grassland, Plains | Desert) if !a.river && rain < 0.95 => (-moisture, Plains),
        (Plains, Grassland) if rain > 0.38 || a.river => (moisture, Grassland),
        (Desert, Plains | Grassland) if rain > 0.32 => (moisture, Plains),
        (Plains, Desert) if !a.river && rain < 0.55 && warmth > 360 => (-moisture, Desert),
        _ => return None,
    };
    Some(result)
}

pub(super) fn refine(g: &Generator, tiles: &mut [GeneratedTile], weather: &Weather, seed: u32) {
    let mut run = Vec::new();
    let mut changed = vec![false; tiles.len()];
    for i in 0..tiles.len() {
        let kind = tiles[i].terrain;
        if !matches!(
            kind,
            Forest | Jungle | Marsh | Grassland | Plains | Desert | Tundra
        ) {
            continue;
        }
        for axis in 0..4 {
            if step(g, i, axis).is_none_or(|j| tiles[j].terrain != kind) {
                continue;
            }
            for side in [axis + 2, axis + 6] {
                let edge = |j: usize| {
                    tiles[j].terrain == kind && flank(g, j, side).all(|k| tiles[k].terrain != kind)
                };
                if !edge(i) || step(g, i, axis + 4).is_some_and(edge) {
                    continue;
                }
                run.clear();
                let mut pos = Some(i);
                while let Some(j) = pos.filter(|&j| edge(j)) {
                    run.push(j);
                    pos = step(g, j, axis).filter(|&k| k != i);
                }
                let mut start = 0;
                while run.len() - start >= 5 {
                    // Vary the break point within the next few tiles, without
                    // aligning successive clearings to a fixed stride.
                    let stop = (start + 5).min(run.len() - 1);
                    let mut best: Option<(f32, usize, usize, Terrain)> = None;
                    for (k, &j) in run.iter().enumerate().take(stop).skip(start + 1) {
                        if tiles[j].terrain != kind
                            || flank(g, j, side).any(|z| tiles[z].terrain == kind)
                        {
                            continue;
                        }
                        for other in flank(g, j, side) {
                            for (from, to) in [(j, other), (other, j)] {
                                if changed[from] {
                                    continue;
                                }
                                let Some((score, next)) =
                                    candidate(g, tiles, weather, seed, from, to)
                                else {
                                    continue;
                                };
                                if from == other && next != kind {
                                    continue;
                                }
                                let score = score - 0.22 * ((k - start) as f32 - 2.5).abs();
                                if best.is_none_or(|(prev, ..)| score > prev) {
                                    best = Some((score, k, from, next));
                                }
                            }
                        }
                    }
                    let Some((_, k, j, next)) = best else {
                        start += 1;
                        continue;
                    };
                    // Broaden favorable changes along the same slope.
                    // Don't disturb headlands, river banks or thin stands.
                    let mut patch = [Some(j), None, None];
                    for (slot, dir) in patch[1..].iter_mut().zip([axis, axis + 4]) {
                        let Some(n) = step(g, j, dir) else { continue };
                        if changed[n] || tiles[n].terrain != tiles[j].terrain {
                            continue;
                        }
                        let suitable =
                            flank(g, n, if run[k] == j { side } else { side + 4 }).any(|other| {
                                tiles[other].terrain != tiles[n].terrain
                                    && candidate(g, tiles, weather, seed, n, other)
                                        .is_some_and(|(score, t)| t == next && score > 0.10)
                            });
                        if suitable {
                            *slot = Some(n);
                        }
                    }
                    for j in patch.into_iter().flatten() {
                        let t = &mut tiles[j];
                        t.terrain = next;
                        t.base_terrain = match next {
                            Forest => t.base_terrain,
                            Plains => TerrainBase::Plains,
                            Tundra => TerrainBase::Tundra,
                            Desert => TerrainBase::Desert,
                            _ => TerrainBase::Grassland,
                        };
                        changed[j] = true;
                    }
                    start = k + 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MapSize;

    #[test]
    fn long_boundary_is_broken_across_wrap_but_rivers_and_relief_survive() {
        let g = Generator {
            wrap: MapSize::Tiny.topology().unwrap(),
            civilization_count: 4,
        };
        let n = g.wrap.tile_count();
        let weather = Weather {
            temperature: vec![600; n],
            rain: vec![0.8; n],
            polar: vec![false; n],
        };
        let mut tiles = vec![
            GeneratedTile {
                terrain: Plains,
                base_terrain: TerrainBase::Plains,
                altitude: 200,
                river: false,
                river_edges: 0,
                hut: false,
                resource: None
            };
            n
        ];
        let at = |x: i32, y| g.wrap.index(x.rem_euclid(g.wrap.width()), y);
        for x in -5..5 {
            for y in 20..24 {
                tiles[at(x, y)].terrain = Forest;
            }
        }
        tiles[at(0, 20)].river = true;
        tiles[at(0, 19)].terrain = Mountains;
        tiles[at(-1, 19)].terrain = FloodPlains;
        tiles[at(-1, 19)].base_terrain = TerrainBase::Desert;
        tiles[at(-1, 19)].river = true;
        refine(&g, &mut tiles, &weather, 81);
        assert_eq!(tiles[at(0, 20)].terrain, Forest);
        assert_eq!(tiles[at(0, 19)].terrain, Mountains);
        assert_eq!(tiles[at(-1, 19)].terrain, FloodPlains);
        assert!(
            (-5..5)
                .any(|x| tiles[at(x, 20)].terrain != Forest || tiles[at(x, 19)].terrain == Forest)
        );
    }

    #[test]
    fn a_short_woodland_is_left_alone() {
        let g = Generator {
            wrap: MapSize::Tiny.topology().unwrap(),
            civilization_count: 4,
        };
        let n = g.wrap.tile_count();
        let weather = Weather {
            temperature: vec![600; n],
            rain: vec![0.75; n],
            polar: vec![false; n],
        };
        let mut tiles = vec![
            GeneratedTile {
                terrain: Grassland,
                base_terrain: TerrainBase::Grassland,
                altitude: 200,
                river: false,
                river_edges: 0,
                hut: false,
                resource: None
            };
            n
        ];
        for x in 8..12 {
            tiles[g.wrap.index(x, 20)].terrain = Forest;
        }
        let before: Vec<_> = tiles.iter().map(|t| t.terrain).collect();
        refine(&g, &mut tiles, &weather, 123);
        assert!(tiles.iter().map(|t| t.terrain).eq(before));
    }
}
