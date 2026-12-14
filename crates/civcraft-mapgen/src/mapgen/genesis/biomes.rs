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

pub(super) fn classify(
    g: &Generator,
    settings: WorldSettings,
    rock: &[Rock],
    elevation: &[f32],
    weather: &Weather,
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
    for (i, tile) in tiles.iter_mut().enumerate() {
        if tile.terrain.is_water() {
            continue;
        }
        let z = elevation[i];
        let warmth = weather.temperature[i];
        let moisture = weather.rain[i];
        let patch = rock[i].variation;
        let wet = moisture + if tile.river { 0.24 } else { 0. };
        let dry = moisture < 0.565 && warmth > 360;
        let (ground, plain) = if warmth < 285 {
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
        tile.terrain = if rugged > 0.40 && rock[i].volcanic > 0.24 && rng.below(12) == 0 {
            Terrain::Volcano
        } else if rugged > MOUNTAIN {
            Terrain::Mountains
        } else if rugged > HILL {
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
