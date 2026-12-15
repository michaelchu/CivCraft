//! Resource, hut, and starting-location placement during world generation.

use super::{
    BoundedRandom, COLD, GameRng, GeneratedTile, Generator, HutPlacementSettings,
    MapGenerationSettings, OceanDepthSettings, StartPositionScoringSettings, Terrain,
    TerrainMapgenProperties, filtered_rand_map_pos, random_tile, rank_field,
};
use crate::world::Resource;

/// Freeciv's `startpos.c::get_tile_value` starts with native terrain output,
/// adds the best buildable improvement output on a virtual roaded tile, then
/// grants half of that improvement delta. CivCraft keeps its Civ III resource
/// records, so resource and river output is carried across as a delta from
/// the mapped terrain's Civ III base yield.
fn start_tile_value(
    tile: &GeneratedTile,
    terrain_property_table: &[TerrainMapgenProperties],
    scoring_settings: StartPositionScoringSettings,
) -> i32 {
    let scoring = scoring_settings;
    if let Some((property_terrain, base_terrain_choice)) =
        super::terrain::start_scoring_properties(tile.terrain, terrain_property_table)
    {
        let current_yields = tile.yields();
        let retained_native_delta = current_yields.0 + current_yields.1 + current_yields.2
            - base_terrain_choice.base_yields().0
            - base_terrain_choice.base_yields().1
            - base_terrain_choice.base_yields().2;
        let base = property_terrain.food
            + property_terrain.shield
            + property_terrain.trade
            + retained_native_delta;
        let road = if property_terrain.road_time > 0 {
            property_terrain.road_trade_incr_pct * scoring.road_trade_increment / 100
        } else {
            0
        };
        let desert_river_irrigation = if base_terrain_choice == Terrain::Desert
            && tile.river
            && tile.resource != Some(Resource::Oasis)
        {
            scoring.desert_river_irrigation_percent
        } else {
            0
        };
        let irrigation = if property_terrain.irrigation_time > 0 {
            property_terrain.irrigation_food_incr
                * (scoring.irrigation_percent + desert_river_irrigation)
                / 100
        } else {
            0
        };
        let mining = if property_terrain.mining_time > 0 {
            property_terrain.mining_shield_incr * scoring.mining_percent / 100
        } else {
            0
        };
        let best_improvement = irrigation.max(mining);
        // In Freeciv the virtual road is only used when comparing a buildable
        // irrigation/mine result against the original, unroaded tile.
        let improvement_delta =
            if property_terrain.irrigation_time > 0 || property_terrain.mining_time > 0 {
                road + best_improvement
            } else {
                0
            };
        return base + improvement_delta.max(0) / 2;
    }

    // Use native yields for tiles without a matching ruleset record, including water.
    let (food, production, trade) = tile.yields();
    let mine = if tile.terrain == Terrain::Glacier {
        1
    } else {
        tile.terrain.mine_bonus()
    };
    let improvement = tile.terrain.irrigation_bonus().max(mine);
    food + production + trade + (tile.terrain.road_trade_bonus() + improvement) / 2
}

/// Freeciv's `pick_resource` is reservoir sampling over positive resource
/// weights. CivCraft keeps its Civ III candidate catalog, with equal weights
/// until that catalog supplies explicit weights of its own.
fn pick_weighted_resource<R, I>(resources: I, rng: &mut R) -> Option<Resource>
where
    R: BoundedRandom,
    I: IntoIterator<Item = (Resource, i32)>,
{
    let mut total_weight = 0;
    let mut selected = None;
    for (resource, weight) in resources {
        if weight <= 0 {
            continue;
        }
        total_weight += weight;
        if weight > rng.below(total_weight) {
            selected = Some(resource);
        }
    }
    selected
}

fn pick_equal_weight_resource<R: BoundedRandom>(
    resources: &[Resource],
    rng: &mut R,
) -> Option<Resource> {
    pick_weighted_resource(resources.iter().copied().map(|resource| (resource, 1)), rng)
}

/// Uses the civ2civ3 unsafe-coast rule applied to Civ III terrain identities.
pub(super) fn terrain_is_unsafe_coast(
    terrain: Terrain,
    ocean_depths: OceanDepthSettings,
    terrain_properties: &[TerrainMapgenProperties],
) -> bool {
    if let Some(unsafe_coast) = ocean_depths.unsafe_coast_for_terrain(terrain) {
        return unsafe_coast;
    }
    super::terrain::start_scoring_properties(terrain, terrain_properties)
        .map(|(properties, _)| properties.unsafe_coast)
        .unwrap_or(false)
}

/// Follows Freeciv's hut placement eligibility.
fn hut_is_eligible(
    generator: &Generator,
    tile: usize,
    terrain: Terrain,
    settings: HutPlacementSettings,
) -> bool {
    if settings.land_only && terrain.is_water() {
        return false;
    }
    let (_, y) = generator.wrap.position(tile);
    // CivCraft has no independent latitude-bound settings. Its current world
    // model uses Freeciv's full -1000..=1000 range on the bounded Y axis.
    let signed_latitude = 1000 - 2000 * y / (generator.wrap.height() - 1);
    (settings.minimum_latitude..=settings.maximum_latitude).contains(&signed_latitude)
}

/// Spread starts across habitable islands using highest averages with odd
/// divisors (Sainte-Laguë). Award one seat at a time, with stable island
/// order for ties. A slightly larger continent can't claim every start.
fn proportional_allocations(goodness: &[i32], count: usize) -> Option<Vec<usize>> {
    let mut seats = vec![0; goodness.len()];
    for _ in 0..count {
        let id = (0..goodness.len())
            .filter(|&i| goodness[i] > 0)
            .max_by(|&a, &b| {
                let weight = |i| i64::from(goodness[i]);
                let divisor = |i| 2 * seats[i] as i64 + 1;
                (weight(a) * divisor(b))
                    .cmp(&(weight(b) * divisor(a)))
                    .then(b.cmp(&a))
            })?;
        seats[id] += 1;
    }
    Some(seats)
}

impl super::Generator {
    /// The radius-one scan includes the tile itself. Resource placement
    /// visits every tile, so avoid storing a sight footprint for each one.
    fn resource_neighborhood(&self, tile: usize) -> impl Iterator<Item = usize> + use<> {
        std::iter::once(tile).chain(self.neighbors(tile))
    }

    /// Follows Freeciv's resource placement.
    pub(super) fn place_map_resources<R: BoundedRandom>(
        &self,
        tiles: &mut [GeneratedTile],
        rng: &mut R,
        settings: MapGenerationSettings,
        terrain_properties: &[TerrainMapgenProperties],
    ) {
        // Reserve neighbors only when a resource is present. Account for
        // pre-existing resources before consuming the first chance roll.
        let mut reserved = vec![false; tiles.len()];
        for (i, tile) in tiles.iter().enumerate() {
            if tile.resource.is_some() {
                for j in self.resource_neighborhood(i) {
                    reserved[j] = true;
                }
            }
        }
        for tile in 0..tiles.len() {
            if reserved[tile] {
                continue;
            }
            if rng.below(1000) >= settings.specials_per_thousand {
                continue;
            }

            // This intentionally follows the chance roll. Freeciv consumes a
            // roll for unsafe ocean tiles before rejecting their resources.
            if tiles[tile].terrain.is_water()
                && !settings.ocean_resources
                && !self.near_safe_coast(tiles, tile, settings, terrain_properties)
            {
                continue;
            }

            if let Some(resource) =
                pick_equal_weight_resource(tiles[tile].terrain.resource_options(), rng)
            {
                tiles[tile].resource = Some(resource);
                for j in self.resource_neighborhood(tile) {
                    reserved[j] = true;
                }
            }
        }
    }

    /// Follows Freeciv's safe-coast adjacency test.
    fn near_safe_coast(
        &self,
        tiles: &[GeneratedTile],
        tile: usize,
        settings: MapGenerationSettings,
        terrain_properties: &[TerrainMapgenProperties],
    ) -> bool {
        self.resource_neighborhood(tile).any(|neighbor| {
            !terrain_is_unsafe_coast(
                tiles[neighbor].terrain,
                settings.ocean_depths,
                terrain_properties,
            )
        })
    }

    /// Follows Freeciv's hut placement.
    pub(super) fn place_map_huts<R: BoundedRandom>(
        &self,
        tiles: &mut [GeneratedTile],
        rng: &mut R,
        settings: MapGenerationSettings,
    ) {
        let mut remaining = settings.huts_per_thousand * self.wrap.tile_count() as i32 / 1000;
        let mut reserved = vec![false; self.wrap.tile_count()];
        for _ in 0..self.wrap.tile_count() * 2 {
            if remaining <= 0 {
                break;
            }
            let Some(pick) = random_tile(self.wrap.tile_count(), rng, |tile| !reserved[tile])
            else {
                break;
            };
            // Freeciv consumes one hut attempt even when no generated Hut
            // extra is eligible on the chosen tile, then reserves the region.
            remaining -= 1;
            if hut_is_eligible(self, pick, tiles[pick].terrain, settings.hut_placement) {
                // C2C3 has one generated Hut extra. `rand_extra_for_tile()`
                // still calls `fc_rand(1)`, which returns zero without
                // advancing the source RNG state.
                let _hut_option = rng.below(1);
                tiles[pick].hut = true;
            }
            self.reserve_hut_area(pick, &mut reserved);
        }
    }

    fn reserve_hut_area(&self, pick: usize, reserved: &mut [bool]) {
        // Hut placement is a one-off scan. Don't retain these neighborhoods
        // in the gameplay sight cache across successive worlds.
        let (x, y) = self.wrap.position(pick);
        for (nx, ny, _) in self.wrap.tiles_within_steps(x, y, 3) {
            reserved[self.wrap.index(nx, ny)] = true;
        }
    }

    /// Genesis can place fertile flood plains alongside barren ridges. Count
    /// the food and production a city could actually work across its radius.
    /// The caps are selection heuristics, so a surplus of one yield cannot
    /// make up for a shortage of the other. This never changes tile yields.
    fn habitable_site(&self, tiles: &[GeneratedTile], tile: usize, quality: i32) -> i32 {
        let (x, y) = self.wrap.position(tile);
        let mut food = 0;
        let mut production = 0;
        for (_, _, nx, ny) in self.wrap.city_radius(x, y) {
            let (f, p, _) = tiles[self.wrap.index(nx, ny)].yields();
            food += f;
            production += p;
        }
        // Aim for at least 1.5 food and 0.6 shields per tile over 21 tiles.
        let support = food.min(32) * (production.min(13) + 7);
        (quality + 200) * support / (32 * 20)
    }

    pub(super) fn start_positions(
        &self,
        terrain: &[Terrain],
        tiles: &[GeneratedTile],
        temperature: &[i32],
        terrain_property_table: &[TerrainMapgenProperties],
        scoring_settings: StartPositionScoringSettings,
        rng: &mut GameRng,
    ) -> Option<Vec<(i32, i32)>> {
        let yields: Vec<_> = tiles
            .iter()
            .map(|tile| start_tile_value(tile, terrain_property_table, scoring_settings))
            .collect();
        let peaks: Vec<_> = (0..self.wrap.tile_count())
            .map(|tile| {
                let mut better = 0;
                let mut worse = 0;
                // Freeciv compares over CITY_MAP_DEFAULT_RADIUS_SQ; the
                // campaign adapter expresses that as Civ III's clipped,
                // horizontally wrapped 21-tile city radius.
                let (x, y) = self.wrap.position(tile);
                for (_, _, nx, ny) in self.wrap.city_radius(x, y) {
                    let next = self.wrap.index(nx, ny);
                    better += i32::from(yields[next] > yields[tile]);
                    worse += i32::from(yields[next] < yields[tile]);
                }
                if worse > better {
                    yields[tile] * 100
                } else {
                    0
                }
            })
            .collect();
        let smooth = |values: &[i32], horizontal: bool, weights: [f32; 5]| -> Vec<i32> {
            (0..self.wrap.tile_count())
                .map(|tile| {
                    let (x, y) = self.wrap.position(tile);
                    let mut total = 0.0;
                    for (delta, weight) in (-2..=2).zip(weights) {
                        let position = if horizontal {
                            self.wrap.normalize(x + delta, y)
                        } else {
                            self.wrap.normalize(x, y + delta)
                        };
                        if let Some((nx, ny)) = position {
                            total += weight * values[self.wrap.index(nx, ny)] as f32;
                        }
                    }
                    total as i32
                })
                .collect()
        };
        let horizontal = smooth(&peaks, true, [0.13, 0.19, 0.37, 0.19, 0.13]);
        let mut quality = smooth(&horizontal, false, [0.15, 0.21, 0.29, 0.21, 0.15]);
        let starters = super::terrain::starter_terrains(terrain_property_table);
        let starter = |tile: usize| starters.contains(&terrain[tile]);
        let groups = self.components(terrain, false);
        let mut landmass = vec![usize::MAX; self.wrap.tile_count()];
        let mut goodness = vec![0; groups.len()];
        for (id, group) in groups.iter().enumerate() {
            for &tile in group {
                landmass[tile] = id;
                if starter(tile) {
                    quality[tile] = self.habitable_site(tiles, tile, quality[tile]);
                    goodness[id] += quality[tile];
                }
            }
        }
        let civilization_count = self.civilization_count;
        let allocated = proportional_allocations(&goodness, civilization_count)?;
        let candidates: Vec<_> = (0..self.wrap.tile_count())
            .filter(|&tile| starter(tile))
            .collect();
        let mut scores: Vec<_> = candidates.iter().map(|&tile| quality[tile]).collect();
        rank_field(&mut scores, 1000);
        let mut score_by_tile = vec![0; self.wrap.tile_count()];
        for (&tile, score) in candidates.iter().zip(scores) {
            score_by_tile[tile] = score;
        }

        let mut remaining = allocated.clone();
        let mut starts = Vec::with_capacity(civilization_count);
        let mut threshold = 900;
        while threshold > 10 {
            let eligible = |tile: usize| {
                if score_by_tile[tile] < threshold || tiles[tile].hut || temperature[tile] < COLD {
                    return false;
                }
                let id = landmass[tile];
                remaining[id] > 0
                    && starts.iter().all(|&other| {
                        // Freeciv checks real_map_distance() here. Generator's
                        // distance adapter uses the campaign's X-wrapped,
                        // bounded-Y staggered grid for the same scaling tests.
                        let scaled = self.distance(tile, other) * 1000 / threshold;
                        scaled >= 5
                            && (landmass[other] != id
                                || f64::from(scaled)
                                    > ((groups[id].len() / allocated[id]) as f64).sqrt())
                    })
            };
            if let Some(tile) = filtered_rand_map_pos(self.wrap.tile_count(), rng, eligible) {
                remaining[landmass[tile]] -= 1;
                starts.push(tile);
                if starts.len() == civilization_count {
                    return Some(
                        starts
                            .into_iter()
                            .map(|tile| self.wrap.position(tile))
                            .collect(),
                    );
                }
            } else {
                // startpos.c performs `data.min_value *= 0.95` on an int.
                threshold = (f64::from(threshold) * 0.95) as i32;
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::{MapWrap, TerrainBase};
    use super::*;

    #[derive(Default)]
    struct ScriptedRng {
        values: Vec<i32>,
        next_value: usize,
        limits: Vec<i32>,
    }

    impl BoundedRandom for ScriptedRng {
        fn below(&mut self, limit: i32) -> i32 {
            self.limits.push(limit);
            let value = self.values.get(self.next_value).copied().unwrap_or(0);
            self.next_value += 1;
            if limit <= 1 {
                0
            } else {
                value.rem_euclid(limit)
            }
        }
    }

    fn tile(terrain: Terrain, resource: Option<Resource>, river: bool) -> GeneratedTile {
        GeneratedTile {
            terrain,
            base_terrain: TerrainBase::default(),
            altitude: 0,
            hut: false,
            river,
            river_edges: 0,
            resource,
        }
    }

    fn placement_fixture(
        wrap: MapWrap,
    ) -> (
        Generator,
        MapGenerationSettings,
        Vec<TerrainMapgenProperties>,
    ) {
        (
            Generator {
                wrap,
                civilization_count: 4,
            },
            super::super::defaults::default_map_generation_settings(),
            super::super::defaults::default_terrain_mapgen_properties(),
        )
    }
    #[test]
    fn resource_reservations_match_radius_one_at_the_seam_and_poles() {
        let wrap = MapWrap::with_dimensions(16, 16).unwrap();
        let (generator, _, _) = placement_fixture(wrap);
        for i in 0..wrap.tile_count() {
            assert!(
                generator
                    .resource_neighborhood(i)
                    .eq(generator.within(i, 1))
            );
            // Marking outward from resources must also cover every tile
            // that would have found that resource by looking inward.
            for j in generator.resource_neighborhood(i) {
                assert!(generator.resource_neighborhood(j).any(|k| k == i));
            }
        }
    }

    /// Mirrors Freeciv behavior.
    #[test]
    fn reference_resource_chance_draw_is_skipped_near_existing_resources() {
        let wrap = MapWrap::with_dimensions(16, 16).unwrap();
        let (generator, mut settings, properties) = placement_fixture(wrap);
        settings.specials_per_thousand = 0;
        let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
        let resource_tile = wrap.index(8, 8);
        tiles[resource_tile].resource = Some(Resource::Fish);
        let skipped: Vec<_> = generator.within(resource_tile, 1).collect();
        let expected_rolls = wrap.tile_count() - skipped.len();
        let mut rng = ScriptedRng::default();

        generator.place_map_resources(&mut tiles, &mut rng, settings, &properties);

        assert_eq!(rng.limits, vec![1000; expected_rolls]);
        assert!(
            tiles
                .iter()
                .filter(|tile| tile.resource.is_some())
                .all(|tile| tile.terrain == Terrain::Sea)
        );
    }

    /// Mirrors Freeciv behavior.
    #[test]
    fn reference_ocean_resource_gate_runs_after_chance_and_respects_setting() {
        let wrap = MapWrap::with_dimensions(16, 16).unwrap();
        let (generator, mut settings, properties) = placement_fixture(wrap);
        settings.specials_per_thousand = 1000;
        let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
        let mut rng = ScriptedRng::default();

        generator.place_map_resources(&mut tiles, &mut rng, settings, &properties);

        assert!(tiles.iter().all(|tile| tile.resource.is_none()));
        assert_eq!(rng.limits, vec![1000; wrap.tile_count()]);

        settings.ocean_resources = true;
        let mut tiles = vec![tile(Terrain::Sea, None, false); wrap.tile_count()];
        let mut rng = ScriptedRng::default();
        generator.place_map_resources(&mut tiles, &mut rng, settings, &properties);

        assert_eq!(tiles[0].resource, Some(Resource::Whales));
        assert_eq!(&rng.limits[..3], &[1000, 1, 2]);
    }

    /// Mirrors Freeciv behavior.
    #[test]
    fn reference_resource_picker_uses_sequential_weighted_replacement() {
        let mut rng = ScriptedRng {
            values: vec![1, 3],
            ..ScriptedRng::default()
        };
        let selected =
            pick_weighted_resource([(Resource::Fish, 2), (Resource::Whales, 3)], &mut rng);

        assert_eq!(selected, Some(Resource::Fish));
        assert_eq!(rng.limits, [2, 5]);
    }

    /// Mirrors Freeciv behavior.
    #[test]
    fn reference_huts_consume_ineligible_attempts_and_reserve_radius_three() {
        let wrap = MapWrap::with_dimensions(16, 16).unwrap();
        let (generator, settings, _) = placement_fixture(wrap);
        let tiles = &mut vec![tile(Terrain::Plains, None, false); wrap.tile_count()];
        let mut rng = ScriptedRng::default();

        assert!(!hut_is_eligible(
            &generator,
            wrap.index(0, 0),
            Terrain::Plains,
            settings.hut_placement,
        ));
        assert!(hut_is_eligible(
            &generator,
            wrap.index(0, 1),
            Terrain::Plains,
            settings.hut_placement,
        ));
        assert!(!hut_is_eligible(
            &generator,
            wrap.index(0, 0),
            Terrain::Coast,
            settings.hut_placement,
        ));

        generator.place_map_huts(tiles, &mut rng, settings);

        let first_reserved = generator.within(wrap.index(0, 0), 3).count();
        assert_eq!(rng.limits[0], wrap.tile_count() as i32);
        assert_eq!(
            rng.limits[26],
            (wrap.tile_count() - first_reserved) as i32,
            "the first polar attempt reserves radius three before the next filtered fallback"
        );
        assert_eq!(
            rng.limits
                .iter()
                .filter(|&&limit| limit == wrap.tile_count() as i32)
                .count(),
            51,
            "all three hut attempts are consumed even when candidates are polar"
        );
        assert!(!tiles[wrap.index(0, 0)].hut);
    }

    /// Mirrors the civ2civ3 ruleset and Civ III behavior.
    #[test]
    fn start_tile_value_uses_ruleset_outputs_and_retains_native_resources() {
        let terrain_properties = super::super::defaults::default_terrain_mapgen_properties();
        let scoring = super::super::defaults::default_start_position_scoring_settings();

        assert_eq!(scoring.road_trade_increment, 1);
        assert_eq!(scoring.irrigation_percent, 100);
        assert_eq!(scoring.desert_river_irrigation_percent, 100);
        assert_eq!(scoring.mining_percent, 100);

        let grassland = tile(Terrain::Grassland, None, false);
        assert_eq!(
            start_tile_value(&grassland, &terrain_properties, scoring),
            3,
            "C2C3 Grassland is 2 base output plus half of a road-and-irrigation delta"
        );

        let cattle_grassland = tile(Terrain::Grassland, Some(Resource::Cattle), false);
        assert_eq!(
            start_tile_value(&cattle_grassland, &terrain_properties, scoring),
            6,
            "the native C2C3 terrain score should retain Civ III's resource output delta"
        );

        let hills = tile(Terrain::Hills, None, false);
        assert_eq!(
            start_tile_value(&hills, &terrain_properties, scoring),
            3,
            "Hills use C2C3's better mine increment, with no road trade bonus"
        );

        let plain_desert = tile(Terrain::Desert, None, false);
        let desert_river = tile(Terrain::Desert, None, true);
        let desert_oasis_river = tile(Terrain::Desert, Some(Resource::Oasis), true);
        assert_eq!(
            start_tile_value(&plain_desert, &terrain_properties, scoring),
            2
        );
        assert_eq!(
            start_tile_value(&desert_river, &terrain_properties, scoring),
            3,
            "C2C3's extra Nile irrigation output applies only to Desert+River without Oasis"
        );
        assert_eq!(
            start_tile_value(&desert_oasis_river, &terrain_properties, scoring),
            5,
            "the Oasis resource suppresses the Nile bonus while preserving Civ III output"
        );

        let flood_plains = tile(Terrain::FloodPlains, None, true);
        assert_eq!(
            start_tile_value(&flood_plains, &terrain_properties, scoring),
            5,
            "Civ III Flood Plains retain their output delta over Freeciv Desert"
        );
    }

    #[test]
    fn start_site_local_comparison_radius_adapts_to_x_wrap_and_bounded_y() {
        let wrap = MapWrap::with_dimensions(20, 20).unwrap();
        let center = wrap.index(0, 10);
        let radius: Vec<_> = wrap
            .city_radius(0, 10)
            .map(|(_, _, x, y)| wrap.index(x, y))
            .collect();
        assert_eq!(radius.len(), 21);
        assert!(radius.iter().all(|&tile| {
            let (x, y) = wrap.position(tile);
            (0..wrap.height()).contains(&y) && (0..wrap.width()).contains(&x)
        }));
        assert!(radius.contains(&center));
        assert!(
            radius
                .iter()
                .any(|&tile| wrap.position(tile).0 == wrap.width() - 1)
        );

        let polar_radius: Vec<_> = wrap
            .city_radius(0, 0)
            .map(|(_, _, x, y)| wrap.index(x, y))
            .collect();
        assert!(polar_radius.len() < 21);
        assert!(polar_radius.iter().all(|&tile| wrap.position(tile).1 >= 0));
    }

    #[test]
    fn proportional_starts_give_both_large_continents_a_share() {
        assert_eq!(
            proportional_allocations(&[6000, 4000, 100, 0], 8),
            Some(vec![5, 3, 0, 0])
        );
        assert_eq!(proportional_allocations(&[0, 0], 4), None);
    }

    #[test]
    fn reference_filtered_map_draw_returns_the_first_valid_index() {
        let mut expected_rng = GameRng::new(42);
        let expected = expected_rng.draw(32) as usize;
        let mut actual_rng = GameRng::new(42);
        assert_eq!(
            filtered_rand_map_pos(32, &mut actual_rng, |tile| tile == expected),
            Some(expected)
        );
        assert_eq!(actual_rng, expected_rng);
    }

    /// Mirrors Freeciv behavior.
    #[test]
    fn reference_filtered_map_fallback_draws_from_valid_map_order() {
        let count = 30;
        let mut expected_rng = GameRng::new(314);
        let rejected: Vec<_> = (0..count / 10)
            .map(|_| expected_rng.draw(count as u32) as usize)
            .collect();
        let candidates: Vec<_> = (0..count)
            .filter(|tile| !rejected.contains(tile))
            .take(4)
            .collect();
        let expected = candidates[expected_rng.draw(candidates.len() as u32) as usize];

        let mut actual_rng = GameRng::new(314);
        assert_eq!(
            filtered_rand_map_pos(count, &mut actual_rng, |tile| {
                candidates.contains(&tile)
            }),
            Some(expected)
        );
        assert_eq!(actual_rng, expected_rng);
    }
}
