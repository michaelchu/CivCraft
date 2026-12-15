//! Shape upland interiors before biome edges, then finish their visible slopes.
use super::{
    GeneratedTile, Generator, Terrain, TerrainBase, WorldSettings,
    biomes::{MIN_RELIEF_WARMTH, local_cover, relief_edges},
    climate::Weather,
    compact_scale,
    mountains::{self, peak},
};

pub(super) fn open_ranges(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
    settings: WorldSettings,
) {
    mountains::refine(g, tiles);
    super::biomes::open_valleys(g, tiles, weather, seed);
    thin_foothills(g, tiles, weather, seed);
    if compact_scale(g) > 0. {
        open_uplands(g, tiles, weather, settings);
    }
    settle_outlying_hills(g, tiles, weather);
}

pub(super) fn finish_slopes(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
    settings: WorldSettings,
) {
    mountains::vary_ridges(g, tiles, seed);
    if compact_scale(g) > 0. {
        link_summits(g, tiles);
        scarce_foothills(g, tiles, weather);
    }
    blend_foothills(g, tiles, weather, seed, settings);
    // Finalize transitions only after every relief edit has been applied.
    super::biomes::smooth_lowlands(g, tiles);
}

fn shoulder(tile: &GeneratedTile, warmth: i32) -> bool {
    !tile.river
        && warmth >= MIN_RELIEF_WARMTH
        && matches!(
            tile.terrain,
            Terrain::Grassland | Terrain::Plains | Terrain::Desert
        )
}

// Broad hill belts can still ring a range even when a few valleys cross it.
// Keep isolated hills and local crests. Use the same snapshot on both sides
// of the map seam so clearing one slope cannot bias the opposite slope.
pub(super) fn thin_foothills(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
) {
    // Match the four shared edges used by the relief and woodland atlases.
    // Corner contacts do not visually connect the two sprites.
    let edges = |i| relief_edges(g, i);
    let peak = |j: usize| peak(tiles[j].terrain);
    let mut keep = vec![false; tiles.len()];
    let mut shoulders = Vec::new();
    for i in (0..tiles.len()).filter(|&i| peak(i)) {
        // Keep the high shoulder at a ridge tip and two around an isolated
        // summit. Where possible use the same hill to link nearby peaks.
        let connected = edges(i).filter(|&j| peak(j)).count();
        let mut slopes: Vec<_> = edges(i)
            .filter(|&j| tiles[j].terrain == Terrain::Hills)
            .collect();
        slopes.sort_unstable_by_key(|&j| {
            std::cmp::Reverse((edges(j).filter(|&k| peak(k)).count(), tiles[j].altitude, j))
        });
        for (n, &j) in slopes.iter().enumerate() {
            if n + connected < 2 || edges(j).filter(|&k| peak(k)).count() >= 2 {
                keep[j] = true;
            }
        }
        if connected == 0
            && slopes.is_empty()
            && !edges(i).any(|j| matches!(tiles[j].terrain, Terrain::Forest | Terrain::Jungle))
        {
            // A bare summit can borrow one high shoulder from nearby open
            // ground. Leave floodplains, polar land and river passes alone.
            let candidate = edges(i)
                .filter(|&j| shoulder(&tiles[j], weather.temperature[j]))
                .max_by_key(|&j| (edges(j).filter(|&k| peak(k)).count(), tiles[j].altitude));
            if let Some(j) = candidate {
                shoulders.push(j);
            }
        }
    }
    let mut openings = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if t.terrain != Terrain::Hills || keep[i] {
            continue;
        }
        let mut hills = 0;
        let mut higher = 0;
        for j in g.neighbors(i) {
            hills += i32::from(tiles[j].terrain == Terrain::Hills);
            higher += i32::from(tiles[j].altitude > t.altitude);
        }
        if hills < 2 || higher < 2 {
            continue;
        }
        let mut range = false;
        let mut belt = 0;
        for j in g.within(i, 2) {
            match tiles[j].terrain {
                Terrain::Mountains | Terrain::Volcano => range = true,
                Terrain::Hills => belt += 1,
                _ => {}
            }
        }
        // Follow a thick belt a little farther through connected hills.
        // Otherwise the first two rows can open around a solid plateau.
        if !range && hills >= 5 && belt >= 10 {
            range = g.neighbors(i).any(|j| {
                tiles[j].terrain == Terrain::Hills
                    && g.neighbors(j).any(|k| {
                        tiles[k].terrain == Terrain::Hills
                            && g.within(k, 2).any(|m| {
                                matches!(tiles[m].terrain, Terrain::Mountains | Terrain::Volcano)
                            })
                    })
            });
        }
        if !range || belt < 7 {
            continue;
        }
        let pressure =
            0.08 * (hills - 4) as f32 + 0.07 * (higher - 4) as f32 + 0.035 * (belt - 10) as f32;
        if local_cover(g, i, seed ^ 0x48494c4c) < pressure - 0.16 {
            openings.push(i);
        }
    }
    for i in shoulders {
        tiles[i].terrain =
            if tiles[i].base_terrain == TerrainBase::Grassland && weather.rain[i] > 1.0 {
                Terrain::Forest
            } else {
                Terrain::Hills
            };
    }
    for i in openings {
        let t = &mut tiles[i];
        t.terrain = match t.base_terrain {
            TerrainBase::Grassland if weather.rain[i] > 0.94 && local_cover(g, i, seed) > -0.12 => {
                Terrain::Forest
            }
            _ => exposed_ground(t, weather.rain[i]),
        };
    }
}

// Keep late cosmetic shoulders under the same local limit as valley
// carving. Changing a hill to a summit does not consume this allowance.
fn local_limit(settings: WorldSettings) -> usize {
    29 - 2 * usize::from(settings.age.billions())
}

fn density(g: &Generator, tiles: &[GeneratedTile], i: usize) -> usize {
    g.within(i, 3)
        .filter(|&j| matches!(tiles[j].terrain, Terrain::Hills | Terrain::Mountains))
        .count()
}

// Open broad mountain shoulders into existing valleys. Use
// actual land components so an open island can't hide a crowded mainland.
pub(super) fn open_uplands(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    settings: WorldSettings,
) {
    use Terrain::{Hills, Mountains};
    let high = |terrain| matches!(terrain, Mountains | Hills);
    // Leave more room for rugged terrain in younger worlds. Both limits are
    // soft: a narrow crest or the last shoulder of a peak can exceed them.
    let age = usize::from(settings.age.billions());
    let local = local_limit(settings);
    let percent = 39 - 4 * age;
    for land in g.connected_regions(|i| !tiles[i].terrain.is_water()) {
        if land.len() < 100 {
            continue;
        }
        let mut candidates = Vec::new();
        let mut rugged = 0;
        for &i in &land {
            let t = &tiles[i];
            if !high(t.terrain) {
                continue;
            }
            rugged += 1;
            let count = density(g, tiles, i);
            if count < 14 {
                continue;
            }
            let above = g
                .neighbors(i)
                .filter(|&j| tiles[j].altitude > t.altitude)
                .count();
            // Retain summits and thin ridges. Prefer lower saddles, river
            // banks and secondary hills where several folds overlap.
            if t.terrain == Mountains
                && (above == 0 || g.neighbors(i).filter(|&j| peak(tiles[j].terrain)).count() < 3)
            {
                continue;
            }
            // A saddle between two open banks joins both sides in one cut.
            let (x, y) = g.wrap.position(i);
            let bank = |d| {
                g.wrap.eight_way_neighbor(x, y, d).is_some_and(|(a, b)| {
                    let terrain = tiles[g.wrap.index(a, b)].terrain;
                    !terrain.is_water() && !high(terrain) && !peak(terrain)
                })
            };
            let saddle = [1, 3].into_iter().any(|d| bank(d) && bank(d + 4));
            let score = t.altitude
                - 10 * count as i32
                - 12 * above as i32
                - 100 * i32::from(t.river)
                - 45 * i32::from(saddle);
            candidates.push((score, i));
        }
        candidates.sort_unstable();
        for (_, i) in candidates {
            let count = density(g, tiles, i);
            if count <= local && (count < 14 || rugged * 100 <= percent * land.len()) {
                continue;
            }
            // Extend an existing lowland, or open an incised river channel.
            if !tiles[i].river
                && !relief_edges(g, i).any(|j| {
                    !tiles[j].terrain.is_water()
                        && !high(tiles[j].terrain)
                        && !peak(tiles[j].terrain)
                })
            {
                continue;
            }
            // Retain the shoulder that joins two peaks along shared edges.
            if tiles[i].terrain == Hills
                && !tiles[i].river
                && relief_edges(g, i)
                    .filter(|&j| peak(tiles[j].terrain))
                    .count()
                    >= 2
            {
                continue;
            }
            // Do not leave a neighboring summit without its last companion.
            if g.neighbors(i).any(|j| {
                peak(tiles[j].terrain)
                    && !g.neighbors(j).any(|k| {
                        k != i
                            && (peak(tiles[k].terrain)
                                || (tiles[i].terrain == Hills && tiles[k].terrain == Hills))
                    })
            }) {
                continue;
            }
            let t = &mut tiles[i];
            t.terrain = exposed_ground(t, weather.rain[i]);
            rugged -= 1;
        }
    }
}

// A high shoulder between two summits can carry the crest across one tile.
// Only use existing hills so this never consumes lowland or closes a river pass.
pub(super) fn link_summits(g: &Generator, tiles: &mut [GeneratedTile]) {
    use Terrain::{Hills, Mountains};
    for i in 0..tiles.len() {
        if tiles[i].terrain != Mountains || g.neighbors(i).any(|j| peak(tiles[j].terrain)) {
            continue;
        }
        let link = relief_edges(g, i)
            .filter(|&j| {
                tiles[j].terrain == Hills
                    && !tiles[j].river
                    && tiles[j].altitude >= tiles[i].altitude
                    && relief_edges(g, j).any(|k| k != i && peak(tiles[k].terrain))
            })
            .max_by_key(|&j| tiles[j].altitude);
        if let Some(j) = link {
            tiles[j].terrain = Mountains;
        }
    }
}

// On very flat islands iron, aluminum, saltpeter and coal can compete for
// the same two tiles. Retain separated high shoulders before placing deposits.
pub(super) fn scarce_foothills(g: &Generator, tiles: &mut [GeneratedTile], weather: &Weather) {
    use Terrain::{Grassland, Hills, Mountains, Plains};
    let mut sites = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if t.terrain == Hills && sites.iter().all(|&j| g.distance(i, j) > 1) {
            sites.push(i);
            if sites.len() == 4 {
                return;
            }
        }
    }
    // A completely eroded world has no slope from which to grow a
    // foothill. Start at the highest warm, connected shoulder pair.
    if sites.is_empty() && !tiles.iter().any(|t| t.terrain == Mountains) {
        let eligible = |i: usize| shoulder(&tiles[i], weather.temperature[i]);
        let pair = (0..tiles.len())
            .filter(|&i| eligible(i))
            .flat_map(|i| {
                relief_edges(g, i)
                    .filter(|&j| eligible(j))
                    .map(move |j| (i, j))
            })
            .max_by_key(|&(i, j)| tiles[i].altitude + tiles[j].altitude);
        if let Some((i, j)) = pair {
            tiles[i].terrain = Hills;
            tiles[j].terrain = Hills;
            sites.push(i);
        }
    }
    while sites.len() < 4 {
        let best = (0..tiles.len())
            .filter(|&i| {
                matches!(tiles[i].terrain, Grassland | Plains)
                    && shoulder(&tiles[i], weather.temperature[i])
                    && sites.iter().all(|&j| g.distance(i, j) > 1)
                    && g.within(i, 2)
                        .any(|j| matches!(tiles[j].terrain, Mountains | Hills))
            })
            .max_by_key(|&i| {
                (
                    relief_edges(g, i).any(|j| tiles[j].terrain == Mountains),
                    tiles[i].altitude,
                )
            });
        let Some(i) = best else {
            break;
        };
        tiles[i].terrain = Hills;
        sites.push(i);
    }
}

fn exposed_ground(t: &mut GeneratedTile, rain: f32) -> Terrain {
    match t.base_terrain {
        TerrainBase::Grassland => Terrain::Grassland,
        TerrainBase::Desert if t.river => Terrain::FloodPlains,
        TerrainBase::Desert if rain >= 0.40 => {
            t.base_terrain = TerrainBase::Plains;
            Terrain::Plains
        }
        TerrainBase::Desert => Terrain::Desert,
        _ => Terrain::Plains,
    }
}

// Retain the foot of each range and follow its slopes for two more
// shared edges. Corner-only contacts do not join hills in the renderer.
pub(super) fn settle_outlying_hills(g: &Generator, tiles: &mut [GeneratedTile], weather: &Weather) {
    let mut keep = vec![false; tiles.len()];
    let mut queue = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if t.terrain == Terrain::Hills
            && g.neighbors(i)
                .any(|j| matches!(tiles[j].terrain, Terrain::Mountains | Terrain::Volcano))
        {
            keep[i] = true;
            queue.push(i);
        }
    }
    let mut start = 0;
    for _ in 0..2 {
        let end = queue.len();
        for k in start..end {
            for j in relief_edges(g, queue[k]) {
                if !keep[j] && tiles[j].terrain == Terrain::Hills {
                    keep[j] = true;
                    queue.push(j);
                }
            }
        }
        start = end;
    }

    // Away from peaks, allow a short independent ridge only when it
    // rises above adjoining land. Ignore the drop to the sea floor.
    let mut seen = keep;
    for i in 0..tiles.len() {
        if seen[i] || tiles[i].terrain != Terrain::Hills {
            continue;
        }
        queue.clear();
        queue.push(i);
        seen[i] = true;
        let mut cursor = 0;
        let mut prominent = false;
        while cursor < queue.len() {
            let j = queue[cursor];
            cursor += 1;
            for k in relief_edges(g, j) {
                if tiles[k].terrain == Terrain::Hills {
                    if !seen[k] {
                        seen[k] = true;
                        queue.push(k);
                    }
                } else if !tiles[k].terrain.is_water()
                    && tiles[j].altitude - tiles[k].altitude >= 75
                {
                    prominent = true;
                }
            }
        }
        if prominent && (3..=8).contains(&queue.len()) {
            continue;
        }
        for &j in &queue {
            let t = &mut tiles[j];
            t.terrain = exposed_ground(t, weather.rain[j]);
        }
    }
}

// Final slope treatment, before terrain-dependent resources and starts.
// Prefer a single high shoulder facing open country over a ring of hills.
pub(super) fn blend_foothills(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
    settings: WorldSettings,
) {
    use Terrain::*;
    let edges = |i| relief_edges(g, i);
    let relief = |t| peak(t) || t == Hills;
    let mut shoulders = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if !peak(t.terrain) || edges(i).any(|j| tiles[j].terrain == Hills) {
            continue;
        }
        let high = edges(i)
            .filter(|&j| {
                let slope = &tiles[j];
                slope.terrain == Plains
                    && shoulder(slope, weather.temperature[j])
                    && slope.altitude < t.altitude
                    && !edges(j).any(|k| tiles[k].terrain == Hills)
                    && edges(j).any(|k| {
                        tiles[k].terrain == Plains
                            && tiles[k].altitude < slope.altitude
                            && edges(k).any(|l| tiles[l].terrain == Plains && l != j)
                    })
            })
            .max_by_key(|&j| tiles[j].altitude);
        if let Some(j) = high {
            shoulders.push(j);
        }
    }
    shoulders.sort_unstable_by_key(|&i| std::cmp::Reverse((tiles[i].altitude, i)));
    for i in shoulders {
        if !g.neighbors(i).any(|j| tiles[j].terrain == Hills)
            && (compact_scale(g) == 0. || density(g, tiles, i) < local_limit(settings))
        {
            tiles[i].terrain = Hills;
        }
    }

    // A meadow follows the slope into the valley. Keep dry margins near
    // sand and let moisture extend the meadow beyond the first edge.
    let mut grass = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if t.terrain != Plains {
            continue;
        }
        let adjacent = edges(i).any(|j| relief(tiles[j].terrain));
        if !adjacent && !g.neighbors(i).any(|j| relief(tiles[j].terrain)) {
            continue;
        }
        let dry = edges(i).any(|j| matches!(tiles[j].terrain, Desert | FloodPlains));
        let moisture = weather.rain[i] + 0.18 * local_cover(g, i, seed ^ 0x736c6f70);
        if adjacent && (!dry || t.river || moisture > 0.62)
            || !dry && moisture > 0.78 && edges(i).any(|j| tiles[j].terrain == Grassland)
        {
            grass.push(i);
        }
    }
    for i in grass {
        super::biomes::set_lowland(&mut tiles[i], Grassland);
    }
    for tile in tiles {
        if relief(tile.terrain)
            && matches!(tile.base_terrain, TerrainBase::Plains | TerrainBase::Desert)
        {
            tile.base_terrain = TerrainBase::Grassland;
        }
    }
}
