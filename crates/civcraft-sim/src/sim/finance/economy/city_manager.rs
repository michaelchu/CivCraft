//! Automated city worker assignment and production management.

use super::super::{GovernorSettings, MapWrap, city_radius_order_key};
use super::ruleset::{
    CityEconomySettings, CityOutputRuleCache, CityTradeRuleCache, GoldUpkeepStyle,
};
use super::{
    City, CityForecast, CityManagerCandidateOutputs, CityMoodProfile, EffectKind, Government,
    HUMAN, Simulation,
};
use crate::sim::upkeep::UnitUpkeep;
use crate::sim::{TradeShare, output_slot};

// common/aicore/cm.c:estimate_fitness and compare_tile_type_by_fitness.
pub(super) fn cm_estimated_fitness(
    raw: [i32; 6],
    bonuses: [i32; 6],
    rates: [i32; 3],
    factors: [i32; 6],
) -> f64 {
    let mut outputs = raw.map(f64::from);
    let trade =
        (outputs[output_slot::TRADE] * f64::from(bonuses[output_slot::TRADE]) / 100.0) as i32;
    for share in TradeShare::ALL {
        outputs[output_slot::of_trade_share(share)] += f64::from(rates[share] * trade) / 100.0;
    }
    for index in 0..output_slot::COUNT {
        outputs[index] *= f64::from(bonuses[index]) / 100.0;
    }
    (0..output_slot::COUNT)
        .map(|index| outputs[index] * f64::from(factors[index]))
        .sum::<f64>()
        + outputs[output_slot::LUXURY]
}

pub(super) fn cm_compare_types(
    a: (f64, usize, [i32; 6]),
    b: (f64, usize, [i32; 6]),
) -> std::cmp::Ordering {
    let difference = b.0 - a.0;
    if difference > 0.5 {
        std::cmp::Ordering::Greater
    } else if difference < -0.5 {
        std::cmp::Ordering::Less
    } else {
        a.1.cmp(&b.1).then_with(|| b.2.cmp(&a.2))
    }
}

pub(super) const CM_INFINITY: i32 = 1_000_000_000;
pub(super) const CM_MAX_LOOP: usize = 27_500;

pub(super) struct CmLattice {
    pub(super) tiles: Vec<(i32, i32)>,
    pub(super) groups: Vec<Vec<usize>>,
    pub(super) production: Vec<[i32; 6]>,
    pub(super) capacity: Vec<i32>,
    pub(super) better: Vec<Vec<usize>>,
    pub(super) worse: Vec<Vec<usize>>,
    pub(super) orders: [Vec<usize>; 2],
    pub(super) by_stat: [Vec<usize>; 6],
}

#[derive(Clone)]
pub(super) struct CmPartial {
    pub(super) counts: Vec<i32>,
    prerequisites_filled: Vec<i32>,
    pub(super) production: [i32; 6],
    pub(super) idle: i32,
}

impl CmPartial {
    fn add(&mut self, lattice: &CmLattice, kind: usize, count: i32) {
        let old_count = self.counts[kind];
        self.idle -= count;
        self.counts[kind] += count;
        let new_count = self.counts[kind];
        if old_count != lattice.capacity[kind] && new_count == lattice.capacity[kind] {
            for &worse in &lattice.worse[kind] {
                self.prerequisites_filled[worse] += 1;
            }
        } else if old_count == lattice.capacity[kind] && new_count != lattice.capacity[kind] {
            for &worse in &lattice.worse[kind] {
                self.prerequisites_filled[worse] -= 1;
            }
        }
        for output in 0..6 {
            self.production[output] += count * lattice.production[kind][output];
        }
    }

    fn prerequisites_filled(&self, lattice: &CmLattice, kind: usize) -> bool {
        self.prerequisites_filled[kind] == lattice.better[kind].len() as i32
    }
}

pub(super) struct CmQueryResult {
    pub(super) city: Option<City>,
    #[cfg(test)]
    pub(super) iterations: usize,
    #[cfg(test)]
    pub(super) aborted: bool,
    #[cfg(test)]
    pub(super) disorder_prunes: usize,
}

struct CmTradeCache {
    rates: [i32; 3],
    rules: CityTradeRuleCache,
    religion_outputs: [i32; 2],
    center_additions: [i32; 3],
    group_additions: Vec<Vec<[i32; 3]>>,
}

impl CmTradeCache {
    fn new(
        simulation: &Simulation,
        city: &City,
        lattice: &CmLattice,
        output_rules: &CityOutputRuleCache,
    ) -> Self {
        let government = simulation.players[city.owner].government;
        let output_types = ["Science", "Gold", "Luxury"];
        let additions_at = |(x, y)| {
            output_types.map(|output_type| {
                simulation.city_rule_effect(
                    city,
                    crate::rules::engine_rules::EffectKind::OutputAddTile,
                    Some((x, y)),
                    Some(output_type),
                    None,
                    false,
                    government,
                    None,
                )
            })
        };
        let center_additions = additions_at((city.x, city.y));
        // Invariant: `city_manager_apply` works the first `counts[group]`
        // tiles of each group in lattice order, and `output_add_tile` effects
        // here are summed per tile (center counted once). Prefix sums are only
        // valid while both hold; if tile selection order or the per-tile
        // summation in `city_output_additions` changes, update this too. The
        // `trade_cache_tests` compare the result against `city_trade`.
        let group_additions = lattice
            .groups
            .iter()
            .map(|group| {
                let mut prefix = Vec::with_capacity(group.len() + 1);
                prefix.push([0; 3]);
                for &tile in group {
                    let position = lattice.tiles[tile];
                    let tile_additions = if position == (city.x, city.y) {
                        [0; 3]
                    } else {
                        additions_at(position)
                    };
                    let previous = *prefix.last().unwrap();
                    prefix.push(std::array::from_fn(|output| {
                        previous[output] + tile_additions[output]
                    }));
                }
                prefix
            })
            .collect();
        Self {
            rates: simulation.players[city.owner].rates,
            rules: output_rules.trade,
            religion_outputs: [
                simulation.religion.religion_output(city, "Science"),
                simulation.religion.religion_output(city, "Gold"),
            ],
            center_additions,
            group_additions,
        }
    }

    fn candidate(&self, partial: &CmPartial, raw_offset: i32) -> super::CityManagerCandidateTrade {
        let mut rules = self.rules;
        rules.output_additions = self.center_additions;
        for (group, prefix) in self.group_additions.iter().enumerate() {
            let count =
                partial.counts[group].clamp(0, prefix.len().saturating_sub(1) as i32) as usize;
            for (addition, tile_output) in rules.output_additions.iter_mut().zip(prefix[count]) {
                *addition += tile_output;
            }
        }
        super::CityManagerCandidateTrade {
            rates: self.rates,
            citizens: [
                partial.production[output_slot::SCIENCE].wrapping_add(raw_offset),
                partial.production[output_slot::GOLD].wrapping_add(raw_offset),
                partial.production[output_slot::LUXURY].wrapping_add(raw_offset),
            ],
            rules,
            religion_outputs: self.religion_outputs,
        }
    }
}

impl Simulation {
    pub fn city_manager_surplus(&self, city: &City, forecast: &CityForecast) -> [i32; 6] {
        [
            forecast.food_surplus(city.size, forecast.support.food),
            if forecast.disorder {
                (forecast.shields - forecast.support.shields).min(0)
            } else {
                forecast.shields - forecast.support.shields
            },
            forecast.trade,
            forecast.gold_surplus(forecast.support.gold),
            forecast.luxury,
            forecast.science,
        ]
    }

    fn city_manager_candidate_surplus(
        city: &City,
        output: &CityManagerCandidateOutputs,
        support: &UnitUpkeep,
        building_upkeep: i32,
    ) -> [i32; 6] {
        let settings = CityEconomySettings::campaign();
        let unit_gold = if settings.gold_upkeep_style == GoldUpkeepStyle::City {
            support.gold
        } else {
            0
        };
        let building_gold = if settings.gold_upkeep_style == GoldUpkeepStyle::Nation {
            0
        } else {
            building_upkeep
        };
        [
            if output.disorder {
                (output.food - city.size * Self::citizen_food_cost() - support.food).min(0)
            } else {
                output.food - city.size * Self::citizen_food_cost() - support.food
            },
            if output.disorder {
                (output.shields - support.shields).min(0)
            } else {
                output.shields - support.shields
            },
            output.trade,
            output.gold - building_gold - unit_gold,
            output.luxury,
            output.science,
        ]
    }

    pub(in crate::sim) fn city_manager_result(
        &self,
        city: &City,
        occupied: &std::collections::HashSet<(i32, i32)>,
    ) -> City {
        self.arrange_city(city, occupied, None)
            .unwrap_or_else(|| city.clone())
    }

    pub(in crate::sim) fn governor_assignment(
        &self,
        city: &City,
        occupied: &std::collections::HashSet<(i32, i32)>,
        settings: GovernorSettings,
    ) -> Option<City> {
        self.arrange_city(city, occupied, Some(settings))
    }

    fn arrange_city(
        &self,
        city: &City,
        occupied: &std::collections::HashSet<(i32, i32)>,
        governor: Option<GovernorSettings>,
    ) -> Option<City> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("city_manager.arrange");
        let citizens = (city.size - city.resisting()).max(0) as usize;
        let mut city_tiles: Vec<_> = self.map_city_radius(city).collect();
        // common/city.c:compare_iter_index defines reproducible city indices.
        city_tiles.sort_by_key(|&(dx, dy, _, _)| city_radius_order_key(dx, dy));
        let mut tiles: Vec<_> = city_tiles
            .into_iter()
            .map(|(_, _, x, y)| (x, y))
            .filter(|tile| {
                !occupied.contains(tile) && self.tile_can_support_worker(city, tile.0, tile.1)
            })
            .map(|tile| {
                (
                    tile,
                    self.city_tile_yields(city, tile.0, tile.1, false, None),
                )
            })
            .collect();
        tiles.sort_by_key(|&(_, (food, shields, trade))| (-food, -shields, -trade));
        // cm.c's lattice permits a weaker tile type only after every
        // strictly better type has been filled. Group equal types first;
        // identical tiles retain city-map traversal order within their type.
        let mut groups: Vec<(Vec<usize>, (i32, i32, i32))> = Vec::new();
        for (index, &(_, output)) in tiles.iter().enumerate() {
            if let Some(group) = groups.iter_mut().find(|group| group.1 == output) {
                group.0.push(index);
            } else {
                groups.push((vec![index], output));
            }
        }
        let full = city.food == Self::growth_box(city.size);
        let food_factor = if city.size == 1 {
            20
        } else if full {
            0
        } else {
            10
        };
        let mut production: Vec<[i32; 6]> = groups
            .iter()
            .map(|group| [group.1.0, group.1.1, group.1.2, 0, 0, 0])
            .collect();
        for (specialist, output_type, output_index) in [
            ("Scientist", "Science", 5),
            ("Taxman", "Gold", 3),
            ("Elvis", "Luxury", 4),
        ] {
            let mut output = [0; 6];
            output[output_index] = self.city_rule_effect(
                city,
                EffectKind::SpecialistOutput,
                None,
                Some(output_type),
                Some(specialist),
                false,
                self.players[city.owner].government,
                None,
            );
            production.push(output);
        }
        let depth: Vec<usize> = production
            .iter()
            .enumerate()
            .map(|(index, output)| {
                production
                    .iter()
                    .enumerate()
                    .filter(|&(other, better)| {
                        other != index
                            && better.iter().zip(output).all(|(a, b)| a >= b)
                            && (better != output || other >= groups.len() && index < groups.len())
                    })
                    .map(|(other, _)| {
                        groups
                            .get(other)
                            .map_or(citizens + 1, |group| group.0.len())
                    })
                    .sum()
            })
            .collect();
        let government = self.players[city.owner].government;
        let bonuses = [
            self.city_output_bonus_percent(city, "Food", government, None),
            self.city_output_bonus_percent(city, "Shield", government, None),
            self.city_output_bonus_percent(city, "Trade", government, None),
            self.city_output_bonus_percent(city, "Gold", government, None),
            self.city_output_bonus_percent(city, "Luxury", government, None),
            self.city_output_bonus_percent(city, "Science", government, None),
        ];
        let rates = if governor.is_some() && government == Government::during_revolution() {
            [0, 0, 100]
        } else {
            self.players[city.owner].rates
        };
        let orders: [Vec<usize>; 2] = std::array::from_fn(|emergency| {
            let factors = if emergency == 0 {
                governor.map_or([food_factor, 5, 0, 2, 0, 2], |settings| settings.weight)
            } else {
                [1; 6]
            };
            let estimates: Vec<f64> = production
                .iter()
                .map(|&raw| cm_estimated_fitness(raw, bonuses, rates, factors))
                .collect();
            let mut order: Vec<_> = (0..production.len()).collect();
            order.sort_by(|&a, &b| {
                cm_compare_types(
                    (estimates[a], depth[a], production[a]),
                    (estimates[b], depth[b], production[b]),
                )
            });
            order
        });
        let capacity: Vec<i32> = (0..production.len())
            .map(|index| {
                groups
                    .get(index)
                    .map_or(CM_INFINITY, |group| group.0.len() as i32)
            })
            .collect();
        let better: Vec<Vec<usize>> = production
            .iter()
            .enumerate()
            .map(|(index, output)| {
                production
                    .iter()
                    .enumerate()
                    .filter(|&(other, candidate)| {
                        other != index
                            && candidate.iter().zip(output).all(|(a, b)| a >= b)
                            && (candidate != output
                                || other >= groups.len() && index < groups.len())
                    })
                    .map(|(other, _)| other)
                    .collect()
            })
            .collect();
        let mut worse = vec![Vec::new(); production.len()];
        for (kind, prerequisites) in better.iter().enumerate() {
            for &prerequisite in prerequisites {
                worse[prerequisite].push(kind);
            }
        }
        let orders = orders.map(|order| {
            order
                .into_iter()
                .filter(|&index| depth[index] < citizens)
                .collect()
        });
        let by_stat = std::array::from_fn(|output| {
            let trade_bonus = match output {
                output_slot::SCIENCE => rates[TradeShare::Science],
                output_slot::GOLD => rates[TradeShare::Tax],
                output_slot::LUXURY => rates[TradeShare::Lux],
                _ => 0,
            } as f64
                * f64::from(bonuses[output_slot::TRADE])
                / 100.0;
            let mut order: Vec<_> = (0..production.len())
                .filter(|&index| depth[index] < citizens)
                .collect();
            order.sort_by(|&a, &b| {
                let value_a = f64::from(production[a][output])
                    + trade_bonus * f64::from(production[a][output_slot::TRADE]);
                let value_b = f64::from(production[b][output])
                    + trade_bonus * f64::from(production[b][output_slot::TRADE]);
                if value_a != value_b {
                    ((value_b - value_a) as i32).cmp(&0)
                } else {
                    depth[a]
                        .cmp(&depth[b])
                        .then_with(|| production[b].cmp(&production[a]))
                }
            });
            order
        });
        let lattice = CmLattice {
            tiles: tiles.into_iter().map(|entry| entry.0).collect(),
            groups: groups.into_iter().map(|group| group.0).collect(),
            production,
            capacity,
            better,
            worse,
            orders,
            by_stat,
        };
        let mood_profile = self.city_mood_profile(city);
        if let Some(mut settings) = governor {
            if settings.fastest_growth {
                // cm.c computes this from the free city center and raw tile food.
                let center_surplus =
                    self.city_manager_center_yields(city).0 - city.size * Self::citizen_food_cost();
                let needed = Self::growth_box(city.size) - city.food;
                settings.minimum[output_slot::FOOD] = if center_surplus <= 0 {
                    center_surplus
                } else if needed <= 0 {
                    0
                } else {
                    let mut workers = citizens;
                    let mut maximum = center_surplus;
                    for &kind in &lattice.by_stat[output_slot::FOOD] {
                        let count = workers.min(lattice.capacity[kind] as usize);
                        maximum += count as i32 * lattice.production[kind][output_slot::FOOD];
                        workers -= count;
                        if workers == 0 {
                            break;
                        }
                    }
                    let turns = (needed + maximum - 1) / maximum;
                    (needed + turns - 1) / turns
                };
            }
            return self
                .city_manager_query_with_mood_profile(
                    city,
                    &lattice,
                    food_factor,
                    settings.minimum,
                    false,
                    CM_MAX_LOOP,
                    mood_profile,
                    Some(settings),
                )
                .city;
        }
        let original = self.city_manager_surplus(city, &self.city_forecast(city));
        for stage in 0..4 {
            let minima = match stage {
                0 => [i32::from(!full), 1, 0, -CM_INFINITY, 0, 0],
                1 => [0, 0, 0, -CM_INFINITY, 0, 0],
                2 => [
                    original[output_slot::FOOD].min(0),
                    original[output_slot::SHIELD].min(0),
                    original[output_slot::TRADE].min(0),
                    -CM_INFINITY,
                    original[output_slot::LUXURY].min(0),
                    original[output_slot::SCIENCE].min(0),
                ],
                _ => [-CM_INFINITY; 6],
            };
            let result = self.city_manager_query_with_mood_profile(
                city,
                &lattice,
                food_factor,
                minima,
                stage == 3,
                CM_MAX_LOOP,
                mood_profile,
                None,
            );
            // cityturn.c deliberately checks validity, not the abort flag:
            // a sufficient incumbent from a truncated search is applied.
            if let Some(city) = result.city {
                return Some(city);
            }
        }
        None
    }

    fn city_manager_apply(&self, city: &City, lattice: &CmLattice, partial: &CmPartial) -> City {
        let mut result = city.clone();
        Self::city_manager_apply_to(&mut result, lattice, partial);
        result
    }

    /// Give `city` the workers and specialists of `partial`, keeping its
    /// allocations. A search scores thousands of assignments of one city.
    fn city_manager_apply_to(city: &mut City, lattice: &CmLattice, partial: &CmPartial) {
        city.worked_tiles.clear();
        city.worked_tiles
            .extend(lattice.groups.iter().enumerate().flat_map(|(kind, group)| {
                group
                    .iter()
                    .take(partial.counts[kind] as usize)
                    .map(|&tile| lattice.tiles[tile])
            }));
        city.specialists =
            std::array::from_fn(|index| partial.counts[lattice.groups.len() + index]);
    }

    #[cfg(test)]
    pub(in crate::sim) fn city_manager_raw_production(
        &self,
        city: &City,
        raw: [i32; 6],
    ) -> [i32; 6] {
        let center = self.city_manager_center_yields(city);
        let rules = self.city_output_rule_cache(city, self.players[city.owner].government, None);
        self.city_manager_raw_production_with_center(city, raw, center, &rules)
    }

    fn city_manager_center_yields(&self, city: &City) -> (i32, i32, i32) {
        self.trace
            .count_operation("city_manager.center_yield_evaluations", 1);
        self.city_tile_yields(city, city.x, city.y, true, None)
    }

    fn city_manager_raw_production_with_center(
        &self,
        city: &City,
        raw: [i32; 6],
        center: (i32, i32, i32),
        output_rules: &CityOutputRuleCache,
    ) -> [i32; 6] {
        // cm.c:compute_max_stats_heuristic combines maxima for six different
        // completions into a synthetic citizen_base, then set_city_production.
        let (food, shield, trade) = self.finalize_city_outputs_cached(
            city,
            (
                raw[output_slot::FOOD] + center.0,
                raw[output_slot::SHIELD] + center.1,
                raw[output_slot::TRADE] + center.2,
            ),
            output_rules,
        );
        let [science, gold, luxury] = self.split_city_trade_from_citizens_cached(
            city,
            trade,
            self.players[city.owner].rates,
            [
                raw[output_slot::SCIENCE],
                raw[output_slot::GOLD],
                raw[output_slot::LUXURY],
            ],
            &output_rules.trade,
            [
                self.religion.religion_output(city, "Science"),
                self.religion.religion_output(city, "Gold"),
            ],
        );
        [
            food,
            shield,
            trade,
            gold.max(0),
            luxury.max(0),
            science.max(0),
        ]
    }

    #[cfg(test)]
    pub(super) fn city_manager_query(
        &self,
        city: &City,
        lattice: &CmLattice,
        food_factor: i32,
        minima: [i32; 6],
        emergency: bool,
        limit: usize,
    ) -> CmQueryResult {
        let mood_profile = self.city_mood_profile(city);
        self.city_manager_query_with_mood_profile(
            city,
            lattice,
            food_factor,
            minima,
            emergency,
            limit,
            mood_profile,
            None,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The city-manager search context is explicit and its mood profile spans staged queries."
    )]
    fn city_manager_query_with_mood_profile(
        &self,
        city: &City,
        lattice: &CmLattice,
        food_factor: i32,
        minima: [i32; 6],
        emergency: bool,
        limit: usize,
        mood_profile: CityMoodProfile,
        governor: Option<GovernorSettings>,
    ) -> CmQueryResult {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("city_manager.query");
        let order = &lattice.orders[usize::from(emergency)];
        let mut rank = vec![usize::MAX; lattice.production.len()];
        for (position, &kind) in order.iter().enumerate() {
            rank[kind] = position;
        }
        let factors = if let Some(settings) = governor {
            settings.weight
        } else if emergency {
            [1; 6]
        } else {
            [food_factor, 5, 0, 2, 0, 2]
        };
        let celebration_weight =
            governor.map_or(i32::from(emergency), |settings| settings.celebration_weight);
        let require_celebration = governor.is_some_and(|settings| settings.require_celebration);
        let initial = self.city_forecast(city);
        let settings = CityEconomySettings::campaign();
        let unit_gold = if settings.gold_upkeep_style == GoldUpkeepStyle::City {
            initial.support.gold
        } else {
            0
        };
        let building_gold = if settings.gold_upkeep_style == GoldUpkeepStyle::Nation {
            0
        } else {
            initial.building_upkeep
        };
        let usage = [
            city.size * Self::citizen_food_cost() + initial.support.food,
            initial.support.shields,
            0,
            building_gold + unit_gold,
            0,
            0,
        ];
        let min_production: [i32; 6] = std::array::from_fn(|index| usage[index] + minima[index]);
        let mut current = CmPartial {
            counts: vec![0; lattice.production.len()],
            prerequisites_filled: vec![0; lattice.production.len()],
            production: if emergency { [-CM_INFINITY; 6] } else { [0; 6] },
            idle: (city.size - city.resisting()).max(0),
        };
        let mut best = current.clone();
        let mut best_fitness = (false, -i64::from(CM_INFINITY));
        let mut best_is_celebrating = false;
        let mut min_luxury = -CM_INFINITY;
        let mut stack: Vec<usize> = Vec::new();
        let mut iterations = 0;
        // Reuse the completion buffer across promising-branch checks. The
        // Freeciv CM keeps partial-search state in its search object; cloning
        // a new counts vector for every bound check adds allocation churn.
        let mut completion = CmPartial {
            counts: vec![0; lattice.production.len()],
            prerequisites_filled: vec![0; lattice.production.len()],
            production: [0; 6],
            idle: 0,
        };
        let completion_scratch_reuses = std::cell::Cell::new(0_u64);
        #[cfg(test)]
        let disorder_prunes = std::cell::Cell::new(0);
        let max_content = self
            .city_base_content(city, self.players[city.owner].government)
            .max(0);
        let happy_cost = CityEconomySettings::campaign().happy_cost.max(1);
        // Freeciv's common/city.c maintains a city-tile output cache across
        // repeated CM branch bounds. The center tile is constant throughout
        // this query, so evaluate it once instead of once per bound check.
        let center = self.city_manager_center_yields(city);
        let output_rules =
            self.city_output_rule_cache(city, self.players[city.owner].government, None);
        // Candidate assignments only change worked tiles and specialists.
        // Trade-route income depends on route and city state, so resolve it
        // once rather than repeating route, city, and effect lookups per leaf.
        self.trace
            .count_operation("city_manager.trade_route_income_evaluations", 1);
        let route_income = self.trade_route_income(city, None);
        let trade_cache = CmTradeCache::new(self, city, lattice, &output_rules);
        let mut candidate = city.clone();
        loop {
            if current.idle == 0 {
                let _leaf_profile = profiler.scope("city_manager.query.leaf_evaluation");
                self.trace
                    .count_operation("city_manager.leaf_evaluations", 1);
                Self::city_manager_apply_to(&mut candidate, lattice, &current);
                // Emergency searches seed each output with -CM_INFINITY so
                // the initial synthetic incumbent cannot satisfy a minimum.
                // Remove that search sentinel before using the partial sums
                // as real gross tile output.
                let raw_offset = if emergency { CM_INFINITY } else { 0 };
                let trade = trade_cache.candidate(&current, raw_offset);
                let output = self.city_manager_candidate_outputs(
                    &candidate,
                    (
                        current.production[output_slot::FOOD].wrapping_add(raw_offset) + center.0,
                        current.production[output_slot::SHIELD].wrapping_add(raw_offset) + center.1,
                        current.production[output_slot::TRADE].wrapping_add(raw_offset) + center.2,
                    ),
                    route_income,
                    trade,
                    &output_rules,
                    mood_profile,
                );
                let surplus = Self::city_manager_candidate_surplus(
                    &candidate,
                    &output,
                    &initial.support,
                    initial.building_upkeep,
                );
                if output.disorder {
                    min_luxury = surplus[output_slot::LUXURY]
                        + happy_cost
                            * (candidate.specialists.iter().sum::<i32>() - max_content).max(0)
                        + 1;
                }
                let sufficient = (emergency || !output.disorder)
                    && (!require_celebration || output.happy)
                    && (0..6).all(|index| surplus[index] >= minima[index]);
                let fitness = (
                    sufficient,
                    (0..6)
                        .map(|index| i64::from(surplus[index]) * i64::from(factors[index]))
                        .sum::<i64>()
                        + i64::from(celebration_weight) * i64::from(output.happy),
                );
                if fitness > best_fitness {
                    best.clone_from(&current);
                    best_fitness = fitness;
                    best_is_celebrating = output.happy;
                }
            }
            let mut promising = |partial: &CmPartial, kind: usize| {
                let _bound_profile = profiler.scope("city_manager.query.branch_bound");
                self.trace
                    .count_operation("city_manager.branch_bound_calls", 1);
                let _completion_profile = profiler.scope("city_manager.query.bound_completion");
                let mut raw = [0; 6];
                if partial.idle == 1 {
                    raw = std::array::from_fn(|output| {
                        partial.production[output] + lattice.production[kind][output]
                    });
                } else {
                    completion_scratch_reuses
                        .set(completion_scratch_reuses.get().saturating_add(1));
                    for (output, raw_output) in raw.iter_mut().enumerate() {
                        completion.clone_from(partial);
                        completion.add(lattice, kind, 1);
                        let last = completion
                            .counts
                            .iter()
                            .enumerate()
                            .filter(|&(_, count)| *count > 0)
                            .map(|(kind, _)| rank[kind])
                            .max()
                            .unwrap_or(0);
                        for &other in &lattice.by_stat[output] {
                            if rank[other] < last
                                || !completion.prerequisites_filled(lattice, other)
                            {
                                continue;
                            }
                            let take = (lattice.capacity[other] - completion.counts[other])
                                .min(completion.idle);
                            completion.add(lattice, other, take);
                            if completion.idle == 0 {
                                break;
                            }
                        }
                        *raw_output = completion.production[output];
                    }
                }
                drop(_completion_profile);
                let _output_profile = profiler.scope("city_manager.query.bound_output");
                let production =
                    self.city_manager_raw_production_with_center(city, raw, center, &output_rules);
                drop(_output_profile);
                let _prune_profile = profiler.scope("city_manager.query.bound_prune");
                let meets_min = (0..6).all(|output| production[output] >= min_production[output]);
                // Output alone cannot bound the first feasible result or a
                // celebration bonus the incumbent has not earned.
                let beats_best = (governor.is_some()
                    && (!best_fitness.0 || (celebration_weight > 0 && !best_is_celebrating)))
                    || (0..6).any(|output| {
                        factors[output] > 0 && production[output] > best.production[output]
                    });
                let specialists = partial.counts[lattice.groups.len()..].iter().sum::<i32>();
                let luxury = production[output_slot::LUXURY]
                    + happy_cost * (specialists + partial.idle - max_content).max(0);
                #[cfg(test)]
                if luxury < min_luxury {
                    disorder_prunes.set(disorder_prunes.get() + 1);
                }
                let promising = meets_min && beats_best && luxury >= min_luxury;
                drop(_prune_profile);
                promising
            };
            let mut next = |partial: &CmPartial, start: usize| {
                (start..order.len()).find(|&position| {
                    let kind = order[position];
                    partial.counts[kind] < lattice.capacity[kind]
                        && partial.prerequisites_filled(lattice, kind)
                        && promising(partial, kind)
                })
            };
            if current.idle > 0
                && let Some(position) = next(&current, stack.last().copied().unwrap_or(0))
            {
                current.add(lattice, order[position], 1);
                stack.push(position);
            } else {
                let mut sibling = false;
                while let Some(position) = stack.pop() {
                    current.add(lattice, order[position], -1);
                    if let Some(replacement) = next(&current, position + 1) {
                        current.add(lattice, order[replacement], 1);
                        stack.push(replacement);
                        sibling = true;
                        break;
                    }
                }
                if !sibling {
                    break;
                }
            }
            iterations += 1;
            if iterations == limit + 1 {
                break;
            }
        }
        self.trace.count_operation(
            "city_manager.completion_scratch_reuses",
            completion_scratch_reuses.get(),
        );
        self.trace
            .count_operation("city_manager.search_iterations", iterations as u64);
        CmQueryResult {
            city: if best.idle == 0 && best_fitness.0 {
                Some(self.city_manager_apply(city, lattice, &best))
            } else {
                None
            },
            #[cfg(test)]
            iterations,
            #[cfg(test)]
            aborted: iterations > limit,
            #[cfg(test)]
            disorder_prunes: disorder_prunes.get(),
        }
    }
}

impl City {
    pub(crate) fn tile_workers(&self) -> i32 {
        (self.size - self.resisting() - self.total_specialists()).max(0)
    }

    pub(in crate::sim) fn remove_specialists(&mut self, mut excess: i32) {
        // Remove entertainers first, then scientists, taxmen, policemen, and civil engineers.
        for index in [2, 0, 1, 3, 4] {
            if let Some(count) = self.specialist_count_mut(index) {
                let removed = excess.min(*count);
                *count -= removed;
                excess -= removed;
            }
        }
    }

    pub(in crate::sim) fn remove_citizen_assignments(&mut self, loss: i32, wrap: MapWrap) {
        let before = self.total_specialists();
        self.remove_specialists(loss);
        let remaining = loss - (before - self.total_specialists());
        if remaining <= 0 {
            return;
        }
        // cityturn.c:city_reduce_workers removes the first worked fields in
        // native city-index order, before the whole city is rearranged.
        let mut order: Vec<_> = wrap.city_radius(self.x, self.y).collect();
        order.sort_by_key(|&(dx, dy, _, _)| city_radius_order_key(dx, dy));
        let removed: std::collections::HashSet<_> = order
            .into_iter()
            .map(|(_, _, x, y)| (x, y))
            .filter(|tile| self.worked_tiles.contains(tile))
            .take(remaining as usize)
            .collect();
        self.worked_tiles.retain(|tile| !removed.contains(tile));
    }
}

impl Simulation {
    pub(in crate::sim) fn arrange_city_event_workers(&mut self, city_id: u32) {
        let mut occupied = std::collections::HashSet::new();
        let mut displaced = Vec::new();
        // Native city_map_update_all removes invalid workers, staging each
        // displaced citizen as the default specialist until queued CM runs.
        // Do not greedily fill those vacancies before the event city chooses.
        for index in 0..self.cities.len() {
            let city = &self.cities[index];
            let workers = city.tile_workers().max(0) as usize;
            let tiles: Vec<_> = city
                .worked_tiles
                .iter()
                .copied()
                .take(workers)
                .filter(|&(x, y)| self.tile_can_support_worker(city, x, y))
                .filter(|tile| occupied.insert(*tile))
                .collect();
            let missing = workers.saturating_sub(tiles.len());
            if missing > 0 {
                displaced.push(city.id);
            }
            *self.cities[index].entertainers_mut() += missing as i32;
            self.cities[index].worked_tiles = tiles;
        }
        // citytools founding/transfer arranges the event city before thawing
        // displaced neighboring cities. Existing valid manual allocations in
        // other cities remain untouched.
        let mut queue = vec![city_id];
        queue.extend(displaced.into_iter().filter(|&id| id != city_id));
        for id in queue {
            let Some(index) = self.city_index_by_id(id) else {
                continue;
            };
            for tile in &self.cities[index].worked_tiles {
                occupied.remove(tile);
            }
            let arranged = self.city_manager_result(&self.cities[index], &occupied);
            occupied.extend(arranged.worked_tiles.iter().copied());
            self.cities[index].worked_tiles = arranged.worked_tiles;
            self.cities[index].specialists = arranged.specialists;
        }
    }

    pub(in crate::sim) fn arrange_ai_emergency_workers(&mut self, owner: usize) {
        let indices: Vec<_> = self
            .player_cities_ordered(owner)
            .filter_map(|city| {
                self.cities
                    .iter()
                    .position(|candidate| candidate.id == city.id)
            })
            .collect();
        let mut occupied: std::collections::HashSet<_> = self
            .cities
            .iter()
            .flat_map(|city| city.worked_tiles.iter().copied())
            .collect();
        for index in indices {
            let city = self.cities[index].clone();
            let forecast = self.city_forecast(&city);
            let surplus = self.city_manager_surplus(&city, &forecast);
            // daicity.c:CITY_EMERGENCY or a full granary, not an arbitrary
            // low-food threshold or unconditional optimization every phase.
            if surplus[output_slot::SHIELD] >= 0
                && !forecast.disorder
                && city.food + surplus[output_slot::FOOD] >= 0
                && city.food != Self::growth_box(city.size)
            {
                continue;
            }
            for tile in &city.worked_tiles {
                occupied.remove(tile);
            }
            // daicity.c:resolve_city_emergency first frees every eligible
            // tile in the emergency city's radius that another same-owner
            // city is working. The donor keeps its population by converting
            // each displaced worker to the default specialist.
            let reclaim: Vec<_> = self
                .map_city_radius(&city)
                .filter_map(|(_, _, x, y)| {
                    let tile = (x, y);
                    if !self.tile_can_support_worker(&city, x, y) {
                        return None;
                    }
                    self.cities
                        .iter()
                        .enumerate()
                        .find(|(other_index, other)| {
                            *other_index != index
                                && other.owner == owner
                                && other.worked_tiles.contains(&tile)
                        })
                        .map(|(other_index, _)| (tile, other_index))
                })
                .collect();
            for (tile, donor_index) in reclaim {
                if let Some(worker) = self.cities[donor_index]
                    .worked_tiles
                    .iter()
                    .position(|&worked| worked == tile)
                {
                    self.cities[donor_index].worked_tiles.remove(worker);
                    *self.cities[donor_index].entertainers_mut() += 1;
                    occupied.remove(&tile);
                }
            }
            let arranged = self.city_manager_result(&city, &occupied);
            occupied.extend(arranged.worked_tiles.iter().copied());
            self.cities[index].worked_tiles = arranged.worked_tiles;
            self.cities[index].specialists = arranged.specialists;
        }
    }

    pub(in crate::sim) fn arrange_government_workers(&mut self, owner: usize) {
        let indices: Vec<_> = self
            .player_cities_ordered(owner)
            .filter_map(|city| {
                self.cities
                    .iter()
                    .position(|candidate| candidate.id == city.id)
            })
            .collect();
        let mut occupied: std::collections::HashSet<_> = self
            .cities
            .iter()
            .flat_map(|city| city.worked_tiles.iter().copied())
            .collect();
        for index in indices {
            for tile in &self.cities[index].worked_tiles {
                occupied.remove(tile);
            }
            let arranged = self.city_manager_result(&self.cities[index], &occupied);
            occupied.extend(arranged.worked_tiles.iter().copied());
            self.cities[index].worked_tiles = arranged.worked_tiles;
            self.cities[index].specialists = arranged.specialists;
        }
    }

    pub(in crate::sim) fn assign_specialist(
        &mut self,
        city_id: u32,
        index: usize,
        delta: i32,
    ) -> bool {
        if self.governor_controls(city_id) {
            return false;
        }
        let Some(city) = self
            .cities
            .iter_mut()
            .find(|city| city.id == city_id && city.owner == HUMAN)
        else {
            return false;
        };
        if index >= City::SPECIALIST_COUNT
            || !matches!(delta, -1 | 1)
            || (delta == 1 && city.tile_workers() == 0)
            || (delta == -1 && city.specialist_count(index) == 0)
        {
            return false;
        }
        if let Some(count) = city.specialist_count_mut(index) {
            *count += delta;
        }
        self.reconcile_city_workers();
        true
    }

    pub(in crate::sim) fn tile_can_support_worker(&self, city: &City, x: i32, y: i32) -> bool {
        self.tile(x, y).owner == Some(city.owner)
            && !self.any_city_at_cached(x, y)
            && !self.any_unit_at(x, y, |unit| {
                unit.kind.is_military()
                    && unit.transport.is_none()
                    && self.at_war(unit.owner, city.owner)
            })
    }

    pub(crate) fn can_assign_city_tile(&self, city: &City, x: i32, y: i32) -> bool {
        self.map_city_radius(city)
            .any(|(_, _, tx, ty)| (x, y) == (tx, ty))
            && self.tile_can_support_worker(city, x, y)
            && !self
                .cities
                .iter()
                .any(|other| other.worked_tiles.contains(&(x, y)))
    }

    pub(in crate::sim) fn toggle_city_tile(&mut self, id: u32, x: i32, y: i32) -> bool {
        if self.governor_controls(id) {
            return false;
        }
        let Some(index) = self
            .cities
            .iter()
            .position(|city| city.id == id && city.owner == HUMAN)
        else {
            return false;
        };
        let city = &self.cities[index];
        if let Some(tile) = city.worked_tiles.iter().position(|&pos| pos == (x, y)) {
            self.cities[index].worked_tiles.remove(tile);
            *self.cities[index].entertainers_mut() += 1;
        } else {
            let Some(specialist) = [2, 0, 1, 3, 4]
                .into_iter()
                .find(|&i| city.specialist_count(i) > 0)
            else {
                return false;
            };
            if !self.can_assign_city_tile(city, x, y) {
                return false;
            }
            if let Some(count) = self.cities[index].specialist_count_mut(specialist) {
                *count -= 1;
            }
            self.cities[index].worked_tiles.push((x, y));
        }
        true
    }

    pub(in crate::sim) fn reconcile_city_workers(&mut self) {
        let mut occupied = std::collections::HashSet::new();
        // Preserve existing assignments before placing any newly available workers.
        for index in 0..self.cities.len() {
            let city = &self.cities[index];
            let tiles = city
                .worked_tiles
                .iter()
                .copied()
                .filter(|&(x, y)| self.tile_can_support_worker(city, x, y))
                .filter(|pos| !occupied.contains(pos))
                .take(city.tile_workers() as usize)
                .collect::<Vec<_>>();
            occupied.extend(tiles.iter().copied());
            self.cities[index].worked_tiles = tiles;
        }
        for index in 0..self.cities.len() {
            let city = &self.cities[index];
            let needed = city.tile_workers() as usize - city.worked_tiles.len();
            if needed == 0 {
                continue;
            }
            let mut candidates: Vec<_> = self
                .map_city_radius(city)
                .filter(|&(_, _, x, y)| !occupied.contains(&(x, y)))
                .filter(|&(_, _, x, y)| self.tile_can_support_worker(city, x, y))
                .map(|(_, _, x, y)| {
                    let (food, shields, trade) = self.city_tile_yields(city, x, y, false, None);
                    (food * 4 + shields * 3 + trade * 2, (x, y))
                })
                .collect();
            candidates.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
            let city = &mut self.cities[index];
            for (_, pos) in candidates.into_iter().take(needed) {
                city.worked_tiles.push(pos);
                occupied.insert(pos);
            }
            *city.entertainers_mut() += city.tile_workers() - city.worked_tiles.len() as i32;
        }
    }
}

#[cfg(test)]
mod trade_cache_tests {
    use super::super::super::{Terrain, offset_native_by_map};
    use super::super::Building;
    use super::*;

    #[test]
    fn candidate_trade_cache_matches_city_trade_across_worker_and_specialist_assignments() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 24);
        game.cities[0].size = 5;
        game.cities[0]
            .buildings
            .push(Building::COPERNICUS_OBSERVATORY);
        game.players[HUMAN].government = Government::REPUBLIC;
        game.players[HUMAN].rates = [40, 30, 30];
        let city = game.cities[0].clone();
        let tiles = [
            offset_native_by_map(city.x, city.y, 1, 0),
            offset_native_by_map(city.x, city.y, 0, 1),
        ];
        let government = game.players[HUMAN].government;
        let scientist = game.city_rule_effect(
            &city,
            crate::rules::engine_rules::EffectKind::SpecialistOutput,
            None,
            Some("Science"),
            Some("Scientist"),
            false,
            government,
            None,
        );
        let taxman = game.city_rule_effect(
            &city,
            crate::rules::engine_rules::EffectKind::SpecialistOutput,
            None,
            Some("Gold"),
            Some("Taxman"),
            false,
            government,
            None,
        );
        let elvis = game.city_rule_effect(
            &city,
            crate::rules::engine_rules::EffectKind::SpecialistOutput,
            None,
            Some("Luxury"),
            Some("Elvis"),
            false,
            government,
            None,
        );
        let lattice = CmLattice {
            tiles: tiles.to_vec(),
            groups: vec![vec![0, 1]],
            production: vec![[0; 6]; 4],
            capacity: vec![2, CM_INFINITY, CM_INFINITY, CM_INFINITY],
            better: vec![vec![]; 4],
            worse: vec![vec![]; 4],
            orders: [Vec::new(), Vec::new()],
            by_stat: std::array::from_fn(|_| Vec::new()),
        };
        let output_rules = game.city_output_rule_cache(&city, government, None);
        let cache = CmTradeCache::new(&game, &city, &lattice, &output_rules);

        for (worked, specialists) in [(2, [1, 1, 1]), (1, [2, 1, 1]), (0, [3, 1, 1])] {
            let mut candidate = city.clone();
            candidate.worked_tiles = tiles[..worked].to_vec();
            candidate.specialists = specialists;
            let mut counts = vec![0; 4];
            counts[0] = worked as i32;
            counts[1..].copy_from_slice(&specialists);
            let citizens = [
                scientist * specialists[0],
                taxman * specialists[1],
                elvis * specialists[2],
            ];
            let mut partial = CmPartial {
                counts,
                prerequisites_filled: vec![0; 4],
                production: [0; 6],
                idle: 0,
            };
            partial.production[output_slot::SCIENCE] = citizens[0];
            partial.production[output_slot::GOLD] = citizens[1];
            partial.production[output_slot::LUXURY] = citizens[2];

            let optimized = cache.candidate(&partial, 0);
            let actual = game.split_city_trade_from_citizens_cached(
                &candidate,
                37,
                optimized.rates,
                optimized.citizens,
                &optimized.rules,
                optimized.religion_outputs,
            );
            assert_eq!(actual, game.city_trade(&candidate, 37));

            let mut emergency = partial.clone();
            for value in emergency.production.iter_mut().skip(3) {
                *value = value.wrapping_sub(CM_INFINITY);
            }
            let emergency_trade = cache.candidate(&emergency, CM_INFINITY);
            assert_eq!(
                game.split_city_trade_from_citizens_cached(
                    &candidate,
                    37,
                    emergency_trade.rates,
                    emergency_trade.citizens,
                    &emergency_trade.rules,
                    emergency_trade.religion_outputs,
                ),
                game.city_trade(&candidate, 37)
            );
        }
    }

    #[test]
    fn candidate_trade_cache_matches_city_trade_across_multiple_groups_and_center_effects() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 24);
        game.cities[0].size = 6;
        for building in [Building::COPERNICUS_OBSERVATORY, Building::GREAT_LIBRARY] {
            game.cities[0].buildings.push(building);
        }
        game.players[HUMAN].government = Government::REPUBLIC;
        game.players[HUMAN].rates = [30, 40, 30];
        let city = game.cities[0].clone();
        let tiles = [
            offset_native_by_map(city.x, city.y, 1, 0),
            offset_native_by_map(city.x, city.y, 0, 1),
            offset_native_by_map(city.x, city.y, -1, 0),
            offset_native_by_map(city.x, city.y, 0, -1),
        ];
        let government = game.players[HUMAN].government;
        let specialist = |output: &str, kind: &str| {
            game.city_rule_effect(
                &city,
                crate::rules::engine_rules::EffectKind::SpecialistOutput,
                None,
                Some(output),
                Some(kind),
                false,
                government,
                None,
            )
        };
        let per_specialist = [
            specialist("Science", "Scientist"),
            specialist("Gold", "Taxman"),
            specialist("Luxury", "Elvis"),
        ];
        // Two groups, the second one non-empty only after the first fills,
        // so counts exercise prefixes at several offsets in each group.
        let lattice = CmLattice {
            tiles: tiles.to_vec(),
            groups: vec![vec![0, 1], vec![2, 3]],
            production: vec![[0; 6]; 5],
            capacity: vec![2, 2, CM_INFINITY, CM_INFINITY, CM_INFINITY],
            better: vec![vec![]; 5],
            worse: vec![vec![]; 5],
            orders: [Vec::new(), Vec::new()],
            by_stat: std::array::from_fn(|_| Vec::new()),
        };
        let output_rules = game.city_output_rule_cache(&city, government, None);
        let cache = CmTradeCache::new(&game, &city, &lattice, &output_rules);

        for first in 0..=2 {
            for second in 0..=2 {
                for specialists in [[0, 0, 0], [1, 0, 1], [0, 2, 1]] {
                    let mut candidate = city.clone();
                    candidate.worked_tiles = tiles[..first]
                        .iter()
                        .chain(&tiles[2..2 + second])
                        .copied()
                        .collect();
                    candidate.specialists = specialists;
                    let citizens: [i32; 3] =
                        std::array::from_fn(|i| per_specialist[i] * specialists[i]);
                    let mut partial = CmPartial {
                        counts: vec![
                            first as i32,
                            second as i32,
                            specialists[0],
                            specialists[1],
                            specialists[2],
                        ],
                        prerequisites_filled: vec![0; 5],
                        production: [0; 6],
                        idle: 0,
                    };
                    partial.production[output_slot::SCIENCE] = citizens[0];
                    partial.production[output_slot::GOLD] = citizens[1];
                    partial.production[output_slot::LUXURY] = citizens[2];
                    let trade = cache.candidate(&partial, 0);
                    assert_eq!(
                        game.split_city_trade_from_citizens_cached(
                            &candidate,
                            29,
                            trade.rates,
                            trade.citizens,
                            &trade.rules,
                            trade.religion_outputs,
                        ),
                        game.city_trade(&candidate, 29),
                        "first={first} second={second} specialists={specialists:?}"
                    );
                }
            }
        }
    }
}
