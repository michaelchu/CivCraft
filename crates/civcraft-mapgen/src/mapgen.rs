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
use fractal_settings::{FractalParameters, FractalRuleset};
use landmass::{FractalLandmass, Landmass, OpenSimplexLandmass};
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

    fn relief_bands(self) -> (i32, i32, i32, i32, i32) {
        match self {
            Self::Billion3 => (150, 300, 600, 750, 5),
            Self::Billion4 => (200, 300, 650, 750, 3),
            Self::Billion5 => (230, 300, 680, 750, 1),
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

impl Landform {
    // OpenCiv3's world setup uses these scales for its landmass field.
    fn noise_scale(self) -> f64 {
        match self {
            Self::Archipelago => 0.2,
            Self::Continents => 0.05,
            Self::Pangaea => 0.02,
        }
    }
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

impl Temperature {
    // OpenCiv3's AssignBiomes uses percentile bands and a latitude cutoff for
    // tundra. Latitude is represented here as 0 at the poles and 1000 at the
    // equator, the inverse of absolute degrees latitude.
    fn biome_bands(self, climate: Climate) -> (i32, i32, i32, i32, i32, i32, i32) {
        let (tundra_low, tundra_high, tundra_latitude, plains_high, desert_high) = match self {
            Self::Cool => (700, 930, 500, 300, 600),
            Self::Temperate => (770, 930, 344, 350, 650),
            Self::Warm => (830, 930, 267, 400, 700),
        };
        let (plains_boost, desert_boost) = if climate == Climate::Arid {
            (80, 50)
        } else {
            (0, 0)
        };
        (
            tundra_low,
            tundra_high,
            tundra_latitude,
            150,
            plains_high + plains_boost,
            450,
            desert_high + desert_boost,
        )
    }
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
mod fractal_settings;
mod genesis;
pub use genesis::GenesisMapGenerator;
mod landmass;
mod noise;
mod placement;
mod rivers;
mod shape;
mod temperature;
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

/// `srv_main.c` retries an unsuitable random map at most three times.
///
/// Freeciv retries map generation this many times.
const MAPGEN_MAX_ATTEMPTS: usize = 3;

// Keep map draws on the same tested Freeciv primitive while maintaining an
// independent state from campaign/gameplay randomness.
struct MapRng {
    state: GameRng,
}

impl OceanDepthSettings {
    /// Map C2C3's depth-ranked ocean terrains to Civ III's water labels.
    /// The shallow band up to C2C3's Ocean depth becomes Civ III Coast, the
    /// next band becomes Sea, and deeper water becomes Ocean. Depth-zero lakes
    /// are still assigned separately by the small-basin pass.
    ///
    /// Maps civ2civ3 ocean depth bands onto Civ III water terrains.
    fn ocean_for_depth(self, depth: i32) -> Terrain {
        if depth < self.ocean {
            Terrain::Coast
        } else if depth < self.deep_ocean {
            Terrain::Sea
        } else {
            Terrain::Ocean
        }
    }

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

    fn lowland(self) -> i32 {
        self.shore() + (1000 - self.shore()) * 28 / 100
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

    fn cardinal_neighbors(&self, tile: usize) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = self.wrap.position(tile);
        (0..EIGHT_WAY_DIRS.len())
            .step_by(2)
            .filter_map(move |direction| {
                self.wrap
                    .eight_way_neighbor(x, y, direction)
                    .map(|(nx, ny)| self.wrap.index(nx, ny))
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
    fn height_field(&self, seed: u64, scale: f64) -> Vec<i32> {
        const NOISE_WIDTH: i32 = 128;
        const NOISE_HEIGHT: i32 = 64;
        let noise = noise::OpenSimplex3::new(seed);
        let x_radius = f64::from(NOISE_WIDTH) / (std::f64::consts::PI * 2.0);
        // OpenCiv3 generates and globally normalizes a fixed 128x64 field,
        // then nearest-samples it at map coordinates. Keeping that order
        // matters: normalizing only the samples for one map size changes the
        // height thresholds when the map is resized.
        let mut source = Vec::with_capacity((NOISE_WIDTH * NOISE_HEIGHT) as usize);
        for y in 0..NOISE_HEIGHT {
            for x in 0..NOISE_WIDTH {
                let theta = f64::from(x) / f64::from(NOISE_WIDTH) * std::f64::consts::TAU;
                let mut amplitude = 1.0;
                let mut frequency = 1.0;
                let mut value = 0.0;
                for octave in 0..8 {
                    let octave_scale = scale * frequency;
                    let offset = f64::from(octave) * 1000.0;
                    let sample_x = 1000.0 + octave_scale * x_radius * theta.sin() + offset;
                    let sample_y = 1000.0 + octave_scale * x_radius * theta.cos() + offset;
                    let sample_z = 1000.0 + octave_scale * f64::from(y) + offset;
                    value += noise.sample(sample_x, sample_y, sample_z) * amplitude;
                    amplitude *= 0.5;
                    frequency *= 2.0;
                }
                let normalized_y = f64::from(y) / f64::from(NOISE_HEIGHT - 1);
                let polar_distance = (normalized_y - 0.5).abs() * 2.0;
                value *= 1.0 - polar_distance * polar_distance;
                source.push(value);
            }
        }
        let min = source.iter().copied().fold(f64::INFINITY, f64::min);
        let max = source.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let range = max - min;
        let source: Vec<i32> = source
            .into_iter()
            .map(|value| (((value - min) / range).clamp(0.0, 1.0) * 255.0) as i32)
            .collect();

        (0..self.wrap.tile_count())
            .map(|tile| {
                let (map_x, map_y) = self.wrap.position(tile);
                let x = (map_x * NOISE_WIDTH / self.wrap.width()) as usize;
                let y = (map_y * NOISE_HEIGHT / self.wrap.height()) as usize;
                source[y * NOISE_WIDTH as usize + x]
            })
            .collect()
    }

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

const VERY_COLD: i32 = 56;
const COLD: i32 = 85;
const TROPICAL: i32 = 572;

impl Generator {
    fn colatitude(&self, tile: usize) -> i32 {
        let (_, y) = self.wrap.position(tile);
        let latitude = (1000.0 - 2000.0 * f64::from(y) / f64::from(self.wrap.height() - 1)) as i32;
        1000 - latitude.abs()
    }

    fn taper_polar_landmass(&self, heights: &mut [i32], seed: u64) {
        let width = self.wrap.width();
        let height = self.wrap.height();
        let band_depth = (f64::from(height) * 0.10).clamp(5.0, 12.0);
        // Sample a 3D noise field around a circle so the displacement is smooth
        // across the horizontal wrap seam. Two scales make broad inlets and
        // headlands without giving each longitude an independent offset.
        let boundary_noise = noise::OpenSimplex3::new(seed ^ 0x706f_6c61_725f_6564);
        let broad_radius = f64::from(width) / (std::f64::consts::TAU * 24.0);
        let detail_radius = f64::from(width) / (std::f64::consts::TAU * 11.0);

        for x in 0..width {
            let longitude = std::f64::consts::TAU * f64::from(x) / f64::from(width);
            let (cos_longitude, sin_longitude) = (longitude.cos(), longitude.sin());
            let polar_depth = |hemisphere| {
                let broad = boundary_noise.sample(
                    broad_radius * cos_longitude,
                    hemisphere,
                    broad_radius * sin_longitude,
                );
                let detail = boundary_noise.sample(
                    detail_radius * cos_longitude,
                    hemisphere + 17.3,
                    detail_radius * sin_longitude,
                );
                (band_depth + 0.65 * band_depth * broad + 0.30 * band_depth * detail)
                    .clamp(band_depth * 0.45, band_depth * 1.8)
            };
            let north_depth = polar_depth(-11.7);
            let south_depth = polar_depth(23.9);

            for y in 0..height {
                let (edge_distance, local_depth) = if y < height / 2 {
                    (f64::from(y), north_depth)
                } else {
                    (f64::from(height - 1 - y), south_depth)
                };
                let t = ((local_depth - edge_distance) / local_depth).clamp(0.0, 1.0);
                let smooth_taper = t * t * (3.0 - 2.0 * t);
                let attenuation = 1.0 - 0.95 * smooth_taper;
                let tile = self.wrap.index(x, y);
                heights[tile] = (f64::from(heights[tile]) * attenuation).round() as i32;
            }
        }
    }
}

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

impl Generator {}

impl Generator {}

impl Generator {
    pub fn generate(
        &self,
        world: WorldSettings,
        game_seed: u64,
        map_seed: u32,
        gameplay_rng: GameRng,
    ) -> GeneratedMap {
        self.generate_with_landmass(
            game_seed,
            map_seed,
            gameplay_rng,
            &OpenSimplexLandmass(world),
        )
    }

    /// Runs the shared passes; `landmass` supplies the generator-specific steps.
    fn generate_with_landmass(
        &self,
        game_seed: u64,
        map_seed: u32,
        gameplay_rng: GameRng,
        landmass: &impl Landmass,
    ) -> GeneratedMap {
        let map_seed_u64 = u64::from(map_seed);
        let (relief, biome_field) = landmass.terrain_fields(self, map_seed_u64);
        let start_temperature = landmass.start_temperature(self);
        let placement = landmass.placement();
        let map_settings = placement.map(|inputs| inputs.map_settings);
        let terrain_properties = placement.map(|inputs| inputs.terrain_properties);
        let start_scoring_settings = placement.map(|inputs| inputs.start_scoring_settings);
        let mut attempt = 0_usize;
        let mut gameplay_rng = gameplay_rng;
        let mut current_map_seed = map_seed;
        loop {
            let water_seed = landmass.attempt_seed(
                attempt,
                map_seed_u64,
                &mut current_map_seed,
                &mut gameplay_rng,
            );
            // Freeciv seeds one map-generation stream, then continues it
            // through height, relief, terrain, rivers, water depth, and extras.
            let (field, mut rng) = self.shaped_height_field(landmass, water_seed);
            let terrain_source = landmass.terrain_source(self, &field);
            let heights = &field.heights;
            let (mut terrain, mut base_terrain, temperature) = self.terrain_pass(
                heights,
                field.water_heights(),
                &relief,
                &biome_field,
                field.land_mask.as_deref(),
                &terrain_source,
                field.ocean_coverage,
                &mut rng,
            );
            landmass.assign_water(self, &mut terrain, &field);
            let mut tiles: Vec<_> = terrain
                .iter()
                .copied()
                .enumerate()
                .map(|(index, terrain)| GeneratedTile {
                    terrain,
                    base_terrain: base_terrain[index],
                    altitude: heights[index],
                    hut: false,
                    river: false,
                    river_edges: 0,
                    resource: None,
                })
                .collect();
            self.place_rivers(&mut tiles, heights, &temperature, &terrain_source, &mut rng);
            landmass.finish_water(self, &mut terrain, &mut rng);
            for (index, (tile, &terrain)) in tiles.iter_mut().zip(&terrain).enumerate() {
                tile.terrain = terrain;
                if terrain.is_water() {
                    base_terrain[index] = match terrain {
                        Terrain::Coast | Terrain::Lake => TerrainBase::Coast,
                        Terrain::Sea => TerrainBase::Sea,
                        Terrain::Ocean => TerrainBase::Ocean,
                        _ => base_terrain[index],
                    };
                }
                tile.base_terrain = base_terrain[index];
            }
            // In Civ III, Flood Plains are a desert terrain variant on river
            // tiles. Rivers are represented per tile here, so use the marked
            // river tiles as the closest direct equivalent.
            for (index, tile) in tiles.iter_mut().enumerate() {
                if tile.terrain == Terrain::Desert && tile.river {
                    tile.terrain = Terrain::FloodPlains;
                    terrain[index] = Terrain::FloodPlains;
                }
            }
            prune_river_edges(self.wrap, &mut tiles);
            self.place_resources(&mut tiles, &mut rng, map_settings, terrain_properties);
            self.place_huts(&mut tiles, &mut rng, map_settings, terrain_properties);
            // Freeciv restores the game-seeded stream after map generation.
            // CivCraft currently omits Freeciv nation/leader selection draws,
            // but the map-seed draw has already advanced this saved state.
            let mut start_rng = gameplay_rng.clone();
            if let Some(starts) = self.start_positions(
                &terrain,
                &tiles,
                &temperature,
                start_temperature.as_ref(),
                terrain_properties,
                start_scoring_settings,
                placement::StartDistribution::Freeciv,
                &mut start_rng,
            ) {
                landmass.after_starts(self, &tiles, &mut start_rng);
                // After the starts, so the variant changes no start site.
                if terrain_properties.is_some() {
                    place_bonus_grassland(&mut tiles, &mut rng);
                }
                return GeneratedMap {
                    seed: game_seed,
                    map_seed: current_map_seed,
                    map_wrap: self.wrap,
                    game_random: start_rng,
                    tiles,
                    starts,
                    civilization_count: self.civilization_count,
                };
            }
            landmass.on_failed_attempt(attempt, &mut gameplay_rng, start_rng);
            attempt += 1;
        }
    }

    /// Freeciv's FRACTAL generator uses recursive midpoint displacement over
    /// a coarse grid, then ranks the field by cumulative frequency into
    /// `[0, 1000]`. This adapts its X-wrapped, bounded-Y topology before the
    /// CivCraft terrain, feature, and resource passes.
    /// C2C3 sets `flatpoles=0`; its latitude-sensitive pole-midpoint branch is
    /// not replicated because CivCraft applies its ocean-only edge afterward.
    /// Algorithm source: Freeciv `server/generator/height_map.c` (GPL-2.0-or-later).
    ///
    /// Follows Freeciv's fractal height generator.
    fn fractal_height_field(
        &self,
        rng: &mut MapRng,
        divisions: i32,
        land_percent: i32,
        avoid_bounded_edges: bool,
    ) -> Vec<i32> {
        let divisions = divisions.max(2);
        let width = self.wrap.width();
        let height = self.wrap.height();
        let xmax = width;
        let ymax = height - 1;
        let step = width + height;
        let avoid_edge = (100 - land_percent) * step / 100 + step / 3;
        // Freeciv uses zero as the unset sentinel for shared midpoints.
        let mut values = vec![0; self.wrap.tile_count()];

        for x_current in 0..divisions {
            for y_current in 0..=divisions {
                let x = x_current * xmax / divisions;
                let y = y_current * ymax / divisions;
                let tile = self.wrap.index(x, y);
                let mut value = rng.below(2 * step) - (2 * step) / 2;
                if avoid_bounded_edges && self.near_bounded_edge(y) {
                    value -= avoid_edge;
                }
                values[tile] = value;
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

/// Freeciv-native inputs of one fractal generation.
#[derive(Clone, Copy)]
struct FractalConfig<'a> {
    settings: MapGenerationSettings,
    water_depths: OceanDepthSettings,
    divisions: i32,
    landform: Option<Landform>,
    terrain_properties: &'a [TerrainMapgenProperties],
    start_scoring_settings: StartPositionScoringSettings,
}

/// Follows Freeciv's land mask derivation.
fn fractal_land_mask(heights: &[i32], settings: MapGenerationSettings) -> Vec<bool> {
    let shore = settings.shore_level();
    heights.iter().map(|&height| height >= shore).collect()
}

#[cfg(test)]
mod base_terrain_tests {
    use super::*;

    #[test]
    fn generated_feature_tiles_keep_their_assigned_biome_and_relief_ground() {
        let request = map_generation_request(
            42,
            MapWrap::X,
            WorldSettings::default(),
            crate::world::DEFAULT_CIVILIZATION_COUNT,
        );
        let map = generate_with_map_generator(&OpenSimplexMapGenerator, request);
        let mut feature_count = 0;
        let mut base_ground_seen = [false; 4];
        for tile in &map.tiles {
            let expected_water_ground = match tile.terrain {
                Terrain::Coast | Terrain::Lake => Some(TerrainBase::Coast),
                Terrain::Sea => Some(TerrainBase::Sea),
                Terrain::Ocean => Some(TerrainBase::Ocean),
                _ => None,
            };
            if let Some(expected) = expected_water_ground {
                assert_eq!(tile.base_terrain, expected);
            }
            if TerrainBase::is_feature_terrain(tile.terrain) {
                let index = match tile.base_terrain {
                    TerrainBase::Grassland => 0,
                    TerrainBase::Plains => 1,
                    TerrainBase::Desert => 2,
                    TerrainBase::Tundra => 3,
                    _ => panic!(
                        "land feature {:?} has non-land base terrain {:?}",
                        tile.terrain, tile.base_terrain
                    ),
                };
                feature_count += 1;
                base_ground_seen[index] = true;
            }
        }
        assert!(feature_count > 0);
        assert!(base_ground_seen.into_iter().all(|seen| seen));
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
    /// Reroll the fractal landmass until it has the chosen landform. The
    /// fixed reference preset turns this off to keep its seeded maps.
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

/// Seeded OpenSimplex terrain and campaign-map implementation.
pub struct OpenSimplexMapGenerator;

/// Freeciv-inspired recursive fractal landmass field with CivCraft's
/// terrain, feature, river, resource, and starting-location passes.
///
/// Follows Freeciv's fractal map generator.
#[derive(Default)]
pub struct FractalMapGenerator {
    ruleset: FractalRuleset,
}

impl FractalMapGenerator {
    /// Generator that uses `ruleset` instead of the campaign ruleset defaults.
    #[cfg(test)]
    pub fn with_ruleset(ruleset: FractalRuleset) -> Self {
        Self { ruleset }
    }
}

/// Historical reference preset, retained for existing oracle fixtures. Its
/// maps are not rerolled to match a landform.
/// Generates a world using the default horizontal-wrap topology.
pub fn generate(seed: u64) -> GeneratedMap {
    generate_with_wrap(seed, MapWrap::X)
}
/// Generates a reproducible world using `wrap` from the start of generation.
pub fn generate_with_wrap(seed: u64, wrap: MapWrap) -> GeneratedMap {
    let mut request = map_generation_request(
        seed,
        wrap,
        WorldSettings::default(),
        crate::world::DEFAULT_CIVILIZATION_COUNT,
    );
    request.enforce_landform = false;
    generate_with_map_generator(&FractalMapGenerator::default(), request)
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

impl MapGenerator for OpenSimplexMapGenerator {
    fn generate(&self, request: MapGenerationRequest) -> GeneratedMap {
        let MapGenerationRequest {
            seed,
            map_seed,
            gameplay_rng,
            wrap,
            settings,
            civilization_count,
            enforce_landform: _,
        } = request;
        assert!((4..=16).contains(&civilization_count));
        let generator = Generator {
            wrap,
            civilization_count,
        };
        let map = generator.generate(settings, seed, map_seed, gameplay_rng);
        finalize_polar_ocean_boundary(&generator, settings.shore(), map_seed, map, None)
    }
}

impl MapGenerator for FractalMapGenerator {
    fn generate(&self, request: MapGenerationRequest) -> GeneratedMap {
        let MapGenerationRequest {
            seed,
            map_seed,
            gameplay_rng,
            wrap,
            settings,
            civilization_count,
            enforce_landform,
        } = request;
        assert!((4..=16).contains(&civilization_count));
        let FractalRuleset {
            map_generation_settings,
            terrain_properties,
            start_scoring_settings,
        } = &self.ruleset;
        terrain::validate_terrain_mappings(terrain_properties)
            .expect("mapgen terrains must map to CivCraft terrain identities");
        let FractalParameters {
            settings: map_generation_settings,
            divisions,
        } = FractalParameters::resolve(*map_generation_settings, settings, civilization_count);
        let generator = Generator {
            wrap,
            civilization_count,
        };
        let shore = map_generation_settings.shore_level();
        let water_depths = map_generation_settings.ocean_depths;
        let map = generator.generate_with_landmass(
            seed,
            map_seed,
            gameplay_rng,
            &FractalLandmass(FractalConfig {
                settings: map_generation_settings,
                water_depths,
                divisions,
                landform: enforce_landform.then_some(settings.landform),
                terrain_properties,
                start_scoring_settings: *start_scoring_settings,
            }),
        );
        finalize_polar_ocean_boundary(&generator, shore, map_seed, map, Some(water_depths))
    }
}

fn finalize_polar_ocean_boundary(
    generator: &Generator,
    shore: i32,
    map_seed: u32,
    mut map: GeneratedMap,
    fractal_water_depths: Option<OceanDepthSettings>,
) -> GeneratedMap {
    let wrap = generator.wrap;
    // The polar cap is a visual boundary in Civ III, not generated land.
    for (tile_index, tile) in map.tiles.iter_mut().enumerate() {
        if !generator.is_polar_cap_tile(tile_index) {
            continue;
        }
        tile.terrain = Terrain::Ocean;
        tile.base_terrain = TerrainBase::Ocean;
        tile.altitude = tile.altitude.min(shore - 1);
        tile.resource = None;
        tile.river = false;
        tile.river_edges = 0;
        tile.hut = false;
    }
    let mut terrain: Vec<_> = map.tiles.iter().map(|tile| tile.terrain).collect();
    if let Some(_water_depths) = fractal_water_depths {
        generator.finish_lake_pass(&mut terrain);
    } else {
        generator.finish_water(&mut terrain, &mut MapRng::new(u64::from(map_seed)));
    }
    for (tile, water) in map.tiles.iter_mut().zip(terrain) {
        tile.terrain = water;
        if water.is_water() {
            tile.base_terrain = match water {
                Terrain::Coast | Terrain::Lake => TerrainBase::Coast,
                Terrain::Sea => TerrainBase::Sea,
                Terrain::Ocean => TerrainBase::Ocean,
                _ => tile.base_terrain,
            };
        }
    }
    for (tile_index, tile) in map.tiles.iter_mut().enumerate() {
        if !generator.is_polar_cap_tile(tile_index) {
            continue;
        }
        tile.terrain = Terrain::Ocean;
        tile.base_terrain = TerrainBase::Ocean;
        tile.resource = None;
        tile.river = false;
        tile.hut = false;
    }
    prune_river_edges(wrap, &mut map.tiles);
    map
}

#[cfg(test)]
mod tests;
