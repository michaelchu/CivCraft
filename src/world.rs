//! Neutral world data shared by map generation and campaign simulation.
//!
//! These values describe generated geography without ownership, visibility,
//! improvements, or other mutable campaign state. Keeping the output contract
//! here lets map generation and simulation depend on shared data without
//! depending on each other's modules.

use crate::random::GameRng;

mod terrain;
pub(crate) mod topology;

pub(crate) use terrain::{Resource, Terrain, TerrainBase};

/// Default number of active civilizations in a standard generated world.
pub(crate) const DEFAULT_CIVILIZATION_COUNT: usize = 6;
/// The number of playable civilization slots; barbarians take the next index.
pub(crate) const MAX_CIVILIZATIONS: usize = 16;
pub(crate) const TILES_PER_PLAYER: i32 = 100;
pub(crate) const PERCENT_SCALE: i32 = 100;

/// Compact map-generation output, independent of campaign ownership,
/// visibility, and improvement state.
pub(crate) struct GeneratedMap {
    /// Caller-provided campaign/game seed retained as the reproducible world
    /// identity. The Freeciv generator uses a separate 32-bit map seed.
    pub(crate) seed: u64,
    /// Distinct value drawn from the initialized gameplay stream for map work.
    pub(crate) map_seed: u32,
    pub(crate) map_wrap: topology::MapWrap,
    pub(crate) game_random: GameRng,
    pub(crate) tiles: Vec<GeneratedTile>,
    pub(crate) starts: Vec<(i32, i32)>,
    pub(crate) civilization_count: usize,
}

/// One generated tile before campaign-only state is initialized.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct GeneratedTile {
    pub(crate) terrain: Terrain,
    pub(crate) base_terrain: TerrainBase,
    pub(crate) altitude: i32,
    pub(crate) hut: bool,
    pub(crate) river: bool,
    pub(crate) river_edges: u8,
    pub(crate) resource: Option<Resource>,
}
