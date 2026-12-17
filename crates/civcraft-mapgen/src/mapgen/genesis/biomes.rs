//! Translate continuous fields to the native ground and overlay catalog.
//! Geographic lakes are Coast. Ice is a client decoration, never a terrain.

use super::super::{GeneratedTile, Generator, MapRng, Terrain, TerrainBase, WorldSettings};
use super::climate::Weather;
use super::compact_scale;
use super::geology::Rock;
use super::ground::set_lowland;

mod edges;
mod lowlands;
pub(super) use edges::refine as refine_edges;
pub(super) use lowlands::{open_valleys, smooth_lowlands, vary_plains};

pub(super) const MIN_RELIEF_WARMTH: i32 = 285;
const HILL: f32 = 0.29;
const MOUNTAIN: f32 = 0.49;
/// Cold land keeps only its tallest ridges, which the client can draw with
/// snow. Lower ones would crowd the scarce city sites of northern islands.
/// Compact maps have the least room, so they add the second margin.
const COLD_PEAK_MARGIN: f32 = 0.5;
const COMPACT_COLD_PEAK_MARGIN: f32 = 1.;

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
    let local = rain[i] + sum / (weight + 24.) + 0.11 * soil + 0.075 * drainage;
    // Require room for at least five regional cells. A single dry patch
    // can dominate the available habitat on a compact island.
    if g.wrap.width().min(g.wrap.height() / 2) < 45 {
        return local;
    }
    // Regional soil retention varies over roughly nine columns. Warp the
    // boundaries to avoid lattice-aligned bands. Keep the local octaves for
    // groves and meadows, and taper the effect in already extreme climates.
    // Both coordinates are in units of map width. The number of periods
    // around the cylinder must therefore depend on width alone.
    let period = g.wrap.width() / 9;
    let bend = super::geology::noise(seed ^ 0x42454e44, longitude, latitude, period * 2);
    let region = super::geology::noise(
        seed ^ 0x534f414b,
        longitude + 0.24 * bend / period as f32,
        latitude - 0.18 * bend / period as f32,
        period,
    );
    let strength = (1. - (rain[i] - 0.95).abs()).clamp(0., 1.);
    // Let rainfall and local drainage set the desert margin. Taper both
    // wetting and drying near the sand threshold to retain dry river valleys.
    // Keep the local drainage variation even inside broad dry regions.
    let shift = strength * 0.16 * region;
    local + shift * ((local - 0.54) / 0.24).clamp(0., 1.)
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
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
    rng: &mut MapRng,
) {
    let shore = settings.shore();
    // River incision can open a pass through a ridge. Use the exported
    // elevations on both banks for relief and vegetation.
    let elevation: Vec<_> = tiles
        .iter()
        .map(|tile| (tile.altitude - shore) as f32 / (1000 - shore) as f32)
        .collect();
    let valley = valley_moisture(g, tiles, &elevation, &weather.rain);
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
        // forest. It has no hills, and tundra has no relief at all.
        let cold = warmth < MIN_RELIEF_WARMTH;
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
        let mut sea = 0usize;
        for (d, j) in g.neighbors(i).enumerate() {
            if elevation[j] > 0.0 {
                drop[d] = z - elevation[j];
            } else {
                sea += 1;
            }
        }
        let (escarpment, rugged) = relief(z, drop, tile.river);
        // Narrow spits have fewer land slopes supporting a ridge. Discount
        // marginal hills there. Keep the cliffs on compact islands.
        let hill = HILL * (1. + 0.025 * sea.saturating_sub(1) as f32 * (1. - compact));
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
        let cold_peak = MOUNTAIN * (1. + COLD_PEAK_MARGIN + COMPACT_COLD_PEAK_MARGIN * compact);
        let allow_peak = allow_relief || !tundra && rugged > cold_peak;
        tile.terrain = if allow_relief && volcano {
            Terrain::Volcano
        } else if allow_peak && rugged > MOUNTAIN {
            Terrain::Mountains
        } else if allow_relief && rugged > hill {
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
    let step = |i, d: usize| crate::mapgen::grid::step(g, i, d % 8);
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

pub(super) fn refine_vegetation(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    weather: &Weather,
    seed: u32,
) {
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

#[cfg(test)]
mod tests;
