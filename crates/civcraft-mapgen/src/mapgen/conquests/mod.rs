//! Civ III Conquests' own map generator (MAP-02, `0x5fadd0`). Every step draws
//! from its own generator, seeded from the map seed, so the order of draws
//! within a step decides the map.
use super::{GeneratedMap, GeneratedTile, Generator, MapGenerationRequest, WorldSettings, starts};
use crate::random::Civ3Rng;
use crate::world::{Terrain, TerrainBase};
use masses::Masses;

mod climate;
mod fractal;
mod goods;
mod land;
mod lots;
mod masses;
mod relief;
mod rivers;
mod water;

/// A map in the making. A tile's terrain is what stands on it and its base is
/// the soil under that.
struct Land<'a> {
    g: &'a Generator,
    seed: u32,
    settings: WorldSettings,
    tiles: Vec<GeneratedTile>,
    masses: Masses,
}

impl Land<'_> {
    /// The generator of one step.
    fn rng(&self, step: u32) -> Civ3Rng {
        Civ3Rng::new(self.seed.wrapping_add(step))
    }

    /// Column and row, with the two kinds of row half a tile apart.
    fn place(&self, tile: usize) -> (i32, i32) {
        let (x, y) = self.g.wrap.position(tile);
        (2 * x + (y & 1), y)
    }

    /// The map's width and height in those columns and rows.
    fn size(&self) -> (i32, i32) {
        (2 * self.g.wrap.width(), self.g.wrap.height())
    }

    fn is_water(&self, tile: usize) -> bool {
        self.tiles[tile].terrain.is_water()
    }

    /// How many steps beyond two a landmass or a resource keeps its distance.
    fn margin(&self) -> i32 {
        let (width, height) = self.size();
        ((width + height) / 100).min(4)
    }

    fn set(&mut self, tile: usize, terrain: Terrain) {
        set(&mut self.tiles[tile], terrain);
    }
}

/// Puts a terrain on a tile, with the soil it brings (`0x5f9190`).
fn set(tile: &mut GeneratedTile, terrain: Terrain) {
    tile.terrain = terrain;
    tile.base_terrain = match terrain {
        Terrain::Desert if tile.river_edges != 0 => {
            tile.terrain = Terrain::FloodPlains;
            TerrainBase::Desert
        }
        Terrain::Desert | Terrain::FloodPlains => TerrainBase::Desert,
        Terrain::Plains => TerrainBase::Plains,
        Terrain::Tundra => TerrainBase::Tundra,
        Terrain::Coast => TerrainBase::Coast,
        Terrain::Sea => TerrainBase::Sea,
        Terrain::Ocean => TerrainBase::Ocean,
        Terrain::Forest
            if matches!(tile.base_terrain, TerrainBase::Plains | TerrainBase::Tundra) =>
        {
            tile.base_terrain
        }
        _ => TerrainBase::Grassland,
    };
}

pub(super) fn generate(request: MapGenerationRequest) -> GeneratedMap {
    let g = Generator {
        wrap: request.wrap,
        civilization_count: request.civilization_count,
    };
    let seed = request.map_seed;
    let mut land = Land::raise(&g, seed, request.settings);
    land.add_relief();
    let lots = land.lots();
    land.add_climate(&lots);
    land.add_lakes();
    land.add_rivers();
    land.smooth();
    land.place_resources();
    if request.villages {
        land.place_villages();
    }
    land.place_bonus_grassland();
    let tiles = land.tiles;
    let starts = starts::choose(&g, &tiles, seed, request.sea_quota);
    GeneratedMap {
        seed: request.seed,
        map_seed: seed,
        map_wrap: g.wrap,
        game_random: request.gameplay_rng,
        tiles,
        civilization_count: starts.len(),
        starts,
    }
}

#[cfg(test)]
mod tests;
