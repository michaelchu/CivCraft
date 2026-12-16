//! Ferry planning that moves settlers to viable founding sites.

use crate::sim::UnitId;
use crate::sim::movement::WorkerRouteZoneCache;
use crate::sim::normal_paths::GotoTask;
use crate::sim::settlement::SiteSearch;
use crate::sim::{EIGHT_WAY_DIRS, MoveResult, Simulation, Unit, UnitKind, campaign_move_fragments};

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

struct Rendezvous {
    tile: (i32, i32),
    turns: i32,
    land_endpoint: Option<usize>,
}

/// The ship-independent land half of a rendezvous search: one founder's
/// walking costs and the pickup tiles it can reach, shared by every ship.
struct FounderLandSearch {
    previous: Vec<Option<(usize, (i32, i32))>>,
    pickup_land_candidates: Vec<Vec<(i32, i32, usize)>>,
    pickup_goals: Vec<usize>,
}

struct RendezvousSearch {
    points: Vec<Rendezvous>,
    previous: Vec<Option<(usize, (i32, i32))>>,
}

impl RendezvousSearch {
    fn at(tile: (i32, i32)) -> Self {
        Self {
            points: vec![Rendezvous {
                tile,
                turns: 0,
                land_endpoint: None,
            }],
            previous: Vec::new(),
        }
    }
}

pub(in crate::sim) struct SettlementFerry {
    pub(in crate::sim) founder: UnitId,
    pickup: (i32, i32),
    pickup_walk: Vec<(i32, i32)>,
    approach: (i32, i32),
    /// The site, which the Settler steps onto from the ship.
    landing: (i32, i32),
    rank: LandingRank,
}

/// A site in an earlier round beats any in a later one; within a round the
/// better site wins, and of equals the one found first.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LandingRank {
    /// Zero for a site a turn away, one within eight turns, two beyond
    /// (`0x45ce87`, `0x45cef3`).
    round: i32,
    score: i32,
}

impl LandingRank {
    fn new(turns: i32, score: i32) -> Self {
        let round = match turns {
            ..=1 => 0,
            2..=8 => 1,
            _ => 2,
        };
        Self { round, score }
    }

    fn beats(self, other: Self) -> bool {
        (self.round, -self.score) < (other.round, -other.score)
    }
}

impl Simulation {
    fn founder_land_search(&self, founder: &Unit) -> FounderLandSearch {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("settlement.ferry.rendezvous");
        self.trace
            .count_operation("settlement.ferry.rendezvous_searches", 1);
        let start = self.map_wrap.index(founder.x, founder.y);
        let land_speed = self.unit_move_rate(founder).max(1);
        let land_initial = founder.moves_left.max(0);
        let arrival = |cost: i32, initial: i32, speed: i32| {
            if cost <= initial {
                0
            } else {
                (cost - initial + speed - 1) / speed
            }
        };
        let mut costs = vec![i32::MAX; self.tiles.len()];
        let mut previous = vec![None; self.tiles.len()];
        let mut queue = BinaryHeap::from([Reverse((0, start))]);
        let mut pickup_land_candidates = vec![Vec::<(i32, i32, usize)>::new(); self.tiles.len()];
        let blocked_units = self.foreign_unit_tiles(founder.owner);
        let blocked_land = self.settler_blocked_tiles(founder.owner);
        let route_zone_cache = WorkerRouteZoneCache::new(self);
        let movement_profile = self.worker_route_movement_profile(founder.kind);
        costs[start] = 0;
        let mut traveler = founder.clone();
        let mut expanded = 0_u64;
        let mut pickup_candidates = 0_u64;
        while let Some(Reverse((cost, index))) = queue.pop() {
            if cost != costs[index] {
                continue;
            }
            expanded += 1;
            let land_turns = arrival(cost, land_initial, land_speed);
            let arrival_remaining = if cost <= land_initial {
                land_initial - cost
            } else {
                land_speed - (cost - land_initial - 1) % land_speed - 1
            };
            let step_remaining =
                crate::sim::movement::remaining_moves_after(cost, land_initial, land_speed);
            let (x, y) = self.map_wrap.position(index);
            (traveler.x, traveler.y) = (x, y);
            traveler.moves_left = step_remaining;
            let port = route_zone_cache
                .city_at(self, x, y)
                .is_some_and(|city| city.owner == founder.owner && self.is_port(city));
            for pickup in port.then_some((x, y)).into_iter().chain(
                self.map_wrap.eight_way_neighbors(x, y).filter(|&(sx, sy)| {
                    self.tile(sx, sy).terrain.is_water()
                        && !self.treaty_blocks_move(&traveler, sx, sy)
                        && !blocked_units[self.map_wrap.index(sx, sy)]
                }),
            ) {
                pickup_candidates += 1;
                let pickup_index = self.map_wrap.index(pickup.0, pickup.1);
                // One land tile can reach a pickup tile through several
                // neighbors. Keep each arrival until the ship's shared route
                // map gives us its turn count, then apply the original
                // (turns, land cost, map index) tie-break exactly.
                let land_ready = land_turns + i32::from(pickup != (x, y) && arrival_remaining == 0);
                pickup_land_candidates[pickup_index].push((land_ready, cost, index));
            }
            for (nx, ny, step, direction) in
                self.settler_land_steps(&traveler, &blocked_land, &movement_profile)
            {
                let next = self.map_wrap.index(nx, ny);
                let next_cost = cost + step.min(step_remaining);
                if next_cost < costs[next] {
                    costs[next] = next_cost;
                    previous[next] = Some((index, direction));
                    queue.push(Reverse((next_cost, next)));
                }
            }
        }
        self.trace
            .count_operation("settlement.ferry.rendezvous_expansions", expanded);
        self.trace
            .count_operation("settlement.ferry.pickup_candidates", pickup_candidates);
        let (zoc_cache_hits, allied_cache_hits) = route_zone_cache.cache_hits();
        self.trace
            .count_operation("settlement.ferry.rendezvous_zoc_cache_hits", zoc_cache_hits);
        self.trace.count_operation(
            "settlement.ferry.rendezvous_allied_cache_hits",
            allied_cache_hits,
        );
        let pickup_goals = pickup_land_candidates
            .iter()
            .enumerate()
            .filter_map(|(tile, candidates)| (!candidates.is_empty()).then_some(tile))
            .collect::<Vec<_>>();
        self.trace.count_operation(
            "settlement.ferry.pickup_route_destinations",
            pickup_goals.len() as u64,
        );
        self.trace.count_operation(
            "settlement.ferry.pickup_duplicate_candidates",
            pickup_candidates.saturating_sub(pickup_goals.len() as u64),
        );
        FounderLandSearch {
            previous,
            pickup_land_candidates,
            pickup_goals,
        }
    }

    fn settler_rendezvous_points(&self, land: &FounderLandSearch, ship: &Unit) -> RendezvousSearch {
        let ship_speed = self.unit_move_rate(ship).max(1);
        let sea_initial = ship.moves_left.max(0);
        let arrival = |cost: i32, initial: i32, speed: i32| {
            if cost <= initial {
                0
            } else {
                (cost - initial + speed - 1) / speed
            }
        };
        let pickup_goals = land.pickup_goals.clone();
        let pickup_land_candidates = &land.pickup_land_candidates;
        let mut rendezvous = vec![None; self.tiles.len()];
        let sea_costs = if pickup_goals.is_empty() {
            Vec::new()
        } else {
            self.trace
                .count_operation("settlement.ferry.pickup_route_searches", 1);
            let destinations = pickup_goals
                .iter()
                .map(|&tile| self.map_wrap.position(tile))
                .collect::<Vec<_>>();
            let profiler = self.trace.profiler();
            let _profile = profiler.scope("settlement.ferry.pickup_route_search");
            self.route_costs_to_many(ship, &destinations)
        };
        for (goal, sea_cost) in pickup_goals.into_iter().zip(sea_costs) {
            let Some(sea_cost) = sea_cost else {
                continue;
            };
            let sea_turns = arrival(sea_cost, sea_initial, ship_speed);
            let Some(&(land_ready, cost, index)) = pickup_land_candidates[goal]
                .iter()
                .min_by_key(|&&(land_ready, cost, index)| (land_ready.max(sea_turns), cost, index))
            else {
                continue;
            };
            let turns = land_ready.max(sea_turns);
            rendezvous[goal] = Some((turns, cost, index));
        }
        let points = rendezvous
            .into_iter()
            .enumerate()
            .filter_map(|(tile, meeting)| {
                let (turns, _, cursor) = meeting?;
                Some(Rendezvous {
                    tile: self.map_wrap.position(tile),
                    turns,
                    land_endpoint: Some(cursor),
                })
            })
            .collect();
        RendezvousSearch {
            points,
            previous: land.previous.clone(),
        }
    }

    pub(in crate::sim) fn best_settlement_ferry(
        &self,
        founder: &Unit,
        unavailable: impl Fn(UnitId) -> bool,
    ) -> Option<(UnitId, SettlementFerry)> {
        self.best_settlement_ferry_with_capacity(founder, unavailable, 1)
    }

    fn best_settlement_ferry_with_capacity(
        &self,
        founder: &Unit,
        unavailable: impl Fn(UnitId) -> bool,
        capacity: usize,
    ) -> Option<(UnitId, SettlementFerry)> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("settlement.ferry.best_plan");
        self.trace
            .count_operation("settlement.ferry.best_plan_calls", 1);
        let mut best: Option<(UnitId, SettlementFerry)> = None;
        let mut eligible_ships = 0_u64;
        let mut land_search: Option<FounderLandSearch> = None;
        let mut site_search: Option<SiteSearch> = None;
        for ship in self.units.iter().filter(|ship| {
            ship.owner == founder.owner
                && self.ferry_can_take_unit(ship, founder)
                && ship.kind.is_naval()
                && ship.kind.can_carry(UnitKind::Settler)
                && !unavailable(ship.id)
                && founder.transport.map_or_else(
                    || {
                        self.cargo_count(ship.id) + capacity <= ship.kind.transport_capacity()
                            && self.ship_suits_settlers(ship)
                    },
                    |id| id == ship.id,
                )
        }) {
            eligible_ships += 1;
            let rendezvous = if founder.transport.is_some() {
                RendezvousSearch::at((founder.x, founder.y))
            } else {
                let land = land_search.get_or_insert_with(|| self.founder_land_search(founder));
                self.settler_rendezvous_points(land, ship)
            };
            let search = site_search.get_or_insert_with(|| SiteSearch::new(self, founder));
            if let Some(plan) = self.settlement_ferry_route(founder, ship, &rendezvous, search)
                && best
                    .as_ref()
                    .is_none_or(|(_, previous)| plan.rank.beats(previous.rank))
            {
                best = Some((ship.id, plan));
            }
        }
        self.trace
            .count_operation("settlement.ferry.eligible_ships", eligible_ships);
        best
    }

    /// A ship for Settlers is undamaged and has fewer of them aboard than
    /// half its room (`0x44ee40`).
    fn ship_suits_settlers(&self, ship: &Unit) -> bool {
        let settlers = self
            .units
            .iter()
            .filter(|unit| unit.transport == Some(ship.id) && unit.kind == UnitKind::Settler)
            .count();
        ship.hp >= ship.max_hit_points() && settlers < ship.kind.transport_capacity() / 2
    }

    fn foreign_unit_tiles(&self, owner: usize) -> Vec<bool> {
        let mut tiles = vec![false; self.tiles.len()];
        for unit in self.units.iter().filter(|unit| unit.owner != owner) {
            tiles[self.map_wrap.index(unit.x, unit.y)] = true;
        }
        tiles
    }

    /// The best landing the ship can make (`0x45cc49`): the site is the
    /// shore tile itself, on any landmass, never in the map's outermost rows.
    fn settlement_ferry_route(
        &self,
        founder: &Unit,
        ship: &Unit,
        rendezvous: &RendezvousSearch,
        search: &SiteSearch,
    ) -> Option<SettlementFerry> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("settlement.ferry.route");
        self.trace
            .count_operation("settlement.ferry.route_searches", 1);
        let speed = self.unit_move_rate(ship).max(1);
        let blocked_units = self.foreign_unit_tiles(founder.owner);
        let blocked_land = self.settler_blocked_tiles(founder.owner);
        let assigned = self
            .ai
            .memory
            .settlement_targets
            .get(&founder.id)
            .filter(|reservation| reservation.owner == founder.owner)
            .map(|reservation| reservation.destination);
        let mut costs = vec![i32::MAX; self.tiles.len()];
        let mut queue = BinaryHeap::new();
        for (meeting, rendezvous) in rendezvous.points.iter().enumerate() {
            let index = self.map_wrap.index(rendezvous.tile.0, rendezvous.tile.1);
            // A ship that meets its Settler this turn has spent some of it.
            let spent = match rendezvous.turns {
                0 => speed - ship.moves_left.clamp(0, speed),
                _ => 0,
            };
            costs[index] = rendezvous.turns * speed + spent;
            queue.push(Reverse((costs[index], index, meeting)));
        }
        let mut staged = ship.clone();
        let mut judged = vec![false; self.tiles.len()];
        let mut best: Option<(LandingRank, usize, usize, usize)> = None;
        let mut expansions = 0_u64;
        while let Some(Reverse((cost, tile, meeting))) = queue.pop() {
            if cost != costs[tile] {
                continue;
            }
            expansions += 1;
            let (x, y) = self.map_wrap.position(tile);
            (staged.x, staged.y) = (x, y);
            let afloat = self.tile(x, y).terrain.is_water();
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let index = self.map_wrap.index(nx, ny);
                if !self.tile(nx, ny).terrain.is_water() {
                    if !afloat
                        || std::mem::replace(&mut judged[index], true)
                        || blocked_land[index]
                        || !(1..self.map_wrap.height() - 1).contains(&ny)
                        || assigned.is_some_and(|site| site != (nx, ny))
                    {
                        continue;
                    }
                    if let Some(score) = search.score(self, (nx, ny)) {
                        let rank = LandingRank::new((cost + speed - 1) / speed, score);
                        if best.is_none_or(|(most, ..)| rank.beats(most)) {
                            best = Some((rank, meeting, tile, index));
                        }
                    }
                    continue;
                }
                let next = cost + campaign_move_fragments();
                if next < costs[index]
                    && !blocked_units[index]
                    && self.movement_cost_for(&staged, nx, ny).is_some()
                    && !self.treaty_blocks_move(&staged, nx, ny)
                {
                    costs[index] = next;
                    queue.push(Reverse((next, index, meeting)));
                }
            }
        }
        self.trace
            .count_operation("settlement.ferry.route_sea_expansions", expansions);
        let (rank, meeting, approach, landing) = best?;
        let meeting = &rendezvous.points[meeting];
        Some(SettlementFerry {
            founder: founder.id,
            pickup: meeting.tile,
            pickup_walk: match meeting.land_endpoint {
                Some(endpoint) => {
                    crate::sim::pathfinding::reconstruct_path_to_root(
                        &rendezvous.previous,
                        endpoint,
                    )?
                    .1
                }
                None => Vec::new(),
            },
            approach: self.map_wrap.position(approach),
            landing: self.map_wrap.position(landing),
            rank,
        })
    }

    pub(in crate::sim) fn dispatch_settlement_ferries(
        &mut self,
        owner: usize,
        reserved_defenders: &std::collections::HashSet<UnitId>,
    ) -> BTreeMap<UnitId, SettlementFerry> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("settlement.ferry.dispatch");
        self.trace
            .count_operation("settlement.ferry.dispatch_calls", 1);
        let mut dispatch = BTreeMap::new();
        let founders: Vec<_> = self
            .units
            .iter()
            .filter(|unit| unit.owner == owner && unit.kind == UnitKind::Settler)
            .cloned()
            .collect();
        self.trace.count_operation(
            "settlement.ferry.founders_considered",
            founders.len() as u64,
        );
        let surplus = !founders.is_empty() && self.enough_cities(owner);
        for founder in &founders {
            if surplus && founder.transport.is_none() {
                continue;
            }
            let assigned = self
                .ai
                .memory
                .settlement_targets
                .get(&founder.id)
                .map(|claim| claim.destination);
            // A ship is for a Settler with no site in walking distance.
            let walks = founder.transport.is_none()
                && match assigned {
                    Some((x, y)) => {
                        (founder.x, founder.y) == (x, y)
                            || !self.path_for_unit(founder, x, y).is_empty()
                    }
                    None => self.has_city_site_nearby(founder),
                };
            if walks {
                continue;
            }
            let Some((ship, plan)) = self.best_settlement_ferry(founder, |id| {
                dispatch.contains_key(&id) || reserved_defenders.contains(&id)
            }) else {
                continue;
            };
            if assigned.is_none() {
                self.reserve_settlement_site(founder, plan.landing, plan.rank.score);
            }
            let needs_guard =
                self.ai_guard_for_destination(founder.id, plan.landing.0, plan.landing.1);
            let actual = if needs_guard && founder.transport.is_none() {
                self.best_settlement_ferry_with_capacity(
                    founder,
                    |id| dispatch.contains_key(&id) || reserved_defenders.contains(&id),
                    2,
                )
            } else {
                Some((ship, plan))
            };
            if let Some((ship, plan)) = actual {
                if self.assign_ai_ferry(ship, founder.id) {
                    dispatch.insert(ship, plan);
                }
            } else {
                self.release_ai_ferry(founder.id);
                self.request_ai_ferry(founder.id);
            }
        }
        dispatch
    }

    pub(in crate::sim) fn run_settlement_ferry(&mut self, ship: UnitId, plan: &SettlementFerry) {
        let Some(founder) = self
            .units
            .iter()
            .find(|unit| unit.id == plan.founder)
            .cloned()
        else {
            return;
        };
        if founder.transport.is_none() {
            self.follow_grid_path(founder.id, plan.pickup_walk.iter().copied());
            self.set_goto_order(ship, plan.pickup);
            self.ai_goto_unit(ship, plan.pickup, GotoTask::None);
            if !self.board_specific_ship(founder.id, ship)
                && !self.embark_adjacent_ship(founder.id, ship)
            {
                return;
            }
        }
        if !self.ai_guard_prepare_ferry(founder.id, ship) {
            return;
        }
        let (x, y) = plan.approach;
        self.ai_ferry_goto_waypoint(ship, (x, y), plan.landing);
        if self
            .units
            .iter()
            .any(|unit| unit.id == ship && (unit.x, unit.y) == (x, y))
        {
            let direction = EIGHT_WAY_DIRS.iter().position(|&(dx, dy)| {
                self.map_wrap.eight_way_offset(x, y, dx, dy) == Some(plan.landing)
            });
            if direction.is_some_and(|direction| {
                self.try_move_unit(founder.id, direction) == MoveResult::Moved
            }) && self
                .unit_by_id(founder.id)
                .is_some_and(|unit| unit.moves_left > 0)
            {
                self.found_settlement(founder.id);
            }
        }
    }
}

#[cfg(test)]
mod tests;
