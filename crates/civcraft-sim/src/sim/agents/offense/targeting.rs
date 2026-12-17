//! Implements targeting behavior within the offense subsystem.

use super::{
    City, NormalPaths, OffensiveTarget, Unit, UnitFlag, campaign_move_fragments, kill_desire,
};
use crate::sim::CityId;
use crate::sim::UnitId;

/// Read-only inputs of one offensive target search.
struct TargetSearchContext<'a> {
    seed: &'a Unit,
    output: i32,
    assigned: &'a std::collections::HashMap<CityId, (i32, i32)>,
    virtual_unit: bool,
    rating: i32,
    connectivity: &'a crate::sim::ai::MovementConnectivity,
    invasion_support: &'a std::collections::BTreeMap<CityId, (i32, i32)>,
}

/// What the search has found so far and the pathing state it reuses.
struct TargetSearchState<'a> {
    map: NormalPaths,
    best: Option<OffensiveTarget>,
    fallback: f32,
    deferred_over_horizon: Vec<&'a City>,
}

impl super::Simulation {
    #[cfg(test)]
    pub(super) fn offensive_target(&self, city: &City, seed: &Unit) -> Option<OffensiveTarget> {
        self.offensive_target_with_assignments(
            self.city_forecast(city).shield_surplus().max(1),
            seed,
            &self.assigned_attack_strength(seed),
        )
    }
    pub(in crate::sim) fn offensive_target_with_assignments(
        &self,
        output: i32,
        seed: &Unit,
        assigned: &std::collections::HashMap<CityId, (i32, i32)>,
    ) -> Option<OffensiveTarget> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("offense.target_search");
        self.trace.count_operation("offensive.target_searches", 1);
        let virtual_unit = seed.id == UnitId::VIRTUAL;
        let rating = Self::offensive_attack_rating(seed);
        let hostile = |owner| self.search_hostile(seed, virtual_unit, owner);
        if rating == 0 || !(0..self.players.len()).any(hostile) {
            return None;
        }
        let map = NormalPaths::attack_map(self, seed);
        let connectivity = self.movement_connectivity(seed.owner);
        let cached;
        let live;
        let invasion_support = if virtual_unit {
            cached = self.offensive_invasion_support(seed.owner);
            cached.as_ref()
        } else {
            let target_cities: Vec<_> = (0..self.players.len())
                .filter(|&owner| hostile(owner))
                .flat_map(|owner| self.player_cities_ordered(owner))
                .collect();
            live = self.invasion_support_many(seed.owner, &target_cities, seed.id);
            &live
        };
        let ctx = TargetSearchContext {
            seed,
            output,
            assigned,
            virtual_unit,
            rating,
            connectivity: &connectivity,
            invasion_support,
        };
        let mut state = TargetSearchState {
            map,
            best: None,
            fallback: 0.0,
            deferred_over_horizon: Vec::new(),
        };
        for pass in 0..2 {
            if pass == 1
                && (!virtual_unit
                    || state.best.as_ref().is_some_and(|target| target.want > 0.0)
                    || state.deferred_over_horizon.is_empty())
            {
                break;
            }
            let bounded = pass == 0;
            let pass_cities: Vec<&City> = if bounded {
                (0..self.players.len())
                    .filter(|&owner| hostile(owner))
                    .flat_map(|owner| self.player_cities_ordered(owner))
                    .filter(|enemy| {
                        self.tile(enemy.x, enemy.y).known_by[seed.owner]
                            && self.offensive_can_attack(seed.kind, enemy.x, enemy.y)
                    })
                    .collect()
            } else {
                std::mem::take(&mut state.deferred_over_horizon)
            };
            self.search_enemy_cities(&ctx, &mut state, pass_cities, bounded);
            if bounded {
                self.scan_enemy_units(&ctx, &mut state);
            }
        }
        self.finish_target_plan(&ctx, state)
    }

    fn search_hostile(&self, seed: &Unit, virtual_unit: bool, owner: usize) -> bool {
        if virtual_unit {
            self.ai_potentially_hostile(seed.owner, owner)
        } else {
            self.at_war(seed.owner, owner)
        }
    }

    /// Score each candidate city: how many turns away it is, then how much
    /// the attack is worth. Updates the search's best target and fallback.
    fn search_enemy_cities<'a>(
        &'a self,
        ctx: &TargetSearchContext,
        state: &mut TargetSearchState<'a>,
        pass_cities: Vec<&'a City>,
        bounded: bool,
    ) {
        let virtual_unit = ctx.virtual_unit;
        for enemy in pass_cities {
            let Some(turns) = self.city_travel_turns(ctx, state, enemy, bounded) else {
                continue;
            };
            // Beyond the attack horizon a city can only serve as the
            // production advisor's fallback until it finds a positive target.
            if turns > 10 {
                if bounded && virtual_unit {
                    state.deferred_over_horizon.push(enemy);
                    continue;
                }
                if !virtual_unit || state.best.as_ref().is_some_and(|target| target.want > 0.0) {
                    continue;
                }
            }
            self.score_enemy_city(ctx, state, enemy, turns);
        }
    }

    /// Turns to reach `enemy` overland. `None` when it is out of reach
    /// (deferred past the horizon).
    fn city_travel_turns<'a>(
        &self,
        ctx: &TargetSearchContext,
        state: &mut TargetSearchState<'a>,
        enemy: &'a City,
        bounded: bool,
    ) -> Option<i32> {
        let seed = ctx.seed;
        let direct_possible = ctx.connectivity.can_directly_reach_tile(
            self,
            seed.kind,
            (seed.x, seed.y),
            (enemy.x, enemy.y),
            false,
        );
        let turns = if !direct_possible {
            None
        } else if bounded {
            state.map.position_turn_within(self, enemy.x, enemy.y, 10)
        } else {
            state.map.position_turn(self, enemy.x, enemy.y)
        };
        if turns.is_none() && bounded && ctx.virtual_unit {
            state.deferred_over_horizon.push(enemy);
        }
        turns
    }

    /// Value of attacking `enemy` (`turns` away); records it as the best
    /// target or fallback when it beats the current one.
    fn score_enemy_city(
        &self,
        ctx: &TargetSearchContext,
        state: &mut TargetSearchState,
        enemy: &City,
        turns: i32,
    ) {
        let profiler = self.trace.profiler();
        let seed = ctx.seed;
        let output = ctx.output;
        let assigned = ctx.assigned;
        let virtual_unit = ctx.virtual_unit;
        let rating = ctx.rating;
        let invasion_support = ctx.invasion_support;
        let _score_profile = profiler.scope("offense.target_search.city_scoring");
        let (defender, vulnerability) = if virtual_unit && self.ai.advisor_cache.active() {
            let key = (
                enemy.id,
                seed.owner,
                seed.kind.index(),
                seed.veteran,
                turns <= 1,
                virtual_unit,
            );
            if let Some(cached) = self.ai.advisor_cache.memos().anticipated_defender(key) {
                cached
            } else {
                let defender = self.anticipated_city_defender(enemy, seed, turns, virtual_unit);
                let vulnerability = defender.as_ref().map_or(0, |d| {
                    self.offensive_defense_squared(d, seed.kind, enemy.x, enemy.y, virtual_unit)
                });
                let entry = (defender, vulnerability);
                self.ai
                    .advisor_cache
                    .memos()
                    .remember_anticipated_defender(key, entry.clone());
                entry
            }
        } else {
            let defender = self.anticipated_city_defender(enemy, seed, turns, virtual_unit);
            let vulnerability = defender.as_ref().map_or(0, |d| {
                self.offensive_defense_squared(d, seed.kind, enemy.x, enemy.y, virtual_unit)
            });
            (defender, vulnerability)
        };
        let mut benefit = defender
            .as_ref()
            .map_or(0.0, |d| d.kind.stats().cost as f32);
        let (helper, helper_cost) = self.offensive_helpers(seed, enemy, assigned);
        let (invaders, occupiers) = invasion_support.get(&enemy.id).copied().unwrap_or_default();
        let victims = self.tile_units_ordered(enemy.x, enemy.y).count() as i32;
        let reserves = invaders - victims
            + if !virtual_unit {
                0
            } else if seed.kind.has_flag(UnitFlag::OneAttack) {
                1
            } else {
                seed.kind.stats().moves * campaign_move_fragments()
            };
        if reserves > 0 && (seed.kind.can_occupy_city() || occupiers > 0) {
            benefit += (self.cached_advisor_city_output(enemy) * reserves / 5) as f32;
        }
        let power = (rating + helper).pow(2);
        let mut want = if !seed.kind.can_occupy_city() && defender.is_none() || turns > 10 {
            0.0
        } else if seed.kind.can_occupy_city() && occupiers == 0 && (invaders > 0 || victims == 0) {
            (seed.kind.stats().cost * 17) as f32
        } else {
            kill_desire(
                benefit,
                power,
                seed.kind.stats().cost + helper_cost,
                vulnerability,
                victims + 1,
            )
        };
        want -= (turns * 17) as f32;
        let cost = Self::offensive_balanced_cost(seed.kind);
        want = Self::amortize_attack(want, turns.max(1), cost, output);
        let choose_fallback = virtual_unit
            && want <= 0.0
            && state.best.as_ref().is_none_or(|old| old.want <= 0.0)
            && {
                let bk = Self::amortize_attack(benefit * 17.0, turns.max(1), cost, output);
                if bk > state.fallback {
                    state.fallback = bk;
                    true
                } else {
                    false
                }
            };
        if choose_fallback || want > state.best.as_ref().map_or(0.0, |old| old.want) {
            state.best = Some(OffensiveTarget {
                path: Vec::new(),
                x: enemy.x,
                y: enemy.y,
                city: Some(enemy.id),
                want,
            });
        }
    }

    /// Consider hostile field units that could be attacked within the horizon.
    fn scan_enemy_units(&self, ctx: &TargetSearchContext, state: &mut TargetSearchState) {
        let profiler = self.trace.profiler();
        let _unit_profile = profiler.scope("offense.target_search.unit_scan");
        let hostile = |owner| self.search_hostile(ctx.seed, ctx.virtual_unit, owner);
        let seed = ctx.seed;
        let output = ctx.output;
        let virtual_unit = ctx.virtual_unit;
        let rating = ctx.rating;
        let connectivity = ctx.connectivity;
        let _unit_profile = profiler.scope("offense.target_search.unit_scan");
        let balanced_cost = Self::offensive_balanced_cost(seed.kind);
        let seed_cost = seed.kind.stats().cost;
        let rating_sq = rating * rating;
        for owner in 0..self.players.len() {
            if !hostile(owner) {
                continue;
            }
            for enemy in self.player_units_ordered(owner) {
                if !self.tile(enemy.x, enemy.y).known_by[seed.owner]
                    || self.any_city_at_cached(enemy.x, enemy.y)
                    || virtual_unit && !enemy.kind.has_hostile_action()
                    || !self.offensive_can_attack(seed.kind, enemy.x, enemy.y)
                    || !connectivity.can_directly_reach_tile(
                        self,
                        seed.kind,
                        (seed.x, seed.y),
                        (enemy.x, enemy.y),
                        true,
                    )
                {
                    continue;
                }
                let current_best_want = state.best.as_ref().map_or(0.0, |old| old.want);
                let vulnerability = self.offensive_defense_squared(
                    enemy,
                    seed.kind,
                    enemy.x,
                    enemy.y,
                    virtual_unit,
                );
                let raw_desire = kill_desire(
                    enemy.kind.stats().cost as f32,
                    rating_sq,
                    seed_cost,
                    vulnerability,
                    1,
                );
                if Self::amortize_attack(raw_desire, 1, balanced_cost, output) <= current_best_want
                {
                    continue;
                }
                if self.attack_target_id(seed, enemy.x, enemy.y) != Some(enemy.id) {
                    continue;
                }
                let Some(turns) = state.map.position_turn_within(self, enemy.x, enemy.y, 10) else {
                    continue;
                };
                if turns > 10 {
                    continue;
                }
                let want = Self::amortize_attack(
                    raw_desire - (turns * 17) as f32,
                    turns.max(1),
                    balanced_cost,
                    output,
                );
                if want > current_best_want {
                    state.best = Some(OffensiveTarget {
                        path: Vec::new(),
                        x: enemy.x,
                        y: enemy.y,
                        city: None,
                        want,
                    });
                }
            }
        }
    }

    /// Compute the unit's path.
    fn finish_target_plan(
        &self,
        ctx: &TargetSearchContext,
        mut state: TargetSearchState,
    ) -> Option<OffensiveTarget> {
        if !ctx.virtual_unit
            && let Some(target) = state.best.as_mut()
        {
            target.path = state.map.path(self, target.x, target.y)?.0;
        }
        state.best
    }
}
