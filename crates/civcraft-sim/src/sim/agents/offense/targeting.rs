//! Implements targeting behavior within the offense subsystem.

use super::super::UnitState;
use super::{
    City, NormalPaths, OffensivePlan, OffensiveTarget, Unit, UnitAiStrategy, UnitFlag, UnitKind,
    campaign_move_fragments, kill_desire,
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
    ferry_initialized: bool,
    ferry: Option<Unit>,
    ferry_map: Option<NormalPaths>,
    deferred_over_horizon: Vec<&'a City>,
}

impl super::Simulation {
    pub(in crate::sim) fn offensive_beachhead(
        &self,
        map: &mut NormalPaths,
        cargo: UnitKind,
        owner: usize,
        x: i32,
        y: i32,
    ) -> Option<(i32, i32, (i32, i32))> {
        self.offensive_beachhead_within(map, cargo, owner, x, y, None)
    }

    fn offensive_beachhead_within(
        &self,
        map: &mut NormalPaths,
        cargo: UnitKind,
        owner: usize,
        x: i32,
        y: i32,
        max_cost: Option<i32>,
    ) -> Option<(i32, i32, (i32, i32))> {
        let mut best = None;
        let mut best_cost = max_cost.unwrap_or(i32::MAX);
        if cargo.has_marine_attack() {
            let beach = (x, y);
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let cost = if best_cost < i32::MAX {
                    map.movement_cost_within(self, nx, ny, best_cost.saturating_sub(1))
                } else {
                    map.movement_cost(self, nx, ny)
                };
                if let Some(cost) = cost
                    && cost < best_cost
                {
                    best_cost = cost;
                    best = Some((nx, ny, beach));
                }
            }
        } else {
            let mut checked = [(x, y); 32];
            let mut checked_len = 1_usize;
            for (bx, by) in self.map_wrap.eight_way_neighbors(x, y) {
                if !self.pf_native_tile(cargo, bx, by) {
                    continue;
                }
                for (sx, sy) in self.map_wrap.eight_way_neighbors(bx, by) {
                    if checked[..checked_len].contains(&(sx, sy)) {
                        continue;
                    }
                    if checked_len < checked.len() {
                        checked[checked_len] = (sx, sy);
                        checked_len += 1;
                    }
                    if self.any_unit_at(sx, sy, |unit| owner != unit.owner) {
                        continue;
                    }
                    let cost = if best_cost < i32::MAX {
                        map.movement_cost_within(self, sx, sy, best_cost.saturating_sub(1))
                    } else {
                        map.movement_cost(self, sx, sy)
                    };
                    if let Some(cost) = cost
                        && cost < best_cost
                    {
                        best_cost = cost;
                        best = Some((sx, sy, (bx, by)));
                    }
                }
            }
        }
        best
    }

    fn continent_adjacent_seas(&self, continent: usize) -> std::sync::Arc<[usize]> {
        if self.ai.advisor_cache.active()
            && let Some(cached) = self
                .ai
                .advisor_cache
                .memos()
                .continent_adjacent_seas(continent)
        {
            return cached;
        }
        let continents = self.advisor_continent_labels();
        let seas = self.advisor_sea_regions();
        let mut adj = Vec::new();
        for (idx, &c) in continents.iter().enumerate() {
            if c != continent {
                continue;
            }
            let (x, y) = self.map_wrap.position(idx);
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let s = seas[self.map_wrap.index(nx, ny)];
                if s != 0 && !adj.contains(&s) {
                    adj.push(s);
                }
            }
        }
        let result: std::sync::Arc<[usize]> = adj.into();
        if self.ai.advisor_cache.active() {
            self.ai
                .advisor_cache
                .memos()
                .remember_continent_adjacent_seas(continent, std::sync::Arc::clone(&result));
        }
        result
    }

    pub(super) fn offensive_find_ferry(&self, passenger: &Unit) -> Option<Unit> {
        let memo_key = (
            passenger.owner,
            passenger.kind.index(),
            passenger.x,
            passenger.y,
            passenger.moves_left,
        );
        if self.ai.advisor_cache.active()
            && let Some(cached) = self.ai.advisor_cache.memos().found_ferry(memo_key)
        {
            return cached;
        }
        // Collect eligible transports first so we can prune disconnected lakes/seas
        // before launching NormalPaths::ferry_search_map.
        let mut candidates = Vec::new();
        for boat in &self.units {
            if boat.owner == passenger.owner
                && self.ferry_can_take_unit(boat, passenger)
                && self.cargo_count(boat.id) < boat.kind.transport_capacity()
                && boat.kind.fuel_capacity() == 0
                && boat.kind.hp_loss_percent() == 0
            {
                candidates.push(boat);
            }
        }
        if candidates.is_empty() {
            if self.ai.advisor_cache.active() {
                self.ai
                    .advisor_cache
                    .memos()
                    .remember_found_ferry(memo_key, None);
            }
            return None;
        }
        let continents = self.advisor_continent_labels();
        let seas = self.advisor_sea_regions();
        let start_idx = self.map_wrap.index(passenger.x, passenger.y);
        let passenger_continent = continents[start_idx];
        let start_sea = seas[start_idx];
        let adjacent_seas =
            (passenger_continent != 0).then(|| self.continent_adjacent_seas(passenger_continent));
        let sea_reachable = |sea: usize| -> bool {
            if sea == 0 {
                return false;
            }
            if let Some(adj) = adjacent_seas.as_ref() {
                adj.contains(&sea)
            } else {
                sea == start_sea
            }
        };
        let mut watch = Vec::new();
        let mut remaining_watch = 0_usize;
        for boat in candidates {
            let bi = self.map_wrap.index(boat.x, boat.y);
            let boat_tile_reachable = (passenger_continent != 0
                && continents[bi] == passenger_continent)
                || sea_reachable(seas[bi]);
            if boat_tile_reachable {
                if watch.is_empty() {
                    watch = vec![false; self.tiles.len()];
                }
                if !watch[bi] {
                    watch[bi] = true;
                    remaining_watch += 1;
                }
            }
            for (nx, ny) in self.map_wrap.eight_way_neighbors(boat.x, boat.y) {
                let ni = self.map_wrap.index(nx, ny);
                if self.tiles[ni].terrain.is_water() && sea_reachable(seas[ni]) {
                    if watch.is_empty() {
                        watch = vec![false; self.tiles.len()];
                    }
                    if !watch[ni] {
                        watch[ni] = true;
                        remaining_watch += 1;
                    }
                }
            }
        }
        if remaining_watch == 0 {
            if self.ai.advisor_cache.active() {
                self.ai
                    .advisor_cache
                    .memos()
                    .remember_found_ferry(memo_key, None);
            }
            return None;
        }
        // aiferry_find_boat's combined PF and sea_move EC. The source
        // intentionally cannot cross sea back onto a second continent.
        let mut map = NormalPaths::ferry_search_map(self, passenger);
        let mut best_turns = i32::MAX;
        let mut best = None;
        while let Some((x, y, turn, extra)) = map.next_position(self) {
            if turn + (extra / 65536) as i32 > best_turns {
                break;
            }
            let idx = self.map_wrap.index(x, y);
            if !watch[idx] {
                continue;
            }
            let mut tiles = [(x, y); 9];
            let mut tile_len = 1_usize;
            if self.tiles[idx].terrain.is_water() {
                for neighbor in self.map_wrap.eight_way_neighbors(x, y) {
                    tiles[tile_len] = neighbor;
                    tile_len += 1;
                }
            }
            for &(tx, ty) in &tiles[..tile_len] {
                for boat in self.tile_units_ordered(tx, ty) {
                    if !self.ferry_can_take_unit(boat, passenger)
                        || self.cargo_count(boat.id) >= boat.kind.transport_capacity()
                        || boat.kind.fuel_capacity() > 0
                        || boat.kind.hp_loss_percent() > 0
                    {
                        continue;
                    }
                    let ferry_turns = (((extra / 65536) as i32 * 16) - boat.moves_left)
                        / (boat.kind.stats().moves * campaign_move_fragments());
                    let turns = turn.max(ferry_turns);
                    if turns < best_turns {
                        best_turns = turns;
                        best = Some(boat.clone());
                    }
                }
            }
            remaining_watch -= 1;
            if remaining_watch == 0 {
                break;
            }
        }
        if self.ai.advisor_cache.active() {
            self.ai
                .advisor_cache
                .memos()
                .remember_found_ferry(memo_key, best.clone());
        }
        best
    }

    fn offensive_ferry_candidate(&self, seed: &Unit) -> Option<Unit> {
        self.offensive_find_ferry(seed).or_else(|| {
            UnitKind::all()
                .rev()
                .find(|kind| {
                    kind.has_ai_strategy(UnitAiStrategy::NavalTransport)
                        && self.unit_available(seed.owner, *kind)
                })
                .or_else(|| {
                    UnitKind::all()
                        .find(|kind| kind.has_ai_strategy(UnitAiStrategy::NavalTransport))
                })
                .filter(|_| {
                    self.map_wrap
                        .eight_way_neighbors(seed.x, seed.y)
                        .any(|(x, y)| self.tile(x, y).terrain.is_water())
                })
                .map(|kind| self.make_unit(UnitId::VIRTUAL, seed.owner, kind, seed.x, seed.y))
        })
    }

    #[cfg(test)]
    pub(super) fn offensive_target(&self, city: &City, seed: &Unit) -> Option<OffensiveTarget> {
        self.offensive_target_with_assignments(
            self.cached_offensive_output(city),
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
        self.offensive_target_plan(output, seed, assigned)
            .map(|plan| plan.target)
    }

    pub(super) fn offensive_target_plan(
        &self,
        output: i32,
        seed: &Unit,
        assigned: &std::collections::HashMap<CityId, (i32, i32)>,
    ) -> Option<OffensivePlan> {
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
            ferry_initialized: seed.kind.is_naval(),
            ferry: None,
            ferry_map: None,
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
            let Some((turns, by_boat)) = self.city_travel_turns(ctx, state, enemy, bounded) else {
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
            self.score_enemy_city(ctx, state, enemy, turns, by_boat);
        }
    }

    /// Turns to reach `enemy` overland or by ferry, and whether a boat is
    /// needed. `None` when it is out of reach (deferred past the horizon).
    fn city_travel_turns<'a>(
        &self,
        ctx: &TargetSearchContext,
        state: &mut TargetSearchState<'a>,
        enemy: &'a City,
        bounded: bool,
    ) -> Option<(i32, bool)> {
        let profiler = self.trace.profiler();
        let seed = ctx.seed;
        let virtual_unit = ctx.virtual_unit;
        let connectivity = ctx.connectivity;
        let mut by_boat = false;
        let direct_possible = connectivity.can_directly_reach_tile(
            self,
            seed.kind,
            (seed.x, seed.y),
            (enemy.x, enemy.y),
            false,
        );
        let direct = {
            let _direct_profile = profiler.scope("offense.target_search.direct");
            if !direct_possible {
                None
            } else if bounded {
                state.map.position_turn_within(self, enemy.x, enemy.y, 10)
            } else {
                state.map.position_turn(self, enemy.x, enemy.y)
            }
        };
        if direct.is_none() && !state.ferry_initialized {
            let _ferry_profile = profiler.scope("offense.target_search.ferry_init");
            state.ferry = if virtual_unit {
                self.offensive_ferry_candidate(seed)
            } else {
                self.offensive_find_ferry(seed)
            };
            state.ferry_map = state.ferry.as_ref().map(|boat| {
                let key = (
                    boat.owner,
                    boat.kind.index(),
                    boat.x,
                    boat.y,
                    boat.moves_left,
                    boat.hp,
                    boat.veteran,
                );
                if self.ai.advisor_cache.active()
                    && let Some(cached) = self.ai.advisor_cache.memos().take_overlap_map(key)
                {
                    cached
                } else {
                    NormalPaths::overlap_map(self, boat)
                }
            });
            state.ferry_initialized = true;
        }
        let turns = if let Some(turns) = direct {
            turns
        } else if let Some(fmap) = state.ferry_map.as_mut() {
            let _ferry_profile = profiler.scope("offense.target_search.ferry_beachhead");
            let ferry_max_cost = bounded.then(|| {
                let boat_rate = state
                    .ferry
                    .as_ref()
                    .map_or(campaign_move_fragments(), |boat| self.unit_move_rate(boat));
                11_i32.saturating_mul(boat_rate)
            });
            let Some((x, y, beach)) = self.offensive_beachhead_within(
                fmap,
                seed.kind,
                seed.owner,
                enemy.x,
                enemy.y,
                ferry_max_cost,
            ) else {
                if bounded && virtual_unit {
                    state.deferred_over_horizon.push(enemy);
                }
                return None;
            };
            let mut ferry_turns =
                fmap.position_turn(self, x, y).unwrap() + i32::from((x, y) != beach);
            if let Some(boat) = state.ferry.as_ref()
                && boat.id != UnitId::VIRTUAL
                && (boat.x, boat.y) != (seed.x, seed.y)
            {
                let walk = if bounded {
                    state
                        .map
                        .position_turn_within(self, boat.x, boat.y, (10 - ferry_turns).max(0))
                } else {
                    state.map.position_turn(self, boat.x, boat.y)
                };
                let Some(walk) = walk else {
                    if bounded && virtual_unit {
                        state.deferred_over_horizon.push(enemy);
                    }
                    return None;
                };
                ferry_turns += walk;
            }
            drop(_ferry_profile);
            if direct_possible && bounded {
                if ferry_turns > 10 {
                    if virtual_unit {
                        state.deferred_over_horizon.push(enemy);
                    }
                    return None;
                }
                let _direct_profile = profiler.scope("offense.target_search.direct");
                // Only use a ferry when the enemy city is truly unreachable
                // by land, not merely farther than 10 turns on the same landmass.
                if let Some(land_turns) = state.map.position_turn(self, enemy.x, enemy.y) {
                    return Some((land_turns, false));
                }
            }
            by_boat = true;
            ferry_turns
        } else {
            if bounded && virtual_unit {
                state.deferred_over_horizon.push(enemy);
            }
            return None;
        };
        Some((turns, by_boat))
    }

    /// Value of attacking `enemy` (`turns` away); records it as the best
    /// target or fallback when it beats the current one.
    fn score_enemy_city(
        &self,
        ctx: &TargetSearchContext,
        state: &mut TargetSearchState,
        enemy: &City,
        turns: i32,
        by_boat: bool,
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
        let new_ferry = by_boat
            && state
                .ferry
                .as_ref()
                .is_some_and(|f| f.id == UnitId::VIRTUAL);
        let cost = Self::offensive_balanced_cost(seed.kind)
            + if new_ferry {
                state.ferry.as_ref().unwrap().kind.stats().cost
            } else {
                0
            };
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
                turns,
                want,
                ferry: by_boat.then(|| state.ferry.clone().unwrap()),
                new_ferry,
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
                if self.best_defender_id(seed, enemy.x, enemy.y) != Some(enemy.id) {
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
                        turns,
                        want,
                        ferry: None,
                        new_ferry: false,
                    });
                }
            }
        }
    }

    /// Return pooled ferry maps, compute the unit's path and build the plan.
    fn finish_target_plan(
        &self,
        ctx: &TargetSearchContext,
        mut state: TargetSearchState,
    ) -> Option<OffensivePlan> {
        let virtual_unit = ctx.virtual_unit;
        let invasion_support = ctx.invasion_support;
        let keep_ferry_map = virtual_unit
            && state
                .best
                .as_ref()
                .is_some_and(|target| target.ferry.is_some());
        if !keep_ferry_map
            && self.ai.advisor_cache.active()
            && let (Some(boat), Some(fmap)) = (state.ferry.as_ref(), state.ferry_map.take())
        {
            let key = (
                boat.owner,
                boat.kind.index(),
                boat.x,
                boat.y,
                boat.moves_left,
                boat.hp,
                boat.veteran,
            );
            self.ai.advisor_cache.memos().return_overlap_map(key, fmap);
        }
        if !virtual_unit && let Some(target) = state.best.as_mut() {
            let goal = target
                .ferry
                .as_ref()
                .map_or((target.x, target.y), |boat| (boat.x, boat.y));
            target.path = state.map.path(self, goal.0, goal.1)?.0;
        }
        state.best.map(|target| {
            let invasion = target
                .city
                .and_then(|id| invasion_support.get(&id).copied())
                .unwrap_or_default();
            // Freeciv's pferrymap output preserves the search for production advice.
            let ferry_map = state.ferry_map.filter(|_| keep_ferry_map);
            OffensivePlan {
                target,
                ferry_map,
                invasion,
            }
        })
    }

    pub(super) fn offensive_victim_count(&self, x: i32, y: i32) -> i32 {
        if self.stack_vulnerable(x, y) {
            1
        } else {
            1 + self.tile_units_ordered(x, y).count() as i32
        }
    }

    pub(super) fn offensive_victim(
        &self,
        seed: &Unit,
        target: &OffensiveTarget,
    ) -> (Option<Unit>, f32) {
        if let Some(city) = target.city.and_then(|id| self.city_by_id(id)) {
            // kill_something_with deliberately retains def_type on the
            // <=1-turn branch while clearing benefit and def_vet. The later
            // type loop therefore still rates an unbuilt rank-zero defender.
            let mut defender = self.defender_versus(city, seed);
            if target.turns <= 1
                && let Some(unit) = defender.as_mut()
            {
                unit.set_experience_rank(0);
                unit.hp = unit.max_hit_points();
            }
            let vulnerability = if target.turns > 1 {
                defender.as_ref().map_or(0, |d| {
                    self.offensive_defense_squared(d, seed.kind, target.x, target.y, true)
                })
            } else {
                0
            };
            let mut benefit = if target.turns > 1 {
                defender
                    .as_ref()
                    .map_or(0.0, |d| d.kind.stats().cost as f32)
            } else {
                0.0
            };
            if let Some(current) = self
                .best_defender_id(seed, target.x, target.y)
                .and_then(|id| self.unit_by_id(id))
            {
                let mut current = current.clone();
                current.hp = current.max_hit_points();
                current.state = UnitState::Idle;
                let power =
                    self.offensive_defense_squared(&current, seed.kind, target.x, target.y, true);
                if power > vulnerability {
                    benefit = current.kind.stats().cost as f32;
                    defender = Some(current);
                }
            }
            (defender, benefit)
        } else {
            let defender = self
                .best_defender_id(seed, target.x, target.y)
                .and_then(|id| self.unit_by_id(id))
                .map(|unit| {
                    let mut unit = unit.clone();
                    unit.hp = unit.max_hit_points();
                    unit.state = UnitState::Idle;
                    unit
                });
            let benefit = defender
                .as_ref()
                .map_or(0.0, |d| d.kind.stats().cost as f32);
            (defender, benefit)
        }
    }

    #[cfg(test)]
    pub(super) fn offensive_candidate_turns(
        &self,
        candidate: &Unit,
        target: &OffensiveTarget,
        ferry_map: Option<&mut NormalPaths>,
    ) -> Option<i32> {
        let connectivity = self.movement_connectivity(candidate.owner);
        self.offensive_candidate_turns_with_connectivity(
            candidate,
            target,
            ferry_map,
            &connectivity,
        )
    }

    #[cfg(test)]
    pub(super) fn offensive_candidate_turns_with_connectivity(
        &self,
        candidate: &Unit,
        target: &OffensiveTarget,
        ferry_map: Option<&mut NormalPaths>,
        connectivity: &crate::sim::ai::MovementConnectivity,
    ) -> Option<i32> {
        self.offensive_candidate_turns_with_connectivity_within(
            candidate,
            target,
            ferry_map,
            connectivity,
            None,
        )
    }

    pub(super) fn offensive_candidate_turns_with_connectivity_within(
        &self,
        candidate: &Unit,
        target: &OffensiveTarget,
        ferry_map: Option<&mut NormalPaths>,
        connectivity: &crate::sim::ai::MovementConnectivity,
        max_turns: Option<i32>,
    ) -> Option<i32> {
        let _profile = self.trace.profiler().scope("offense.candidate_route");
        self.trace.count_operation("offensive.candidate_routes", 1);
        let direct_possible = connectivity.can_directly_reach_tile(
            self,
            candidate.kind,
            (candidate.x, candidate.y),
            (target.x, target.y),
            target.city.is_none(),
        );
        if (target.ferry.is_none() || ferry_map.is_none()) && !direct_possible {
            return None;
        }
        let _map_profile = self
            .trace
            .profiler()
            .scope("offense.candidate_route.map_build");
        let mut pf = NormalPaths::enemy_map(self, candidate);
        drop(_map_profile);
        let mut turns = None;
        if let (Some(boat), Some(fmap)) = (target.ferry.as_ref(), ferry_map) {
            let beachhead = {
                let _profile = self
                    .trace
                    .profiler()
                    .scope("offense.candidate_route.beachhead");
                self.offensive_beachhead(fmap, candidate.kind, candidate.owner, target.x, target.y)
            };
            if let Some((x, y, _)) = beachhead {
                {
                    let _profile = self
                        .trace
                        .profiler()
                        .scope("offense.candidate_route.ferry_sea_reach");
                    turns = fmap.position_turn(self, x, y);
                }
                let first = {
                    let _profile = self
                        .trace
                        .profiler()
                        .scope("offense.candidate_route.ferry_land_scan");
                    let mut first = None;
                    while let Some(position) = pf.next_position(self) {
                        if (position.0, position.1) == (boat.x, boat.y)
                            || (position.0, position.1) == (target.x, target.y)
                        {
                            first = Some(position);
                            break;
                        }
                    }
                    first
                };
                if let Some((x, y, travel, _)) = first {
                    if (x, y) == (target.x, target.y) {
                        turns = Some(travel);
                    } else {
                        turns = turns.map(|sea| sea + travel);
                    }
                }
            }
        }
        if let Some(turns) = turns {
            Some(turns)
        } else if !direct_possible {
            None
        } else {
            let _profile = self
                .trace
                .profiler()
                .scope("offense.candidate_route.target_reach");
            if let Some(limit) = max_turns {
                pf.position_turn_astar_within(self, target.x, target.y, limit)
            } else {
                pf.position_turn_astar(self, target.x, target.y)
            }
        }
    }
}
