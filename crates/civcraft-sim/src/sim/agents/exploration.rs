//! Unit exploration and frontier target selection.

mod occupancy;
mod routes;
mod targets;

use crate::sim::Terrain;
use crate::sim::UnitId;
#[cfg(test)]
use crate::sim::UnitKind;

use crate::sim::{
    BARBARIANS, EIGHT_WAY_DIRS, MoveResult, Simulation, Unit, campaign_move_fragments,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum ExploreResult {
    Okay,
    Paused,
    Done,
    Dead,
}
impl Simulation {
    pub(in crate::sim) fn explorer_danger_at(&self, unit: &Unit, x: i32, y: i32) -> bool {
        if self
            .city_at_cached(x, y)
            .is_some_and(|city| unit.owner == city.owner)
            && !self.any_unit_at(x, y, |other| unit.owner != other.owner)
        {
            return false;
        }
        // Use the escort planner's single-fight threshold. A stack of
        // weak attackers cannot combine their strengths into a single hit.
        let mut projected = unit.clone();
        (projected.x, projected.y) = (x, y);
        self.map_wrap
            .eight_way_neighbors(x, y)
            .flat_map(|(tx, ty)| self.tile_units_ordered(tx, ty))
            .any(|enemy| {
                self.at_war(unit.owner, enemy.owner)
                    && self.spots(unit.owner, enemy)
                    && self.pf_physical_attack(enemy, unit.kind, x, y)
                    && (unit.kind.stats().defense <= 0
                        || self
                            .fight(enemy, &projected, x, y)
                            .reckoned_win(self.expects_defensive_hit(enemy, &projected))
                            >= 512)
            })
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
                        self.explorer_detects(unit.owner, other)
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
                && self
                    .map_wrap
                    .eight_way_neighbor(unit.x, unit.y, usize::from(via % 8))
                    .and_then(|at| {
                        self.explorer_edge(&unit, at, routes::Mode::Resume, unit.moves_left)
                    })
                    .is_none()
            {
                stack.clear();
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
