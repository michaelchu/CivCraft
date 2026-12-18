//! Implements guards behavior within the sim subsystem.

use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::normal_paths::GotoTask;
use crate::sim::{BARBARIANS, EIGHT_WAY_DIRS, Simulation, Unit, UnitKind, UnitState, search_queue};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) enum GuardTarget {
    Unit(UnitId),
    City(CityId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) enum GuardState {
    #[default]
    None,
    Wanted,
    Assigned(UnitId),
}

impl Simulation {
    /// Whether `owner` is an agent seat. An agent plans its own escorts, so
    /// the classic guard registry keeps no record of its units.
    pub(in crate::sim) fn keeps_no_classic_unit_records(&self, owner: usize) -> bool {
        self.is_agent(owner)
    }

    /// Whether this unit escorts another. Conquests stores an escort's charge
    /// on the unit; our only counterpart is the classic AI's guard assignment,
    /// so other seats have no escorts.
    pub(in crate::sim) fn escorts_a_unit(&self, unit: UnitId) -> bool {
        matches!(
            self.ai.memory.guard_targets.get(&unit),
            Some(GuardTarget::Unit(_))
        )
    }

    pub(in crate::sim) fn ai_guard_state(&self, charge: UnitId) -> GuardState {
        if let Some((&guard, _)) = self
            .ai
            .memory
            .guard_targets
            .iter()
            .find(|(_, target)| **target == GuardTarget::Unit(charge))
        {
            GuardState::Assigned(guard)
        } else if self.ai.memory.guard_requests.contains(&charge) {
            GuardState::Wanted
        } else {
            GuardState::None
        }
    }

    fn accepts_guard_request(&self, id: UnitId) -> bool {
        self.unit_by_id(id).is_some_and(|u| {
            !self.keeps_no_classic_unit_records(u.owner) && self.charge_of(u).is_none()
        }) && !self.has_assigned_escort(id)
    }

    pub(in crate::sim) fn clear_ai_guard(&mut self, charge: UnitId) {
        self.ai.memory.guard_requests.remove(&charge);
        self.ai
            .memory
            .guard_targets
            .retain(|_, target| *target != GuardTarget::Unit(charge));
    }

    pub(in crate::sim) fn clear_ai_charge(&mut self, guard: UnitId) {
        self.ai.memory.guard_targets.remove(&guard);
    }

    pub(in crate::sim) fn request_ai_guard(&mut self, charge: UnitId) {
        // Repeating a request must not dismiss an escort still on its way.
        if self.accepts_guard_request(charge) {
            self.ai.memory.guard_requests.insert(charge);
        }
    }

    fn valid_guard_target(&self, guard: UnitId, target: GuardTarget) -> bool {
        let Some(actor) = self.unit_by_id(guard) else {
            return false;
        };
        !self.keeps_no_classic_unit_records(actor.owner)
            && match target {
                GuardTarget::Unit(id) => {
                    id != guard && self.unit_by_id(id).is_some_and(|u| u.owner == actor.owner)
                }
                GuardTarget::City(id) => {
                    self.city_by_id(id).is_some_and(|c| c.owner == actor.owner)
                }
            }
    }

    pub(in crate::sim) fn assign_ai_guard(&mut self, guard: UnitId, target: GuardTarget) -> bool {
        if !self.valid_guard_target(guard, target) {
            return false;
        }
        if let GuardTarget::Unit(id) = target {
            // Dedicated escort roles can form groups. A destination request
            // has one follower, so a replacement takes over the old post.
            if self
                .unit_by_id(id)
                .is_some_and(|u| self.charge_of(u).is_none())
            {
                self.clear_ai_guard(id);
            } else {
                self.ai.memory.guard_requests.remove(&id);
            }
        }
        self.ai.memory.guard_targets.insert(guard, target);
        true
    }

    pub(in crate::sim) fn forget_ai_guard_unit(&mut self, id: UnitId) {
        self.clear_ai_guard(id);
        self.clear_ai_charge(id);
    }

    fn valid_assignment(
        &self,
        guard: UnitId,
        target: GuardTarget,
        singles: &mut BTreeSet<UnitId>,
    ) -> bool {
        self.valid_guard_target(guard, target)
            && match target {
                GuardTarget::Unit(id) => {
                    self.unit_by_id(id)
                        .is_some_and(|u| self.charge_of(u).is_some())
                        || singles.insert(id)
                }
                GuardTarget::City(_) => true,
            }
    }

    pub(in crate::sim) fn validate_ai_guards(&self) -> bool {
        let mut singles = BTreeSet::new();
        self.ai
            .memory
            .guard_targets
            .iter()
            .all(|(&guard, &target)| self.valid_assignment(guard, target, &mut singles))
            && self
                .ai
                .memory
                .guard_requests
                .iter()
                .all(|&id| self.accepts_guard_request(id))
    }

    pub(in crate::sim) fn refresh_ai_guards(&mut self) {
        let mut singles = BTreeSet::new();
        let mut assignments = std::mem::take(&mut self.ai.memory.guard_targets);
        assignments.retain(|&guard, target| self.valid_assignment(guard, *target, &mut singles));
        self.ai.memory.guard_targets = assignments;
        let mut requests = std::mem::take(&mut self.ai.memory.guard_requests);
        requests.retain(|&id| self.accepts_guard_request(id));
        self.ai.memory.guard_requests = requests;
    }

    pub(in crate::sim) fn guard_basic_defense(unit: &Unit) -> i32 {
        crate::sim::unit_rating(unit.veteran_defense_power(), unit.hp)
    }

    pub(in crate::sim) fn guard_defender_role(kind: UnitKind) -> bool {
        kind.has_ai_strategy(crate::sim::unit_catalog::UnitAiStrategy::Defense)
    }

    /// An escort must be able to follow the charge off roads. Air
    /// missions cannot accompany surface movement.
    pub(in crate::sim) fn guard_can_follow(guard: UnitKind, charge: UnitKind) -> bool {
        use crate::rules::unit_capabilities::Capability;
        let wheeled = |kind: UnitKind| kind.conquests_rule().has_capability(Capability::Wheeled);
        guard.conquests_rule().unit_type == charge.conquests_rule().unit_type
            && !guard.is_air_domain()
            && (!wheeled(guard) || wheeled(charge))
    }

    /// Check an observed opponent against the charge at its planned destination.
    pub(in crate::sim) fn ai_guard_for_destination(&mut self, id: UnitId, x: i32, y: i32) -> bool {
        let Some(actor) = self.unit_by_id(id).cloned() else {
            return false;
        };
        if self.charge_of(&actor).is_some() {
            return false;
        }
        if actor.owner == BARBARIANS {
            self.clear_ai_guard(id);
            return false;
        }
        let existing = match self.ai_guard_state(id) {
            GuardState::Assigned(guard) => self.unit_by_id(guard),
            _ => None,
        };
        if existing.is_some_and(|u| (u.x, u.y) == (actor.x, actor.y)) {
            return true;
        }
        let mut projected = actor.clone();
        (projected.x, projected.y) = (x, y);
        let exposed = self.tile_units_ordered(x, y).into_iter().any(|enemy| {
            self.ai_potentially_hostile(actor.owner, enemy.owner)
                && self.spots(actor.owner, enemy)
                && self.pf_physical_attack(enemy, actor.kind, x, y)
                && (actor.kind.stats().defense <= 0
                    || self
                        .fight(enemy, &projected, x, y)
                        .reckoned_win(self.expects_defensive_hit(enemy, &projected))
                        >= 512)
        });
        if exposed {
            self.request_ai_guard(id);
            true
        } else {
            self.clear_ai_guard(id);
            false
        }
    }

    pub(in crate::sim) fn ai_guard_allows_step(&self, actor: &Unit, _target: (i32, i32)) -> bool {
        if !self.is_classic(actor.owner) || self.charge_of(actor).is_some() {
            return true;
        }
        match self.ai_guard_state(actor.id) {
            GuardState::Assigned(guard) => !self
                .units
                .iter()
                .any(|u| u.id == guard && (u.x, u.y) == (actor.x, actor.y) && u.moves_left == 0),
            _ => true,
        }
    }

    pub(in crate::sim) fn ai_guard_follow_step(
        &mut self,
        charge: UnitId,
        old_position: (i32, i32),
    ) {
        let Some(actor) = self.unit_by_id(charge).cloned() else {
            return;
        };
        if !self.is_classic(actor.owner)
            || (actor.x, actor.y) == old_position
            || self.charge_of(&actor).is_some()
        {
            return;
        }
        let GuardState::Assigned(id) = self.ai_guard_state(charge) else {
            return;
        };
        let Some(guard) = self.unit_by_id(id).cloned() else {
            return;
        };
        if guard.moves_left <= 0
            || self
                .map_wrap
                .step_distance(guard.x, guard.y, actor.x, actor.y)
                != 1
        {
            return;
        }
        let direction = EIGHT_WAY_DIRS.iter().position(|&(dx, dy)| {
            self.map_wrap.eight_way_offset(guard.x, guard.y, dx, dy) == Some((actor.x, actor.y))
        });
        self.set_unit_state(id, UnitState::Idle);
        if let Some(direction) = direction {
            self.try_move_unit(id, direction);
        }
    }

    fn ai_charge_goal(&self, charge: &Unit) -> Option<(i32, i32)> {
        self.goto_orders.get(charge.id).or_else(|| {
            self.ai
                .memory
                .ground_targets
                .get(&charge.id)
                .and_then(|id| self.city_by_id(*id))
                .map(|c| (c.x, c.y))
                .or_else(|| {
                    self.ai
                        .memory
                        .settlement_targets
                        .get(&charge.id)
                        .map(|t| t.destination)
                })
        })
    }

    fn ai_guard_rendezvous(&self, guard: &Unit, target: GuardTarget) -> Option<(i32, i32)> {
        match target {
            GuardTarget::City(id) => self.city_by_id(id).map(|c| (c.x, c.y)),
            GuardTarget::Unit(id) => {
                let charge = self.unit_by_id(id)?;
                let Some(goal) = self.ai_charge_goal(charge) else {
                    return Some((charge.x, charge.y));
                };
                let me_them = self.map_distance(guard.x, guard.y, charge.x, charge.y);
                let me_goal = self.map_distance(guard.x, guard.y, goal.0, goal.1);
                let them_goal = self.map_distance(charge.x, charge.y, goal.0, goal.1);
                let mine = self.unit_move_rate(guard).max(1);
                let theirs = self.unit_move_rate(charge).max(1);
                Some(
                    if me_goal < me_them
                        || (me_goal / mine < them_goal / theirs
                            && me_goal / mine < me_them / mine
                            && mine > theirs)
                    {
                        goal
                    } else {
                        (charge.x, charge.y)
                    },
                )
            }
        }
    }

    pub(super) fn guard_reachable_sites(&self, guard: &Unit, limit: i32) -> Vec<(i32, i32, i32)> {
        let _profile = self.trace.profiler().scope("ai.guard.reachable_sites");
        self.trace.count_operation("guard_route.searches", 1);
        let allowance = self.unit_move_rate(guard).max(1);
        let tile_count = self.tiles.len();
        let mut costs = vec![i32::MAX; tile_count];
        let start = self.map_wrap.index(guard.x, guard.y);
        costs[start] = 0;
        let mut queue = search_queue::ExplorerQueue::default();
        queue.insert(0, start);
        let profile = self.step_movement_profile(guard.kind);
        let (allied_mask, _, _) = self.pact_masks(guard.owner);
        let mut sites = Vec::new();
        let mut actor = guard.clone();
        while let Some((cost, index)) = queue.pop() {
            let spent = cost as i32;
            if spent != costs[index] {
                continue;
            }
            if spent > limit {
                break;
            }
            (actor.x, actor.y) = self.map_wrap.position(index);
            sites.push((spent, actor.x, actor.y));
            let remaining =
                crate::sim::movement::remaining_moves_after(spent, guard.moves_left, allowance);
            for (x, y) in self.map_wrap.eight_way_neighbors(actor.x, actor.y) {
                let next = self.map_wrap.index(x, y);
                if costs[next] <= spent {
                    continue;
                }
                let Some(step) = self.movement_cost_with_profile(&actor, x, y, &profile) else {
                    continue;
                };
                let candidate = spent + step.min(remaining);
                if candidate > limit || candidate >= costs[next] {
                    continue;
                }
                let dest_city = self.city_at_cached(x, y);
                if dest_city
                    .is_some_and(|city| city.owner >= 64 || ((allied_mask >> city.owner) & 1) == 0)
                    || self.any_unit_at(x, y, |u| {
                        u.owner >= 64 || ((allied_mask >> u.owner) & 1) == 0
                    })
                    || self.treaty_blocks_move(&actor, x, y)
                {
                    continue;
                }
                let new_entry = costs[next] == i32::MAX;
                self.trace.count_operation(
                    if new_entry {
                        "guard_route.queue_inserts"
                    } else {
                        "guard_route.queue_decrease_keys"
                    },
                    1,
                );
                if !new_entry {
                    self.trace.count_operation(
                        "guard_route.queue_frontier_entries_at_decrease_key",
                        queue.frontier_len() as u64,
                    );
                }
                costs[next] = candidate;
                queue.insert(i64::from(candidate), next);
            }
        }
        self.trace
            .count_operation("guard_route.sites_returned", sites.len() as u64);
        sites
    }

    pub(in crate::sim) fn look_for_ai_charge(&self, guard: &Unit) -> Option<(GuardTarget, f32)> {
        let _profile = self.trace.profiler().scope("ai.guard.charge_selection");
        let strength = Self::guard_basic_defense(guard);
        if strength <= 0 || !Self::can_escort(guard) || guard.transport.is_some() {
            return None;
        }
        let speed = self.unit_move_rate(guard).max(1);
        let mut best = None;
        let mut priority = 0;
        // Extend the Settler search horizon to ordinary requests. Break
        // equal arrival times by stable unit ID, independent of map order.
        let remaining = guard.moves_left.max(0);
        for (cost, x, y) in self.guard_reachable_sites(guard, remaining + 3 * speed) {
            use crate::sim::movement::MoveFragments;
            let delay = MoveFragments::new(cost)
                .travel_turns(MoveFragments::new(remaining), MoveFragments::new(speed))
                as i32;
            for charge in self.tile_units_ordered(x, y) {
                if charge.owner != guard.owner
                    || charge.id == guard.id
                    || !self.ai.memory.guard_requests.contains(&charge.id)
                    || !Self::guard_can_follow(guard.kind, charge.kind)
                    || self.unit_move_rate(charge) > speed
                    || charge.kind.stats().defense >= guard.kind.stats().defense
                    || (charge.kind.stats().attack > 0
                        && charge.kind.transport_capacity() == 0
                        && charge.kind.stats().attack <= guard.kind.stats().attack)
                {
                    continue;
                }
                if self.escorts_beside(charge).count() as i32 >= self.escorts_needed(charge) {
                    continue;
                }
                let value = if (guard.x, guard.y) == (x, y) {
                    100
                } else {
                    100 / (delay + 1)
                };
                if value > priority
                    || (value == priority
                        && matches!(best,Some(GuardTarget::Unit(id)) if charge.id<id))
                {
                    best = Some(GuardTarget::Unit(charge.id));
                    priority = value;
                }
            }
            if guard.kind.is_naval() {
                continue;
            }
            let Some(city) = self.city_at_cached(x, y).filter(|c| c.owner == guard.owner) else {
                continue;
            };
            let need = self.advisor_guard_city_assessment(city);
            if need.urgency <= 0 || need.defense >= need.danger {
                continue;
            }
            let deficit =
                (100 * i64::from(need.danger - need.defense) / i64::from(need.danger)) as i32;
            let value = (deficit + need.urgency.min(10) * 10) / delay
                + if need.grave > 0 { 300 } else { 0 };
            if value > priority {
                best = Some(GuardTarget::City(city.id));
                priority = value;
            }
        }
        best.map(|target| (target, priority as f32))
    }

    /// Once assigned, a guard holds its rendezvous instead of leaving
    /// the charge to chase an unrelated enemy stack.
    pub(in crate::sim) fn run_ai_guard(&mut self, id: UnitId) -> bool {
        let Some(actor) = self.unit_by_id(id).cloned() else {
            return false;
        };
        if actor.owner == BARBARIANS {
            return false;
        }
        if actor.transport.is_some() {
            return self.ai.memory.guard_targets.contains_key(&id);
        }
        if let Some(target) = self.ai.memory.guard_targets.get(&id).copied() {
            let keep = match target {
                GuardTarget::Unit(charge) => self.unit_by_id(charge).is_some_and(|u| {
                    u.owner == actor.owner
                        && Self::guard_basic_defense(&actor) > Self::guard_basic_defense(u)
                }),
                GuardTarget::City(city) => self
                    .city_by_id(city)
                    .filter(|c| c.owner == actor.owner)
                    .is_some_and(|c| {
                        let d = self.advisor_guard_city_assessment(c);
                        d.urgency > 0 && d.danger > d.defense
                    }),
            };
            if !keep {
                self.clear_ai_charge(id);
                self.cancel_goto_order(id);
            }
        }
        if !self.ai.memory.guard_targets.contains_key(&id)
            && Self::guard_defender_role(actor.kind)
            && let Some((target, _)) = self.look_for_ai_charge(&actor)
        {
            self.assign_ai_guard(id, target);
            self.ai.memory.ground_targets.remove(&id);
            let goal = match target {
                GuardTarget::Unit(charge) => self.unit_by_id(charge).map(|u| (u.x, u.y)),
                GuardTarget::City(city) => self.city_by_id(city).map(|c| (c.x, c.y)),
            };
            if let Some(goal) = goal {
                self.set_goto_order(id, goal);
            }
        }
        let Some(target) = self.ai.memory.guard_targets.get(&id).copied() else {
            return false;
        };
        if actor.kind.is_air_type() {
            return true;
        }
        let Some(destination) = self.ai_guard_rendezvous(&actor, target) else {
            self.clear_ai_charge(id);
            return false;
        };
        if (actor.x, actor.y) != destination {
            if self.ai_goto_is_sane(&actor, destination) {
                self.ai_guard_for_destination(id, destination.0, destination.1);
                self.set_goto_order(id, destination);
                let result = self.ai_goto_unit_checked(id, destination, GotoTask::Escort, true);
                // A guard still en route keeps its assignment.
                if !result.alive
                    || self.unit_by_id(id).is_none_or(|u| {
                        self.map_wrap
                            .step_distance(u.x, u.y, destination.0, destination.1)
                            > 1
                    })
                {
                    return true;
                }
            } else {
                self.clear_ai_charge(id);
                self.cancel_goto_order(id);
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
