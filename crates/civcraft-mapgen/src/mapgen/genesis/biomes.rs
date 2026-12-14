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
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valley_fertility_fades_across_wrap_and_stops_at_steep_slopes() {
        let g = Generator {
            wrap: crate::MapSize::Tiny.topology().unwrap(),
            civilization_count: 4,
        };
        let n = g.wrap.tile_count();
        let mut tiles: Vec<_> = (0..n)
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
