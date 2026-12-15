//! Deterministic world generation from a seed and a fixed map topology.
//!
//! Generation builds terrain elevation and climate, classifies land and water,
//! places rivers and extras, and selects starting locations. The map RNG is
//! separate from the campaign RNG stored in [`GeneratedMap`], so generation
//! draws do not shift later gameplay randomness. The submodules split terrain
//! shaping, river drainage, and placement/scoring while sharing the same
//! wrapped-coordinate rules.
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

/// Named world sizes and custom dimensions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MapSize {
    Tiny,
    Small,
    #[default]
    Standard,
    Large,
    Huge,
    Custom(i32, i32),
}

impl MapSize {
    pub fn topology(self) -> Result<MapWrap, String> {
        // Conquests WSIZ counts both x parities. Each staggered row stores
        // half that width. Custom dimensions already count playable tiles.
        let (width, height) = match self {
            Self::Tiny => (30, 60),
            Self::Small => (40, 80),
            Self::Standard => (50, 100),
            Self::Large => (65, 130),
            Self::Huge => (80, 160),
            Self::Custom(width, height) => (width, height),
        };
        MapWrap::with_dimensions(width, height)
    }

    pub const fn civilization_count(self) -> usize {
        match self {
            Self::Tiny => 4,
            Self::Small => 6,
            Self::Standard => 8,
            Self::Large => 12,
            Self::Huge => 16,
            // Custom dimensions have no fixed Civ III preset count; use the
            // Standard roster until the UI exposes an explicit civilization
            // selector for custom maps.
            Self::Custom(_, _) => 8,
        }
    }
}

impl std::str::FromStr for MapSize {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "tiny" => Ok(Self::Tiny),
            "small" => Ok(Self::Small),
            "standard" => Ok(Self::Standard),
            "large" => Ok(Self::Large),
            "huge" => Ok(Self::Huge),
            dimensions => {
                let (width, height) = dimensions
                    .split_once('x')
                    .and_then(|(width, height)| {
                        Some((width.parse::<i32>().ok()?, height.parse::<i32>().ok()?))
                    })
                    .ok_or_else(|| {
                        "map size must be tiny, small, standard, large, huge, or WIDTHxHEIGHT"
                            .to_owned()
                    })?;
                MapWrap::with_dimensions(width, height)?;
                Ok(Self::Custom(width, height))
            }
        }
    }
}

impl std::fmt::Display for MapSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tiny => f.write_str("tiny"),
            Self::Small => f.write_str("small"),
            Self::Standard => f.write_str("standard"),
            Self::Large => f.write_str("large"),
            Self::Huge => f.write_str("huge"),
            Self::Custom(width, height) => write!(f, "{width}x{height}"),
        }
    }
}

/// Ocean coverage percentage choices for world generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum OceanCoverage {
    Percent60,
    #[default]
    Percent70,
    Percent80,
}

impl OceanCoverage {
    pub const fn percent(self) -> i32 {
        match self {
            Self::Percent60 => 60,
            Self::Percent70 => 70,
            Self::Percent80 => 80,
        }
    }
}

impl std::str::FromStr for OceanCoverage {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "60" => Ok(Self::Percent60),
            "70" => Ok(Self::Percent70),
            "80" => Ok(Self::Percent80),
            _ => Err("ocean coverage must be 60, 70, or 80".into()),
        }
    }
}

/// Climate choices for world generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Climate {
    Arid,
    #[default]
    Normal,
    Wet,
}

impl std::str::FromStr for Climate {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "arid" => Ok(Self::Arid),
            "normal" => Ok(Self::Normal),
            "wet" => Ok(Self::Wet),
            _ => Err("climate must be arid, normal, or wet".into()),
        }
    }
}

/// World age controls the amount of hilly and mountainous terrain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum WorldAge {
    Billion3,
    #[default]
    Billion4,
    Billion5,
}

impl WorldAge {
    pub const fn billions(self) -> u8 {
        match self {
            Self::Billion3 => 3,
            Self::Billion4 => 4,
            Self::Billion5 => 5,
        }
    }
}
impl std::str::FromStr for WorldAge {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "3" => Ok(Self::Billion3),
            "4" => Ok(Self::Billion4),
            "5" => Ok(Self::Billion5),
            _ => Err("world age must be 3, 4, or 5 billion years".into()),
        }
    }
}

/// Landmass scale choices for world generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Landform {
    Archipelago,
    #[default]
    Continents,
    Pangaea,
}

impl std::str::FromStr for Landform {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "archipelago" => Ok(Self::Archipelago),
            "continents" => Ok(Self::Continents),
            "pangaea" => Ok(Self::Pangaea),
            _ => Err("landform must be archipelago, continents, or pangaea".into()),
        }
    }
}

/// Global temperature choices for world generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Temperature {
    Cool,
    #[default]
    Temperate,
    Warm,
}

impl std::str::FromStr for Temperature {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "cool" => Ok(Self::Cool),
            "temperate" => Ok(Self::Temperate),
            "warm" => Ok(Self::Warm),
            _ => Err("temperature must be cool, temperate, or warm".into()),
        }
    }
}

/// Generator-agnostic world-generation choices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorldSettings {
    pub ocean_coverage: OceanCoverage,
    pub climate: Climate,
    pub age: WorldAge,
    pub landform: Landform,
    pub temperature: Temperature,
}

mod defaults;
mod genesis;
pub use genesis::GenesisMapGenerator;
mod placement;
mod shape;
mod terrain;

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
/// table has no record for it, so the campaign path only makes plain
/// Grassland; this turns some of it into the bonus variant afterwards, as the
/// legacy terrain pass does. Civ III documents the variant but not its
/// frequency (`conquests.biq` TERR holds none), so the 1-in-4 share is the
/// same project heuristic. Tiles with a resource keep plain Grassland, and
/// start scoring already reads the bonus variant as Grassland.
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

impl WorldSettings {
    /// Land share of the map, in percent.
    fn land_percent(self) -> i32 {
        100 - self.ocean_coverage.percent()
    }

    /// Height threshold between water and land on the 0-1000 scale.
    fn shore(self) -> i32 {
        1000 * self.ocean_coverage.percent() / 100
    }
}

impl Generator {
    #[cfg(test)]
    fn index(&self, x: i32, y: i32) -> usize {
        let (x, y) = self.wrap.normalize(x, y).expect("generator tile is real");
        self.wrap.index(x, y)
    }

    fn is_polar_cap_tile(&self, tile: usize) -> bool {
        let (_, y) = self.wrap.position(tile);
        y < 2 || y >= self.wrap.height() - 2
    }
}

impl Generator {
    fn neighbors(&self, tile: usize) -> impl Iterator<Item = usize> + use<> {
        let wrap = self.wrap;
        let (x, y) = wrap.position(tile);
        (0..EIGHT_WAY_DIRS.len()).filter_map(move |direction| {
            wrap.eight_way_neighbor(x, y, direction)
                .map(|(nx, ny)| wrap.index(nx, ny))
        })
    }

    fn within(&self, tile: usize, radius: i32) -> impl Iterator<Item = usize> + use<> {
        let wrap = self.wrap;
        let (x, y) = wrap.position(tile);
        let tiles = wrap.tiles_within_steps_shared(x, y, radius);
        (0..tiles.len()).map(move |index| {
            let (nx, ny, _) = tiles[index];
            wrap.index(nx, ny)
        })
    }

    fn distance(&self, a: usize, b: usize) -> i32 {
        let (ax, ay) = self.wrap.position(a);
        let (bx, by) = self.wrap.position(b);
        self.wrap.step_distance(ax, ay, bx, by)
    }
}

impl Generator {
    fn components(&self, terrain: &[Terrain], water: bool) -> Vec<Vec<usize>> {
        self.connected_regions(|i| terrain[i].is_water() == water)
    }

    fn connected_regions(&self, include: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
        let mut visited = vec![false; self.wrap.tile_count()];
        let mut groups = Vec::new();
        for tile in 0..self.wrap.tile_count() {
            if visited[tile] || !include(tile) {
                continue;
            }
            let mut group = vec![tile];
            visited[tile] = true;
            let mut cursor = 0;
            while cursor < group.len() {
                for next in self.neighbors(group[cursor]) {
                    if !visited[next] && include(next) {
                        visited[next] = true;
                        group.push(next);
                    }
                }
                cursor += 1;
            }
            groups.push(group);
        }
        groups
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

impl Generator {
    /// Genesis uses a wrapped midpoint field to vary the continental shelf.
    /// Algorithm source: Freeciv `server/generator/height_map.c` (GPL-2.0-or-later).
    fn shelf_detail_field(&self, rng: &mut MapRng, divisions: i32) -> Vec<i32> {
        let divisions = divisions.max(2);
        let width = self.wrap.width();
        let height = self.wrap.height();
        let xmax = width;
        let ymax = height - 1;
        let step = width + height;
        // Freeciv uses zero as the unset sentinel for shared midpoints.
        let mut values = vec![0; self.wrap.tile_count()];

        for x_current in 0..divisions {
            for y_current in 0..=divisions {
                let x = x_current * xmax / divisions;
                let y = y_current * ymax / divisions;
                let tile = self.wrap.index(x, y);
                values[tile] = rng.below(2 * step) - step;
            }
        }

        for x_current in 0..divisions {
            for y_current in 0..divisions {
                let xl = x_current * xmax / divisions;
                let yt = y_current * ymax / divisions;
                let xr = (x_current + 1) * xmax / divisions;
                let yb = (y_current + 1) * ymax / divisions;
                self.fractal_subdivide(&mut values, rng, step, xl, yt, xr, yb);
            }
        }

        for value in &mut values {
            *value = 8 * *value + rng.below(4) - 2;
        }
        rank_field(&mut values, 1000);
        values
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Recursive subdivision carries the height field, RNG, step, and rectangular bounds."
    )]
    /// Follows Freeciv's fractal midpoint subdivision.
    fn fractal_subdivide(
        &self,
        values: &mut [i32],
        rng: &mut MapRng,
        step: i32,
        xl: i32,
        yt: i32,
        xr: i32,
        yb: i32,
    ) {
        if xr - xl <= 0 || yb - yt <= 0 || (xr - xl == 1 && yb - yt == 1) {
            return;
        }
        let xmid = (xl + xr) / 2;
        let ymid = (yt + yb) / 2;
        let left = xl.rem_euclid(self.wrap.width());
        let right = xr.rem_euclid(self.wrap.width());
        let top_left = self.fractal_value(values, left, yt);
        let top_right = self.fractal_value(values, right, yt);
        let bottom_left = self.fractal_value(values, left, yb);
        let bottom_right = self.fractal_value(values, right, yb);
        let reduced_step = 2 * step / 3;

        self.set_fractal_value(values, rng, step, xmid, yt, (top_left + top_right) / 2);
        self.set_fractal_value(
            values,
            rng,
            step,
            xmid,
            yb,
            (bottom_left + bottom_right) / 2,
        );
        self.set_fractal_value(values, rng, step, xl, ymid, (top_left + bottom_left) / 2);
        self.set_fractal_value(values, rng, step, xr, ymid, (top_right + bottom_right) / 2);
        self.set_fractal_value(
            values,
            rng,
            step,
            xmid,
            ymid,
            (top_left + top_right + bottom_left + bottom_right) / 4,
        );

        self.fractal_subdivide(values, rng, reduced_step, xl, yt, xmid, ymid);
        self.fractal_subdivide(values, rng, reduced_step, xl, ymid, xmid, yb);
        self.fractal_subdivide(values, rng, reduced_step, xmid, yt, xr, ymid);
        self.fractal_subdivide(values, rng, reduced_step, xmid, ymid, xr, yb);
    }

    fn fractal_value(&self, values: &[i32], x: i32, y: i32) -> i32 {
        values[self.wrap.index(x, y)]
    }

    fn near_bounded_edge(&self, y: i32) -> bool {
        // `near_singularity()` uses the city radius (2 map tiles) on an
        // unwrapped axis. CivCraft has no wrapped-Y topology.
        y < 2 || y >= self.wrap.height() - 2
    }

    fn set_fractal_value(
        &self,
        values: &mut [i32],
        rng: &mut MapRng,
        step: i32,
        x: i32,
        y: i32,
        midpoint: i32,
    ) {
        let tile = self.wrap.index(x, y);
        // Freeciv evaluates the jitter before checking whether this midpoint
        // is shared or near a singular edge, so every invocation consumes a
        // map-stream draw even when its value is discarded.
        let jittered = midpoint + rng.below(step) - step / 2;
        if !self.near_bounded_edge(y) && values[tile] == 0 {
            values[tile] = jittered;
        }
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

/// Inputs shared by interchangeable map-generation implementations.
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

/// Produces a complete campaign map from validated world-generation inputs.
pub trait MapGenerator {
    fn generate(&self, request: MapGenerationRequest) -> GeneratedMap;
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
    generate_with_map_generator(&GenesisMapGenerator, request)
}

pub fn generate_for_map_size(seed: u64, map_size: MapSize) -> GeneratedMap {
    generate_for_map_size_with(
        &GenesisMapGenerator,
        seed,
        map_size,
        WorldSettings::default(),
    )
}

/// Generates a map through the selected implementation for a named or custom map size.
pub fn generate_for_map_size_with(
    map_generator: &dyn MapGenerator,
    seed: u64,
    map_size: MapSize,
    settings: WorldSettings,
) -> GeneratedMap {
    let wrap = map_size
        .topology()
        .expect("validated map size has valid dimensions");
    generate_with_map_generator(
        map_generator,
        map_generation_request(seed, wrap, settings, map_size.civilization_count()),
    )
}

/// Generates a world through an explicitly selected map-generation implementation.
pub fn generate_with_map_generator(
    map_generator: &dyn MapGenerator,
    request: MapGenerationRequest,
) -> GeneratedMap {
    assert!((4..=16).contains(&request.civilization_count));
    map_generator.generate(request)
}

#[cfg(test)]
mod tests;
