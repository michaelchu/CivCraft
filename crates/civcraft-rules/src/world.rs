//! Neutral world data shared by map generation and campaign simulation.
//!
//! These values describe generated geography without ownership, visibility,
//! improvements, or other mutable campaign state. Keeping the output contract
//! here lets map generation and simulation depend on shared data without
//! depending on each other's modules.

use crate::random::GameRng;

pub mod city_site;
mod fresh_water;
mod regions;
mod terrain;
pub mod topology;

pub use fresh_water::{LAKE_TILES, has_fresh_water};
pub use regions::Regions;
pub use terrain::{Resource, Terrain, TerrainBase};

/// Default number of active civilizations in a standard generated world.
pub const DEFAULT_CIVILIZATION_COUNT: usize = 6;
/// The number of playable civilization slots; barbarians take the next index.
pub const MAX_CIVILIZATIONS: usize = 16;
pub const TILES_PER_PLAYER: i32 = 100;
pub const PERCENT_SCALE: i32 = 100;

/// Compact map-generation output, independent of campaign ownership,
/// visibility, and improvement state.
pub struct GeneratedMap {
    /// Caller-provided campaign/game seed retained as the reproducible world
    /// identity. The Freeciv generator uses a separate 32-bit map seed.
    pub seed: u64,
    /// Distinct value drawn from the initialized gameplay stream for map work.
    pub map_seed: u32,
    pub map_wrap: topology::MapWrap,
    pub game_random: GameRng,
    pub tiles: Vec<GeneratedTile>,
    /// One for each nation in the game, the person's first.
    pub starts: Vec<(i32, i32)>,
    pub civilization_count: usize,
}

/// One generated tile before campaign-only state is initialized.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct GeneratedTile {
    pub terrain: Terrain,
    pub base_terrain: TerrainBase,
    pub altitude: i32,
    pub hut: bool,
    pub river: bool,
    pub river_edges: u8,
    pub resource: Option<Resource>,
}

impl GeneratedTile {
    /// Starting-site yield before campaign improvements, matching a fresh
    /// campaign tile's yield calculation.
    pub fn yields(&self) -> (i32, i32, i32) {
        self.terrain.yields_with_resource(self.resource, self.river)
    }
}

impl topology::RiverEdgeTile for GeneratedTile {
    fn has_river(&self) -> bool {
        self.river
    }
    fn is_water(&self) -> bool {
        self.terrain.is_water()
    }
    fn river_edges(&self) -> u8 {
        self.river_edges
    }
    fn set_river_edges(&mut self, edges: u8) {
        self.river_edges = edges;
    }
}
