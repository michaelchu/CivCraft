//! Ferry planning that moves settlers to viable founding sites.

use crate::sim::UnitId;
use crate::sim::movement::{WorkerRouteMovementProfile, WorkerRouteZoneCache};
use crate::sim::normal_paths::GotoTask;
use crate::sim::{
    BARBARIANS, City, EIGHT_WAY_DIRS, Government, MoveResult, Simulation, Tech, Unit, UnitKind,
    campaign_move_fragments,
};

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

const SETTLEMENT_FERRY_ROLE: &str = "Ferryboat";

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

/// Ship-independent founder context and reusable Dijkstra scratch buffers
/// shared across all eligible ships evaluated for a single founder.
struct FerryRouteShared {
    government: Government,
    reservations: Vec<i32>,
    city_distance_blocked: Vec<bool>,
    assigned: Option<(i32, i32)>,
    blocked_units: Vec<bool>,
    blocked_cities: Vec<bool>,
    blocked_land: Vec<bool>,
    hostile_military: Vec<bool>,
    route_zone_cache: WorkerRouteZoneCache,
    movement_profile: WorkerRouteMovementProfile,
    land_speed: i32,
    sea_costs: Vec<i32>,
    sea_queue: BinaryHeap<Reverse<(i32, usize, usize)>>,
    land_costs: Vec<i32>,
    beaches: Vec<Option<((i32, i32), usize)>>,
    previous: Vec<Option<(usize, (i32, i32))>>,
    land_queue: BinaryHeap<Reverse<(i32, usize)>>,
}

impl FerryRouteShared {
    fn new(sim: &Simulation, founder: &Unit) -> Self {
        let len = sim.tiles.len();
        let (blocked_units, blocked_cities, blocked_land, hostile_military) =
            sim.settlement_route_blocked_tiles(founder.owner);
        let assigned = sim
            .ai
            .memory
            .settlement_targets
            .get(&founder.id)
            .filter(|reservation| reservation.owner == founder.owner)
            .map(|reservation| reservation.destination);
        Self {
            government: sim.ai_goal_government(founder.owner),
            reservations: sim.settlement_citymap(founder.owner, Some(founder.id)),
            city_distance_blocked: sim.city_distance_blocked_map(),
            assigned,
            blocked_units,
            blocked_cities,
            blocked_land,
            hostile_military,
            route_zone_cache: WorkerRouteZoneCache::new(sim),
            movement_profile: sim.worker_route_movement_profile(founder.kind),
            land_speed: sim.unit_move_rate(founder),
            sea_costs: vec![i32::MAX; len],
            sea_queue: BinaryHeap::new(),
            land_costs: vec![i32::MAX; len],
            beaches: vec![None; len],
            previous: vec![None; len],
            land_queue: BinaryHeap::new(),
        }
    }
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
    landing: (i32, i32),
    destination: (i32, i32),
    inland_path: Vec<(i32, i32)>,
    value: f64,
}

impl Simulation {
    fn settlement_ferry_unit_kinds() -> impl Iterator<Item = UnitKind> {
        // daisettler.c and daidomestic.c use the ruleset's Ferryboat role for
        // ordinary settlement trips. BarbarianBoat is a separate creation
        // role and must not qualify a unit for this production choice.
        UnitKind::all()
            .filter(|&kind| crate::sim::action_rules::unit_has_role(kind, SETTLEMENT_FERRY_ROLE))
    }

    pub(in crate::sim) fn ferry_tech_want(&self, owner: usize, tech: Tech) -> i32 {
        if owner == BARBARIANS
            || !self.is_ai_controlled(owner)
            || tech != Tech::MAP_MAKING
            || self.has_tech(owner, tech)
            || Self::settlement_ferry_unit_kinds().any(|kind| self.unit_available(owner, kind))
        {
            return 0;
        }
        let ferries: Vec<_> = self
            .units
            .iter()
            .filter(|ship| {
                ship.owner == owner
                    && ship.kind.is_naval()
                    && ship.kind.can_carry(UnitKind::Settler)
                    && self.cargo_count(ship.id) == 0
            })
            .collect();
        let ports = self
            .cities
            .iter()
            .filter(|city| {
                city.owner == owner
                    && self.is_port(city)
                    && !self.local_settlement_site_is_sufficient(owner, city)
                    && !ferries.iter().any(|ship| {
                        (ship.x, ship.y) == (city.x, city.y)
                            || !self.path_for_unit(ship, city.x, city.y).is_empty()
                    })
            })
            .count() as i32;
        // Freeciv's settlement advisor assigns this want to the first ferry role's tech.
        crate::rules::engine_rules::SettlementAiSettings::campaign().ferry_tech_want * ports
    }

    fn local_settlement_site_is_sufficient(&self, owner: usize, city: &City) -> bool {
        // daisettler.c::find_best_city_placement stops before the ferry search
        // when the local search clears the ruleset's Freeciv advisor threshold.
        let virtual_settler = self.make_unit(
            UnitId::VIRTUAL_MAX,
            owner,
            UnitKind::Settler,
            city.x,
            city.y,
        );
        self.best_city_site(&virtual_settler)
            .is_some_and(|(_, _, score)| {
                score
                    > f64::from(
                        crate::rules::engine_rules::SettlementAiSettings::campaign().good_enough,
                    )
            })
    }

    pub(in crate::sim) fn settlement_production_choice(
        &self,
        city: &City,
    ) -> Option<(UnitKind, f64)> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("settlement.production_choice");
        self.trace
            .count_operation("settlement.production_choice_calls", 1);
        // Freeciv's contemplate_new_city evaluates a virtual founder for every
        // city each planning pass; it does not suppress the want because a
        // Settler is waiting in the city or because current population delays
        // production completion.
        let virtual_founder = self.make_unit(
            UnitId::VIRTUAL,
            city.owner,
            UnitKind::Settler,
            city.x,
            city.y,
        );
        // Freeciv's default AI only considers founder production when the
        // city's food surplus can cover the Settler's raw food upkeep. This
        // is an advisor heuristic (not a Settler upkeep rule documented by
        // the selected ruleset); city production applies the population cost
        // from Civ III data when the unit completes.
        // Do not substitute a magic-number default if the selected
        // Civ2Civ3 unit-economics ruleset stops defining this value.
        let upkeep = self
            .virtual_unit_raw_food_upkeep(city, &virtual_founder)
            .expect("Civ2Civ3 Settler food upkeep must resolve from the selected ruleset");
        let forecast = self.city_forecast(city);
        if forecast.food_surplus(city.size, forecast.support.food) < upkeep {
            return None;
        }
        let founder = &virtual_founder;
        let land = self
            .best_city_site(founder)
            .map_or(0.0, |(_, _, value)| value);
        if land
            > f64::from(crate::rules::engine_rules::SettlementAiSettings::campaign().good_enough)
        {
            self.trace
                .count_operation("settlement.local_sites_above_ferry_cutoff", 1);
            self.trace
                .count_operation("settlement.ferry_searches_skipped_good_local_site", 1);
            // Freeciv's find_best_city_placement returns the local result
            // above RESULT_IS_ENOUGH before it searches for a ferry.
            return Some((UnitKind::Settler, land));
        }
        let existing = self
            .best_settlement_ferry(founder, |_| false)
            .map_or(0.0, |(_, plan)| plan.value);
        if existing > 0.0 {
            return Some((UnitKind::Settler, existing.max(land)));
        }

        if !self.is_port(city) {
            return (land > 0.0).then_some((UnitKind::Settler, land));
        }
        let forecast = self.city_forecast(city);
        if !forecast.disorder {
            let labels = self.advisor_continent_labels();
            let origin = labels[self.map_wrap.index(city.x, city.y)];
            let rendezvous = RendezvousSearch::at((city.x, city.y));
            let mut shared_route_state: Option<FerryRouteShared> = None;
            let new_ferry = Self::settlement_ferry_unit_kinds()
                .filter(|&kind| self.unit_buildable(city, kind))
                .filter_map(|kind| {
                    let ship = self.make_unit(UnitId::VIRTUAL, city.owner, kind, city.x, city.y);
                    let shared = shared_route_state
                        .get_or_insert_with(|| FerryRouteShared::new(self, founder));
                    // daisettler.c creates a virtual Ferryboat at the coastal
                    // city and charges one third of its shield cost in the
                    // city-result score. Production delay is not added to the
                    // route's travel turns; the founder/boat costs are the
                    // source advisor's explicit penalties.
                    self.settlement_ferry_route(
                        founder,
                        &ship,
                        &labels,
                        origin,
                        &rendezvous,
                        shared,
                    )
                    .map(|plan| (kind, plan.value))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((kind, value)) = new_ferry
                && value > land
            {
                return Some((kind, value));
            }
        }
        (land > 0.0).then_some((UnitKind::Settler, land))
    }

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
        let (blocked_units, _, blocked_land, _) =
            self.settlement_route_blocked_tiles(founder.owner);
        let mut route_zone_cache = WorkerRouteZoneCache::new(self);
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
            for (nx, ny, step, direction) in self.settler_land_steps(
                &traveler,
                &blocked_land,
                &mut route_zone_cache,
                &movement_profile,
            ) {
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

    fn best_settlement_ferry(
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
        let labels = self.advisor_continent_labels();
        let origin =
            if founder.transport.is_some() && self.tile(founder.x, founder.y).terrain.is_water() {
                self.cities
                    .iter()
                    .find(|city| Some(city.id) == founder.home_city)
                    .map_or(0, |city| labels[self.map_wrap.index(city.x, city.y)])
            } else {
                labels[self.map_wrap.index(founder.x, founder.y)]
            };
        let mut best: Option<(UnitId, SettlementFerry)> = None;
        let mut eligible_ships = 0_u64;
        let mut land_search: Option<FounderLandSearch> = None;
        let mut shared_route_state: Option<FerryRouteShared> = None;
        for ship in self.units.iter().filter(|ship| {
            ship.owner == founder.owner
                && self.ferry_can_take_unit(ship, founder)
                && ship.kind.is_naval()
                && ship.kind.can_carry(UnitKind::Settler)
                && !unavailable(ship.id)
                && founder.transport.map_or_else(
                    || self.cargo_count(ship.id) + capacity <= ship.kind.transport_capacity(),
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
            let shared =
                shared_route_state.get_or_insert_with(|| FerryRouteShared::new(self, founder));
            if let Some(plan) =
                self.settlement_ferry_route(founder, ship, &labels, origin, &rendezvous, shared)
                && best
                    .as_ref()
                    .is_none_or(|(_, previous)| plan.value > previous.value)
            {
                best = Some((ship.id, plan));
            }
        }
        self.trace
            .count_operation("settlement.ferry.eligible_ships", eligible_ships);
        best
    }

    fn settlement_ferry_route(
        &self,
        founder: &Unit,
        ship: &Unit,
        labels: &[usize],
        origin: usize,
        rendezvous: &RendezvousSearch,
        shared: &mut FerryRouteShared,
    ) -> Option<SettlementFerry> {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("settlement.ferry.route");
        self.trace
            .count_operation("settlement.ferry.route_searches", 1);
        let site_context = crate::sim::settlement::CitySiteSearchContext {
            government: shared.government,
            reservations: &shared.reservations,
            hostile_military: Some(&shared.hostile_military),
            city_distance_blocked: Some(&shared.city_distance_blocked),
        };
        let sea_speed = self.unit_move_rate(ship);
        let land_speed = shared.land_speed;
        let turn_cost = sea_speed * land_speed;
        shared.sea_costs.fill(i32::MAX);
        shared.sea_queue.clear();
        shared.land_costs.fill(i32::MAX);
        shared.beaches.fill(None);
        shared.previous.fill(None);
        shared.land_queue.clear();
        let (sea_costs, sea_queue) = (&mut shared.sea_costs, &mut shared.sea_queue);
        let (land_costs, beaches, previous, land_queue) = (
            &mut shared.land_costs,
            &mut shared.beaches,
            &mut shared.previous,
            &mut shared.land_queue,
        );
        let route_zone_cache = &mut shared.route_zone_cache;
        let movement_profile = &shared.movement_profile;
        let blocked_units = &shared.blocked_units;
        let blocked_cities = &shared.blocked_cities;
        let blocked_land = &shared.blocked_land;
        let assigned = shared.assigned;
        for (meeting, rendezvous) in rendezvous.points.iter().enumerate() {
            let index = self.map_wrap.index(rendezvous.tile.0, rendezvous.tile.1);
            let cost = rendezvous.turns * turn_cost;
            sea_costs[index] = cost;
            sea_queue.push(Reverse((cost, index, meeting)));
        }
        let mut staged = ship.clone();
        let mut sea_expansions = 0_u64;
        while let Some(Reverse((cost, tile, meeting))) = sea_queue.pop() {
            if cost != sea_costs[tile] {
                continue;
            }
            sea_expansions += 1;
            let (x, y) = self.map_wrap.position(tile);
            (staged.x, staged.y) = (x, y);
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let index = self.map_wrap.index(nx, ny);
                let blocked = blocked_units[index];
                if labels[index] > 0
                    && labels[index] != origin
                    && self.tile(x, y).terrain.is_water()
                    && !blocked
                    && !blocked_cities[index]
                    && !self.zone_blocks_worker_route_step_with_profile(
                        founder,
                        (x, y),
                        (nx, ny),
                        route_zone_cache,
                        movement_profile,
                    )
                {
                    let cost = cost + turn_cost;
                    if cost < land_costs[index] {
                        land_costs[index] = cost;
                        beaches[index] = Some(((x, y), meeting));
                        land_queue.push(Reverse((cost, index)));
                    }
                }
                if cost + campaign_move_fragments() * land_speed < sea_costs[index]
                    && self.tile(nx, ny).terrain.is_water()
                    && self.movement_cost_for(&staged, nx, ny).is_some()
                    && !self.treaty_blocks_move(&staged, nx, ny)
                    && !blocked
                {
                    let cost = cost + campaign_move_fragments() * land_speed;
                    sea_costs[index] = cost;
                    sea_queue.push(Reverse((cost, index, meeting)));
                }
            }
        }

        let mut traveler = founder.clone();
        traveler.transport = None;
        let mut best = None;
        let mut best_value = 0.0;
        let settings = crate::rules::engine_rules::SettlementAiSettings::campaign();
        let discount_base = (settings.discount_period - 1) as f64 / settings.discount_period as f64;
        let unit_cost = crate::sim::action_rules::unit_build_cost(founder.kind)
            + crate::sim::action_rules::unit_build_cost(ship.kind) / settings.ferry_cost_divisor;
        let mut land_expansions = 0_u64;
        while let Some(Reverse((cost, index))) = land_queue.pop() {
            if cost != land_costs[index] {
                continue;
            }
            land_expansions += 1;
            let turns = cost / turn_cost;
            let discount = discount_base.powi(settings.perfection * turns);
            let (x, y) = self.map_wrap.position(index);
            if assigned.is_none_or(|destination| destination == (x, y))
                && let Some(site) =
                    self.advisor_city_site_result_with_threat_map(founder, x, y, &site_context)
            {
                let value = site.value * discount - f64::from(unit_cost);
                if value > best_value {
                    best = Some(index);
                    best_value = value;
                }
            }
            (traveler.x, traveler.y) = (x, y);
            for (nx, ny, step, direction) in
                self.settler_land_steps(&traveler, blocked_land, route_zone_cache, movement_profile)
            {
                let next = self.map_wrap.index(nx, ny);
                let cost = cost + step * sea_speed;
                if cost < land_costs[next] {
                    land_costs[next] = cost;
                    beaches[next] = None;
                    previous[next] = Some((index, direction));
                    land_queue.push(Reverse((cost, next)));
                }
            }
        }
        self.trace
            .count_operation("settlement.ferry.route_sea_expansions", sea_expansions);
        self.trace
            .count_operation("settlement.ferry.route_land_expansions", land_expansions);
        let (zoc_cache_hits, allied_cache_hits) = route_zone_cache.cache_hits();
        self.trace
            .count_operation("settlement.ferry.route_zoc_cache_hits", zoc_cache_hits);
        self.trace.count_operation(
            "settlement.ferry.route_allied_cache_hits",
            allied_cache_hits,
        );
        let destination = best?;
        let (cursor, inland_path) =
            crate::sim::pathfinding::reconstruct_path_to_root(previous, destination)?;
        let (approach, meeting) = beaches[cursor]?;
        Some(SettlementFerry {
            founder: founder.id,
            pickup: rendezvous.points[meeting].tile,
            pickup_walk: match rendezvous.points[meeting].land_endpoint {
                Some(endpoint) => {
                    crate::sim::pathfinding::reconstruct_path_to_root(
                        &rendezvous.previous,
                        endpoint,
                    )?
                    .1
                }
                None => Vec::new(),
            },
            approach,
            landing: self.map_wrap.position(cursor),
            destination: self.map_wrap.position(destination),
            inland_path,
            value: best_value,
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
        for founder in &founders {
            let assigned = self.ai.memory.settlement_targets.contains_key(&founder.id);
            if !assigned && founder.work_left > 0 {
                continue;
            }
            // Freeciv's settler placement search checks the local result
            // before looking for a ferry. Keep the result for the comparison
            // below so an unassigned founder does not repeat the search.
            let local_site = if !assigned && founder.transport.is_none() {
                Some(self.best_city_site(founder).map(|(_, _, land)| land))
            } else {
                None
            };
            if matches!(local_site, Some(Some(land)) if land > f64::from(crate::rules::engine_rules::SettlementAiSettings::campaign().good_enough))
            {
                self.trace
                    .count_operation("settlement.local_sites_above_ferry_cutoff", 1);
                self.trace
                    .count_operation("settlement.ferry_searches_skipped_good_local_site", 1);
                continue;
            }
            let improvement = if assigned {
                0.0
            } else {
                self.worker_improvement_want(founder)
            };
            let ferry_plan = self.best_settlement_ferry(founder, |id| {
                dispatch.contains_key(&id) || reserved_defenders.contains(&id)
            });
            let Some((ship, plan)) = ferry_plan else {
                continue;
            };
            if !(assigned || plan.value as f32 > improvement) {
                continue;
            }
            let local_score = if founder.transport.is_some() {
                None
            } else if let Some(local_site) = local_site {
                local_site
            } else {
                self.best_city_site(founder).map(|(_, _, land)| land)
            };
            if founder.transport.is_some() || local_score.is_none_or(|land| plan.value > land) {
                if !self.ai.memory.settlement_targets.contains_key(&founder.id) {
                    self.reserve_settlement_site(founder, plan.destination);
                }
                let needs_guard = self.ai_guard_for_destination(
                    founder.id,
                    plan.destination.0,
                    plan.destination.1,
                );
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
        self.ai_ferry_goto_waypoint(ship, (x, y), plan.destination);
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
            }) {
                self.follow_grid_path(founder.id, plan.inland_path.iter().copied());
                if self.units.iter().any(|unit| {
                    unit.id == founder.id
                        && unit.moves_left > 0
                        && (unit.x, unit.y) == plan.destination
                }) {
                    self.found_city(founder.id);
                    self.ai.memory.settlement_targets.remove(&founder.id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
