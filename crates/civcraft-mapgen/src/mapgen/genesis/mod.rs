//! Genesis generates physical fields in isolation, then exports ordinary Civ III
//! tiles. Only the generated tiles, starts and gameplay RNG reach campaign state.

use super::{
    GameRng, GeneratedMap, GeneratedTile, Generator, MapGenerationRequest, MapGenerator, MapRng,
    Terrain, TerrainBase, WorldSettings, defaults, place_bonus_grassland, terrain,
};

mod biomes;
mod climate;
mod drainage;
mod edges;
mod erosion;
mod geology;
mod mountains;
mod resources;
mod rivers;
mod shores;
mod starts;

/// Plate-based terrain with erosion and rainfall-driven river junctions.
pub struct GenesisMapGenerator;

impl MapGenerator for GenesisMapGenerator {
    fn generate(&self, request: MapGenerationRequest) -> GeneratedMap {
        generate(request, 4)
    }
}

fn generate(request: MapGenerationRequest, scale: usize) -> GeneratedMap {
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
    let mut tiles = biomes::classify(
        &g,
        settings,
        &layout.rock,
        &surface.elevation,
        &weather,
        layout.seed,
        &mut rng,
    );
    mountains::refine(&g, &mut tiles);
    biomes::open_valleys(&g, &mut tiles, &weather, layout.seed);
    biomes::thin_foothills(&g, &mut tiles, &weather, layout.seed);
    biomes::open_uplands(&g, &mut tiles, &weather, settings);
    biomes::settle_outlying_hills(&g, &mut tiles, &weather);
    biomes::vary_plains(&g, &mut tiles, &weather, layout.seed);
    edges::refine(&g, &mut tiles, &weather, layout.seed);
    mountains::vary_ridges(&g, &mut tiles, layout.seed);
    if biomes::compact_scale(&g) > 0. {
        biomes::link_summits(&g, &mut tiles);
        biomes::scarce_foothills(&g, &mut tiles, &weather);
    }
    biomes::blend_foothills(&g, &mut tiles, &weather, layout.seed);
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
    // Small custom maps can be almost entirely mountains or desert. Ensure
    // enough legal sites before assigning resources to their terrain.
    let mut available: Vec<_> = (0..tiles.len())
        .filter(|&i| starters.contains(&tiles[i].terrain))
        .take(g.civilization_count)
        .collect();
    while available.len() < g.civilization_count {
        // Every repaired site will be used. Space them apart, even on a
        // featureless plateau where sorting on elevation alone picks a row.
        let i = (0..tiles.len())
            .filter(|&i| !tiles[i].terrain.is_water() && !starters.contains(&tiles[i].terrain))
            .max_by_key(|&i| {
                let distance = available.iter().map(|&j| g.distance(i, j)).min();
                (distance, tiles[i].river, -tiles[i].altitude)
            })
            .expect("the minimum land budget exceeds the largest roster");
        tiles[i].terrain = Terrain::Plains;
        tiles[i].base_terrain = TerrainBase::Plains;
        available.push(i);
    }
    g.place_resources(tiles, rng, Some(rules), Some(&properties));
    resources::distribute(g, tiles, rng);
    g.place_huts(tiles, rng, Some(rules), Some(&properties));
    let terrain: Vec<_> = tiles.iter().map(|t| t.terrain).collect();
    let mut start_rng = gameplay.clone();
    let mut starts = if let Some(starts) = g.start_positions(
        &terrain,
        tiles,
        temperature,
        None,
        Some(&properties),
        Some(defaults::default_start_position_scoring_settings()),
        super::placement::StartDistribution::Proportional,
        &mut start_rng,
    ) {
        *gameplay = start_rng;
        starts
    } else {
        dispersed_starts(g, tiles, &starters)
    };
    place_bonus_grassland(tiles, rng);
    starts::refine(g, tiles, temperature, &starters, &mut starts);
    starts
}

/// Look up to four land steps from a dry start, keeping island quotas,
/// each civilization's nearest-neighbor spacing and both local yields.
/// This pass runs after bonus grassland and consumes no random draws.
fn improve_dry_starts(
    g: &Generator,
    tiles: &[GeneratedTile],
    temperature: &[i32],
    starters: &[Terrain],
    starts: &mut [(i32, i32)],
) {
    // Match city_size_limit_from_ruleset. Genesis lakes are Coast and
    // do not themselves lift the growth cap.
    let fresh = |i| {
        std::iter::once(i)
            .chain(g.neighbors(i))
            .any(|j| tiles[j].river || tiles[j].terrain == Terrain::Lake)
    };
    let support = |i| {
        let (x, y) = g.wrap.position(i);
        g.wrap
            .city_radius(x, y)
            .fold((0, 0), |(food, shields), (_, _, a, b)| {
                let (f, p, _) = tiles[g.wrap.index(a, b)].yields();
                (food + f, shields + p)
            })
    };
    let mut sites: Vec<_> = starts.iter().map(|&(x, y)| g.wrap.index(x, y)).collect();
    let spacing: Vec<_> = sites
        .iter()
        .map(|&i| {
            sites
                .iter()
                .filter(|&&j| j != i)
                .map(|&j| g.distance(i, j))
                .min()
                .unwrap_or(0)
        })
        .collect();
    for k in 0..sites.len() {
        let origin = sites[k];
        if fresh(origin) {
            continue;
        }
        let (food, shields) = support(origin);
        let coastal = |i| g.neighbors(i).any(|j| tiles[j].terrain.is_water());
        let keep_coast = coastal(origin);
        // Walk over land so a short distance across a strait cannot move
        // a civilization to another island.
        let mut nearby = vec![origin];
        let mut cursor = 0;
        for _ in 0..4 {
            let end = nearby.len();
            while cursor < end {
                for i in g.neighbors(nearby[cursor]) {
                    if !tiles[i].terrain.is_water() && !nearby.contains(&i) {
                        nearby.push(i);
                    }
                }
                cursor += 1;
            }
        }
        let best = nearby
            .into_iter()
            .filter(|&i| {
                starters.contains(&tiles[i].terrain)
                    && !tiles[i].hut
                    && temperature[i] >= super::COLD
                    && fresh(i)
                    && (!keep_coast || coastal(i))
                    && sites.iter().enumerate().all(|(n, &other)| {
                        n == k || g.distance(i, other) >= spacing[k].max(spacing[n])
                    })
            })
            .filter_map(|i| {
                let (f, p) = support(i);
                (f >= food && p >= shields).then_some((
                    tiles[i].river,
                    f + p,
                    -g.distance(i, origin),
                    i,
                ))
            })
            .max();
        if let Some((_, _, _, i)) = best {
            sites[k] = i;
            starts[k] = g.wrap.position(i);
        }
    }
}

/// No unbounded world retries on small, fragmented or cold maps. When island
/// quotas cannot be met, spread the roster among legal land sites instead.
fn dispersed_starts(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    starters: &[Terrain],
) -> Vec<(i32, i32)> {
    let mut candidates: Vec<_> = (0..tiles.len())
        .filter(|&i| starters.contains(&tiles[i].terrain))
        .map(|i| {
            let neighbors = g
                .neighbors(i)
                .filter(|&j| !tiles[j].terrain.is_water())
                .count();
            (i, i32::MAX, neighbors + usize::from(tiles[i].river) * 2)
        })
        .collect();
    let mut starts = Vec::with_capacity(g.civilization_count);
    while starts.len() < g.civilization_count {
        let best = candidates
            .iter()
            .enumerate()
            .max_by_key(|&(_, &(i, d, q))| (d, q, !tiles[i].hut))
            .unwrap()
            .0;
        let (tile, _, _) = candidates.swap_remove(best);
        tiles[tile].hut = false;
        starts.push(g.wrap.position(tile));
        for (i, d, _) in &mut candidates {
            *d = (*d).min(g.distance(*i, tile));
        }
    }
    starts
}

#[cfg(test)]
mod tests;
