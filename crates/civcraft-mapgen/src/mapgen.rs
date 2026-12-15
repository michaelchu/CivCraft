//! Deterministic world generation from a seed and a fixed map topology.
//!
//! Genesis builds elevation and climate, routes rivers, then classifies terrain
//! and places resources and starts. Physical fields and resources use a separate
//! map RNG. Successful start allocation advances the campaign stream stored in
//! [`GeneratedMap`]. Subsequent relocation consumes no random draws.
//!
//! Pass the requested [`MapWrap`] to [`generate_with_wrap`] before generation:
//! changing wrapping afterward would leave tile arrays and generated features
//! inconsistent with the map topology. Reference-map fixtures rely on stable
//! iteration and random-draw order, so seemingly harmless reordering can alter
//! seeded output.

use crate::random::GameRng;
pub use crate::world::{GeneratedMap, GeneratedTile};
#[allow(
    clippy::wildcard_imports,
    reason = "generator stages share the world topology vocabulary"
)]
use crate::world::{Terrain, TerrainBase, topology::*};
use defaults::{
    HutPlacementSettings, MapGenerationSettings, OceanDepthSettings, StartPositionScoringSettings,
    TerrainMapgenProperties,
};
use std::{collections::hash_map::RandomState, hash::BuildHasher};

mod defaults;
mod genesis;
mod grid;
mod settings;
mod shape;
mod terrain;

pub use settings::{
    Climate, Landform, MapSize, OceanCoverage, Temperature, WorldAge, WorldSettings,
};

/// Produces a process-local seed for a newly generated world.
pub fn random_seed() -> u64 {
    RandomState::new().hash_one("CivCraft world")
}

/// Initialize the campaign stream from Freeciv's 32-bit seed domain and draw
/// the separate map seed before the generator snapshots gameplay randomness.
/// The full `u64` remains the CivCraft world identity; only its low 32 bits
/// seed the Freeciv-compatible RNG.
fn campaign_randomness(game_seed: u64) -> (u32, GameRng) {
    let mut gameplay_rng = GameRng::new(game_seed as u32);
    let map_seed = draw_map_seed(&mut gameplay_rng);
    (map_seed, gameplay_rng)
}

/// Matches `map_fractal_generate()` when the ruleset leaves `mapseed` unset.
/// Each call consumes one gameplay draw and retries only for the zero seed.
///
/// Follows Freeciv's map seed draw order.
fn draw_map_seed(gameplay_rng: &mut GameRng) -> u32 {
    loop {
        let map_seed = gameplay_rng.draw(u32::MAX) & (u32::MAX >> 1);
        if map_seed != 0 {
            return map_seed;
        }
    }
}

// Keep map draws on the same tested Freeciv primitive while maintaining an
// independent state from campaign/gameplay randomness.
struct MapRng {
    state: GameRng,
}

impl OceanDepthSettings {
    /// Uses the civ2civ3 unsafe-coast rule applied to Civ III terrain identities.
    fn unsafe_coast_for_terrain(self, terrain: Terrain) -> Option<bool> {
        match terrain {
            Terrain::Coast | Terrain::Lake => Some(self.lake_unsafe_coast),
            Terrain::Sea => Some(self.ocean_unsafe_coast),
            Terrain::Ocean => Some(self.deep_ocean_unsafe_coast),
            _ => None,
        }
    }
}

impl MapRng {
    fn new(seed: u64) -> Self {
        let folded_seed = seed as u32 ^ (seed >> 32) as u32;
        Self {
            state: GameRng::new(folded_seed),
        }
    }

    fn draw(&mut self, limit: u32) -> u32 {
        self.state.draw(limit)
    }

    fn below(&mut self, limit: i32) -> i32 {
        self.draw(limit as u32) as i32
    }
}

/// Civ III's Grassland (Shield) on generated campaign maps. The C2C3 terrain
/// table has no record for it. Assign the bonus after initial placement.
/// Civ III documents the variant but not its
/// frequency (`conquests.biq` TERR holds none), so the 1-in-4 share is the
/// same project heuristic. Tiles with a resource keep plain Grassland, and
/// the bonus variant remains eligible for start relocation.
fn place_bonus_grassland(tiles: &mut [GeneratedTile], rng: &mut MapRng) {
    for tile in tiles {
        if tile.terrain == Terrain::Grassland && tile.resource.is_none() && rng.below(4) == 0 {
            tile.terrain = Terrain::GrasslandShield;
        }
    }
}

trait BoundedRandom {
    fn below(&mut self, limit: i32) -> i32;
}

impl BoundedRandom for MapRng {
    fn below(&mut self, limit: i32) -> i32 {
        MapRng::below(self, limit)
    }
}

impl BoundedRandom for GameRng {
    fn below(&mut self, limit: i32) -> i32 {
        self.draw(limit as u32) as i32
    }
}

// Freeciv scales elevation by cumulative frequency, keeping ties together.
/// Replaces raw values with percentile-like ranks while preserving ties.
fn rank_field(values: &mut [i32], maximum: i32) {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    for value in values {
        *value =
            sorted.partition_point(|other| other <= value) as i32 * maximum / sorted.len() as i32;
    }
}

const COLD: i32 = 85;
fn random_tile<R: BoundedRandom>(
    count: usize,
    rng: &mut R,
    eligible: impl Fn(usize) -> bool,
) -> Option<usize> {
    for _ in 0..count / 10 {
        let tile = rng.below(count as i32) as usize;
        if eligible(tile) {
            return Some(tile);
        }
    }
    let candidates: Vec<_> = (0..count).filter(|&tile| eligible(tile)).collect();
    if candidates.is_empty() {
        None
    } else {
        Some(candidates[rng.below(candidates.len() as i32) as usize])
    }
}

/// Freeciv's `rand_map_pos_filtered` sampling contract, adapted to CivCraft's
/// flattened X-wrap/bounded-Y tile array. After count/10 random probes, its
/// fallback draws once from eligible positions in map order.
///
/// Follows Freeciv's filtered random map position draw.
fn filtered_rand_map_pos<R: BoundedRandom>(
    count: usize,
    rng: &mut R,
    eligible: impl Fn(usize) -> bool,
) -> Option<usize> {
    let max_tries = count / 10; // Freeciv ACTIVITY_FACTOR is 10.
    let mut tries = 0;
    loop {
        let tile = rng.below(count as i32) as usize;
        if eligible(tile) {
            return Some(tile);
        }
        tries += 1;
        if tries >= max_tries {
            break;
        }
    }
    let candidates: Vec<_> = (0..count).filter(|&tile| eligible(tile)).collect();
    if candidates.is_empty() {
        None
    } else {
        Some(candidates[rng.below(candidates.len() as i32) as usize])
    }
}

#[cfg(test)]
mod base_terrain_tests {
    use super::*;

    #[test]
    fn generated_feature_tiles_keep_their_assigned_biome_and_relief_ground() {
        // Genesis blends relief into grassland and keeps cold forest
        // over tundra. Desert is open or carries flood plains.
        let mut forest_bases = std::collections::HashSet::new();
        for seed in 1..=12 {
            let map = generate(seed);
            for tile in map.tiles {
                let expected = match tile.terrain {
                    Terrain::Coast | Terrain::Lake => TerrainBase::Coast,
                    Terrain::Sea => TerrainBase::Sea,
                    Terrain::Ocean => TerrainBase::Ocean,
                    Terrain::Forest => {
                        assert!(matches!(
                            tile.base_terrain,
                            TerrainBase::Grassland | TerrainBase::Plains | TerrainBase::Tundra
                        ));
                        forest_bases.insert(tile.base_terrain as u8);
                        continue;
                    }
                    Terrain::Desert | Terrain::FloodPlains => TerrainBase::Desert,
                    Terrain::Plains => TerrainBase::Plains,
                    Terrain::Tundra => TerrainBase::Tundra,
                    Terrain::Glacier => panic!("unexpected glacier"),
                    _ => TerrainBase::Grassland,
                };
                assert_eq!(
                    tile.base_terrain, expected,
                    "{:?}, seed {seed}",
                    tile.terrain
                );
            }
        }
        assert_eq!(forest_bases.len(), 3);
    }

    #[test]
    fn custom_map_dimensions_flow_through_generation() {
        let wrap = MapWrap::with_dimensions(80, 60).unwrap();
        let map = generate_with_wrap(43, wrap);
        assert_eq!(map.map_wrap, wrap);
        assert_eq!(map.tiles.len(), 80 * 60);
        assert!(
            map.starts
                .iter()
                .all(|start| { (0..80).contains(&start.0) && (1..59).contains(&start.1) })
        );
        assert!(map.tiles[..80].iter().all(|tile| tile.terrain.is_water()));
        assert!(
            map.tiles[80 * 59..]
                .iter()
                .all(|tile| tile.terrain.is_water())
        );
    }
}

struct Generator {
    wrap: MapWrap,
    civilization_count: usize,
}

/// Inputs for generating a Genesis world from a prepared campaign stream.
pub struct MapGenerationRequest {
    /// The caller-provided campaign/game seed, preserved as a 64-bit world ID.
    pub seed: u64,
    pub map_seed: u32,
    /// Gameplay RNG after Freeciv's unconditional map-seed draw.
    pub gameplay_rng: GameRng,
    pub wrap: MapWrap,
    pub settings: WorldSettings,
    pub civilization_count: usize,
    /// Search for a layout matching the requested landform.
    pub enforce_landform: bool,
}

fn map_generation_request(
    seed: u64,
    wrap: MapWrap,
    settings: WorldSettings,
    civilization_count: usize,
) -> MapGenerationRequest {
    let (map_seed, gameplay_rng) = campaign_randomness(seed);
    MapGenerationRequest {
        seed,
        map_seed,
        gameplay_rng,
        wrap,
        settings,
        civilization_count,
        enforce_landform: true,
    }
}

/// Generates a world using the default horizontal-wrap topology.
pub fn generate(seed: u64) -> GeneratedMap {
    generate_with_wrap(seed, MapWrap::X)
}
/// Generates a reproducible world using `wrap` from the start of generation.
pub fn generate_with_wrap(seed: u64, wrap: MapWrap) -> GeneratedMap {
    let request = map_generation_request(
        seed,
        wrap,
        WorldSettings::default(),
        crate::world::DEFAULT_CIVILIZATION_COUNT,
    );
    generate_from_request(request)
}

pub fn generate_for_map_size(seed: u64, map_size: MapSize) -> GeneratedMap {
    generate_with_settings(seed, map_size, WorldSettings::default())
}

/// Generate a named or custom world with the requested controls.
pub fn generate_with_settings(
    seed: u64,
    map_size: MapSize,
    settings: WorldSettings,
) -> GeneratedMap {
    let wrap = map_size
        .topology()
        .expect("validated map size has valid dimensions");
    generate_from_request(map_generation_request(
        seed,
        wrap,
        settings,
        map_size.civilization_count(),
    ))
}

/// Generate a world using an explicit map seed and campaign stream.
pub fn generate_from_request(request: MapGenerationRequest) -> GeneratedMap {
    assert!((4..=16).contains(&request.civilization_count));
    genesis::generate(request, 4)
}

#[cfg(test)]
mod tests;
