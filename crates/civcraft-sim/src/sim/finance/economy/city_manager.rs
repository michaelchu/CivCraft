//! Assign free citizens in stable radius order, then repair the city's budget
//! and mood with individual job changes. Fixed specialists stay in place.
use super::{City, CityForecast, CityManagerCandidateOutputs, Simulation};
use crate::rules::native::CorruptionClass;
use crate::sim::{GovernorSettings, city_radius_order_key, output_slot};

#[derive(Clone, Copy)]
struct Priorities {
    growth: bool,
    shields: bool,
    commerce: bool,
    emphasis: [bool; 3],
}

impl Priorities {
    fn score(self, (food, shields, commerce): (i32, i32, i32), balance: i32) -> i32 {
        let target = if self.growth { 2 } else { 0 };
        let need = (target - balance).max(0);
        let essential = food.min(need);
        let [farm, build, trade] = self.emphasis;
        let extra = if !self.growth {
            0
        } else if farm {
            16
        } else {
            4
        };
        let industry = if !self.shields {
            0
        } else if need > 0 {
            4
        } else if build {
            64
        } else {
            16
        };
        let market = if !self.commerce {
            0
        } else if need == 0 && trade {
            4
        } else {
            1
        };
        essential * 16 + (food - essential) * extra + shields * industry + commerce * market
    }
}

impl Simulation {
    pub fn city_manager_surplus(&self, city: &City, forecast: &CityForecast) -> [i32; 6] {
        [
            forecast.food_surplus(city),
            forecast.shield_surplus(),
            forecast.trade,
            forecast.gold - forecast.building_upkeep,
            forecast.luxury,
            forecast.science,
        ]
    }

    fn city_manager_candidate_surplus(
        city: &City,
        output: &CityManagerCandidateOutputs,
        building_upkeep: i32,
    ) -> [i32; 6] {
        [
            if output.disorder {
                0
            } else {
                output.food - city.food_eaten()
            },
            if output.disorder { 0 } else { output.shields },
            output.trade,
            output.gold - building_upkeep,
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

        let government = self.players[city.owner].government;
        let productive =
            super::ruleset::corruption_class(government) != CorruptionClass::Catastrophic;
        let priorities = Priorities {
            growth: city.size < self.city_size_limit(city),
            shields: productive && city.shields < city.production.cost(),
            commerce: productive,
            emphasis: governor.map_or([false; 3], |g| {
                [
                    g.fastest_growth || g.weight[0] == 25,
                    g.weight[1] == 25,
                    [
                        output_slot::TRADE,
                        output_slot::GOLD,
                        output_slot::LUXURY,
                        output_slot::SCIENCE,
                    ]
                    .into_iter()
                    .any(|slot| g.weight[slot] == 25),
                ]
            }),
        };
        let mut sites: Vec<_> = self
            .map_city_radius(city)
            .filter(|&(_, _, x, y)| {
                !occupied.contains(&(x, y)) && self.tile_can_support_worker(city, x, y)
            })
            .collect();
        sites.sort_by_key(|&(dx, dy, _, _)| city_radius_order_key(dx, dy));
        let yields: Vec<_> = sites
            .iter()
            .map(|&(_, _, x, y)| self.city_tile_yields(city, x, y, false, None))
            .collect();
        let center = self.city_tile_yields(city, city.x, city.y, true, None);
        let mut result = city.clone();
        result.worked_tiles.clear();
        result.specialists = [0; 3];
        let mut balance = center.0 - city.food_eaten();
        for _ in 0..city.movable_citizens() {
            let mut best = None;
            let mut value = 0;
            for (i, &(_, _, x, y)) in sites.iter().enumerate() {
                let score = priorities.score(yields[i], balance);
                if score > value && !result.worked_tiles.contains(&(x, y)) {
                    value = score;
                    best = Some((i, x, y));
                }
            }
            if let Some((i, x, y)) = best {
                result.worked_tiles.push((x, y));
                balance += yields[i].0;
            } else {
                result.specialists[0] += 1;
            }
        }

        // Evaluate real after-tax outcomes for each assignment.
        let rules = self.city_output_rule_cache(city, government, None);
        let mood = self.city_mood_profile(city);
        let upkeep = self.city_forecast(city).building_upkeep;
        // Fast growth asks for the least food that still achieves the
        // earliest turn, leaving excess workers free for other objectives.
        let governor = governor.map(|mut g| {
            if g.fastest_growth && priorities.growth {
                let mut food: Vec<_> = yields.iter().map(|y| y.0).collect();
                food.sort_unstable_by(|a, b| b.cmp(a));
                let base = center.0 - city.food_eaten();
                let maximum = base
                    + food
                        .into_iter()
                        .take(city.movable_citizens() as usize)
                        .sum::<i32>();
                let needed = Self::growth_box(city.size) - city.food;
                g.minimum[output_slot::FOOD] = if maximum > 0 && needed > 0 {
                    let turns = (needed + maximum - 1) / maximum;
                    (needed + turns - 1) / turns
                } else {
                    base
                };
            }
            g
        });
        let evaluate = |candidate: &City, raw: (i32, i32, i32)| {
            let trade = super::CityManagerCandidateTrade {
                rates: self.players[city.owner].rates,
                rules: rules.trade,
                citizens: candidate.specialist_commerce(),
            };
            let output = self.city_manager_candidate_outputs(candidate, raw, trade, &rules, mood);
            let net = Self::city_manager_candidate_surplus(candidate, &output, upkeep);
            let calm = !output.disorder;
            if let Some(g) = governor {
                let missing: i32 = net
                    .iter()
                    .zip(g.minimum)
                    .map(|(&n, m)| (m - n).max(0))
                    .sum();
                let celebration = g.require_celebration && !output.happy;
                let value = net.iter().zip(g.weight).map(|(&n, w)| n * w).sum::<i32>()
                    + i32::from(output.happy) * g.celebration_weight;
                (calm, !celebration, -missing, 0, value)
            } else {
                let floor = net[output_slot::FOOD].min(0);
                let growth = priorities.growth && net[output_slot::FOOD] > 0;
                let value = priorities.score(
                    (
                        raw.0 - center.0,
                        net[output_slot::SHIELD],
                        net[output_slot::TRADE],
                    ),
                    center.0 - city.food_eaten(),
                ) + net[output_slot::GOLD]
                    + net[output_slot::SCIENCE];
                (calm, true, floor, i32::from(growth), value)
            }
        };
        let rank = |candidate: &City| {
            let mut raw = center;
            for (i, &(_, _, x, y)) in sites.iter().enumerate() {
                if candidate.worked_tiles.contains(&(x, y)) {
                    let (f, s, c) = yields[i];
                    raw.0 += f;
                    raw.1 += s;
                    raw.2 += c;
                }
            }
            evaluate(candidate, raw)
        };
        let mut best = rank(&result);
        let mut trial = result.clone();
        if governor.is_some() {
            // Weighted orders are CivCraft policy. Equal gross yields with
            // the same worker count leave identical specialist choices.
            let citizens = city.movable_citizens() as usize;
            let mut states = vec![std::collections::BTreeMap::new(); citizens.min(sites.len()) + 1];
            states[0].insert((0, 0, 0), 0u32);
            for (i, &(food, shields, trade)) in yields.iter().enumerate() {
                for count in (1..=citizens.min(i + 1)).rev() {
                    let (prev, next) = states.split_at_mut(count);
                    for (&(f, s, c), &mask) in &prev[count - 1] {
                        next[0]
                            .entry((f + food, s + shields, c + trade))
                            .or_insert(mask | (1 << i));
                    }
                }
            }
            for (count, groups) in states.iter().enumerate() {
                let idle = (citizens - count) as i32;
                for (&(f, s, c), &mask) in groups {
                    let raw = (center.0 + f, center.1 + s, center.2 + c);
                    trial.worked_tiles.clear();
                    for (i, &(_, _, x, y)) in sites.iter().enumerate() {
                        if mask & (1 << i) != 0 {
                            trial.worked_tiles.push((x, y));
                        }
                    }
                    for entertainers in 0..=idle {
                        for scientists in 0..=idle - entertainers {
                            trial.specialists =
                                [scientists, idle - entertainers - scientists, entertainers];
                            let score = evaluate(&trial, raw);
                            if score > best {
                                best = score;
                                result.clone_from(&trial);
                            }
                        }
                    }
                }
            }
            return (best.0 && best.1 && best.2 == 0).then_some(result);
        }
        // A single entertainer may leave the city in disorder. Start
        // from a calm fallback and return citizens to productive jobs.
        if !best.0 {
            trial.worked_tiles.clear();
            trial.specialists = [0, 0, city.movable_citizens()];
            let score = rank(&trial);
            if score > best {
                best = score;
                result.clone_from(&trial);
            }
        }
        // Strict improvements prevent cycling on identical jobs. Test each
        // specialist class once even if several citizens share the job.
        for _ in 0..100 {
            let mut change = None;
            let workers = result.worked_tiles.len();
            for from in 0..workers + 3 {
                if from >= workers && result.specialists[from - workers] == 0 {
                    continue;
                }
                trial.worked_tiles.clone_from(&result.worked_tiles);
                trial.specialists = result.specialists;
                if from < workers {
                    trial.worked_tiles.remove(from);
                } else {
                    trial.specialists[from - workers] -= 1;
                }
                for to in 0..sites.len() + 3 {
                    if to < sites.len() {
                        let (_, _, x, y) = sites[to];
                        if result.worked_tiles.contains(&(x, y)) {
                            continue;
                        }
                        trial.worked_tiles.push((x, y));
                    } else {
                        trial.specialists[to - sites.len()] += 1;
                    }
                    let score = rank(&trial);
                    if score > best {
                        best = score;
                        change = Some((trial.worked_tiles.clone(), trial.specialists));
                    }
                    if to < sites.len() {
                        trial.worked_tiles.pop();
                    } else {
                        trial.specialists[to - sites.len()] -= 1;
                    }
                }
            }
            let Some((tiles, specialists)) = change else {
                break;
            };
            result.worked_tiles = tiles;
            result.specialists = specialists;
        }

        result
            .worked_tiles
            .sort_by_key(|&(x, y)| sites.iter().position(|&(_, _, a, b)| (a, b) == (x, y)));
        Some(result)
    }
}
#[cfg(test)]
mod trade_cache_tests {
    use super::*;
    use crate::sim::Government;

    #[test]
    fn tile_priorities_cover_shortfall_growth_and_finished_orders() {
        let mut policy = Priorities {
            growth: true,
            shields: true,
            commerce: true,
            emphasis: [false; 3],
        };
        assert_eq!(policy.score((2, 1, 1), 1), 25);
        policy.growth = false;
        assert_eq!(policy.score((2, 1, 1), 0), 17);
        policy.shields = false;
        assert_eq!(policy.score((2, 1, 1), 0), 1);
        policy.commerce = false;
        assert_eq!(policy.score((2, 1, 1), -1), 16);
    }
    use crate::sim::{Building, HUMAN};
    use crate::sim::{Terrain, offset_native_by_map};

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
        let output_rules = game.city_output_rule_cache(&city, government, None);

        for (worked, specialists) in [(2, [1, 1, 1]), (1, [2, 1, 1]), (0, [3, 1, 1])] {
            let mut candidate = city.clone();
            candidate.worked_tiles = tiles[..worked].to_vec();
            candidate.specialists = specialists;
            let citizens = candidate.specialist_commerce();
            assert_eq!(
                citizens,
                [3 * specialists[0], 2 * specialists[1], specialists[2]]
            );
            let optimized = super::super::CityManagerCandidateTrade {
                rates: game.players[HUMAN].rates,
                citizens,
                rules: output_rules.trade,
            };
            let actual = game.split_city_trade_from_citizens_cached(
                &candidate,
                37,
                optimized.rates,
                optimized.citizens,
                &optimized.rules,
            );
            assert_eq!(actual, game.city_trade(&candidate, 37));
        }
    }

    #[test]
    fn candidate_trade_cache_matches_city_trade_with_wonders_and_different_worked_tiles() {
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
        let output_rules = game.city_output_rule_cache(&city, government, None);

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
                    let citizens = candidate.specialist_commerce();
                    let trade = super::super::CityManagerCandidateTrade {
                        rates: game.players[HUMAN].rates,
                        citizens,
                        rules: output_rules.trade,
                    };
                    assert_eq!(
                        game.split_city_trade_from_citizens_cached(
                            &candidate,
                            29,
                            trade.rates,
                            trade.citizens,
                            &trade.rules,
                        ),
                        game.city_trade(&candidate, 29),
                        "first={first} second={second} specialists={specialists:?}"
                    );
                }
            }
        }
    }
}
