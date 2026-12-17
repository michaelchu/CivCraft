//! Clear overcrowded interiors and shape gradual lowland transitions.
use super::{GeneratedTile, Generator, Terrain, TerrainBase, Weather, local_cover, set_lowland};
use crate::mapgen::grid::relief_edges;
// Find broad interiors across biome boundaries. A mixed belt of hills,
// jungle and forest can leave just as little farmland as a solid range.
pub(in crate::mapgen::genesis) fn open_valleys(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
) {
    let difficult = |t: Terrain| {
        !t.is_water()
            && !matches!(
                t,
                Terrain::Grassland
                    | Terrain::GrasslandShield
                    | Terrain::Plains
                    | Terrain::FloodPlains
            )
    };
    let mut interior: Vec<_> = tiles.iter().map(|t| difficult(t.terrain)).collect();
    // Erode from water and open ground. After two steps, each surviving
    // center has a full 25-tile neighborhood with no open land.
    for _ in 0..2 {
        interior = interior
            .iter()
            .enumerate()
            .map(|(i, &inside)| inside && g.neighbors(i).all(|j| interior[j]))
            .collect();
    }
    let mut centers: Vec<_> = interior
        .iter()
        .enumerate()
        .filter_map(|(i, &inside)| inside.then_some(i))
        .collect();
    centers.sort_by_cached_key(|&i| {
        let depth = g.neighbors(i).filter(|&j| interior[j]).count();
        (
            std::cmp::Reverse(depth),
            tiles[i].altitude,
            (local_cover(g, i, seed) * 1000.) as i32,
            i,
        )
    });
    for i in centers {
        if g.within(i, 2).any(|j| !difficult(tiles[j].terrain)) {
            continue;
        }
        // Prefer valley floors and wetter shoulders. Leave summits, polar
        // cores, river vegetation and the driest deserts alone.
        let mut options = Vec::new();
        for j in g.within(i, 2) {
            let t = &tiles[j];
            if !matches!(
                t.terrain,
                Terrain::Forest
                    | Terrain::Jungle
                    | Terrain::Marsh
                    | Terrain::Hills
                    | Terrain::Desert
                    | Terrain::Tundra
            ) || (t.river && t.terrain != Terrain::Hills)
                || (t.base_terrain == TerrainBase::Tundra && weather.temperature[j] < 220)
                || (t.base_terrain == TerrainBase::Desert && weather.rain[j] < 0.40)
                || (t.terrain == Terrain::Hills
                    && g.neighbors(j)
                        .filter(|&k| tiles[k].altitude > t.altitude)
                        .count()
                        < 2)
            {
                continue;
            }
            let score = t.altitude
                + (60. * local_cover(g, j, seed ^ 0x56414c45) - 30. * weather.rain[j]) as i32;
            options.push((score, j));
        }
        // Start near the center, then follow low ground beyond the
        // immediate neighborhood. On the staggered grid, tiles one row
        // apart share an edge, the other neighbors touch only at corners.
        options.sort_unstable();
        let Some(&(floor, first)) = options.iter().find(|&&(_, j)| g.distance(i, j) <= 1) else {
            continue;
        };
        let limit = (6.5 - 4. * local_cover(g, first, seed)).clamp(3., 10.) as usize;
        let mut patch = vec![first];
        while patch.len() < limit {
            let next = options
                .iter()
                .take_while(|&&(score, _)| score <= floor + 100)
                .map(|&(_, j)| j)
                .find(|&j| {
                    !patch.contains(&j)
                        && patch.iter().any(|&k| {
                            (g.wrap.position(j).1 - g.wrap.position(k).1).abs() == 1
                                && g.distance(j, k) == 1
                        })
                });
            let Some(j) = next else { break };
            patch.push(j);
        }
        if patch.len() < 3 {
            continue;
        }
        for j in patch {
            let t = &mut tiles[j];
            let next = if t.base_terrain == TerrainBase::Grassland {
                Terrain::Grassland
            } else {
                Terrain::Plains
            };
            set_lowland(t, next);
        }
    }
}

// Only vary broad plains. Work from a snapshot so a new meadow cannot
// propagate along a scan line or change the shape of the next one.
pub(in crate::mapgen::genesis) fn vary_plains(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
) {
    let compact = super::compact_scale(g) > 0.;
    let mut edits = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if t.terrain != Terrain::Plains {
            continue;
        }
        let rain = weather.rain[i];
        let cover = local_cover(g, i, seed ^ 0x4d454144);
        let plains = g
            .neighbors(i)
            .filter(|&j| tiles[j].terrain == Terrain::Plains)
            .count();
        // Keep the ordinary meadow boundary. Only open additional patches
        // deep inside dry country, where the full two-step ring and all
        // tiles inside it have dry soil. Leave compact islands alone.
        let moisture = rain.min(0.8) + 0.34 * cover;
        let meadow = plains >= 5
            && rain > 0.41
            && (moisture > 0.87
                || (!compact
                    && moisture > 0.68
                    && g.within(i, 2).all(|j| {
                        matches!(
                            tiles[j].base_terrain,
                            TerrainBase::Plains | TerrainBase::Desert
                        )
                    })));
        // A channel can sustain grass in a dry region. Let it spread onto
        // low banks, with gaps on high ground and in the driest reaches.
        let bank = g
            .neighbors(i)
            .any(|j| tiles[j].river && tiles[j].altitude.abs_diff(t.altitude) < 35);
        let valley = plains >= 4
            && (t.river || bank)
            && rain.min(0.80) + 0.21 * cover + if t.river { 0.18 } else { 0.05 } > 0.77;
        // Let small stands follow moist plains and existing woodland.
        // A new grove needs a second suitable tile sharing a visible edge.
        let grove = |j: usize| {
            tiles[j].terrain == Terrain::Plains
                && weather.temperature[j] > 126
                && weather.rain[j] > 0.48
                && weather.rain[j].min(0.82) + 0.38 * local_cover(g, j, seed ^ 0x434f5053) > 0.97
        };
        if grove(i) && relief_edges(g, i).any(|j| tiles[j].terrain == Terrain::Forest || grove(j)) {
            edits.push((i, Terrain::Forest));
        } else if meadow || valley {
            edits.push((i, Terrain::Grassland));
        }
    }
    for (i, terrain) in edits {
        set_lowland(&mut tiles[i], terrain);
    }
    blend_plains_edges(g, tiles, weather, seed);
}

// Prefer intermediate soil between dry sand and meadow. Use shared edges
// for isolated tips, and don't smooth across a cliff or into a floodplain.
pub(super) fn blend_plains_edges(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
) {
    let mut changes = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if !matches!(
            t.terrain,
            Terrain::Plains | Terrain::Grassland | Terrain::Desert
        ) {
            continue;
        }
        let mut grass = 0;
        let mut plains = 0;
        let mut sand = 0;
        for j in relief_edges(g, i) {
            if t.altitude.abs_diff(tiles[j].altitude) > 55 {
                continue;
            }
            match tiles[j].terrain {
                Terrain::Plains => plains += 1,
                Terrain::Grassland => grass += 1,
                Terrain::Desert => sand += 1,
                _ => {}
            }
        }
        let rain = weather.rain[i];
        let cover = local_cover(g, i, seed ^ 0x534f494c);
        // Uneven banks avoid drawing a uniform strip down every dry river.
        let low_bank = || {
            relief_edges(g, i)
                .any(|j| tiles[j].river && t.altitude.abs_diff(tiles[j].altitude) < 24)
        };
        let next = match t.terrain {
            Terrain::Desert
                if !t.river && grass > 0 && (grass + plains >= 2 || rain + 0.18 * cover > 0.50) =>
            {
                Terrain::Plains
            }
            Terrain::Grassland if !t.river && grass == 0 && plains + sand >= 3 && rain < 0.8 => {
                Terrain::Plains
            }
            Terrain::Plains if grass == 3 && plains == 1 && rain + cover * 0.15 > 0.60 => {
                Terrain::Grassland
            }
            // On dry plateaus keep meadow strips close to the channel.
            Terrain::Plains
                if plains >= 2
                    && (t.river || low_bank())
                    && rain.min(0.73) + 0.32 * cover > if t.river { 0.53 } else { 0.69 } =>
            {
                Terrain::Grassland
            }
            _ => continue,
        };
        // Leave breaks in large meadows. Filling their last plains tips
        // trades one continuous biome for another.
        if next == Terrain::Grassland
            && g.neighbors(i)
                .filter(|&j| tiles[j].terrain == Terrain::Grassland)
                .count()
                >= 4
        {
            continue;
        }
        changes.push((i, next));
    }
    for (i, next) in changes {
        set_lowland(&mut tiles[i], next);
    }
}

// Work from the finished soil under features as well as open ground.
// Keep a plains strip where it separates sand from meadow. A tip surrounded
// by just one of those soils is a blotch instead. Read a snapshot per pass
// so the result does not depend on scan order or the horizontal seam.
pub(in crate::mapgen::genesis) fn smooth_lowlands(g: &Generator, tiles: &mut [GeneratedTile]) {
    use Terrain::*;
    let mut changes = Vec::new();
    // First bridge grass and sand, then trim up to two tiles from the
    // ends of unsupported plains spurs without eroding broader regions.
    for pass in 0..3 {
        let bridge = pass == 0;
        for (i, t) in tiles.iter().enumerate() {
            if !matches!(
                (bridge, t.terrain),
                (true, Grassland | Desert) | (false, Plains)
            ) {
                continue;
            }
            let (mut grass, mut plains, mut sand) = (0, 0, 0);
            for j in relief_edges(g, i) {
                match tiles[j].base_terrain {
                    TerrainBase::Grassland => grass += 1,
                    TerrainBase::Plains => plains += 1,
                    TerrainBase::Desert => sand += 1,
                    _ => {}
                }
            }
            let next = match t.terrain {
                Desert if grass > 0 && !t.river && (plains > 0 || grass >= 2) => Plains,
                // Where the dry side is a protected floodplain, extend
                // existing plains from the grass side. Spare green slopes.
                Grassland
                    if sand > 0
                        && plains > 0
                        && !t.river
                        && !relief_edges(g, i)
                            .any(|j| super::super::relief::is_upland(tiles[j].terrain))
                        && !relief_edges(g, i).any(|j| tiles[j].terrain == Desert) =>
                {
                    Plains
                }
                Plains if sand == 0 && (grass >= 3 || plains == 0 && grass >= 2) => Grassland,
                Plains if grass == 0 && !t.river && (sand >= 3 || plains == 0 && sand >= 2) => {
                    Desert
                }
                _ => continue,
            };
            changes.push((i, next));
        }
        for (i, next) in changes.drain(..) {
            set_lowland(&mut tiles[i], next);
        }
    }
}
