//! Genesis generates physical fields in isolation, then exports ordinary Civ III
//! tiles. Only the generated tiles, starts and gameplay RNG reach campaign state.

use super::{
    GameRng, GeneratedMap, GeneratedTile, Generator, MapGenerationRequest, MapRng, Terrain,
    TerrainBase, WorldSettings, defaults, place_bonus_grassland, terrain,
};

mod biomes;
mod climate;
mod erosion;
mod geology;
mod ground;
mod hydrology;
mod relief;
mod resources;
mod shores;
mod starts;

// Equivalent compact width for a 1:2 map. Tiny has 30 columns, Small
// has 40 and Standard has 50. Custom maps use the same area scale.
fn compact_scale(g: &Generator) -> f32 {
    ((50. - (g.wrap.tile_count() as f32 / 2.).sqrt()) / 20.).clamp(0., 1.)
}

pub(super) fn generate(request: MapGenerationRequest, scale: usize) -> GeneratedMap {
    let MapGenerationRequest {
        seed,
        map_seed,
        wrap,
        settings,
        civilization_count,
        mut gameplay_rng,
        enforce_landform,
    } = request;
    let g = Generator {
        wrap,
        civilization_count,
    };
    let layout = geology::layout(&g, settings, map_seed, enforce_landform);
    let mut rng = MapRng::new(u64::from(layout.seed) ^ 0x47454e45534953);
    let relief = 1. + (4. - f32::from(settings.age.billions())) * 0.22;
    let elevation: Vec<_> = layout
        .rock
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let z = r.height - layout.sea_level;
            if layout.land[i] {
                // A broad shelf can carry low interior valleys. Give fold
                // belts and fault lines more influence than distance inland.
                let mountain = r.ridges * (z * 1.8 + 0.09).clamp(0., 0.4);
                ((0.64 * z + mountain + r.uplift * 0.3 + 0.056 * r.variation) * relief)
                    .clamp(0.012, 1.)
            } else if g.is_polar_cap_tile(i) {
                -1.
            } else {
                (z * 1.6).clamp(-1., -0.012)
            }
        })
        .collect();
    let initial = climate::simulate(wrap, settings, &layout.rock, &elevation);
    let mut surface = erosion::simulate(
        wrap,
        layout.seed,
        settings.age,
        scale,
        elevation,
        &initial.rain,
    );
    shores::refine(&g, layout.seed, settings, &layout.land, &mut surface);
    let weather = climate::simulate(wrap, settings, &layout.rock, &surface.elevation);
    // River incision changes altitude. Classify the resulting valley floor.
    let mut tiles = hydrology::route(&g, &surface.elevation, settings.shore(), &weather);
    biomes::classify(
        &g,
        settings,
        &layout.rock,
        &mut tiles,
        &weather,
        layout.seed,
        &mut rng,
    );
    biomes::refine_vegetation(&g, &mut tiles, &weather, layout.seed);
    relief::open_passes(&g, &mut tiles);
    biomes::open_valleys(&g, &mut tiles, &weather, layout.seed);
    relief::open_ranges(&g, &mut tiles, &weather, layout.seed, settings);
    biomes::vary_plains(&g, &mut tiles, &weather, layout.seed);
    biomes::refine_edges(&g, &mut tiles, &weather, layout.seed);
    relief::finish_slopes(&g, &mut tiles, &weather, layout.seed, settings);
    // Finalize transition soils after all relief edits, before placing resources.
    biomes::smooth_lowlands(&g, &mut tiles);
    let starts = populate(
        &g,
        &mut tiles,
        &weather.temperature,
        &mut rng,
        &mut gameplay_rng,
    );
    GeneratedMap {
        seed,
        map_seed,
        map_wrap: wrap,
        game_random: gameplay_rng,
        tiles,
        starts,
        civilization_count,
    }
}

fn populate(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    temperature: &[i32],
    rng: &mut MapRng,
    gameplay: &mut GameRng,
) -> Vec<(i32, i32)> {
    let rules = defaults::default_map_generation_settings();
    let properties = defaults::default_terrain_mapgen_properties();
    let starters = terrain::starter_terrains(&properties);
    starts::ensure_sites(g, tiles, &starters);
    g.place_map_resources(tiles, rng, rules, &properties);
    resources::distribute(g, tiles, rng);
    g.place_map_huts(tiles, rng, rules, &starters);
    let mut starts = starts::allocate(g, tiles, temperature, &starters, &properties, gameplay);
    place_bonus_grassland(tiles, rng);
    starts::refine(g, tiles, temperature, &starters, &mut starts);
    resources::balance(g, tiles, &starts);
    starts
}

#[cfg(test)]
mod tests;
