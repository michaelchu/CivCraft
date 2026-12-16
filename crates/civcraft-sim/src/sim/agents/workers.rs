//! Worker automation, tile assignment, and terrain improvement planning.

use super::guards;
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::movement::WorkerRouteZoneCache;
use crate::sim::movement_rules::campaign_move_fragments;
use crate::sim::pathfinding::reconstruct_path;
use crate::sim::{
    Base, EIGHT_WAY_DIRS, MapWrap, Simulation, Terrain, Unit, UnitKind, UnitState, WorkKind,
};

mod connections;
mod outworks;
mod planning;
mod space_resources;
pub(in crate::sim) use planning::WorkMap;
use planning::{WORKER_FACTOR, amortize};
#[cfg(test)]
use planning::{WorkerPlan, consider_action};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashSet};

/// Native city requests are real input orders. The default AI produces none;
/// callers with a request producer can pass them to the same planner.
#[derive(Clone, PartialEq, Eq)]
pub(in crate::sim) struct WorkerRequest {
    pub(in crate::sim) city: CityId,
    pub(in crate::sim) destination: (i32, i32),
    pub(in crate::sim) activity: WorkKind,
    pub(in crate::sim) want: i32,
}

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
    fn worker_guard(kind: UnitKind) -> bool {
        // Native is_guard_unit is precisely !UTYF_CIVILIAN (NonMil).
        !kind.is_civilian()
    }

    fn worker_enemy_native(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        let tile = self.tile(x, y);
        if kind.is_aircraft() || kind.is_missile() {
            return true;
        }
        if kind.is_naval() {
            return tile.terrain.is_water();
        }
        if tile.terrain.is_water() {
            return false;
        }
        !kind.is_big_land()
            || !matches!(
                tile.terrain,
                Terrain::Mountains | Terrain::Marsh | Terrain::Jungle
            )
            || tile.road
            || tile.base.is_some_and(Base::is_fortification)
    }

    fn worker_safe_tile(&self, owner: usize, x: i32, y: i32) -> bool {
        // Native adv_worker_safe_tile accepts any guard on the worksite.
        if self.any_unit_at(x, y, |u| Self::worker_guard(u.kind)) {
            return true;
        }
        !self.units.iter().any(|u| {
            let moves = u.kind.stats().moves;
            let threat_range = if moves >= 2 { (moves + 1).min(4) } else { 2 };
            self.at_war(owner, u.owner)
                && (self.is_classic(owner) || self.unit_visible_to(owner, u))
                && u.kind.stats().attack > 0
                && self.map_wrap.step_distance(x, y, u.x, u.y) <= threat_range
                && (self.worker_enemy_native(u.kind, x, y)
                    || (u.kind.is_naval()
                        && u.kind != UnitKind::Submarine
                        && self
                            .map_wrap
                            .eight_way_neighbors(x, y)
                            .any(|(tx, ty)| self.tile(tx, ty).terrain.is_water())))
        })
    }

    #[cfg(test)]
    fn worker_routes(&self, unit: &Unit) -> WorkerRoutes {
        self.worker_routes_to(unit, None)
    }

    fn worker_routes_to(&self, unit: &Unit, targets: Option<HashSet<usize>>) -> WorkerRoutes {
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
        // Worker routing runs before the advisor spatial index is built.
        // Freeciv's PF queries tile-local unit lists; calling any_unit_at here
        // instead scans every unit for every neighbor examined. Build the
        // equivalent hostile occupancy view once for this route search.
        let (allied_mask, _, _) = self.pact_masks(unit.owner);
        let closed_roads = self.closed_road_mask(unit.owner);
        let not_allied = |owner| owner >= 64 || allied_mask & (1_u64 << owner) == 0;
        // Foreign land takes a Right of Passage.
        let closed_land =
            |owner| not_allied(owner) && !self.diplomacy.passage_granted(owner, unit.owner);
        let mut hostile_units = vec![false; self.tiles.len()];
        for other in &self.units {
            if not_allied(other.owner) {
                hostile_units[self.map_wrap.index(other.x, other.y)] = true;
            }
        }
        self.trace.count_operation(
            "worker.route_hostile_units_indexed",
            self.units.len().try_into().unwrap_or(u64::MAX),
        );
        let route_zone_cache = WorkerRouteZoneCache::new(self);
        let mut entries = vec![None; self.tiles.len()];
        let mut entry = |index: usize, x, y, zone_cache: &WorkerRouteZoneCache| {
            *entries[index].get_or_insert_with(|| {
                let tile = &self.tiles[index];
                // The stack and territory checks already require alliance; the
                // city check requires military access. Together they cover the
                // treaty check, without rescanning units or cities per edge.
                if hostile_units[index]
                    || tile.owner.is_some_and(closed_land)
                    || zone_cache.foreign_city_at(self, unit.owner, index)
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
                    entry(index, x, y, &route_zone_cache),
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
                let destination = entry(next, x, y, &route_zone_cache);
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
        let (zoc_hits, allied_hits) = route_zone_cache.cache_hits();
        self.trace
            .count_operation("worker.route_zoc_cache_hits", zoc_hits);
        self.trace
            .count_operation("worker.route_allied_unit_cache_hits", allied_hits);
        result.expanded_nodes = expanded;
        result
    }

    fn worker_shelter(&mut self, actor: &Unit) {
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
        if let Some((_, path)) = target {
            if !path.is_empty() && self.ai.memory.worker_tasks.insert(actor.id) {
                let destination = path.iter().fold((actor.x, actor.y), |(x, y), &(dx, dy)| {
                    self.map_wrap
                        .eight_way_offset(x, y, dx, dy)
                        .expect("planned step is real")
                });
                self.set_goto_order(actor.id, destination);
            }
            self.follow_grid_path(actor.id, path);
        }
    }

    fn run_worker(
        &mut self,
        id: UnitId,
        state: &mut WorkMap,
        requests: &mut Vec<WorkerRequest>,
        depth: usize,
    ) {
        let Some(mut actor) = self.unit_by_id(id).cloned() else {
            return;
        };
        if depth > 5 && depth * 2 > self.units_owned_by(actor.owner).count() * 3 {
            state.orders.remove(&id);
            state.reservations.retain(|_, (worker, _)| *worker != id);
            self.ai.memory.worker_tasks.remove(&id);
            self.cancel_goto_order(id);
            return;
        }
        if actor.transport.is_some() {
            return;
        }
        if actor.work_left > 0 {
            if self.worker_safe_tile(actor.owner, actor.x, actor.y) {
                return;
            }
            assert!(self.clear_unit_work(id), "worker exists");
            actor.clear_work();
        }
        if actor.state == UnitState::Sentry {
            assert!(self.set_unit_state(id, UnitState::Idle), "worker exists");
        }
        if matches!(actor.state, UnitState::Fortifying | UnitState::Fortified) {
            if self.worker_safe_tile(actor.owner, actor.x, actor.y) {
                return;
            }
            assert!(self.set_unit_state(id, UnitState::Idle), "worker exists");
        }
        let tile_job = self.worker_plan(&actor, state, requests);
        let Some(plan) = self.computer_worker_job(&actor, state, tile_job) else {
            if self.is_classic(actor.owner) && depth == 0 {
                // Default AI's settler_run differs from the generic Human /
                // displaced FindWork callback: no seek-shelter here.
                if actor.kind.stats().can_found {
                    self.ai.memory.worker_tasks.remove(&id);
                    self.cancel_goto_order(id);
                    if matches!(self.ai_guard_state(id), guards::GuardState::Assigned(_)) {
                        self.clear_ai_guard(id);
                    }
                } else if self.ai.memory.worker_tasks.insert(id) {
                    self.cancel_goto_order(id); // first AUTO task, NULL target
                }
                if actor.kind.is_worker() {
                    self.retire_worker(&actor);
                }
            } else {
                if actor.automated && self.is_interactive_viewer(actor.owner) {
                    // An automated worker with no terrain work ends its
                    // automation, so it becomes Ready for the player.
                    self.end_unit_automation(id);
                    self.cancel_goto_order(id);
                }
                self.worker_shelter(&actor);
            }
            return;
        };
        if self.ai.memory.worker_tasks.insert(id) {
            // Native keys this on !is_ai(pplayer): the human autoworker path
            // (auto_worker_findwork) passes a NULL best_tile for city requests,
            // the default AI (dai_auto_settler_run) uses the request tile.
            if self.is_interactive_viewer(actor.owner) && plan.request.is_some() {
                self.cancel_goto_order(id); // native generic request's best_tile is NULL
            } else {
                self.set_goto_order(id, plan.destination);
            }
        }
        state.reservations.retain(|_, (worker, _)| *worker != id);
        let displaced = state
            .reservations
            .insert(plan.destination, (id, plan.arrival))
            .map(|r| r.0)
            .filter(|other| *other != id);
        state.orders.insert(id, (plan.destination, plan.activity));
        if let Some(displaced) = displaced {
            state.orders.remove(&displaced);
            self.cancel_goto_order(displaced); // native clears goto before FindWork recursion
            self.run_worker(displaced, state, requests, depth + 1);
            if state.orders.get(&id) != Some(&(plan.destination, plan.activity))
                || self
                    .units
                    .iter()
                    .find(|u| u.id == id)
                    .is_none_or(|u| (u.x, u.y) != (actor.x, actor.y) || u.work_left > 0)
            {
                return;
            }
        }
        self.follow_grid_path(id, plan.path);
        if self
            .units
            .iter()
            .any(|u| u.id == id && (u.x, u.y) == plan.destination && u.moves_left > 0)
            && self.begin_work(id, plan.activity)
            && let Some(request) = plan.request
            && let Some(index) = requests.iter().position(|candidate| *candidate == request)
        {
            requests.remove(index);
        }
    }

    pub(in crate::sim) fn run_worker_phase_with_requests(
        &mut self,
        owner: usize,
        requests: &mut Vec<WorkerRequest>,
    ) -> HashSet<UnitId> {
        let workers: Vec<_> = self
            .player_units_ordered(owner)
            .filter(|u| {
                u.moves_left > 0
                    && if self.is_classic(owner) {
                        // Settlers are driven here too (settler_run), though
                        // they cannot do terrain work themselves.
                        u.kind.is_worker() || u.kind.stats().can_found
                    } else {
                        u.automated && u.kind.is_worker()
                    }
            })
            .map(|u| u.id)
            .collect();
        let mut state = WorkMap::default();
        self.begin_founder_phase();
        let mut city_count = self.cities.len();
        for &id in &workers {
            if self.cities.len() != city_count {
                city_count = self.cities.len();
                self.clear_founder_phase_maps();
            }
            if self.is_classic(owner)
                && let Some(actor) = self
                    .units
                    .iter()
                    .find(|u| u.id == id && u.kind == UnitKind::Settler)
                    .cloned()
            {
                if self.ai.memory.settlement_targets.contains_key(&id) {
                    self.run_ai_founder_with_improvement(&actor, 0.0);
                    continue;
                }
                let want = self
                    .worker_plan(&actor, &mut state, requests)
                    .map_or(0.0, |plan| {
                        if plan.request.is_some() {
                            1.0
                        } else {
                            amortize(
                                (plan.new - plan.old + plan.extra) * WORKER_FACTOR,
                                plan.delay,
                            ) / WORKER_FACTOR
                        }
                    });
                let cities_before = self.cities.len();
                if self.run_ai_founder_with_improvement(&actor, want) {
                    if self.cities.len() != cities_before {
                        state.clear_projections();
                    }
                    continue;
                }
            }
            self.run_worker(id, &mut state, requests, 0);
        }
        self.end_founder_phase();
        self.clear_founder_phase_maps();
        workers.into_iter().collect()
    }

    pub(in crate::sim) fn run_ai_worker_phase(&mut self, owner: usize) -> HashSet<UnitId> {
        let mut requests = self.space_resource_road_requests(owner);
        requests.extend(self.connection_road_requests(owner));
        self.run_worker_phase_with_requests(owner, &mut requests)
    }

    pub(in crate::sim) fn worker_improvement_want(&mut self, actor: &Unit) -> f32 {
        self.worker_improvement_want_with_cache(actor, &mut WorkMap::default())
    }

    pub(in crate::sim) fn worker_improvement_want_with_cache(
        &mut self,
        actor: &Unit,
        cache: &mut WorkMap,
    ) -> f32 {
        self.evaluate_worker_plan(actor, cache, &[], false)
            .map_or(0.0, |plan| {
                amortize(
                    (plan.new - plan.old + plan.extra) * WORKER_FACTOR,
                    plan.delay,
                ) / WORKER_FACTOR
            })
    }

    /// Whether `actor` would find land to improve, and if so whether the best
    /// job is on a tile a citizen works.
    pub(in crate::sim) fn improvement_on_worked_land(&mut self, actor: &Unit) -> Option<bool> {
        self.evaluate_worker_plan(actor, &mut WorkMap::default(), &[], false)
            .map(|plan| plan.worked)
    }

    pub(in crate::sim) fn run_auto_worker(&mut self, id: UnitId) {
        let mut requests = self
            .unit_by_id(id)
            .filter(|unit| unit.kind.is_worker())
            .map_or_else(Vec::new, |unit| self.connection_road_requests(unit.owner));
        self.run_worker(id, &mut WorkMap::default(), &mut requests, 0);
    }
}

#[cfg(test)]
mod tests;
