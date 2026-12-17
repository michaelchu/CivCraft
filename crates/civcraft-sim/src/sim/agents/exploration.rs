//! Unit exploration and frontier target selection.

#[cfg(test)]
use crate::sim::Terrain;
use crate::sim::UnitId;
#[cfg(test)]
use crate::sim::action_rules;
use crate::sim::movement_rules::MovementRules;
use crate::sim::pathfinding::reconstruct_path;
use crate::sim::search_queue::IndexedExplorerQueue;
use crate::sim::{
    BARBARIANS, EIGHT_WAY_DIRS, MoveResult, Simulation, Unit, UnitKind, UnitState,
    campaign_move_fragments,
};

const BEST_NORMAL: i32 = 60_900;
const HUT_SCORE: i32 = BEST_NORMAL + 2;
const BEST_POSSIBLE: i32 = HUT_SCORE + BEST_NORMAL;
const PF_TURN_FACTOR: i64 = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum ExploreResult {
    Okay,
    Paused,
    Done,
    Dead,
}
struct ExplorerRoutes {
    // Native PF chooses by combined movement and unsigned extra costs.
    costs: Vec<(i32, i64)>,
    previous: Vec<Option<(usize, (i32, i32))>>,
}

impl Simulation {
    /// Whether `owner`'s `kind` may move onto this tile, from its class's
    /// nativity in the movement rules (autoexplorer.c uses is_native_tile),
    /// leaving out water where an early ship could be lost at sea.
    fn explorer_native(&self, owner: usize, kind: UnitKind, x: i32, y: i32) -> bool {
        self.pf_movement_native_to_class(MovementRules::campaign_unit_class(kind), x, y)
            && (!kind.is_naval() || self.ship_safe_at(owner, kind, x, y))
    }

    fn explorer_likely_native(&self, owner: usize, kind: UnitKind, x: i32, y: i32) -> i32 {
        if self.tile(x, y).known_by[owner] {
            return if self.explorer_native(owner, kind, x, y) {
                100
            } else {
                0
            };
        }
        // autoexplorer.c deliberately preserved: the native test uses the
        // unknown CENTER, not the known adjacent tile being iterated.
        let known = self
            .map_wrap
            .eight_way_neighbors(x, y)
            .filter(|&(nx, ny)| self.tile(nx, ny).known_by[owner])
            .count() as i32;
        50 + (50 / EIGHT_WAY_DIRS.len() as i32)
            * known
            * if self.explorer_native(owner, kind, x, y) {
                1
            } else {
                -1
            }
    }

    fn explorer_may_visit(&self, unit: &Unit, x: i32, y: i32) -> bool {
        !self.treaty_blocks_move(unit, x, y)
            && (unit.kind.is_civilian() || !self.is_foreign_land(unit.owner, x, y))
            && !self.any_unit_at(x, y, |other| unit.owner != other.owner)
            && !self.any_city_at(x, y, |city| unit.owner != city.owner)
    }

    // The search scores only tiles that passed its entry checks.
    #[cfg(test)]
    fn explorer_desirable(&self, unit: &Unit, x: i32, y: i32) -> i32 {
        self.explorer_desirable_with(unit, x, y, None)
    }

    /// Steps from every tile to the nearest tile `owner` has not seen, over
    /// the same eight-way graph `tiles_within_steps` walks.
    fn explorer_unknown_distances(&self, owner: usize) -> Vec<i32> {
        let mut distance = vec![i32::MAX; self.tiles.len()];
        let mut queue = std::collections::VecDeque::new();
        for (index, tile) in self.tiles.iter().enumerate() {
            if !tile.known_by[owner] {
                distance[index] = 0;
                queue.push_back(index);
            }
        }
        while let Some(index) = queue.pop_front() {
            let (x, y) = self.map_wrap.position(index);
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let next = self.map_wrap.index(nx, ny);
                if distance[next] == i32::MAX {
                    distance[next] = distance[index] + 1;
                    queue.push_back(next);
                }
            }
        }
        distance
    }

    fn explorer_desirable_with(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
        unknown_distance: Option<&[i32]>,
    ) -> i32 {
        if unit.owner == BARBARIANS && self.tile(x, y).hut {
            return 0;
        }
        // No unknown tile within sight means the scan below would count none
        // and zero the score; only the hut bonus can remain.
        if unknown_distance.is_some_and(|distance| distance[self.map_wrap.index(x, y)] > 2) {
            let tile = self.tile(x, y);
            return if tile.known_by[unit.owner] && tile.hut && !unit.kind.is_aircraft() {
                HUT_SCORE
            } else {
                0
            };
        }
        let mut unknown = 0;
        let mut score = 0;
        for (nx, ny) in self.tiles_in_sight(self.lookout_of_kind(unit.kind, (x, y))) {
            let native = self.explorer_likely_native(unit.owner, unit.kind, nx, ny);
            if !self.tile(nx, ny).known_by[unit.owner] {
                unknown += 1;
                score += native * 21 + (100 - native) * 81;
            } else if self.map_distance(x, y, nx, ny) == 1 {
                score += (100 - native) * 51;
            }
        }
        if unknown == 0 {
            score = 0;
        }
        // Normal AI has no H_HUTS handicap. The own-city bonus remains the
        // unimplemented TODO in the reference, rather than a local addition.
        if self.tile(x, y).known_by[unit.owner] && self.tile(x, y).hut && !unit.kind.is_aircraft() {
            score += HUT_SCORE;
        }
        score
    }

    #[cfg(test)]
    pub(in crate::sim) fn explorer_stack_risk(&self, unit: &Unit, x: i32, y: i32) -> i64 {
        self.explorer_stack_risk_with_rate(unit, x, y, self.unit_move_rate(unit))
    }

    pub(in crate::sim) fn explorer_stack_risk_with_rate(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
        allowance: i32,
    ) -> i64 {
        let tile = self.tile(x, y);
        let stack = if self.any_city_at_cached(x, y) {
            0
        } else {
            self.tile_units_ordered(x, y)
                .filter(|other| other.owner == unit.owner)
                .map(|other| other.kind.stats().cost)
                .sum::<i32>()
        };
        let db = 10 + tile.terrain.defense_bonus() / 10;
        let probability = if tile.terrain.is_water() { 0.05 } else { 0.15 };
        let allowance = allowance.max(1);
        let move_fragments = campaign_move_fragments();
        let fearfulness =
            PF_TURN_FACTOR as f64 / 36.0 * f64::from(move_fragments) / f64::from(allowance);
        let mut risk = f64::from(unit.kind.stats().cost + stack) * probability * 10.0
            / f64::from(db)
            * fearfulness;
        // Applied even to units ignoring ZOC: it estimates being delayed,
        // and is not the PF callback that tests legal movement.
        if self.under_foreign_control(unit.owner, x, y, None) {
            risk += (PF_TURN_FACTOR * 20) as f64;
        }
        risk as i64
    }

    #[cfg(test)]
    fn explorer_step_cost(
        &self,
        unit: &Unit,
        destination: (i32, i32),
        known_only: bool,
        may_visit: &mut Option<bool>,
        profile: &crate::sim::movement::StepMovementProfile,
    ) -> Option<i32> {
        self.explorer_step_cost_with(unit, destination, known_only, may_visit, profile)
    }

    fn explorer_step_cost_with(
        &self,
        unit: &Unit,
        destination: (i32, i32),
        known_only: bool,
        may_visit: &mut Option<bool>,
        profile: &crate::sim::movement::StepMovementProfile,
    ) -> Option<i32> {
        let (x, y) = destination;
        if (known_only && !self.tile(x, y).known_by[unit.owner])
            || !*may_visit.get_or_insert_with(|| self.explorer_may_visit(unit, x, y))
        {
            return None;
        }
        if !known_only && !self.is_classic(unit.owner) && !self.tile(x, y).known_by[unit.owner] {
            return Some(
                MovementRules::campaign()
                    .unknown_tile_move_cost(unit.kind)
                    .expect("selected C2C3 unknown-tile movement cost"),
            );
        }
        self.movement_cost_with_profile(unit, x, y, profile)
            .or_else(|| {
                let fragments = MovementRules::campaign().move_fragments();
                self.boarding_target(unit, x, y).map(|_| fragments)
            })
    }

    fn explorer_search(
        &self,
        unit: &Unit,
        goal: Option<(i32, i32)>,
    ) -> (Option<(i32, i32)>, ExplorerRoutes) {
        let _profile = self.trace.profiler().scope("exploration.search");
        self.trace.count_operation("exploration.searches", 1);
        let start = self.map_wrap.index(unit.x, unit.y);
        let rate = self.unit_move_rate(unit).max(1);
        let mut routes = ExplorerRoutes {
            costs: vec![(i32::MAX, i64::MAX); self.tiles.len()],
            previous: vec![None; self.tiles.len()],
        };
        let movement_profile = self.step_movement_profile(unit.kind);
        let mut may_visit = vec![None; self.tiles.len()];
        // Nothing changes during a search, so a tile's risk is asked once.
        let mut stack_risk: Vec<Option<i64>> = vec![None; self.tiles.len()];
        // Vision depends only on a tile's terrain and base for one unit.
        let priority =
            |spent: i32, extra: i64| i64::from(spent) * PF_TURN_FACTOR + i64::from(rate) * extra;
        routes.costs[start] = (0, 0);
        let mut queue = IndexedExplorerQueue::new(self.tiles.len());
        queue.put(0, start);
        let mut best = None;
        let mut best_log = f64::NEG_INFINITY;
        let mut max_dist = i32::MAX;
        let log_df = 0.6_f64.ln();
        let unknown_distance = goal
            .is_none()
            .then(|| self.explorer_unknown_distances(unit.owner));
        let mut actor = unit.clone();
        while let Some((combined, current)) = queue.pop() {
            let (spent, extra) = routes.costs[current];
            if combined != priority(spent, extra) {
                continue;
            }
            self.trace
                .count_operation("exploration.search_expansions", 1);
            let (x, y) = self.map_wrap.position(current);
            if let Some(goal) = goal {
                if (x, y) == goal {
                    return (Some(goal), routes);
                }
            } else if current != start {
                // pf_map_move_costs_iterate(..., FALSE) excludes the start.
                self.trace
                    .count_operation("exploration.desirability_evaluations", 1);
                let score = self.explorer_desirable_with(unit, x, y, unknown_distance.as_deref());
                if score > 0 {
                    let log_score = f64::from(score).ln() + f64::from(spent) * log_df;
                    if log_score > best_log {
                        best_log = log_score;
                        best = Some((x, y));
                        max_dist = (f64::from(spent)
                            + (f64::from(score).ln() - f64::from(BEST_POSSIBLE).ln()) / log_df)
                            as i32;
                    }
                    if spent > max_dist {
                        break;
                    }
                }
            }
            (actor.x, actor.y) = (x, y);
            let remaining =
                crate::sim::movement::remaining_moves_after(spent, unit.moves_left, rate);
            for (dx, dy) in EIGHT_WAY_DIRS {
                let Some((nx, ny)) = self.map_wrap.eight_way_offset(x, y, dx, dy) else {
                    continue;
                };
                let index = self.map_wrap.index(nx, ny);
                let (old_spent, old_extra) = routes.costs[index];
                let old_priority = if old_spent == i32::MAX {
                    i64::MAX
                } else {
                    priority(old_spent, old_extra)
                };
                // Movement and extra costs are nonnegative. An equal-cost route
                // keeps its original predecessor and heap position.
                if old_priority <= combined {
                    continue;
                }
                let Some(cost) = self.explorer_step_cost_with(
                    &actor,
                    (nx, ny),
                    goal.is_none(),
                    &mut may_visit[index],
                    &movement_profile,
                ) else {
                    continue;
                };
                let movement = spent + cost.min(remaining);
                let extra = extra
                    + if goal.is_some() {
                        // Native pf_normal_node.extra_tile caches EC in an
                        // unsigned short, including the literal truncation.
                        *stack_risk[index].get_or_insert_with(|| {
                            i64::from(self.explorer_stack_risk_with_rate(unit, nx, ny, rate) as u16)
                        })
                    } else {
                        0
                    };
                let next = priority(movement, extra);
                if next < old_priority {
                    self.trace.count_operation(
                        if old_spent == i32::MAX {
                            "exploration.queue_inserts"
                        } else {
                            "exploration.queue_decrease_keys"
                        },
                        1,
                    );
                    if old_spent != i32::MAX {
                        self.trace.count_operation(
                            "exploration.queue_frontier_entries_at_decrease_key",
                            queue.frontier_len() as u64,
                        );
                    }
                    routes.costs[index] = (movement, extra);
                    routes.previous[index] = Some((current, (dx, dy)));
                    queue.put(next, index);
                }
            }
        }
        (if goal.is_none() { best } else { None }, routes)
    }

    pub(in crate::sim) fn explorer_danger_at(&self, unit: &Unit, x: i32, y: i32) -> bool {
        if self
            .city_at_cached(x, y)
            .is_some_and(|city| unit.owner == city.owner)
            && !self.any_unit_at(x, y, |other| unit.owner != other.owner)
        {
            return false;
        }
        let stats = unit.kind.stats();
        let defense =
            crate::sim::unit_rating(unit.veteran_defense_power(), unit.hp, stats.firepower);
        let db = 10 + self.tile(x, y).terrain.defense_bonus() / 10;
        let has_untransported = self.any_unit_at(x, y, |target| target.transport.is_none());
        let mut attack = 0_i64;
        for enemy in self
            .map_wrap
            .eight_way_neighbors(x, y)
            .flat_map(|(tx, ty)| self.tile_units_ordered(tx, ty))
        {
            if self.map_distance(x, y, enemy.x, enemy.y) != 1
                || !self.at_war(unit.owner, enemy.owner)
                || enemy.kind.stats().attack <= 0
                || (!self.is_classic(unit.owner) && !self.viewer_sees_at(enemy.x, enemy.y))
                || !self.pf_physical_attack(enemy, unit.kind, x, y)
                || (has_untransported
                    && !self.any_unit_at(x, y, |target| {
                        target.transport.is_none()
                            && self.pf_physical_attack(enemy, target.kind, x, y)
                    }))
            {
                continue;
            }
            let rating = crate::sim::unit_rating(
                enemy.veteran_attack_power(),
                enemy.hp,
                enemy.kind.stats().firepower,
            );
            attack += i64::from(rating);
            if attack * attack * 10 >= i64::from(defense) * i64::from(defense) * i64::from(db) {
                return true;
            }
        }
        false
    }

    fn follow_explorer_goal(&mut self, unit: &Unit, goal: (i32, i32)) {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("exploration.follow_goal");
        let id = unit.id;
        let (reachable, routes) = self.explorer_search(unit, Some(goal));
        if reachable.is_none() {
            return;
        }
        let start = self.map_wrap.index(unit.x, unit.y);
        let cursor = self.map_wrap.index(goal.0, goal.1);
        let Some(path) = reconstruct_path(&routes.previous, start, cursor) else {
            return;
        };
        self.set_unit_state(id, UnitState::Idle);
        let _profile = profiler.scope("exploration.follow_goal.steps");
        let visibility_batch = self.begin_visibility_batch(!self.is_viewer(unit.owner));
        for (dx, dy) in path {
            let Some(actor) = self.unit_by_id(id).cloned() else {
                break;
            };
            let Some((nx, ny)) = self.map_wrap.eight_way_offset(actor.x, actor.y, dx, dy) else {
                continue;
            };
            let _profile = profiler.scope("exploration.follow_goal.legality");
            if actor.moves_left <= 0
                || (self.ai.memory.explorers.contains(&id)
                    && (actor.x, actor.y) != (unit.x, unit.y)
                    && self.interrupts_exploration(&actor))
                || !self.explorer_may_visit(&actor, nx, ny)
                || (actor.owner == BARBARIANS && self.tile(nx, ny).hut)
            {
                break;
            }
            drop(_profile);
            let _profile = profiler.scope("exploration.follow_goal.movement_cost");
            if let Some(cost) = self.movement_cost_for(&actor, nx, ny)
                && actor.moves_left <= cost
                && self.unit_move_rate(&actor) > cost
                && {
                    let _profile = profiler.scope("exploration.follow_goal.danger");
                    self.explorer_danger_at(&actor, nx, ny)
                }
                && {
                    let _profile = profiler.scope("exploration.follow_goal.danger");
                    !self.explorer_danger_at(&actor, actor.x, actor.y)
                }
            {
                break;
            }
            drop(_profile);
            let Some(direction) = EIGHT_WAY_DIRS.iter().position(|&step| step == (dx, dy)) else {
                break;
            };
            let _profile = profiler.scope("exploration.follow_goal.try_move");
            if self.try_move_unit(id, direction) == MoveResult::Blocked {
                break;
            }
        }
        if self.end_visibility_batch(visibility_batch) {
            let _profile = profiler.scope("exploration.follow_goal.flush_visibility");
            self.flush_deferred_visibility();
        }
        // adv_follow_path restores the caller's activity after temporary GOTO.
        self.set_unit_state(id, unit.state);
    }

    /// State 0x1a. Human automation also represents this order except on
    /// Workers, whose automation builds improvements instead.
    pub(super) fn is_exploring(&self, unit: &Unit) -> bool {
        self.ai.memory.explorers.contains(&unit.id) || (unit.automated && !unit.kind.is_worker())
    }

    /// 44c490 counts live orders on the current tile's continent, including
    /// units out of moves and irrespective of the strategy used to build them.
    pub(super) fn explorer_slot_open(&self, owner: usize, here: impl Fn(&Unit) -> bool) -> bool {
        let enemy = (0..self.players.len()).any(|other| {
            other != BARBARIANS
                && other != owner
                && self.player_alive(other)
                && (self.diplomatic_at_war(owner, other) || self.plans_war_on(owner, other))
        });
        let limit = if enemy { 1 } else { 2 };
        self.units_owned_by(owner)
            .filter(|unit| self.is_exploring(unit) && here(unit))
            .nth(limit - 1)
            .is_none()
    }

    /// 4578cc: dedicated explorers check failed searches without a quota.
    /// Only a previously exhausted region takes the city branch (457913).
    pub(super) fn dedicated_explorer(&mut self, unit: &Unit) -> &'static str {
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return "idle";
        };
        if self.ai.memory.exhausted_land.contains(&(unit.owner, land)) {
            if let Some(city) = self.city_at(unit.x, unit.y) {
                let credit = (city.owner == unit.owner).then_some(city.id);
                if self.disband_unit(unit.id, credit) {
                    return "disband";
                }
            }
            return "idle";
        }
        if self.dispatch_explorer(unit) {
            "explore"
        } else {
            // A newly failed search bypasses disband (4578f8). Do not
            // retry it in the second unit pass of this same turn.
            self.rest_explorer(unit.id);
            "idle"
        }
    }

    /// 0x466944 calls 0x44b760 on the current tile, including in port.
    /// Adjacent tiles of the same terrain domain share a region. An empty
    /// city is no threat here, but an enemy civilian is.
    pub(super) fn interrupts_exploration(&self, unit: &Unit) -> bool {
        let water = self.tile(unit.x, unit.y).terrain.is_water();
        self.map_wrap
            .eight_way_neighbors(unit.x, unit.y)
            .any(|(x, y)| {
                if self.tile(x, y).terrain.is_water() != water {
                    return false;
                }
                self.tile_units_ordered(x, y)
                    .find(|other| {
                        if other.owner == unit.owner {
                            return true;
                        }
                        if other.owner == BARBARIANS || other.kind.hides_nationality() {
                            return false;
                        }
                        let carrier = other
                            .transport
                            .and_then(|id| self.unit_by_id(id))
                            .unwrap_or(other);
                        !carrier.kind.is_invisible()
                            || self.seat_detects_stealth_at(unit.owner, x, y)
                    })
                    .is_some_and(|other| {
                        other.owner != unit.owner
                            && (unit.kind.hides_nationality()
                                || self.diplomatic_at_war(unit.owner, other.owner))
                    })
            })
    }

    /// 453df0 / 455fb2 / 4578df / 45b99b dispatch immediately. A surviving
    /// unit whose order clears can take other work in the same pass.
    pub(super) fn dispatch_explorer(&mut self, unit: &Unit) -> bool {
        use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
        let id = unit.id;
        self.clear_ai_charge(id);
        self.ai.memory.explorers.insert(id);
        self.cancel_goto_order(id);
        let combat =
            unit.kind.has_ai_strategy(Role::Offense) || unit.kind.has_ai_strategy(Role::Defense);
        if combat
            && self.landmass(unit.x, unit.y).is_some_and(|land| {
                self.land_target(unit.owner, land).is_some() || self.is_invaded(unit.owner, land)
            })
        {
            self.ai.memory.explorers.remove(&id);
            return false;
        }
        if self.interrupts_exploration(unit) {
            self.ai.memory.explorers.remove(&id);
            return false;
        }
        if unit.hp < unit.max_hit_points() {
            if self.recovers_here(unit) {
                self.rest_explorer(id);
                return true;
            }
            self.ai.memory.explorers.remove(&id);
            return false;
        }
        let result = self.run_auto_explorer(id);
        self.cancel_goto_order(id);
        if result != ExploreResult::Okay {
            self.ai.memory.explorers.remove(&id);
        }
        // Re-enter planning from a fresh unit snapshot after a partial journey.
        matches!(result, ExploreResult::Okay | ExploreResult::Dead)
            || self
                .unit_by_id(id)
                .is_some_and(|now| (now.x, now.y) != (unit.x, unit.y))
    }

    /// Only a search without a target writes Leader +0x1604 (0x467a6a).
    /// Record the region at the failed search, even after earlier moves.
    /// An explicit Explore order can still search an exhausted region.
    fn record_exhausted_search(&mut self, unit: &Unit) {
        if unit.kind.is_naval() {
            if let Some(sea) = self.ship_sea(unit) {
                let mask = self.sea_exploration_mask(unit);
                *self
                    .ai
                    .memory
                    .exhausted_seas
                    .entry((unit.owner, sea))
                    .or_default() |= mask;
            }
        } else if unit.kind.unit_class().is_ground()
            && let Some(land) = self.landmass(unit.x, unit.y)
        {
            self.ai.memory.exhausted_land.insert((unit.owner, land));
        }
    }

    pub(in crate::sim) fn run_auto_explorer(&mut self, id: UnitId) -> ExploreResult {
        // Native recursion is repeated only after actual displacement. Every
        // movement costs a positive fragment, so this iterative form has the
        // same stopping condition without consuming the Rust call stack.
        loop {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                return ExploreResult::Dead;
            };
            if unit.moves_left <= 0 {
                return ExploreResult::Okay;
            }
            let Some(goal) = self.explorer_search(&unit, None).0 else {
                self.record_exhausted_search(&unit);
                return ExploreResult::Done;
            };
            // autoexplorer.c:explorer_goto sets this before the temporary
            // adv_follow_path activity, which restores this same destination.
            self.set_goto_order(id, goal);
            self.follow_explorer_goal(&unit, goal);
            let Some(actor) = self.unit_by_id(id) else {
                return ExploreResult::Dead;
            };
            if actor.moves_left <= 0 {
                return ExploreResult::Okay;
            }
            if (actor.x, actor.y) == (unit.x, unit.y)
                || (self.ai.memory.explorers.contains(&id) && self.interrupts_exploration(actor))
            {
                return ExploreResult::Paused;
            }
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod selected_unknown_cost_tests {
    use super::*;
    use crate::sim::HUMAN;

    #[test]
    fn human_exploration_uses_ruleset_unknown_cost_in_move_fragments() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.known_by.fill(false);
            tile.owner = None;
            tile.base = None;
            tile.road = false;
            tile.railroad = false;
            tile.river = false;
        }
        let id = sim.spawn_unit(HUMAN, UnitKind::Explorer, 10, 20);
        let actor = sim.unit_by_id(id).unwrap().clone();
        sim.tile_mut(actor.x, actor.y).known_by.set(HUMAN, true);
        let target = sim
            .map_wrap
            .eight_way_neighbor(actor.x, actor.y, 2)
            .unwrap();
        let expected = MovementRules::campaign()
            .unknown_tile_move_cost(actor.kind)
            .unwrap();

        let profile = sim.step_movement_profile(actor.kind);
        let mut may_visit = None;
        assert_eq!(
            sim.explorer_step_cost(&actor, target, false, &mut may_visit, &profile),
            Some(expected)
        );
        assert_eq!(
            sim.explorer_step_cost(&actor, target, true, &mut may_visit, &profile),
            None
        );
        let rules = MovementRules::campaign();
        assert!(super::action_rules::unit_type_flag(actor.kind, "IgTer").unwrap());
        assert_eq!(expected, rules.igter_cost() * 2);
    }
}
