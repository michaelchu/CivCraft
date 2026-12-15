//! Translate continuous fields to the native ground and overlay catalog.
//! Geographic lakes are Coast. Ice is a client decoration, never a terrain.

use super::super::{GeneratedTile, Generator, MapRng, Terrain, TerrainBase, WorldSettings};
use super::climate::Weather;
use super::geology::Rock;
use super::rivers;

const HILL: f32 = 0.29;
const MOUNTAIN: f32 = 0.49;

/// Maximum downhill step and local relief. Opposing slopes distinguish a
/// crest from a hillside. The mean drop (topographic position index) lowers
/// hollows, with a further allowance for channels below an adjacent ridge.
fn relief(z: f32, drop: [f32; 8], river: bool) -> (f32, f32) {
    let steepest = drop.into_iter().fold(0.0, f32::max);
    let crest = (0..4).map(|d| drop[d].min(drop[d + 4])).fold(0.0, f32::max);
    let position = drop.iter().sum::<f32>() / 8.0;
    let valley = river && drop.iter().any(|&d| d < 0.0);
    // Absolute height alone can create a hilly plateau. A mountain must
    // also rise above its surroundings, leaving passes through high country.
    let score = (0.72 * z).min(0.34) + 0.64 * steepest + 0.8 * crest + 0.55 * position
        - if valley { 0.06 } else { 0.0 };
    (steepest, score)
}

/// Local soil moisture varies over a few tiles. Blend nearby rainfall on
/// similar slopes without treating the sea as a dry neighbor or modifying runoff.
fn soil_moisture(g: &Generator, i: usize, seed: u32, elevation: &[f32], rain: &[f32]) -> f32 {
    let mut sum = 0.;
    let mut weight = 0.;
    for j in g.neighbors(i).filter(|&j| elevation[j] > 0.) {
        let w = (1. - 5. * (elevation[j] - elevation[i]).abs()).max(0.);
        sum += w * (rain[j] - rain[i]);
        weight += w;
    }
    let (x, y) = g.wrap.position(i);
    let width = g.wrap.width() as f32;
    let longitude = (x as f32 + 0.5 * (y % 2) as f32) / width;
    let latitude = y as f32 * 0.5 / width;
    let soil = super::geology::noise(
        seed ^ 0x534f494c,
        longitude,
        latitude,
        ((g.wrap.width() * 2) / 3).max(1),
    );
    let drainage = super::geology::noise(seed ^ 0x57415452, longitude, latitude, g.wrap.width());
    rain[i] + sum / (weight + 24.) + 0.11 * soil + 0.075 * drainage
}

/// Spread bank moisture through shallow valley floors. Two synchronous
/// steps keep the result independent of traversal order. Use the strongest
/// source so confluences do not receive an additive moisture spike.
fn valley_moisture(
    g: &Generator,
    tiles: &[GeneratedTile],
    elevation: &[f32],
    rain: &[f32],
) -> Vec<f32> {
    let mut water: Vec<f32> = tiles
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if t.river {
                0.12 + 0.08 * rain[i].min(1.5)
            } else {
                0.
            }
        })
        .collect();
    let mut next = water.clone();
    for _ in 0..2 {
        for (i, t) in tiles.iter().enumerate() {
            if t.terrain.is_water() || t.river {
                continue;
            }
            next[i] = g.neighbors(i).fold(water[i], |best, j| {
                let slope = (1. - 7. * (elevation[i] - elevation[j]).abs()).max(0.);
                best.max(0.56 * water[j] * slope)
            });
        }
        std::mem::swap(&mut water, &mut next);
    }
    water
}

pub(super) fn classify(
    g: &Generator,
    settings: WorldSettings,
    rock: &[Rock],
    elevation: &[f32],
    weather: &Weather,
    seed: u32,
    rng: &mut MapRng,
) -> Vec<GeneratedTile> {
    let shore = settings.shore();
    let mut terrain: Vec<_> = elevation
        .iter()
        .map(|&z| {
            if z > 0. {
                Terrain::Grassland
            } else {
                Terrain::Ocean
            }
        })
        .collect();
    let lakes = g.finish_water(&mut terrain, rng);
    super::shores::vary_shelves(g, &mut terrain, elevation);
    let mut tiles: Vec<_> = terrain
        .into_iter()
        .enumerate()
        .map(|(i, mut t)| {
            if g.is_polar_cap_tile(i) {
                t = Terrain::Ocean;
            }
            let base = match t {
                Terrain::Ocean => TerrainBase::Ocean,
                Terrain::Sea => TerrainBase::Sea,
                Terrain::Coast => TerrainBase::Coast,
                _ => TerrainBase::Grassland,
            };
            let altitude = if t.is_water() {
                shore - 1 + (elevation[i] * (shore - 1) as f32) as i32
            } else {
                shore + 1 + (elevation[i] * (999 - shore) as f32) as i32
            };
            GeneratedTile {
                terrain: t,
                base_terrain: base,
                altitude,
                river: false,
                river_edges: 0,
                hut: false,
                resource: None,
            }
        })
        .collect();
    rivers::route(g, &mut tiles, &weather.rain, shore, &lakes);

    // River incision can open a pass through a ridge. Use the exported
    // elevations on both banks for relief and vegetation.
    let elevation: Vec<_> = tiles
        .iter()
        .map(|tile| (tile.altitude - shore) as f32 / (1000 - shore) as f32)
        .collect();
    let valley = valley_moisture(g, &tiles, &elevation, &weather.rain);
    // Shorter maps sample the same geological folds in fewer tiles. Dampen
    // the apparent slope after drainage so the watershed stays intact.
    let compact = compact_scale(g);
    for (i, tile) in tiles.iter_mut().enumerate() {
        if tile.terrain.is_water() {
            continue;
        }
        let z = elevation[i];
        let warmth = weather.temperature[i];
        let moisture = soil_moisture(g, i, seed, &elevation, &weather.rain);
        let patch = rock[i].variation;
        let wet = moisture + valley[i];
        // Preserve floodplains along desert rivers. Adjacent soils can
        // transition to plains as moisture spreads away from the banks.
        let dry = (if tile.river { moisture } else { wet }) < 0.565 && warmth > 360;
        // Cold land outside the polar fringe supports plains, grass and
        // forest. Keep the same relief exclusion through this transition.
        let cold = warmth < 285;
        let tundra = cold && weather.polar[i];
        let (ground, plain) = if tundra {
            (TerrainBase::Tundra, Terrain::Tundra)
        } else if dry {
            (TerrainBase::Desert, Terrain::Desert)
        } else if wet < 0.79 {
            (TerrainBase::Plains, Terrain::Plains)
        } else {
            (TerrainBase::Grassland, Terrain::Grassland)
        };
        tile.base_terrain = ground;
        // Every land tile is at least two rows from the boundary, so all
        // eight directions are present. Ignore the sea floor on coasts.
        let mut drop = [0.0; 8];
        for (d, j) in g.neighbors(i).enumerate() {
            if elevation[j] > 0.0 {
                drop[d] = z - elevation[j];
            }
        }
        let (escarpment, rugged) = relief(z, drop, tile.river);
        // Roll before filtering tundra so other volcanoes keep their seeded locations.
        let volcano = rugged > 0.40 && rock[i].volcanic > 0.24 && rng.below(12) == 0;
        // Preserve coastal cliffs and level terraces. A zero drop means
        // a water neighbor or another tile at exactly this height.
        let rugged = if !drop.contains(&0.) {
            rugged * (1. - 0.05 * compact)
        } else {
            rugged
        };
        let allow_relief = !cold;
        tile.terrain = if allow_relief && volcano {
            Terrain::Volcano
        } else if allow_relief && rugged > MOUNTAIN {
            Terrain::Mountains
        } else if allow_relief && rugged > HILL {
            Terrain::Hills
        } else if dry && tile.river {
            Terrain::FloodPlains
        } else if dry {
            Terrain::Desert
        } else if wet > 1.45 && z < 0.085 && warmth > 310 && escarpment < 0.06 {
            Terrain::Marsh
        } else if warmth > 730 && wet > 1.34 && patch > -0.35 {
            Terrain::Jungle
        } else if warmth > 126 && wet + patch * 0.34 > 1.16 {
            Terrain::Forest
        } else {
            plain
        };
    }
    refine_vegetation(g, &mut tiles, weather, seed);
    tiles
}

// A second, local scale of variation keeps the size of copses and clearings
// independent of continent size. Stagger odd rows and wrap both octaves.
pub(super) fn local_cover(g: &Generator, i: usize, seed: u32) -> f32 {
    let (x, y) = g.wrap.position(i);
    let width = g.wrap.width();
    let u = (x as f32 + 0.5 * (y % 2) as f32) / width as f32;
    let v = 0.5 * y as f32 / width as f32;
    super::geology::noise(seed ^ 0x47524f56, u, v, width / 3)
        + 0.45 * super::geology::noise(seed ^ 0x474c4144, u, v, width * 2 / 3)
}

// Five trees with an open flank form a straight boundary. Check both
// sides of each axis using native steps so the seam is not a special case.
fn straight_edge(g: &Generator, tiles: &[GeneratedTile], i: usize) -> bool {
    let step = |i, d: usize| {
        let (x, y) = g.wrap.position(i);
        g.wrap
            .eight_way_neighbor(x, y, d % 8)
            .map(|(a, b)| g.wrap.index(a, b))
    };
    let tree = |j: usize| tiles[j].terrain == Terrain::Forest;
    (0..4).any(|axis| {
        [axis + 2, axis + 6].into_iter().any(|side| {
            let edge = |j| tree(j) && step(j, side).is_some_and(|k| !tree(k));
            edge(i)
                && [axis, axis + 4]
                    .into_iter()
                    .all(|d| step(i, d).is_some_and(|j| edge(j) && step(j, d).is_some_and(edge)))
        })
    })
}

fn refine_vegetation(g: &Generator, tiles: &mut [GeneratedTile], weather: &Weather, seed: u32) {
    // Read a single snapshot. A newly planted patch cannot propagate down
    // a scan line or wrap around the world during this pass.
    let mut edits = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if t.base_terrain != TerrainBase::Grassland {
            continue;
        }
        let neighbors = |kind| g.neighbors(i).filter(|&j| tiles[j].terrain == kind).count();
        match t.terrain {
            Terrain::Forest => {
                let trees = neighbors(Terrain::Forest);
                // Retain stream corridors and the narrow portions of a stand.
                let cover = local_cover(g, i, seed);
                if !t.river
                    && ((trees >= 6 && cover < -0.65)
                        || ((4..=6).contains(&trees) && cover < -0.1 && straight_edge(g, tiles, i)))
                {
                    edits.push((i, Terrain::Grassland));
                }
            }
            Terrain::Grassland if weather.temperature[i] > 126 && weather.rain[i] > 0.86 => {
                // Join nearby stands along moist edges. Leave enclosed
                // meadows open and never extend trees into dry grassland.
                let trees = neighbors(Terrain::Forest);
                if (2..=4).contains(&trees) && local_cover(g, i, seed) > 0.57 {
                    edits.push((i, Terrain::Forest));
                }
            }
            // Keep narrow jungle belts and rivers continuous through clearings.
            Terrain::Jungle
                if !t.river
                    && neighbors(Terrain::Jungle) >= 6
                    && local_cover(g, i, seed) < -0.24 =>
            {
                edits.push((i, Terrain::Grassland));
            }
            Terrain::Marsh if !t.river && neighbors(Terrain::Marsh) >= 4 => {
                // Keep wet shorelines and delta mouths. Within broad wetlands,
                // favor openings on rises where water can drain downhill.
                if g.neighbors(i).any(|j| tiles[j].terrain.is_water()) {
                    continue;
                }
                let lower = g
                    .neighbors(i)
                    .filter(|&j| tiles[j].altitude < t.altitude)
                    .count();
                if local_cover(g, i, seed) < -0.46 + 0.08 * lower as f32 {
                    edits.push((i, Terrain::Grassland));
                }
            }
            _ => {}
        }
    }
    for (i, terrain) in edits {
        tiles[i].terrain = terrain;
    }
}

// Find broad interiors across biome boundaries. A mixed belt of hills,
// jungle and forest can leave just as little farmland as a solid range.
pub(super) fn open_valleys(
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
            if t.base_terrain == TerrainBase::Grassland {
                t.terrain = Terrain::Grassland;
            } else {
                t.base_terrain = TerrainBase::Plains;
                t.terrain = Terrain::Plains;
            }
        }
    }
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
    let peak = |j: usize| matches!(tiles[j].terrain, Terrain::Mountains | Terrain::Volcano);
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
                .filter(|&j| {
                    matches!(
                        tiles[j].terrain,
                        Terrain::Grassland | Terrain::Plains | Terrain::Desert
                    ) && !tiles[j].river
                        && weather.temperature[j] >= 285
                })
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

// Equivalent compact width for a 1:2 map. Tiny has 30 columns, Small
// has 40 and Standard has 50. Custom maps use the same area scale.
pub(super) fn compact_scale(g: &Generator) -> f32 {
    ((50. - (g.wrap.tile_count() as f32 / 2.).sqrt()) / 20.).clamp(0., 1.)
}

// Open broad mountain shoulders into existing valleys. Use
// actual land components so an open island can't hide a crowded mainland.
pub(super) fn open_uplands(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    settings: WorldSettings,
) {
    use Terrain::{Hills, Mountains, Volcano};
    if compact_scale(g) == 0. {
        return;
    }
    let peak = |terrain| matches!(terrain, Mountains | Volcano);
    let high = |terrain| matches!(terrain, Mountains | Hills);
    let density =
        |tiles: &[GeneratedTile], i| g.within(i, 3).filter(|&j| high(tiles[j].terrain)).count();
    // Leave more room for rugged terrain in younger worlds. Both limits are
    // soft: a narrow crest or the last shoulder of a peak can exceed them.
    let age = usize::from(settings.age.billions());
    let local = 29 - 2 * age;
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
            let count = density(tiles, i);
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
            let count = density(tiles, i);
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
    use Terrain::{Hills, Mountains, Volcano};
    let peak = |t| matches!(t, Mountains | Volcano);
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
    while sites.len() < 4 {
        let best = (0..tiles.len())
            .filter(|&i| {
                matches!(tiles[i].terrain, Grassland | Plains)
                    && !tiles[i].river
                    && weather.temperature[i] >= 285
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

fn relief_edges(g: &Generator, i: usize) -> impl Iterator<Item = usize> + '_ {
    let (x, y) = g.wrap.position(i);
    [7, 1, 5, 3].into_iter().filter_map(move |dir| {
        g.wrap
            .eight_way_neighbor(x, y, dir)
            .map(|(a, b)| g.wrap.index(a, b))
    })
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

// Only vary broad plains. Work from a snapshot so a new meadow cannot
// propagate along a scan line or change the shape of the next one.
pub(super) fn vary_plains(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
) {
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
        // Local rainfall sets the threshold for continuous meadow patches.
        let meadow = plains >= 5 && rain > 0.41 && rain.min(0.8) + 0.34 * cover > 0.87;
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
        tiles[i].terrain = terrain;
        if terrain == Terrain::Grassland {
            tiles[i].base_terrain = TerrainBase::Grassland;
        }
    }
    blend_plains_edges(g, tiles, weather, seed);
}

// Prefer intermediate soil between dry sand and meadow. Use shared edges
// for isolated tips, and don't smooth across a cliff or into a floodplain.
fn blend_plains_edges(g: &Generator, tiles: &mut [GeneratedTile], weather: &Weather, seed: u32) {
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
        tiles[i].terrain = next;
        tiles[i].base_terrain = if next == Terrain::Grassland {
            TerrainBase::Grassland
        } else {
            TerrainBase::Plains
        };
    }
}

// Final slope treatment, before terrain-dependent resources and starts.
// Prefer a single high shoulder facing open country over a ring of hills.
pub(super) fn blend_foothills(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
) {
    use Terrain::*;
    let edges = |i| relief_edges(g, i);
    let peak = |t| matches!(t, Mountains | Volcano);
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
                    && !slope.river
                    && weather.temperature[j] >= 285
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
        if !g.neighbors(i).any(|j| tiles[j].terrain == Hills) {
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
        tiles[i].terrain = Grassland;
        tiles[i].base_terrain = TerrainBase::Grassland;
    }
    for tile in tiles {
        if relief(tile.terrain)
            && matches!(tile.base_terrain, TerrainBase::Plains | TerrainBase::Desert)
        {
            tile.base_terrain = TerrainBase::Grassland;
        }
    }
}

// Work from the finished soil under features as well as open ground.
// Keep a plains strip where it separates sand from meadow. A tip surrounded
// by just one of those soils is a blotch instead. Read a snapshot per pass
// so the result does not depend on scan order or the horizontal seam.
pub(super) fn smooth_lowlands(g: &Generator, tiles: &mut [GeneratedTile]) {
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
                            .any(|j| matches!(tiles[j].terrain, Hills | Mountains | Volcano))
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
            tiles[i].terrain = next;
            tiles[i].base_terrain = match next {
                Grassland => TerrainBase::Grassland,
                Desert => TerrainBase::Desert,
                _ => TerrainBase::Plains,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_plain() -> (Generator, Vec<GeneratedTile>) {
        let g = Generator {
            wrap: crate::MapSize::Tiny.topology().unwrap(),
            civilization_count: 4,
        };
        let n = g.wrap.tile_count();
        let tiles: Vec<_> = (0..n)
            .map(|_| GeneratedTile {
                terrain: Terrain::Plains,
                base_terrain: TerrainBase::Plains,
                altitude: 100,
                resource: None,
                hut: false,
                river: false,
                river_edges: 0,
            })
            .collect();
        (g, tiles)
    }

    #[test]
    fn a_high_shoulder_links_two_peaks_but_a_river_pass_stays_open() {
        let (g, mut tiles) = flat_plain();
        let shoulder = g.index(0, 30);
        let ends: Vec<_> = relief_edges(&g, shoulder).collect();
        for i in [ends[0], ends[3]] {
            tiles[i].terrain = Terrain::Mountains;
        }
        tiles[shoulder].terrain = Terrain::Hills;
        tiles[shoulder].river = true;
        link_summits(&g, &mut tiles);
        assert_eq!(tiles[shoulder].terrain, Terrain::Hills);
        tiles[shoulder].river = false;
        link_summits(&g, &mut tiles);
        assert_eq!(tiles[shoulder].terrain, Terrain::Mountains);
    }

    #[test]
    fn relief_adjustment_tapers_to_zero_at_standard_size() {
        let (mut g, _) = flat_plain();
        for (size, expected) in [
            (crate::MapSize::Tiny, 1.0),
            (crate::MapSize::Small, 0.5),
            (crate::MapSize::Standard, 0.0),
        ] {
            g.wrap = size.topology().unwrap();
            assert_eq!(compact_scale(&g), expected);
        }
    }

    #[test]
    fn crowded_foothills_open_across_wrap_without_cutting_a_narrow_crest() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let weather = Weather {
            temperature: vec![500; n],
            rain: vec![0.8; n],
            polar: vec![false; n],
        };
        let center = g.index(0, 30);
        for i in g.within(center, 4) {
            tiles[i].terrain = Terrain::Hills;
        }
        let crest = [g.index(g.wrap.width() - 1, 30), center, g.index(1, 30)];
        for i in crest {
            tiles[i].terrain = Terrain::Mountains;
            tiles[i].altitude = 400;
        }
        tiles[center].altitude = 350;
        let channel = g.index(0, 32);
        tiles[channel].river = true;
        tiles[channel].river_edges = 1;
        open_uplands(&g, &mut tiles, &weather, WorldSettings::default());
        assert!(
            crest
                .iter()
                .all(|&i| tiles[i].terrain == Terrain::Mountains)
        );
        assert_ne!(tiles[channel].terrain, Terrain::Hills);
        assert!(tiles[channel].river);
        assert_eq!(tiles[channel].river_edges, 1);
        assert!(
            g.within(center, 4)
                .any(|i| i != channel && tiles[i].terrain != Terrain::Hills && !crest.contains(&i))
        );
    }

    #[test]
    fn smooth_lowlands_absorbs_plains_tips_but_preserves_a_transition_across_wrap() {
        use Terrain::*;
        let (g, mut tiles) = flat_plain();
        let center = g.index(0, 30);
        let west = g.index(g.wrap.width() - 1, 29);
        for tile in &mut tiles {
            tile.terrain = Grassland;
            tile.base_terrain = TerrainBase::Grassland;
        }
        for i in [center, west] {
            tiles[i].terrain = Plains;
            tiles[i].base_terrain = TerrainBase::Plains;
        }
        let mut meadow = tiles.clone();
        smooth_lowlands(&g, &mut meadow);
        for i in [center, west] {
            assert_eq!(meadow[i].terrain, Grassland);
            assert_eq!(meadow[i].base_terrain, TerrainBase::Grassland);
        }

        tiles[west].terrain = FloodPlains;
        tiles[west].base_terrain = TerrainBase::Desert;
        tiles[west].river = true;
        smooth_lowlands(&g, &mut tiles);
        assert_eq!(tiles[center].terrain, Plains);
        assert_eq!(tiles[west].terrain, FloodPlains);
        assert!(tiles[west].river);
    }

    #[test]
    fn smooth_lowlands_keeps_desert_rivers_and_adds_a_plains_margin() {
        use Terrain::*;
        let (g, mut tiles) = flat_plain();
        for tile in &mut tiles {
            tile.terrain = Desert;
            tile.base_terrain = TerrainBase::Desert;
        }
        let inland = g.index(8, 20);
        let river = g.index(12, 20);
        for i in [inland, river] {
            tiles[i].terrain = Plains;
            tiles[i].base_terrain = TerrainBase::Plains;
        }
        tiles[river].river = true;
        let edge = g.index(0, 30);
        for j in relief_edges(&g, edge).take(2) {
            tiles[j].terrain = Grassland;
            tiles[j].base_terrain = TerrainBase::Grassland;
        }
        smooth_lowlands(&g, &mut tiles);
        assert_eq!(tiles[inland].terrain, Desert);
        assert_eq!(tiles[inland].base_terrain, TerrainBase::Desert);
        assert_eq!(tiles[river].terrain, Plains);
        assert_eq!(tiles[edge].terrain, Plains);
        assert_eq!(tiles[edge].base_terrain, TerrainBase::Plains);
    }

    #[test]
    fn descending_meadow_wraps_and_leaves_river_crossings_open() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let weather = Weather {
            temperature: vec![500; n],
            rain: vec![0.65; n],
            polar: vec![false; n],
        };
        let x = g.wrap.width() - 1;
        let peak = g.wrap.index(0, 20);
        let slope = g.wrap.index(x, 21);
        let meadow = g.wrap.index(x, 22);
        let plain = g.wrap.index(x - 1, 23);
        let river = g.wrap.index(0, 21);
        tiles[peak].terrain = Terrain::Mountains;
        tiles[peak].altitude = 800;
        tiles[slope].altitude = 500;
        tiles[river].altitude = 600;
        tiles[river].river = true;
        tiles[river].river_edges = 2;
        blend_foothills(&g, &mut tiles, &weather, 5);
        assert_eq!(
            [peak, slope, meadow, plain].map(|j| tiles[j].terrain),
            [
                Terrain::Mountains,
                Terrain::Hills,
                Terrain::Grassland,
                Terrain::Plains
            ]
        );
        assert!(
            [peak, slope, meadow]
                .iter()
                .all(|&j| tiles[j].base_terrain == TerrainBase::Grassland)
        );
        assert_eq!(tiles[river].river_edges, 2);
        assert_eq!(tiles[river].terrain, Terrain::Grassland);
    }

    #[test]
    fn plains_follow_moisture_and_new_woods_share_an_edge() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let mut weather = Weather {
            temperature: vec![500; n],
            rain: vec![0.25; n],
            polar: vec![false; n],
        };
        vary_plains(&g, &mut tiles, &weather, 42);
        assert!(tiles.iter().all(|t| t.terrain == Terrain::Plains));
        weather.rain.fill(0.75);
        let river = g.wrap.index(0, 22);
        tiles[river].terrain = Terrain::FloodPlains;
        tiles[river].base_terrain = TerrainBase::Desert;
        tiles[river].river = true;
        let peak = g.wrap.index(0, 24);
        tiles[peak].terrain = Terrain::Mountains;
        vary_plains(&g, &mut tiles, &weather, 42);
        assert_eq!(tiles[river].terrain, Terrain::FloodPlains);
        assert_eq!(tiles[peak].terrain, Terrain::Mountains);
        assert!(tiles.iter().any(|t| t.terrain == Terrain::Grassland));
        assert!(tiles.iter().any(|t| t.terrain == Terrain::Forest));
        assert!(tiles.iter().any(|t| t.terrain == Terrain::Plains));
        for (i, t) in tiles.iter().enumerate() {
            if t.terrain == Terrain::Forest {
                assert_eq!(t.base_terrain, TerrainBase::Plains);
                assert!(relief_edges(&g, i).any(|j| tiles[j].terrain == Terrain::Forest));
            }
        }
    }

    #[test]
    fn intermediate_soil_crosses_the_map_seam_but_stops_at_cliffs() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let weather = Weather {
            temperature: vec![500; n],
            rain: vec![0.5; n],
            polar: vec![false; n],
        };
        let sand = g.wrap.index(0, 22);
        let grass = g.wrap.index(g.wrap.width() - 1, 21);
        tiles[sand].terrain = Terrain::Desert;
        tiles[sand].base_terrain = TerrainBase::Desert;
        tiles[grass].terrain = Terrain::Grassland;
        tiles[grass].base_terrain = TerrainBase::Grassland;
        let mut steep = tiles.clone();
        steep[grass].altitude += 100;
        blend_plains_edges(&g, &mut tiles, &weather, 42);
        blend_plains_edges(&g, &mut steep, &weather, 42);
        assert_eq!(tiles[sand].terrain, Terrain::Plains);
        assert_eq!(tiles[sand].base_terrain, TerrainBase::Plains);
        assert_eq!(steep[sand].terrain, Terrain::Desert);
    }

    #[test]
    fn hills_follow_wrapped_slopes_and_only_prominent_remote_chains_survive() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let weather = Weather {
            temperature: vec![500; n],
            rain: vec![0.8; n],
            polar: vec![false; n],
        };
        let w = g.wrap.width();
        let peak = g.wrap.index(0, 22);
        tiles[peak].terrain = Terrain::Mountains;
        let slope = [(w - 1, 21), (w - 1, 20), (w - 2, 19)].map(|(x, y)| g.wrap.index(x, y));
        let ridge = [(10, 20), (10, 21), (11, 22)].map(|(x, y)| g.wrap.index(x, y));
        let isolated = g.wrap.index(15, 22);
        for j in slope.into_iter().chain(ridge).chain([isolated]) {
            tiles[j].terrain = Terrain::Hills;
        }
        tiles[isolated].altitude = 300;
        let mut low = tiles.clone();
        tiles[ridge[1]].altitude = 210;
        settle_outlying_hills(&g, &mut tiles, &weather);
        settle_outlying_hills(&g, &mut low, &weather);
        assert_eq!(tiles[peak].terrain, Terrain::Mountains);
        assert!(slope.iter().all(|&j| tiles[j].terrain == Terrain::Hills));
        assert_eq!(tiles[isolated].terrain, Terrain::Plains);
        assert!(ridge.iter().all(|&j| tiles[j].terrain == Terrain::Hills));
        assert!(ridge.iter().all(|&j| low[j].terrain == Terrain::Plains));
    }

    #[test]
    fn bare_summit_uses_an_edge_sharing_shoulder_and_avoids_the_river() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let weather = Weather {
            temperature: vec![500; n],
            rain: vec![1.2; n],
            polar: vec![false; n],
        };
        let summit = g.wrap.index(0, 22);
        tiles[summit].terrain = Terrain::Mountains;
        let shoulder = g.wrap.index(g.wrap.width() - 1, 21);
        tiles[shoulder].altitude = 200;
        let bank = g.wrap.index(0, 21);
        tiles[bank].altitude = 300;
        tiles[bank].river = true;
        let corner = g.wrap.index(1, 22);
        tiles[corner].altitude = 400;
        let mut moist = tiles.clone();
        moist[shoulder].terrain = Terrain::Grassland;
        moist[shoulder].base_terrain = TerrainBase::Grassland;
        thin_foothills(&g, &mut moist, &weather, 42);
        assert_eq!(moist[shoulder].terrain, Terrain::Forest);
        thin_foothills(&g, &mut tiles, &weather, 42);
        assert_eq!(tiles[shoulder].terrain, Terrain::Hills);
        assert_eq!(tiles[summit].terrain, Terrain::Mountains);
        assert_eq!(tiles[bank].terrain, Terrain::Plains);
        assert_eq!(tiles[corner].terrain, Terrain::Plains);
    }

    #[test]
    fn foothills_thin_across_the_seam_but_spare_peaks_and_remote_hills() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let weather = Weather {
            temperature: vec![600; n],
            rain: vec![1.; n],
            polar: vec![false; n],
        };
        let peak = g.wrap.index(0, 22);
        let volcano = g.wrap.index(0, 24);
        let crest = g.wrap.index(1, 22);
        let isolated = g.wrap.index(0, 18);
        let remote = g.wrap.index(20, 22);
        for center in [peak, remote] {
            for i in g.within(center, 4) {
                tiles[i].terrain = Terrain::Hills;
                tiles[i].altitude = 300 - 25 * g.distance(i, center);
            }
        }
        tiles[peak].terrain = Terrain::Mountains;
        tiles[volcano].terrain = Terrain::Volcano;
        tiles[crest].altitude = 320;
        for j in g.neighbors(isolated) {
            tiles[j].terrain = Terrain::Plains;
        }
        thin_foothills(&g, &mut tiles, &weather, 42);
        assert_eq!(tiles[peak].terrain, Terrain::Mountains);
        assert_eq!(tiles[volcano].terrain, Terrain::Volcano);
        assert_eq!(tiles[crest].terrain, Terrain::Hills);
        assert_eq!(tiles[isolated].terrain, Terrain::Hills);
        assert!(
            g.within(remote, 4)
                .all(|j| tiles[j].terrain == Terrain::Hills)
        );
        assert!(
            g.within(peak, 2)
                .any(|j| g.wrap.position(j).0 > g.wrap.width() / 2
                    && tiles[j].terrain == Terrain::Plains
                    && g.distance(j, isolated) > 1)
        );
    }

    #[test]
    fn desert_openings_require_moisture_and_keep_floodplains() {
        let (g, mut tiles) = flat_plain();
        for t in &mut tiles {
            t.terrain = Terrain::Desert;
            t.base_terrain = TerrainBase::Desert;
        }
        let n = tiles.len();
        let mut weather = Weather {
            temperature: vec![800; n],
            rain: vec![0.2; n],
            polar: vec![false; n],
        };
        let bank = g.wrap.index(10, 12);
        tiles[bank].terrain = Terrain::FloodPlains;
        tiles[bank].river = true;
        open_valleys(&g, &mut tiles, &weather, 7);
        assert!(!tiles.iter().any(|t| t.terrain == Terrain::Plains));
        weather.rain.fill(0.5);
        open_valleys(&g, &mut tiles, &weather, 7);
        assert_eq!(tiles[bank].terrain, Terrain::FloodPlains);
        assert!(tiles.iter().any(|t| t.terrain == Terrain::Plains));
        assert!(
            tiles
                .iter()
                .filter(|t| t.terrain == Terrain::Plains)
                .all(|t| t.base_terrain == TerrainBase::Plains)
        );
    }

    #[test]
    fn mixed_valley_opens_only_in_a_broad_interior() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let weather = Weather {
            temperature: vec![600; n],
            rain: vec![1.; n],
            polar: vec![false; n],
        };
        let center = g.wrap.index(0, 22);
        for (x, y, _) in g.wrap.tiles_within_steps(0, 22, 2) {
            let t = &mut tiles[g.wrap.index(x, y)];
            t.terrain = if y % 2 == 0 {
                Terrain::Jungle
            } else {
                Terrain::Forest
            };
            t.base_terrain = TerrainBase::Grassland;
        }
        tiles[center].terrain = Terrain::Mountains;
        let bank = g.wrap.index(1, 22);
        tiles[bank].terrain = Terrain::Marsh;
        tiles[bank].river = true;
        let mut small = tiles.clone();
        small[g.wrap.index(2, 22)].terrain = Terrain::Grassland;
        open_valleys(&g, &mut small, &weather, 123);
        assert_eq!(
            small
                .iter()
                .filter(|t| t.terrain == Terrain::Grassland)
                .count(),
            1
        );
        open_valleys(&g, &mut tiles, &weather, 123);
        assert_eq!(tiles[center].terrain, Terrain::Mountains);
        assert_eq!(tiles[bank].terrain, Terrain::Marsh);
        assert!(
            tiles
                .iter()
                .filter(|t| t.terrain == Terrain::Grassland)
                .count()
                >= 3
        );
    }

    #[test]
    fn straight_forest_boundary_continues_across_seam() {
        let (g, mut tiles) = flat_plain();
        let w = g.wrap.width();
        for x in [w - 2, w - 1, 0, 1, 2] {
            tiles[g.index(x, 22)].terrain = Terrain::Forest;
        }
        assert!(straight_edge(&g, &tiles, g.index(0, 22)));
        tiles[g.index(w - 2, 22)].terrain = Terrain::Grassland;
        assert!(!straight_edge(&g, &tiles, g.index(0, 22)));
    }

    #[test]
    fn clearings_spare_river_tiles_and_coastal_marsh() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let weather = Weather {
            temperature: vec![800; n],
            rain: vec![1.5; n],
            polar: vec![false; n],
        };
        for kind in [Terrain::Forest, Terrain::Jungle, Terrain::Marsh] {
            for t in &mut tiles {
                t.terrain = kind;
                t.base_terrain = TerrainBase::Grassland;
                t.river = false;
            }
            let mut opened = tiles.clone();
            refine_vegetation(&g, &mut opened, &weather, 42);
            let i = (0..n)
                .find(|&i| opened[i].terrain == Terrain::Grassland && g.neighbors(i).count() == 8)
                .unwrap();
            tiles[i].river = true;
            let mut river = tiles.clone();
            refine_vegetation(&g, &mut river, &weather, 42);
            assert_eq!(river[i].terrain, kind);
            if kind == Terrain::Marsh {
                tiles[i].river = false;
                tiles[g.neighbors(i).next().unwrap()].terrain = Terrain::Coast;
                refine_vegetation(&g, &mut tiles, &weather, 42);
                assert_eq!(tiles[i].terrain, kind);
            }
        }
    }

    #[test]
    fn valley_fertility_fades_across_wrap_and_stops_at_steep_slopes() {
        let (g, mut tiles) = flat_plain();
        let n = tiles.len();
        let source = g.index(0, 22);
        tiles[source].river = true;
        let rain = vec![1.; n];
        let mut z = vec![0.1; n];
        let first = g.index(g.wrap.width() - 1, 22);
        let second = g.index(g.wrap.width() - 2, 22);
        let water = valley_moisture(&g, &tiles, &z, &rain);
        assert!(water[source] > water[first] && water[first] > water[second] && water[second] > 0.);
        assert_eq!(water[g.index(g.wrap.width() - 3, 22)], 0.);
        z[first] = 0.5;
        assert_eq!(valley_moisture(&g, &tiles, &z, &rain)[first], 0.);
    }

    #[test]
    fn offshore_rain_cannot_change_land_soil() {
        let g = Generator {
            wrap: crate::MapSize::Tiny.topology().unwrap(),
            civilization_count: 4,
        };
        let i = g.index(0, 22);
        let mut z = vec![-1.; g.wrap.tile_count()];
        z[i] = 0.1;
        let mut rain = vec![0.; z.len()];
        rain[i] = 1.;
        let local = soil_moisture(&g, i, 42, &z, &rain);
        rain.fill(1.);
        assert_eq!(local, soil_moisture(&g, i, 42, &z, &rain));
    }

    #[test]
    fn a_crest_and_a_valley_on_the_same_high_plateau_get_different_terrain() {
        let plateau = relief(0.7, [0.0; 8], false).1;
        assert!((HILL..MOUNTAIN).contains(&plateau));
        let mut slope = [0.0; 8];
        slope[1] = 0.17;
        slope[5] = 0.17;
        assert!(relief(0.7, slope, false).1 > MOUNTAIN);
        assert!(relief(0.7, slope.map(|d| -d), true).1 < HILL);
    }
}
