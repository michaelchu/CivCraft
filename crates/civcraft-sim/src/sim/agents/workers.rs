//! Worker automation, tile assignment, and terrain improvement planning.

use super::guards;
use crate::sim::UnitId;
use crate::sim::movement::WorkerRouteZoneCache;
use crate::sim::movement_rules::campaign_move_fragments;
use crate::sim::pathfinding::reconstruct_path;
use crate::sim::{Base, EIGHT_WAY_DIRS, MapWrap, Simulation, Unit, UnitKind, UnitState, WorkKind};

mod connections;
mod outworks;
mod planning;
pub(in crate::sim) use planning::WorkMap;
use planning::WorkerPlan;
use std::cell::OnceCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashSet};

struct WorkerRoutes {
    map_wrap: MapWrap,
    costs: Vec<i32>,
    previous: Vec<Option<(usize, (i32, i32))>>,
    start: usize,
    expanded_nodes: u64,
}

#[derive(Clone, Copy)]
enum WorkerRouteEntry {
    Blocked,
    FixedCost(i32),
    TerrainCost,
}

impl WorkerRoutes {
    fn path(&self, destination: (i32, i32)) -> Option<Vec<(i32, i32)>> {
        let cursor = self.map_wrap.index(destination.0, destination.1);
        if self.costs[cursor] == i32::MAX {
            return None;
        }
        reconstruct_path(&self.previous, self.start, cursor)
    }
}

impl Simulation {
    #[cfg(test)]
    fn worker_routes(&self, unit: &Unit) -> WorkerRoutes {
        self.worker_routes_to(unit, None)
    }

    fn worker_routes_to(&self, unit: &Unit, targets: Option<HashSet<usize>>) -> WorkerRoutes {
        self.worker_routes_in(unit, targets, &OnceCell::new())
    }

    fn worker_routes_in(
        &self,
        unit: &Unit,
        targets: Option<HashSet<usize>>,
        zones: &OnceCell<WorkerRouteZoneCache>,
    ) -> WorkerRoutes {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("worker.route_map");
        self.trace.count_operation("worker.route_maps_built", 1);
        let start = self.map_wrap.index(unit.x, unit.y);
        let mut result = WorkerRoutes {
            map_wrap: self.map_wrap,
            costs: vec![i32::MAX; self.tiles.len()],
            previous: vec![None; self.tiles.len()],
            start,
            expanded_nodes: 0,
        };
        result.costs[start] = 0;
        let movement_profile = self.worker_route_movement_profile(unit.kind);
        let human_route = !self.is_classic(unit.owner);
        // Only contacts this owner can spot block planned routes. The
        // executor still handles an unexpected encounter during movement.
        let (allied_mask, _, _) = self.pact_masks(unit.owner);
        let closed_roads = self.closed_road_mask(unit.owner);
        let not_allied = |owner| owner >= 64 || allied_mask & (1_u64 << owner) == 0;
        // Foreign land takes a Right of Passage.
        let closed_land =
            |owner| not_allied(owner) && !self.diplomacy.passage_granted(owner, unit.owner);
        let hostile = |other: &Unit| not_allied(other.owner) && self.spots(unit.owner, other);
        // Planning already maintains tile membership. Outside planning build a
        // single occupancy map rather than scanning every unit for each tile.
        let hostile_units = (!self.list_order.planning_active()).then(|| {
            let mut blocked = vec![false; self.tiles.len()];
            for other in &self.units {
                if hostile(other) {
                    blocked[self.map_wrap.index(other.x, other.y)] = true;
                }
            }
            self.trace.count_operation(
                "worker.route_hostile_units_indexed",
                self.units.len().try_into().unwrap_or(u64::MAX),
            );
            blocked
        });
        let route_zone_cache = zones.get_or_init(|| WorkerRouteZoneCache::new(self));
        let mut entries = vec![None; self.tiles.len()];
        let mut entry = |index: usize, x, y, zone_cache: &WorkerRouteZoneCache| {
            *entries[index].get_or_insert_with(|| {
                let tile = &self.tiles[index];
                // The stack and territory checks already require alliance; the
                // city check requires military access. Together they cover the
                // treaty check, without rescanning units or cities per edge.
                if tile.owner.is_some_and(closed_land)
                    || zone_cache.foreign_city_at(self, unit.owner, index)
                    || hostile_units
                        .as_ref()
                        .map_or_else(|| self.any_unit_at(x, y, hostile), |blocked| blocked[index])
                {
                    WorkerRouteEntry::Blocked
                } else if human_route && !tile.known_by[unit.owner] {
                    WorkerRouteEntry::FixedCost(movement_profile.unknown_tile_cost)
                } else if unit.kind.is_aircraft() {
                    WorkerRouteEntry::FixedCost(campaign_move_fragments())
                } else if self.worker_route_destination_accessible(
                    unit,
                    x,
                    y,
                    zone_cache,
                    &movement_profile,
                ) {
                    WorkerRouteEntry::TerrainCost
                } else {
                    WorkerRouteEntry::Blocked
                }
            })
        };
        let mut remaining_targets = targets;
        if let Some(targets) = &mut remaining_targets {
            targets.remove(&start);
            // A tile that cannot be entered from any direction must not keep
            // Dijkstra exploring the rest of the reachable map.
            targets.retain(|&index| {
                let (x, y) = self.map_wrap.position(index);
                !matches!(
                    entry(index, x, y, route_zone_cache),
                    WorkerRouteEntry::Blocked
                )
            });
            if targets.is_empty() {
                return result;
            }
        }
        let mut queue = BinaryHeap::from([Reverse((0, 0, start))]);
        let mut expanded = 0_u64;
        let allowance = self.unit_move_rate(unit).max(1);
        let mut sequence = 0;
        while let Some(Reverse((spent, _, index))) = queue.pop() {
            if result.costs[index] != spent {
                continue;
            }
            expanded += 1;
            if let Some(targets) = &mut remaining_targets
                && targets.remove(&index)
                && targets.is_empty()
            {
                break;
            }
            let from = self.map_wrap.position(index);
            let remaining =
                crate::sim::movement::remaining_moves_after(spent, unit.moves_left, allowance);
            for (direction, (dx, dy)) in EIGHT_WAY_DIRS.into_iter().enumerate() {
                let Some((x, y)) = self.map_wrap.eight_way_neighbor(from.0, from.1, direction)
                else {
                    continue;
                };
                let next = self.map_wrap.index(x, y);
                if result.costs[next] <= spent {
                    continue;
                }
                let destination = entry(next, x, y, route_zone_cache);
                if matches!(destination, WorkerRouteEntry::Blocked) {
                    continue;
                }
                let cost = match destination {
                    WorkerRouteEntry::FixedCost(cost) => cost,
                    WorkerRouteEntry::TerrainCost => self.worker_route_step_cost(
                        unit,
                        index,
                        next,
                        direction,
                        closed_roads,
                        remaining,
                        &movement_profile,
                    ),
                    WorkerRouteEntry::Blocked => unreachable!("blocked entry was skipped"),
                };
                let candidate = spent + cost.min(remaining);
                if candidate < result.costs[next] {
                    result.costs[next] = candidate;
                    result.previous[next] = Some((index, (dx, dy)));
                    sequence += 1;
                    queue.push(Reverse((candidate, sequence, next)));
                }
            }
        }
        self.trace
            .count_operation("worker.route_expansions", expanded);
        result.expanded_nodes = expanded;
        result
    }

    /// Sends a Worker or Settler to the nearest city of its nation; false if
    /// it can reach none.
    pub(in crate::sim) fn shelter_in_city(&mut self, actor: &Unit) -> bool {
        let targets = self
            .cities
            .iter()
            .filter(|city| actor.owner == city.owner)
            .map(|city| self.map_wrap.index(city.x, city.y))
            .collect();
        let routes = self.worker_routes_to(actor, Some(targets));
        let target = self
            .cities
            .iter()
            .filter(|c| actor.owner == c.owner)
            .filter_map(|c| {
                routes
                    .path((c.x, c.y))
                    .map(|path| (routes.costs[self.map_wrap.index(c.x, c.y)], path))
            })
            .min_by_key(|(cost, _)| *cost);
        let Some((_, path)) = target else {
            return false;
        };
        if !path.is_empty() && self.ai.memory.worker_tasks.insert(actor.id) {
            let destination = path.iter().fold((actor.x, actor.y), |(x, y), &(dx, dy)| {
                self.map_wrap
                    .eight_way_offset(x, y, dx, dy)
                    .expect("planned step is real")
            });
            self.set_goto_order(actor.id, destination);
        }
        self.follow_grid_path(actor.id, path);
        true
    }

    /// A Settler that does no founding, or a unit that cannot work at all,
    /// drops whatever order it had.
    fn drop_automation(&mut self, id: UnitId) {
        self.ai.memory.worker_tasks.remove(&id);
        self.cancel_goto_order(id);
        if matches!(self.ai_guard_state(id), guards::GuardState::Assigned(_)) {
            self.clear_ai_guard(id);
        }
    }

    /// An enemy is near (`0x45eb55`): a computer's Worker caught far outside
    /// its land is given up, any other runs for a city.
    fn flee_worker(&mut self, actor: &Unit) {
        let limit = if actor.nationality == actor.owner {
            6
        } else {
            4
        };
        if self.is_classic(actor.owner)
            && self.tile(actor.x, actor.y).owner != Some(actor.owner)
            && self.cities_owned_by(actor.owner).all(|city| {
                self.map_wrap
                    .step_distance(actor.x, actor.y, city.x, city.y)
                    > limit
            })
        {
            self.disband_unit(actor.id, None);
            return;
        }
        self.shelter_in_city(actor);
    }

    /// Nothing left to do (`0x461868`): a computer's Worker joins its city or
    /// is disbanded, a person's goes there and fortifies.
    fn rest_worker(&mut self, actor: &Unit) {
        if self.is_classic(actor.owner) {
            self.ai.memory.worker_tasks.insert(actor.id);
            self.cancel_goto_order(actor.id);
            self.retire_worker(actor);
            return;
        }
        self.end_unit_automation(actor.id);
        self.cancel_goto_order(actor.id);
        self.shelter_in_city(actor);
        let home = self
            .unit_by_id(actor.id)
            .is_some_and(|unit| self.city_at(unit.x, unit.y).is_some());
        if home {
            self.set_unit_state(actor.id, UnitState::Fortifying);
        }
    }

    fn run_worker(&mut self, id: UnitId, state: &mut WorkMap) {
        let Some(mut actor) = self.unit_by_id(id).cloned() else {
            return;
        };
        if actor.transport.is_some() {
            return;
        }
        if !actor.kind.is_worker() {
            self.drop_automation(id);
            return;
        }
        let danger = self.worker_in_danger(actor.owner, (actor.x, actor.y));
        if actor.work_left > 0 {
            if !danger {
                return;
            }
            assert!(self.clear_unit_work(id), "worker exists");
            actor.clear_work();
        }
        if actor.state == UnitState::Sentry {
            assert!(self.set_unit_state(id, UnitState::Idle), "worker exists");
        }
        if matches!(actor.state, UnitState::Fortifying | UnitState::Fortified) {
            if !danger {
                return;
            }
            assert!(self.set_unit_state(id, UnitState::Idle), "worker exists");
        }
        if danger {
            self.flee_worker(&actor);
            return;
        }
        let Some(plan) = self.worker_plan(&actor) else {
            self.rest_worker(&actor);
            return;
        };
        let home = plan
            .city
            .or_else(|| self.worker_home(&actor).map(|city| city.id));
        if let Some(home) = home {
            self.set_unit_home(id, home);
        }
        if self.ai.memory.worker_tasks.insert(id) {
            self.set_goto_order(id, plan.destination);
        }
        state.orders.insert(id, (plan.destination, plan.activity));
        self.follow_worker_plan(id, plan);
    }

    /// Walks toward the plan's tile and starts the work on arrival.
    fn follow_worker_plan(&mut self, id: UnitId, plan: WorkerPlan) {
        self.follow_grid_path(id, plan.path);
        if self
            .unit_by_id(id)
            .is_none_or(|unit| (unit.x, unit.y) != plan.destination || unit.moves_left <= 0)
        {
            return;
        }
        self.begin_work(id, plan.activity);
    }

    /// Moves a nation's Workers, and a computer's Settlers, returning those
    /// it has dealt with.
    pub(in crate::sim) fn run_ai_worker_phase(&mut self, owner: usize) -> HashSet<UnitId> {
        let workers: Vec<_> = self
            .player_units_ordered(owner)
            .filter(|u| {
                u.moves_left > 0
                    && if self.is_classic(owner) {
                        // Settlers move here too, though they do no terrain
                        // work.
                        u.kind.is_worker() || u.kind.stats().can_found
                    } else {
                        u.automated && u.kind.is_worker()
                    }
            })
            .map(|u| u.id)
            .collect();
        let mut state = WorkMap::default();
        if !workers.is_empty() {
            self.ai.rails = Some((owner, self.can_supply_rails(owner)));
        }
        for &id in &workers {
            if self.is_classic(owner)
                && let Some(actor) = self
                    .unit_by_id(id)
                    .filter(|unit| unit.kind == UnitKind::Settler)
                    .cloned()
            {
                self.run_ai_founder(&actor);
                continue;
            }
            self.run_worker(id, &mut state);
        }
        self.ai.rails = None;
        workers.into_iter().collect()
    }

    pub(in crate::sim) fn run_auto_worker(&mut self, id: UnitId) {
        self.run_worker(id, &mut WorkMap::default());
    }
}

#[cfg(test)]
mod tests;
