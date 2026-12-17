//! Unit exploration and frontier target selection.

mod routes;
mod targets;

use crate::sim::Terrain;
use crate::sim::UnitId;
#[cfg(test)]
use crate::sim::UnitKind;

use crate::sim::{
    BARBARIANS, EIGHT_WAY_DIRS, MoveResult, Simulation, Unit, campaign_move_fragments,
};

const PF_TURN_FACTOR: i64 = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum ExploreResult {
    Okay,
    Paused,
    Done,
    Dead,
}
impl Simulation {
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

    /// State 0x1a. Human automation also represents this order except on
    /// Workers, whose automation builds improvements instead.
    pub(in crate::sim) fn is_exploring(&self, unit: &Unit) -> bool {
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
            self.explorer_paths.remove(&id);
            return false;
        }
        if self.interrupts_exploration(unit) {
            self.ai.memory.explorers.remove(&id);
            self.explorer_paths.remove(&id);
            return false;
        }
        if unit.hp < unit.max_hit_points() {
            if self.recovers_here(unit) {
                self.rest_explorer(id);
                return true;
            }
            self.ai.memory.explorers.remove(&id);
            self.explorer_paths.remove(&id);
            return false;
        }
        let result = self.run_auto_explorer(id);
        self.cancel_goto_order(id);
        if result != ExploreResult::Okay {
            self.ai.memory.explorers.remove(&id);
            self.explorer_paths.remove(&id);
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
        // 0x5c1be0 consumes retained directions before a new search.
        loop {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                return ExploreResult::Dead;
            };
            if unit.moves_left <= 0 {
                return ExploreResult::Okay;
            }
            let mut stack = self.explorer_paths.remove(&id).unwrap_or_default();
            if !self.is_classic(unit.owner)
                && let Some(&via) = stack.last()
            {
                let profile = self.step_movement_profile(unit.kind);
                if self
                    .map_wrap
                    .eight_way_neighbor(unit.x, unit.y, usize::from(via % 8))
                    .and_then(|at| self.explorer_edge(&unit, at, routes::Mode::Explore, &profile))
                    .is_none()
                {
                    stack.clear();
                }
            }
            if stack.is_empty() {
                stack = match self.explorer_priority(&unit) {
                    Some(targets::Priority::Guard) => return ExploreResult::Paused,
                    Some(targets::Priority::Escort) => {
                        self.ai.memory.explorers.remove(&id);
                        self.follow_charge(id);
                        return ExploreResult::Okay;
                    }
                    Some(targets::Priority::Attack(path)) => path,
                    None => {
                        let Some((_, path)) = self.explorer_path(&unit) else {
                            self.record_exhausted_search(&unit);
                            return ExploreResult::Done;
                        };
                        path
                    }
                };
            }
            let Some(via) = stack.pop() else {
                return ExploreResult::Paused;
            };
            if !stack.is_empty() {
                self.explorer_paths.insert(id, stack);
            }
            if self.try_move_unit(id, usize::from(via % 8)) == MoveResult::Blocked {
                self.explorer_paths.remove(&id);
                return ExploreResult::Paused;
            }
            let Some(actor) = self.unit_by_id(id) else {
                return ExploreResult::Dead;
            };
            if unit.automated && !actor.automated {
                self.explorer_paths.remove(&id);
                return ExploreResult::Paused;
            }
            if actor.moves_left <= 0 {
                return ExploreResult::Okay;
            }
            if (actor.x, actor.y) == (unit.x, unit.y)
                || (self.ai.memory.explorers.contains(&id) && self.interrupts_exploration(actor))
            {
                self.explorer_paths.remove(&id);
                return ExploreResult::Paused;
            }
        }
    }
}

#[cfg(test)]
mod tests;
