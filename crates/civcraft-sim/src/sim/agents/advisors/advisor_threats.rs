//! Advisor assessment of military threats and urgency.

use super::{City, GuardCityAssessment, Simulation, UnitFlag, UnitKind};
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::agents::aircraft_ai::OBSERVED_AIR_RAID_TURNS;
use crate::sim::combat_rules::unit_rating;
use crate::sim::movement_rules::MovementRules;
use crate::sim::{EIGHT_WAY_DIRS, EffectKind, Unit, campaign_move_fragments};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct DangerRouteKey {
    owner: usize,
    kind: usize,
    start: usize,
    allowance: i32,
}

/// About 64 MiB of four-byte route costs.
const DANGER_ROUTE_MAP_CELL_LIMIT: usize = 16 << 20;
const UNSAMPLED_STEP: i32 = -2;
const BLOCKED_STEP: i32 = -1;
// Small campaign maps benefit from direct indexing; keep larger/custom maps
// sparse so each movement profile does not allocate a full tile table.
const DENSE_DANGER_STEP_TILE_LIMIT: usize = 8_192;

#[derive(Clone, Default)]
struct DangerRouteCache {
    maps: std::collections::HashMap<DangerRouteKey, Vec<i32>>,
    steps: std::collections::HashMap<(usize, usize), DangerStepCosts>,
    /// World state the shared maps were built for; see `danger_route_signature`.
    signature: Option<u64>,
}

#[derive(Clone)]
enum DangerStepCosts {
    Dense(Vec<[i32; EIGHT_WAY_DIRS.len()]>),
    Sparse(std::collections::HashMap<usize, [i32; EIGHT_WAY_DIRS.len()]>),
}

impl DangerStepCosts {
    fn new(tile_count: usize) -> Self {
        if tile_count <= DENSE_DANGER_STEP_TILE_LIMIT {
            Self::Dense(vec![[UNSAMPLED_STEP; EIGHT_WAY_DIRS.len()]; tile_count])
        } else {
            Self::Sparse(std::collections::HashMap::new())
        }
    }

    fn for_tile(&mut self, tile: usize) -> &mut [i32; EIGHT_WAY_DIRS.len()] {
        match self {
            Self::Dense(steps) => &mut steps[tile],
            Self::Sparse(steps) => steps
                .entry(tile)
                .or_insert([UNSAMPLED_STEP; EIGHT_WAY_DIRS.len()]),
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct ThreatCaches {
    enabled: std::cell::Cell<bool>,
    arrivals: std::cell::RefCell<std::collections::HashMap<(UnitId, CityId), Option<i32>>>,
    routes: std::cell::RefCell<DangerRouteCache>,
    /// Route maps shared with the throwaway previews cloned from this
    /// simulation while one owner's cities are processed. Cloning keeps the
    /// handle, so every preview fills and reuses the same maps.
    shared_routes: std::cell::RefCell<Option<std::sync::Arc<std::sync::Mutex<DangerRouteCache>>>>,
}

impl ThreatCaches {
    pub(super) fn enabled(&self) -> bool {
        self.enabled.get()
    }
    pub(super) fn begin(&self) {
        self.arrivals.borrow_mut().clear();
        self.routes.borrow_mut().clear();
        self.enabled.set(true);
    }
    /// Returns whether this call started the sharing (and so should end it).
    pub(super) fn share_routes(&self) -> bool {
        let mut shared = self.shared_routes.borrow_mut();
        if shared.is_some() {
            return false;
        }
        *shared = Some(Default::default());
        true
    }
    pub(super) fn stop_sharing_routes(&self) {
        *self.shared_routes.borrow_mut() = None;
    }
    /// Drop shared maps built for a different map, city set or diplomacy.
    pub(super) fn sync_shared_routes(&self, signature: impl FnOnce() -> u64) {
        if let Some(shared) = self.shared_routes.borrow().as_ref() {
            let signature = Some(signature());
            let mut routes = shared.lock().expect("shared danger routes");
            if routes.signature != signature {
                routes.clear();
                routes.signature = signature;
            }
        }
    }
    fn with_routes<R>(&self, f: impl FnOnce(&mut DangerRouteCache) -> R) -> R {
        let shared = self.shared_routes.borrow().clone();
        match shared {
            Some(shared) => f(&mut shared.lock().expect("shared danger routes")),
            None => f(&mut self.routes.borrow_mut()),
        }
    }
    pub(super) fn clear(&self) {
        self.enabled.set(false);
        self.arrivals.borrow_mut().clear();
        self.routes.borrow_mut().clear();
    }
    pub(super) fn preserve(&self) {
        self.enabled.set(true);
    }
    #[cfg(test)]
    pub(super) fn route_sizes(&self) -> (usize, usize) {
        self.routes.borrow().sizes()
    }
    #[cfg(test)]
    pub(super) fn sizes(&self) -> (usize, usize, usize) {
        let (maps, steps) = self.routes.borrow().sizes();
        (self.arrivals.borrow().len(), maps, steps)
    }
}

impl DangerRouteCache {
    #[cfg(test)]
    pub(super) fn sizes(&self) -> (usize, usize) {
        (self.maps.len(), self.steps.len())
    }

    fn clear(&mut self) {
        self.maps.clear();
        self.steps.clear();
    }
}

impl Simulation {
    pub(in crate::sim) fn any_unit_at(
        &self,
        x: i32,
        y: i32,
        predicate: impl Fn(&Unit) -> bool,
    ) -> bool {
        if let Some(ids) = self.list_order.unit_ids_at(x, y) {
            return ids
                .iter()
                .filter_map(|id| self.unit_by_id(*id))
                .any(predicate);
        }
        if !self.ai.advisor_cache.active() {
            return self
                .units
                .iter()
                .any(|unit| (unit.x, unit.y) == (x, y) && predicate(unit));
        }
        self.ai
            .advisor_cache
            .any_unit_at(self.map_wrap.index(x, y), &self.units, predicate)
    }

    pub(in crate::sim) fn any_city_at_cached(&self, x: i32, y: i32) -> bool {
        self.city_at_cached(x, y).is_some()
    }

    pub(in crate::sim) fn city_at_cached(&self, x: i32, y: i32) -> Option<&City> {
        if self.ai.advisor_cache.active() {
            let index = self
                .ai
                .advisor_cache
                .city_index_at(self.map_wrap.index(x, y))?;
            self.cities.get(index)
        } else {
            self.city_at(x, y)
        }
    }

    pub(in crate::sim) fn any_city_at(
        &self,
        x: i32,
        y: i32,
        predicate: impl Fn(&City) -> bool,
    ) -> bool {
        if !self.ai.advisor_cache.active() {
            return self
                .cities
                .iter()
                .any(|city| (city.x, city.y) == (x, y) && predicate(city));
        }
        self.ai
            .advisor_cache
            .city_index_at(self.map_wrap.index(x, y))
            .is_some_and(|index| predicate(&self.cities[index]))
    }

    pub(in crate::sim) fn advisor_continent_labels(&self) -> std::sync::Arc<[usize]> {
        if self.ai.advisor_cache.active() {
            self.ai.advisor_cache.continent_labels()
        } else {
            self.continent_labels()
        }
    }

    pub(in crate::sim) fn advisor_sea_regions(&self) -> std::sync::Arc<[usize]> {
        if self.ai.advisor_cache.active()
            && let Some(labels) = self.ai.advisor_cache.sea_region_labels(self.cities.len())
        {
            return labels;
        }
        self.sea_region_labels()
    }

    pub(in crate::sim) fn city_threats<'a>(
        &'a self,
        city: &'a City,
    ) -> impl Iterator<Item = (&'a Unit, i32)> + 'a {
        self.city_threat_arrivals(city)
            .map(|(unit, rating, _)| (unit, rating))
    }

    pub(super) fn danger_route_turns(&self, unit: &Unit, city: &City) -> Option<i32> {
        let allowance = self.unit_move_rate(unit);
        if allowance <= 0 {
            return None;
        }
        let limit = 4 * allowance - 1; // normal assess_danger horizon: turns 0..3
        let positive_steps = MovementRules::campaign_steps_cost_at_least_one();
        let lower_bound = |x, y| {
            if positive_steps {
                self.map_distance(x, y, city.x, city.y)
            } else {
                0
            }
        };
        let first_bound = lower_bound(unit.x, unit.y);
        if first_bound > limit {
            return None;
        }
        if self.ai.advisor_cache.threats().enabled() {
            let goal = self.map_wrap.index(city.x, city.y);
            let key = DangerRouteKey {
                owner: unit.owner,
                kind: unit.kind.index(),
                start: self.map_wrap.index(unit.x, unit.y),
                allowance,
            };
            let tile_count = self.tiles.len();
            return self.ai.advisor_cache.threats().with_routes(|cache| {
                if let Some(costs) = cache.maps.get(&key) {
                    self.trace.count_operation("ai.danger_route.cache_hits", 1);
                    let spent = costs[goal];
                    return (spent != i32::MAX).then_some(spent / allowance);
                }
                self.trace.count_operation("ai.danger_route.maps_built", 1);
                // Step costs depend on the owner, unit type and the current map.
                // They can be shared across starting positions and allowances.
                let steps = cache
                    .steps
                    .entry((key.owner, key.kind))
                    .or_insert_with(|| DangerStepCosts::new(tile_count));
                let costs = self.danger_route_costs(unit, key.start, allowance, limit, steps);
                let spent = costs[goal];
                // Shared maps can outlive one pass; bound what they hold.
                if cache.maps.len() * tile_count >= DANGER_ROUTE_MAP_CELL_LIMIT {
                    cache.maps.clear();
                }
                cache.maps.insert(key, costs);
                (spent != i32::MAX).then_some(spent / allowance)
            });
        }
        self.danger_route_turns_uncached(unit, city, allowance, limit, first_bound, lower_bound)
    }

    fn danger_route_costs(
        &self,
        unit: &Unit,
        start: usize,
        allowance: i32,
        limit: i32,
        steps: &mut DangerStepCosts,
    ) -> Vec<i32> {
        let _profile = self.trace.profiler().scope("ai.danger_route.cost_map");
        use std::{cmp::Reverse, collections::BinaryHeap};
        let mut distance = vec![i32::MAX; self.tiles.len()];
        let mut queue = BinaryHeap::from([Reverse((0, start))]);
        distance[start] = 0;
        let mut actor = unit.clone();
        actor.moves_left = allowance;
        let movement = self.step_movement_profile(unit.kind);
        let mut naval_attack_endpoints = Vec::new();
        let naval = unit.kind.is_naval();
        let mut looked_up = 0;
        let mut computed = 0;
        while let Some(Reverse((spent, index))) = queue.pop() {
            if distance[index] != spent {
                continue;
            }
            (actor.x, actor.y) = self.map_wrap.position(index);
            // Threat maps time every route from the start of a turn.
            let remaining = crate::sim::movement::remaining_moves_after(spent, 0, allowance);
            let steps = steps.for_tile(index);
            for (neighbor, (x, y)) in self
                .map_wrap
                .eight_way_neighbors(actor.x, actor.y)
                .enumerate()
            {
                looked_up += 1;
                let step = &mut steps[neighbor];
                if *step == UNSAMPLED_STEP {
                    computed += 1;
                    *step = self
                        .movement_cost_with_profile(&actor, x, y, &movement)
                        .unwrap_or(BLOCKED_STEP);
                }
                if *step == BLOCKED_STEP {
                    if naval && self.any_city_at_cached(x, y) {
                        let arrival = spent + campaign_move_fragments().min(remaining);
                        if arrival <= limit {
                            naval_attack_endpoints.push((self.map_wrap.index(x, y), arrival));
                        }
                    }
                    continue;
                }
                let index = self.map_wrap.index(x, y);
                let candidate = spent + (*step).min(remaining);
                if candidate <= limit && candidate < distance[index] {
                    distance[index] = candidate;
                    queue.push(Reverse((candidate, index)));
                }
            }
        }
        // A ship can attack an otherwise inaccessible city as its final step.
        // Merge those arrivals after traversal so a city cannot open a sea route through land.
        for (city, arrival) in naval_attack_endpoints {
            distance[city] = distance[city].min(arrival);
        }
        self.trace
            .count_operation("ai.danger_route.steps_computed", computed);
        self.trace
            .count_operation("ai.danger_route.step_cache_hits", looked_up - computed);
        distance
    }

    fn danger_route_turns_uncached(
        &self,
        unit: &Unit,
        city: &City,
        allowance: i32,
        limit: i32,
        first_bound: i32,
        lower_bound: impl Fn(i32, i32) -> i32,
    ) -> Option<i32> {
        use std::{cmp::Reverse, collections::BinaryHeap};
        // pft_fill_reverse_parameter uses a terrain-only reverse map: no
        // current movement, diplomacy, ZOC, fog or intervening-unit blockers.
        let start = self.map_wrap.index(unit.x, unit.y);
        let goal = self.map_wrap.index(city.x, city.y);
        let mut distance = vec![i32::MAX; self.tiles.len()];
        // Keep Freeciv's goal-directed query. The unobstructed step count is
        // admissible when every move spends at least one movement fragment.
        let mut queue = BinaryHeap::from([Reverse((first_bound, 0, start))]);
        distance[start] = 0;
        let mut actor = unit.clone();
        actor.moves_left = allowance;
        let movement = self.step_movement_profile(unit.kind);
        let naval = unit.kind.is_naval();
        while let Some(Reverse((_, spent, index))) = queue.pop() {
            if distance[index] != spent {
                continue;
            }
            if index == goal {
                return Some(spent / allowance);
            }
            (actor.x, actor.y) = self.map_wrap.position(index);
            // Threat maps time every route from the start of a turn.
            let remaining = crate::sim::movement::remaining_moves_after(spent, 0, allowance);
            for (x, y) in self.map_wrap.eight_way_neighbors(actor.x, actor.y) {
                let index = self.map_wrap.index(x, y);
                let cost = self
                    .movement_cost_with_profile(&actor, x, y, &movement)
                    .or_else(|| {
                        // A ship's reverse attack map can reach the city even
                        // when the ship cannot enter its land tile normally.
                        (index == goal && naval).then(campaign_move_fragments)
                    });
                let Some(cost) = cost else {
                    continue;
                };
                let candidate = spent + cost.min(remaining);
                if candidate < distance[index] {
                    let estimate = candidate + lower_bound(x, y);
                    if estimate <= limit {
                        distance[index] = candidate;
                        queue.push(Reverse((estimate, candidate, index)));
                    }
                }
            }
        }
        None
    }

    pub(super) fn city_danger_arrival(&self, unit: &Unit, city: &City) -> Option<i32> {
        if self.ai.advisor_cache.threats().enabled() {
            let key = (unit.id, city.id);
            if let Some(turns) = self.ai.advisor_cache.threats().arrivals.borrow().get(&key) {
                return *turns;
            }
            let turns = self.city_danger_arrival_uncached(unit, city);
            self.ai
                .advisor_cache
                .threats()
                .arrivals
                .borrow_mut()
                .insert(key, turns);
            return turns;
        }
        self.city_danger_arrival_uncached(unit, city)
    }

    fn city_danger_arrival_uncached(&self, unit: &Unit, city: &City) -> Option<i32> {
        // assess_danger_unit initializes with paradrop range, then compares
        // ordinary travel and the current ferry. Paradrop capability is a
        // future action estimate, not a promise that a drop is legal now.
        let mut turns = (unit.kind == UnitKind::Paratrooper)
            .then(|| self.map_distance(unit.x, unit.y, city.x, city.y) / 10);
        let own_route = if unit.kind.is_fixed_wing_aircraft() {
            self.air_strike_turns(unit, city)
        } else {
            self.danger_route_turns(unit, city)
        };
        if let Some(walking) = own_route
            && turns.is_none_or(|current| walking < current)
        {
            turns = Some(walking);
        }
        if let Some(ferry) = unit.transport.and_then(|id| self.unit_by_id(id))
            && let Some(sailing) = self.danger_route_turns(ferry, city)
            && turns.is_none_or(|current| sailing < current)
        {
            turns = Some(sailing + i32::from(!unit.kind.has_marine_attack()));
        }
        turns
    }

    /// Turns before a Civ III fixed-wing aircraft can strike `city`, on the
    /// normal assess_danger horizon (turns 0..3).
    ///
    /// Freeciv's reverse danger map moves an air unit at its move rate and
    /// ignores refuelling (`pft_fill_reverse_parameter`: fuel 1), so its
    /// arrival is distance / move rate. Civ III aircraft do not move tile by
    /// tile: one mission a turn reaches any tile within `operational_range`,
    /// so the operational range stands in for Freeciv's move rate, measured
    /// in the steps the bombard and rebase missions use.
    pub(super) fn air_strike_turns(&self, unit: &Unit, city: &City) -> Option<i32> {
        let range = unit.kind.operational_range();
        if range <= 0 {
            return None;
        }
        let distance = self.map_wrap.step_distance(unit.x, unit.y, city.x, city.y);
        let turns = distance / range;
        (turns <= 3).then_some(turns)
    }

    /// Whether `city`'s owner can observe `aircraft` as a threat. Freeciv's
    /// danger map is omniscient for the default AI, but the recorded Civ III
    /// aircraft exception (AGENTS.md) lets counter-air respond only to
    /// observable air threats: an aircraft counts while its owner can see it,
    /// or while its nation has raided or intercepted the city's owner within
    /// the same 12 turns `observed_enemy_air_threat` uses.
    fn aircraft_threat_observed(&self, city: &City, aircraft: &Unit) -> bool {
        self.unit_visible_to(city.owner, aircraft)
            || self
                .ai
                .memory
                .air_raid_turn
                .get(&(city.owner, aircraft.owner))
                .is_some_and(|&turn| self.turn - turn <= OBSERVED_AIR_RAID_TURNS)
    }

    /// Freeciv `assess_danger_unit`'s attack rating, `adv_unit_att_rating`:
    /// the worst attack action the unit can take against a city, or, when
    /// it has none, its bombard action (the source's anti-bombard fallback).
    /// Civ III fixed-wing aircraft never attack directly and every one of
    /// them bombards, so they always rate by their bombard strength, as do
    /// zero-attack bombard units (Catapult, Cannon, Artillery). Combat rules
    /// are unchanged; this only chooses the strength the estimate reads.
    pub(in crate::sim) fn threat_attack_power(unit: &Unit) -> i32 {
        if !unit.kind.is_fixed_wing_aircraft() && unit.kind.attack_strength() > 0 {
            unit.veteran_attack_power()
        } else {
            unit.veteran_bombard_power()
        }
    }

    /// Freeciv `utype_acts_hostile` plus `carries_occupiers`: the units
    /// assess_danger looks at. Bombard-only units (Bombers, Catapults) act
    /// hostile through their bombard action even with PRTO attack 0.
    fn may_threaten_city(kind: UnitKind) -> bool {
        kind.is_military() || kind.bombard_strength() > 0 || kind.can_carry(UnitKind::Warrior)
    }

    /// Freeciv `assess_danger`'s `get_unittype_bonus(.., EFT_DEFEND_BONUS)`
    /// for `attacker` at the city tile. It is the very evaluation real combat
    /// applies (`defend_bonus_against`): the effect table's RULE city-size
    /// steps (Town 0, City +50, Metropolis +100), Walls (+50, towns only,
    /// against Ground), Civil Defense, Coastal Fortress against ships, the
    /// Great Wall's continent Walls, base extras, SAM and SDI. The advisor keeps
    /// no numbers of its own.
    pub(in crate::sim) fn advisor_city_defend_bonus(&self, city: &City, attacker: UnitKind) -> i32 {
        self.defend_bonus_against(city.owner, attacker, city.x, city.y, None)
    }

    /// Source assess_danger and assess_defense_quadratic, with normal AI's
    /// three-turn horizon. Ratings remain integer at native assignment points.
    pub(in crate::sim) fn advisor_guard_city_assessment(&self, city: &City) -> GuardCityAssessment {
        let _profile = self.trace.profiler().scope("advisor.guard_city_assessment");
        self.trace.count_operation("guard_assessment.calls", 1);
        let cache_enabled = self.ai.advisor_cache.active();
        if cache_enabled
            && let Some(assessment) = self.ai.advisor_cache.memos().guard_assessment(city.id)
        {
            self.trace.count_operation("guard_assessment.cache_hit", 1);
            return assessment;
        }
        if cache_enabled {
            self.trace.count_operation("guard_assessment.cache_miss", 1);
        }
        let danger = self.advisor_guard_city_danger(city);
        let result = self.advisor_guard_city_assessment_with_danger(city, danger);
        if cache_enabled {
            self.ai
                .advisor_cache
                .memos()
                .remember_guard_assessment(city.id, result);
        }
        result
    }

    /// Everything a danger route step cost reads: terrain and infrastructure,
    /// tile and city ownership, and who is at war or shares military access.
    pub(in crate::sim) fn danger_route_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for tile in &self.tiles {
            std::mem::discriminant(&tile.terrain).hash(&mut hasher);
            (tile.river, tile.road, tile.railroad, tile.owner).hash(&mut hasher);
            tile.base
                .as_ref()
                .map(std::mem::discriminant)
                .hash(&mut hasher);
        }
        for city in &self.cities {
            (city.id, city.owner, city.x, city.y).hash(&mut hasher);
        }
        for a in 0..self.players.len() {
            for b in 0..self.players.len() {
                (
                    self.at_war(a, b),
                    self.diplomacy.military_access(a, b),
                    self.diplomacy.passage_granted(a, b),
                )
                    .hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// Fill the frozen guard danger for every city of `owner` before its units
    /// move, as native assess_danger does in its first activities. One set of
    /// route maps is shared across the cities instead of a goal-directed
    /// search per enemy unit and city.
    pub(in crate::sim) fn prefill_guard_dangers(&self, owner: usize) {
        if self.ai.advisor_cache.threats().enabled() {
            return;
        }
        self.ai.advisor_cache.threats().begin();
        self.ai
            .advisor_cache
            .threats()
            .sync_shared_routes(|| self.danger_route_signature());
        for city in self.cities.iter().filter(|city| city.owner == owner) {
            self.advisor_guard_city_danger(city);
        }
        self.ai.advisor_cache.threats().clear();
    }

    fn advisor_guard_city_danger(&self, city: &City) -> super::planning::GuardDanger {
        let _profile = self.trace.profiler().scope("advisor.guard_city_danger");
        self.ai.planning.guard_danger().get_or_init(city.id, || {
            let mut result = super::planning::GuardDanger {
                danger: 0,
                urgency: 0,
                grave: 0,
            };
            let mut city_defenders = None;
            let mut city_defend_bonuses = vec![None; UnitKind::count()];
            for (enemy, _, turns) in self.city_threat_arrivals(city) {
                let occupies =
                    enemy.kind.can_occupy_city() || enemy.kind.can_carry(UnitKind::Warrior);
                let defenders =
                    *city_defenders.get_or_insert_with(|| self.city_threat_defender_types(city));
                let kind = enemy.kind.index();
                let city_defend_bonus = if let Some(bonus) = city_defend_bonuses[kind] {
                    self.trace
                        .count_operation("city_danger.city_defend_bonus_cache_hits", 1);
                    bonus
                } else {
                    self.trace
                        .count_operation("city_danger.city_defend_bonus_cache_misses", 1);
                    let bonus = self.advisor_city_defend_bonus(city, enemy.kind);
                    city_defend_bonuses[kind] = Some(bonus);
                    bonus
                };
                let danger = self.advisor_threat_vulnerability_with_defender_types_and_city_bonus(
                    enemy,
                    defenders,
                    city_defend_bonus,
                );
                if occupies && turns <= 3 {
                    result.urgency += 1;
                    if turns <= 1 {
                        result.grave += 1;
                    }
                }
                result.danger += danger * danger / turns.max(1);
            }
            result.urgency += 10 * result.grave;
            result
        })
    }

    fn advisor_guard_city_assessment_with_danger(
        &self,
        city: &City,
        danger: super::planning::GuardDanger,
    ) -> GuardCityAssessment {
        let _profile = self.trace.profiler().scope("advisor.guard_city_defense");
        let mut result = GuardCityAssessment {
            danger: danger.danger,
            urgency: danger.urgency,
            grave: danger.grave,
            defense: 0,
            defense_igwall: 0,
        };
        let walls = advisor_wall_value(result.danger > 0);
        // city_got_defense_effect(NULL) calls get_city_bonus without a
        // unittype. All class-specific effects are MAYBE and fail CERTAIN.
        // Only these unconditional extra effects survive in this ruleset.
        let has_defense = self.advisor_city_has_defense_effect(city);
        let mut defense = 0;
        for unit in self.tile_units_ordered(city.x, city.y) {
            let mut rating = self.advisor_garrison_defense_rating(city, unit);
            result.defense_igwall += rating * rating;
            if has_defense {
                rating = rating * walls / 10;
            }
            defense += rating;
        }
        result.defense = defense.min(1 << 15).pow(2);
        result
    }

    #[cfg(test)]
    pub(in crate::sim) fn advisor_threat_vulnerability(&self, city: &City, enemy: &Unit) -> i32 {
        let defenders = self.city_threat_defender_types(city);
        self.advisor_threat_vulnerability_with_defender_types(city, enemy, defenders)
    }

    pub(in crate::sim) fn city_threat_defender_types(&self, city: &City) -> (bool, bool) {
        self.trace
            .count_operation("advisor_threat_vulnerability.defender_scans", 1);
        let mut aegis = false;
        let mut destroyer = false;
        for defender in self.tile_units_ordered(city.x, city.y) {
            aegis |= defender.kind == UnitKind::AegisCruiser;
            destroyer |= defender.kind == UnitKind::Destroyer;
            if aegis && destroyer {
                break;
            }
        }
        (aegis, destroyer)
    }

    pub(in crate::sim) fn advisor_threat_vulnerability_with_defender_types(
        &self,
        city: &City,
        enemy: &Unit,
        defenders: (bool, bool),
    ) -> i32 {
        let city_defend_bonus = self.advisor_city_defend_bonus(city, enemy.kind);
        self.advisor_threat_vulnerability_with_defender_types_and_city_bonus(
            enemy,
            defenders,
            city_defend_bonus,
        )
    }

    pub(in crate::sim) fn advisor_threat_vulnerability_with_defender_types_and_city_bonus(
        &self,
        enemy: &Unit,
        (aegis, destroyer): (bool, bool),
        city_defend_bonus: i32,
    ) -> i32 {
        let occupies = enemy.kind.can_occupy_city() || enemy.kind.can_carry(UnitKind::Warrior);
        let stats = enemy.kind.stats();
        // Only_Native_Attack cannot attack a land city; like any unit with
        // no attack action it falls back to its bombard action, if any.
        // Zero-attack occupation carriers still require any protector.
        let power = if crate::sim::native_unit_rules::get(enemy.kind).only_native_attack {
            enemy.veteran_bombard_power()
        } else {
            Self::threat_attack_power(enemy)
        };
        let mut danger = unit_rating(power, enemy.hp, stats.firepower);
        danger = danger * 100 / (100 + city_defend_bonus).max(1);
        if occupies {
            danger = danger.max(1);
        }
        let mut specific = if aegis && enemy.kind.has_flag(UnitFlag::AirAttacker) {
            400
        } else if destroyer && enemy.kind == UnitKind::Submarine {
            100
        } else {
            0
        };
        if specific > 100 {
            specific = (specific + 100) / 2;
        }
        danger = danger * 100 / (specific + 100);
        danger
    }

    pub(in crate::sim) fn advisor_garrison_defense_rating(&self, city: &City, unit: &Unit) -> i32 {
        if !Self::worker_guard_for_advisor(unit.kind) {
            return 0;
        }
        let stats = unit.kind.stats();
        // Freeciv base_assess_defense_unit: get_fortified_defense_power(NULL,
        // unit), the combat defense power with no attacker (so no
        // Defend_Bonus) and the fortified stage applied. Terrain, river and
        // fortification come from the same ruleset reads as real combat.
        let power = self.fortified_defense_power_without_attacker(unit, city.x, city.y);
        // Freeciv halves a BadCityDefender's rating before the divide;
        // floor(floor(x / 2) / D) == floor(floor(x / D) / 2) for x >= 0.
        if unit.kind.has_flag(UnitFlag::BadCityDefender) {
            unit_rating(power, unit.hp, stats.firepower.min(1)) / 2
        } else {
            unit_rating(power, unit.hp, stats.firepower)
        }
    }

    /// Match Freeciv's `city_got_defense_effect(city, nullptr)`, which asks
    /// the selected ruleset whether the city has any certain defense bonus.
    pub(in crate::sim) fn advisor_city_has_defense_effect(&self, city: &City) -> bool {
        self.city_rule_effect(
            city,
            EffectKind::DefendBonus,
            Some((city.x, city.y)),
            None,
            None,
            false,
            self.players[city.owner].government,
            None,
        ) > 0
    }

    fn worker_guard_for_advisor(kind: UnitKind) -> bool {
        !kind.is_civilian()
    }

    pub(in crate::sim) fn city_grave_danger(&self, city: &City) -> usize {
        self.city_threat_arrivals_for(city, true)
            .filter(|(_, _, turns)| *turns <= 1)
            .count()
    }

    /// Same test as `city_grave_danger(city) > 0`, stopping at the first threat.
    pub(in crate::sim) fn city_has_grave_danger(&self, city: &City) -> bool {
        self.city_threat_arrivals_for(city, true)
            .any(|(_, _, turns)| turns <= 1)
    }

    /// Grave danger from players actually at war with the city's owner (or
    /// with no treaty at all, such as barbarians). A distrusted neighbour at
    /// peace still counts for `city_has_grave_danger`, but cannot attack
    /// without first declaring war.
    pub(in crate::sim) fn city_has_wartime_grave_danger(&self, city: &City) -> bool {
        self.city_threat_arrivals_for(city, true)
            .any(|(unit, _, turns)| turns <= 1 && self.at_war(city.owner, unit.owner))
    }

    pub(in crate::sim) fn city_threat_arrivals<'a>(
        &'a self,
        city: &'a City,
    ) -> impl Iterator<Item = (&'a Unit, i32, i32)> + 'a {
        self.city_threat_arrivals_for(city, false)
    }

    /// With `occupiers_only`, units that can neither occupy a city nor carry
    /// an occupier are skipped before their arrival route is computed.
    fn city_threat_arrivals_for<'a>(
        &'a self,
        city: &'a City,
        occupiers_only: bool,
    ) -> impl Iterator<Item = (&'a Unit, i32, i32)> + 'a {
        // Threat consumers aggregate values or only test whether any threat
        // exists; player-list order cannot affect the result. Scan the unit
        // vector once instead of rebuilding and sorting one owner list per
        // player for every city assessment. Threat eligibility is player-wide,
        // so resolve it once per owner rather than once per unit.
        let dangerous_owners = (0..self.players.len())
            .map(|owner| self.advisor_player_dangerous(city.owner, owner))
            .collect::<Vec<_>>();
        self.trace.count_operation(
            "city_threat_arrivals.dangerous_owner_checks",
            dangerous_owners.len() as u64,
        );
        let mut arrivals = std::collections::HashMap::new();
        self.units.iter().filter_map(move |unit| {
            let stats = unit.kind.stats();
            let carries_occupiers = unit.kind.can_carry(UnitKind::Warrior);
            if !Self::may_threaten_city(unit.kind) || !dangerous_owners[unit.owner] {
                return None;
            }
            if occupiers_only && !unit.kind.can_occupy_city() && !carries_occupiers {
                return None;
            }
            if unit.kind.is_fixed_wing_aircraft() && !self.aircraft_threat_observed(city, unit) {
                return None;
            }
            let turns = if unit.transport.is_none() && !self.ai.advisor_cache.threats().enabled() {
                let profile = (
                    unit.owner,
                    unit.kind.index(),
                    unit.x,
                    unit.y,
                    self.unit_move_rate(unit),
                );
                *arrivals
                    .entry(profile)
                    .or_insert_with(|| self.city_danger_arrival(unit, city))
            } else {
                self.city_danger_arrival(unit, city)
            }?;
            let rating = unit_rating(Self::threat_attack_power(unit), unit.hp, stats.firepower);
            // Even an empty occupation transport requires some protection;
            // source assess_danger clamps its zero attack rating to one.
            Some((unit, rating.max(1) / turns.max(1), turns))
        })
    }
}

/// The advisor's walls weight: native chooses a wall value of 90 whenever
/// danger is nonzero and 5 otherwise, then takes the integer ceiling square
/// root of wallvalue*10.
pub(in crate::sim) fn advisor_wall_value(danger: bool) -> i32 {
    let wall_value = if danger { 90 } else { 5 };
    let mut walls = 0;
    while walls * walls < wall_value * 10 {
        walls += 1;
    }
    walls
}

#[cfg(test)]
mod danger_step_cost_tests {
    use super::*;

    #[test]
    fn danger_step_costs_use_dense_storage_only_for_small_maps() {
        let mut dense = DangerStepCosts::new(64);
        assert!(matches!(dense, DangerStepCosts::Dense(_)));
        assert_eq!(*dense.for_tile(17), [UNSAMPLED_STEP; EIGHT_WAY_DIRS.len()]);
        dense.for_tile(17)[3] = 9;
        assert_eq!(dense.for_tile(17)[3], 9);

        let mut sparse = DangerStepCosts::new(DENSE_DANGER_STEP_TILE_LIMIT + 1);
        assert!(matches!(sparse, DangerStepCosts::Sparse(_)));
        assert_eq!(
            *sparse.for_tile(DENSE_DANGER_STEP_TILE_LIMIT),
            [UNSAMPLED_STEP; EIGHT_WAY_DIRS.len()]
        );
        sparse.for_tile(DENSE_DANGER_STEP_TILE_LIMIT)[3] = BLOCKED_STEP;
        assert_eq!(
            sparse.for_tile(DENSE_DANGER_STEP_TILE_LIMIT)[3],
            BLOCKED_STEP
        );
    }
}
