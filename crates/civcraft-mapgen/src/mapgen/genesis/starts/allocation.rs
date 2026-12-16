//! Score viable sites, apportion seats among islands, and handle scarce land.
use super::super::ground;
use crate::mapgen::{
    COLD, GameRng, GeneratedTile, Generator, StartPositionScoringSettings, Terrain,
    TerrainMapgenProperties, defaults, filtered_rand_map_pos, rank_field, terrain,
};
use crate::world::Resource;

pub(in crate::mapgen::genesis) fn ensure_sites(
    g: &Generator,
    tiles: &mut [GeneratedTile],
    starters: &[Terrain],
) {
    // Small custom maps can be almost entirely mountains or desert. Ensure
    // enough legal sites before assigning resources to their terrain.
    let mut available: Vec<_> = (0..tiles.len())
        .filter(|&i| super::start_row(g, i) && starters.contains(&tiles[i].terrain))
        .take(g.civilization_count)
        .collect();
    while available.len() < g.civilization_count {
        // Every repaired site will be used. Space them apart, even on a
        // featureless plateau where sorting on elevation alone picks a row.
        let i = (0..tiles.len())
            .filter(|&i| {
                super::start_row(g, i)
                    && !tiles[i].terrain.is_water()
                    && !starters.contains(&tiles[i].terrain)
            })
            .max_by_key(|&i| {
                let distance = available.iter().map(|&j| g.distance(i, j)).min();
                (distance, tiles[i].river, -tiles[i].altitude)
            })
            .expect("the minimum land budget exceeds the largest roster");
        ground::set_lowland(&mut tiles[i], Terrain::Plains);
        available.push(i);
    }
}

pub(in crate::mapgen::genesis) fn allocate(
    g: &Generator,
    tiles: &[GeneratedTile],
    temperature: &[i32],
    starters: &[Terrain],
    properties: &[TerrainMapgenProperties],
    gameplay: &mut GameRng,
) -> Vec<(i32, i32)> {
    let mut start_rng = gameplay.clone();
    if let Some(starts) = g.start_positions(
        starters,
        tiles,
        temperature,
        properties,
        defaults::default_start_position_scoring_settings(),
        &mut start_rng,
    ) {
        *gameplay = start_rng;
        starts
    } else {
        dispersed_starts(g, tiles, starters)
    }
}
/// No unbounded world retries on small, fragmented or cold maps. When island
/// quotas cannot be met, spread the roster among legal land sites instead.
fn dispersed_starts(
    g: &Generator,
    tiles: &[GeneratedTile],
    starters: &[Terrain],
) -> Vec<(i32, i32)> {
    let mut candidates: Vec<_> = (0..tiles.len())
        .filter(|&i| {
            super::start_row(g, i) && !tiles[i].hut && starters.contains(&tiles[i].terrain)
        })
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
            .max_by_key(|&(_, &(_, d, q))| (d, q))
            .unwrap()
            .0;
        let (tile, _, _) = candidates.swap_remove(best);
        starts.push(g.wrap.position(tile));
        for (i, d, _) in &mut candidates {
            *d = (*d).min(g.distance(*i, tile));
        }
    }
    starts
}

/// Evaluate opening sites before strategic resources are revealed.
fn opening_yields(tile: &GeneratedTile) -> (i32, i32, i32) {
    tile.terrain
        .yields_with_resource(super::opening_resource(tile), tile.river)
}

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
        terrain::start_scoring_properties(tile.terrain, terrain_property_table)
    {
        let current_yields = opening_yields(tile);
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
    let (food, production, trade) = opening_yields(tile);
    let mine = if tile.terrain == Terrain::Glacier {
        1
    } else {
        tile.terrain.mine_bonus()
    };
    let improvement = tile.terrain.irrigation_bonus().max(mine);
    food + production + trade + (tile.terrain.road_trade_bonus() + improvement) / 2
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

impl Generator {
    /// Genesis can place fertile flood plains alongside barren ridges. Count
    /// the food and production a city could actually work across its radius.
    /// The caps are selection heuristics, so a surplus of one yield cannot
    /// make up for a shortage of the other. This never changes tile yields.
    fn habitable_site(&self, tiles: &[GeneratedTile], tile: usize, quality: i32) -> i32 {
        let super::Site {
            food,
            shields: production,
            ..
        } = super::Site::evaluate(self, tiles, tile);
        // Aim for at least 1.5 food and 0.6 shields per tile over 21 tiles.
        let support = food.min(32) * (production.min(13) + 7);
        (quality + 200) * support / (32 * 20)
    }

    fn start_positions(
        &self,
        starters: &[Terrain],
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
        let terrain: Vec<_> = tiles.iter().map(|t| t.terrain).collect();
        let starter =
            |tile: usize| super::start_row(self, tile) && starters.contains(&terrain[tile]);
        let groups = self.components(&terrain, false);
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
mod tests;
