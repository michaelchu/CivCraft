//! City founding and settlement-site selection.

use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::movement::{WorkerRouteMovementProfile, WorkerRouteZoneCache};
use crate::sim::pathfinding::reconstruct_path_to_root;
pub(in crate::sim) mod observations;

use crate::sim::{City, EIGHT_WAY_DIRS, Government, Pact, Simulation, Tech, Unit, trace};

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct SettlementReservation {
    pub(in crate::sim) owner: usize,
    pub(in crate::sim) destination: (i32, i32),
    pub(in crate::sim) worker: Option<(i32, i32)>,
}

#[derive(Clone)]
pub(in crate::sim) struct CitySite {
    pub(in crate::sim) value: f64,
    pub(in crate::sim) worker: Option<(i32, i32)>,
}

/// The original stops settling at this many cities (`0x447efc`).
const MOST_CITIES: usize = 512;

type ScoredCitySite = ((i32, i32), Vec<(i32, i32)>, f64);

pub(in crate::sim) struct CitySiteSearchContext<'a> {
    pub(in crate::sim) government: Government,
    pub(in crate::sim) reservations: &'a [i32],
    pub(in crate::sim) hostile_military: Option<&'a [bool]>,
    pub(in crate::sim) city_distance_blocked: Option<&'a [bool]>,
}

impl Simulation {
    /// Starts a founder-planning pass: settlement maps are cached until
    /// `end_founder_phase`, even outside the advisor cache.
    pub(in crate::sim) fn begin_founder_phase(&mut self) {
        self.founder_phase = true;
    }

    pub(in crate::sim) fn end_founder_phase(&mut self) {
        self.founder_phase = false;
    }

    pub(in crate::sim) fn advisor_city_site_result_with_threat_map(
        &self,
        founder: &Unit,
        x: i32,
        y: i32,
        context: &CitySiteSearchContext<'_>,
    ) -> Option<CitySite> {
        self.advisor_city_site_result_impl(founder, x, y, context)
    }

    fn advisor_city_site_result_impl(
        &self,
        founder: &Unit,
        x: i32,
        y: i32,
        context: &CitySiteSearchContext<'_>,
    ) -> Option<CitySite> {
        let cacheable = self.ai.advisor_cache.active()
            && matches!(founder.id, UnitId::VIRTUAL | UnitId::VIRTUAL_MAX)
            && self.unit_by_id(founder.id).is_none();
        if !cacheable {
            return self.city_site_result_impl(founder.owner, x, y, context);
        }
        let index = self.map_wrap.index(x, y);
        if let Some(cached) = self
            .ai
            .advisor_cache
            .memos()
            .virtual_city_site(founder.owner, index)
        {
            self.trace.count_operation("settlement.site_cache_hits", 1);
            return cached;
        }
        self.trace
            .count_operation("settlement.site_cache_misses", 1);
        let result = self.city_site_result_impl(founder.owner, x, y, context);
        self.ai.advisor_cache.memos().remember_virtual_city_site(
            founder.owner,
            index,
            self.tiles.len(),
            result.clone(),
        );
        result
    }

    fn advisor_virtual_city_tile_yield(
        &self,
        city: &City,
        x: i32,
        y: i32,
        government: Government,
    ) -> (i32, i32, i32) {
        if !self.ai.advisor_cache.active() && !self.founder_phase {
            return self.city_tile_yields_under_government(city, x, y, false, None, government);
        }
        let owner = city.owner;
        let index = self.map_wrap.index(x, y);
        if let Some(output) = self
            .ai
            .advisor_cache
            .memos()
            .virtual_city_tile_yield(owner, government, index)
        {
            self.trace
                .count_operation("settlement.tile_yield_cache_hits", 1);
            return output;
        }
        self.trace
            .count_operation("settlement.tile_yield_cache_misses", 1);
        let output = self.city_tile_yields_under_government(city, x, y, false, None, government);
        self.ai
            .advisor_cache
            .memos()
            .remember_virtual_city_tile_yield(owner, government, index, self.tiles.len(), output);
        output
    }

    pub(in crate::sim) fn clear_founder_phase_maps(&mut self) {
        self.ai.advisor_cache.clear_founder_maps();
    }

    pub(in crate::sim) fn settlement_citymap(
        &self,
        owner: usize,
        except: Option<UnitId>,
    ) -> Vec<i32> {
        let cache = self.founder_phase || self.ai.advisor_cache.active();
        let cached = cache
            .then(|| self.ai.advisor_cache.memos().settlement_base())
            .flatten();
        let mut map = cached.unwrap_or_else(|| {
            let mut map = vec![0; self.tiles.len()];
            for city in &self.cities {
                for (_, _, x, y) in self.map_city_radius_at(city.x, city.y) {
                    let index = self.map_wrap.index(x, y);
                    if map[index] >= 0 {
                        map[index] += 1;
                    }
                }
                for &(x, y) in &city.worked_tiles {
                    map[self.map_wrap.index(x, y)] = -1;
                }
                map[self.map_wrap.index(city.x, city.y)] = -1;
            }
            if cache {
                self.ai
                    .advisor_cache
                    .memos()
                    .remember_settlement_base(map.clone());
            }
            map
        });
        for (&id, reservation) in &self.ai.memory.settlement_targets {
            if reservation.owner != owner
                || Some(id) == except
                || !self
                    .units
                    .iter()
                    .any(|unit| unit.id == id && unit.owner == owner && unit.kind.stats().can_found)
            {
                continue;
            }
            for (_, _, x, y) in
                self.map_city_radius_at(reservation.destination.0, reservation.destination.1)
            {
                let index = self.map_wrap.index(x, y);
                if map[index] >= 0 {
                    map[index] += 1;
                }
            }
            map[self
                .map_wrap
                .index(reservation.destination.0, reservation.destination.1)] = -1;
            if let Some((x, y)) = reservation.worker {
                map[self.map_wrap.index(x, y)] = -1;
            }
        }
        map
    }

    pub(in crate::sim) fn prune_settlement_reservations(&mut self, owner: usize) {
        let invalid: Vec<_> = self
            .ai
            .memory
            .settlement_targets
            .iter()
            .filter_map(|(&id, reservation)| {
                let valid_unit = self.units.iter().any(|unit| {
                    unit.id == id && unit.owner == reservation.owner && unit.kind.stats().can_found
                });
                (!valid_unit).then_some(id)
            })
            .collect();
        for id in invalid {
            self.ai.memory.settlement_targets.remove(&id);
            self.goto_orders.cancel(id);
            self.ai.memory.worker_tasks.remove(&id);
        }
        // citymap_turn_init rebuilds future centers and crowding, but the
        // extra first-worker reservation exists only in the assignment turn.
        for reservation in self
            .ai
            .memory
            .settlement_targets
            .values_mut()
            .filter(|entry| entry.owner == owner)
        {
            reservation.worker = None;
        }
    }

    pub(in crate::sim) fn reserve_settlement_site(
        &mut self,
        founder: &Unit,
        destination: (i32, i32),
    ) {
        let government = self.ai_goal_government(founder.owner);
        let map = self.settlement_citymap(founder.owner, Some(founder.id));
        if let Some(site) = self.city_site_result(
            founder.owner,
            destination.0,
            destination.1,
            government,
            &map,
        ) {
            use std::collections::HashSet;
            let nearest_city = self
                .cities
                .iter()
                .map(|city| {
                    (
                        self.map_distance(destination.0, destination.1, city.x, city.y),
                        city.id,
                    )
                })
                .min();
            let candidate_radius: HashSet<_> = self
                .map_city_radius_at(destination.0, destination.1)
                .map(|(_, _, x, y)| self.map_wrap.index(x, y))
                .collect();
            let city_radius_overlap_tiles = self
                .cities
                .iter()
                .map(|city| {
                    self.map_city_radius_at(city.x, city.y)
                        .filter(|(_, _, x, y)| {
                            candidate_radius.contains(&self.map_wrap.index(*x, *y))
                        })
                        .count()
                })
                .sum();
            let travel_distance =
                self.map_distance(founder.x, founder.y, destination.0, destination.1);
            self.trace.emit(
                self.turn,
                || {
                    vec![
                        trace::Entity::Unit(founder.id),
                        trace::Entity::Civilization(founder.owner),
                    ]
                },
                || observations::SiteSelected {
                    destination,
                    score: site.value,
                    travel_distance,
                    nearest_city_id: nearest_city.map(|(_, id)| id),
                    nearest_city_distance: nearest_city.map(|(distance, _)| distance),
                    city_radius_overlap_tiles,
                    first_worker_tile: site.worker,
                },
            );
            self.ai.memory.worker_tasks.remove(&founder.id);
            self.goto_orders.set(founder.id, destination);
            self.ai.memory.settlement_targets.insert(
                founder.id,
                SettlementReservation {
                    owner: founder.owner,
                    destination,
                    worker: site.worker,
                },
            );
        }
    }

    #[cfg(test)]
    pub(in crate::sim) fn run_ai_founder(&mut self, founder: &Unit) {
        let improvement = if founder.kind.stats().can_work {
            self.worker_improvement_want(founder)
        } else {
            0.0
        };
        if !self.run_ai_founder_with_improvement(founder, improvement) {
            self.run_auto_worker(founder.id);
        }
    }

    pub(in crate::sim) fn run_ai_founder_with_improvement(
        &mut self,
        founder: &Unit,
        improvement: f32,
    ) -> bool {
        if let Some(reservation) = self.ai.memory.settlement_targets.get(&founder.id).copied() {
            if reservation.owner != founder.owner
                || !self.can_found_at(reservation.destination.0, reservation.destination.1)
            {
                self.ai.memory.settlement_targets.remove(&founder.id);
                self.goto_orders.cancel(founder.id);
                self.ai.memory.worker_tasks.remove(&founder.id);
                self.release_ai_ferry(founder.id);
                return true; // daisettler.c BUILD_CITY cancels without same-turn recursion.
            }
            let path = self.path_for_unit(
                founder,
                reservation.destination.0,
                reservation.destination.1,
            );
            if founder.transport.is_none()
                && (!path.is_empty() || (founder.x, founder.y) == reservation.destination)
            {
                self.release_ai_ferry(founder.id);
            }
            // Temporary route obstruction does not abandon an assigned city
            // mission; Freeciv waits for its ferry/route to become available.
            self.ai_guard_for_destination(
                founder.id,
                reservation.destination.0,
                reservation.destination.1,
            );
            self.follow_grid_path(founder.id, path);
            if self.units.iter().any(|unit| {
                unit.id == founder.id
                    && unit.moves_left > 0
                    && (unit.x, unit.y) == reservation.destination
            }) {
                self.found_city(founder.id);
                self.ai.memory.settlement_targets.remove(&founder.id);
            }
            return true;
        }
        if founder.work_left > 0 {
            return false;
        }
        let (city, expanded_tiles, viable_candidates) = self.best_city_site_with_stats(founder);
        self.trace.emit(
            self.turn,
            || {
                vec![
                    trace::Entity::Unit(founder.id),
                    trace::Entity::Civilization(founder.owner),
                ]
            },
            || observations::SiteSearchCompleted {
                expanded_tiles,
                viable_candidates,
                selected: city.is_some(),
            },
        );
        // daisettler.c:dai_auto_settler_run chooses a city only when its
        // adv_want is STRICTLY greater; equal wants keep terrain work.
        if let Some((destination, path, _)) = city.filter(|(_, _, want)| *want as f32 > improvement)
        {
            if founder.transport.is_none() {
                self.release_ai_ferry(founder.id);
            }
            self.reserve_settlement_site(founder, destination);
            self.ai_guard_for_destination(founder.id, destination.0, destination.1);
            self.follow_grid_path(founder.id, path);
            if self.units.iter().any(|unit| {
                unit.id == founder.id && unit.moves_left > 0 && (unit.x, unit.y) == destination
            }) {
                self.found_city(founder.id);
                self.ai.memory.settlement_targets.remove(&founder.id);
            }
            true
        } else {
            if improvement > 0.0 {
                self.release_ai_ferry(founder.id);
            }
            false
        }
    }

    pub(in crate::sim) fn best_city_site(&self, founder: &Unit) -> Option<ScoredCitySite> {
        self.best_city_site_with_stats(founder).0
    }

    fn best_city_site_with_stats(&self, founder: &Unit) -> (Option<ScoredCitySite>, u64, u64) {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let settings = crate::rules::engine_rules::SettlementAiSettings::campaign();
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("settlement.best_city_site");
        self.trace.count_operation("settlement.site_searches", 1);
        let government = self.ai_goal_government(founder.owner);
        let reservations = self.settlement_citymap(founder.owner, Some(founder.id));
        let cache_spacing = self.founder_phase || self.ai.advisor_cache.active();
        let cached = cache_spacing
            .then(|| self.ai.advisor_cache.memos().settlement_spacing())
            .flatten();
        let city_distance_blocked = cached.unwrap_or_else(|| {
            let spacing: std::sync::Arc<[bool]> = self.city_distance_blocked_map().into();
            if cache_spacing {
                self.ai
                    .advisor_cache
                    .memos()
                    .remember_settlement_spacing(spacing.clone());
            }
            spacing
        });
        let start = self.map_wrap.index(founder.x, founder.y);
        let (_, _, blocked_land, hostile_military) =
            self.settlement_route_blocked_tiles(founder.owner);
        // Reject founding sites inside active war zones (within 3 tiles of an
        // at-war enemy combat unit) to stop unescorted Settlers from repeatedly
        // founding pop-1 cities that get immediately razed.
        let mut war_zone = vec![false; self.tiles.len()];
        for u in &self.units {
            if self.at_war(founder.owner, u.owner) && u.kind.stats().attack > 0 {
                let ux = u.x;
                let uy = u.y;
                for dy in -3..=3 {
                    for dx in -6..=6 {
                        if let Some((tx, ty)) = self.map_wrap.eight_way_offset(ux, uy, dx, dy)
                            && self.map_wrap.step_distance(ux, uy, tx, ty) <= 3
                        {
                            war_zone[self.map_wrap.index(tx, ty)] = true;
                        }
                    }
                }
            }
        }
        let context = CitySiteSearchContext {
            government,
            reservations: &reservations,
            hostile_military: Some(&hostile_military),
            city_distance_blocked: Some(&city_distance_blocked),
        };
        let route_zone_cache = WorkerRouteZoneCache::new(self);
        let movement_profile = self.worker_route_movement_profile(founder.kind);
        let mut costs = vec![i32::MAX; self.tiles.len()];
        let mut previous = vec![None; self.tiles.len()];
        costs[start] = 0;
        let mut queue = BinaryHeap::from([Reverse((0, start))]);
        let mut best = None;
        let mut best_score = 0.0;
        let mut best_turn = 0;
        let mut traveler = founder.clone();
        let allowance = self.unit_move_rate(founder).max(1);
        let mut expanded = 0_u64;
        let mut viable_candidates = 0_u64;
        while let Some(Reverse((cost, index))) = queue.pop() {
            if cost != costs[index] {
                continue;
            }
            expanded += 1;
            let (x, y) = self.map_wrap.position(index);
            let turns = cost / allowance;
            if !war_zone[index]
                && let Some(site) =
                    self.advisor_city_site_result_with_threat_map(founder, x, y, &context)
            {
                let mut total_radius = 0_usize;
                let mut unshared = 0_usize;
                for (_, _, tx, ty) in self.map_city_radius_at(x, y) {
                    total_radius += 1;
                    if reservations[self.map_wrap.index(tx, ty)] == 0 {
                        unshared += 1;
                    }
                }
                // Avoid cramped "chicken-pox" filler cities that heavily
                // overlap existing or reserved city radii.
                if total_radius >= 12 && unshared < 12 {
                    continue;
                }
                let overlap_factor = if total_radius > 0 && unshared < total_radius {
                    let ratio = unshared as f64 / total_radius as f64;
                    ratio * ratio
                } else {
                    1.0
                };
                viable_candidates += 1;
                let score = site.value
                    * overlap_factor
                    * ((settings.discount_period - 1) as f64 / settings.discount_period as f64)
                        .powi(settings.perfection * turns)
                    - f64::from(crate::sim::action_rules::unit_build_cost(founder.kind));
                if score > best_score {
                    best = Some(index);
                    best_score = score;
                    best_turn = turns;
                }
                if best_score > f64::from(settings.good_enough)
                    && turns > allowance
                    && best_turn < turns
                {
                    break;
                }
            }
            (traveler.x, traveler.y) = (x, y);
            let remaining =
                crate::sim::movement::remaining_moves_after(cost, founder.moves_left, allowance);
            traveler.moves_left = remaining;
            for (nx, ny, step, direction) in
                self.settler_land_steps(&traveler, &blocked_land, &movement_profile)
            {
                let next = self.map_wrap.index(nx, ny);
                let next_cost = cost + step.min(remaining);
                if next_cost < costs[next] {
                    costs[next] = next_cost;
                    previous[next] = Some((index, direction));
                    queue.push(Reverse((next_cost, next)));
                }
            }
        }
        self.trace
            .count_operation("settlement.site_search_expansions", expanded);
        let (zoc_cache_hits, allied_cache_hits) = route_zone_cache.cache_hits();
        self.trace
            .count_operation("settlement.site_route_zoc_cache_hits", zoc_cache_hits);
        self.trace
            .count_operation("settlement.site_route_allied_cache_hits", allied_cache_hits);

        let result = best.and_then(|destination| {
            let (_, path) = reconstruct_path_to_root(&previous, destination)?;
            Some((self.map_wrap.position(destination), path, best_score))
        });
        (result, expanded, viable_candidates)
    }

    pub(in crate::sim) fn settler_land_steps<'a>(
        &'a self,
        traveler: &'a Unit,
        blocked_land: &'a [bool],
        movement_profile: &'a WorkerRouteMovementProfile,
    ) -> impl Iterator<Item = (i32, i32, i32, (i32, i32))> + 'a {
        // All callers search for a founder. The treaty check only rejects
        // occupied tiles, which blocked_land already covers.
        debug_assert!(traveler.kind.is_civilian());
        EIGHT_WAY_DIRS.into_iter().filter_map(move |direction| {
            let (dx, dy) = direction;
            let (nx, ny) = self
                .map_wrap
                .eight_way_offset(traveler.x, traveler.y, dx, dy)?;
            if blocked_land[self.map_wrap.index(nx, ny)] {
                return None;
            }
            self.movement_cost_with_profile(traveler, nx, ny, &movement_profile.step)
                .map(|step| (nx, ny, step, direction))
        })
    }

    pub(in crate::sim) fn settlement_route_blocked_tiles(
        &self,
        owner: usize,
    ) -> (Vec<bool>, Vec<bool>, Vec<bool>, Vec<bool>) {
        let mut blocked_units = vec![false; self.tiles.len()];
        let mut hostile_military = vec![false; self.tiles.len()];
        for unit in &self.units {
            if unit.owner != owner {
                blocked_units[self.map_wrap.index(unit.x, unit.y)] = true;
            }
            if unit.kind.is_military() && self.at_war(unit.owner, owner) {
                hostile_military[self.map_wrap.index(unit.x, unit.y)] = true;
            }
        }
        let mut blocked_cities = vec![false; self.tiles.len()];
        for city in &self.cities {
            if city.owner != owner {
                blocked_cities[self.map_wrap.index(city.x, city.y)] = true;
            }
        }
        let mut blocked_land = blocked_units.clone();
        for (land, &city) in blocked_land.iter_mut().zip(&blocked_cities) {
            *land |= city;
        }
        (
            blocked_units,
            blocked_cities,
            blocked_land,
            hostile_military,
        )
    }

    #[cfg(test)]
    pub(in crate::sim) fn city_site_value(&self, owner: usize, x: i32, y: i32) -> Option<f64> {
        let government = self.ai_goal_government(owner);
        let reservations = self.settlement_citymap(owner, None);
        self.city_site_result(owner, x, y, government, &reservations)
            .map(|site| site.value)
    }

    pub(in crate::sim) fn city_site_result(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        government: Government,
        reservations: &[i32],
    ) -> Option<CitySite> {
        self.city_site_result_impl(
            owner,
            x,
            y,
            &CitySiteSearchContext {
                government,
                reservations,
                hostile_military: None,
                city_distance_blocked: None,
            },
        )
    }

    /// Whether `owner` could still found a city on the landmass `land`, and
    /// whether it could anywhere. No more than 512 cities may stand.
    pub(in crate::sim) fn free_city_sites(
        &self,
        owner: usize,
        land: Option<usize>,
    ) -> (bool, bool) {
        if self.cities.len() >= MOST_CITIES {
            return (false, false);
        }
        let reservations = self.settlement_citymap(owner, None);
        let blocked = self.city_distance_blocked_map();
        let context = CitySiteSearchContext {
            government: self.ai_goal_government(owner),
            reservations: &reservations,
            hostile_military: None,
            city_distance_blocked: Some(&blocked),
        };
        let labels = self.continent_labels();
        let site_among = |wanted: &dyn Fn(usize) -> bool| {
            labels.iter().enumerate().any(|(index, &label)| {
                let (x, y) = self.map_wrap.position(index);
                label != 0
                    && wanted(label)
                    && self.tiles[index].owner.is_none_or(|holder| holder == owner)
                    && self.city_site_result_impl(owner, x, y, &context).is_some()
            })
        };
        let here = land.is_some_and(|land| site_among(&|label| label == land));
        (here, here || site_among(&|label| Some(label) != land))
    }

    /// Marks every tile too close to an existing city for founding. Build this
    /// once per settlement search so candidate evaluation is constant-time in
    /// city count, matching Freeciv's map-based city spacing checks.
    pub(in crate::sim) fn city_distance_blocked_map(&self) -> Vec<bool> {
        let mut blocked = vec![false; self.tiles.len()];
        let mut visited = vec![0_usize; self.tiles.len()];
        let mut frontier = Vec::new();
        let mut next = Vec::new();

        for (city_index, city) in self.cities.iter().enumerate() {
            let epoch = city_index + 1;
            let center = self.map_wrap.index(city.x, city.y);
            visited[center] = epoch;
            blocked[center] = true;
            frontier.clear();
            frontier.push(center);

            // The ruleset's citymindist defines how far to expand the
            // forbidden zone from each existing city center.
            for _ in
                1..crate::sim::economy::ruleset::CityEconomySettings::campaign().city_min_distance
            {
                next.clear();
                for &index in &frontier {
                    let (x, y) = self.map_wrap.position(index);
                    for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                        let neighbor = self.map_wrap.index(nx, ny);
                        if visited[neighbor] == epoch {
                            continue;
                        }
                        visited[neighbor] = epoch;
                        blocked[neighbor] = true;
                        next.push(neighbor);
                    }
                }
                std::mem::swap(&mut frontier, &mut next);
            }
        }
        blocked
    }

    fn city_site_result_impl(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        context: &CitySiteSearchContext<'_>,
    ) -> Option<CitySite> {
        let settings = crate::rules::engine_rules::SettlementAiSettings::campaign();
        self.trace
            .count_operation("settlement.site_candidate_evaluations", 1);
        let tile = self.tile(x, y);
        let can_found = tile.terrain.allows_city()
            && context.city_distance_blocked.map_or_else(
                || self.can_found_at(x, y),
                |blocked| !blocked[self.map_wrap.index(x, y)],
            );
        if !can_found
            || self
                .map_city_radius_at(x, y)
                .any(|(_, _, tx, ty)| context.reservations[self.map_wrap.index(tx, ty)] < 0)
            || tile
                .owner
                .is_some_and(|other| other != owner && self.pact(owner, other) == Pact::Peace)
            || std::iter::once((x, y))
                .chain(self.map_wrap.eight_way_neighbors(x, y))
                .any(|(tx, ty)| {
                    context.hostile_military.map_or_else(
                        || {
                            self.any_unit_at(tx, ty, |unit| {
                                unit.kind.is_military() && self.at_war(unit.owner, owner)
                            })
                        },
                        |tiles| tiles[self.map_wrap.index(tx, ty)],
                    )
                })
        {
            return None;
        }
        let city = City::new(CityId::VIRTUAL_MAX, owner, x, y, String::new(), self.turn);
        // Freeciv's advdata uses 1 when research is no longer useful, and
        // TRADE_WEIGHTING * 1.2 otherwise. Civ2Civ3 has no Tech_Parasite
        // effect, so Future Tech is the only false case in this campaign.
        let science = if self.players[owner].researching == Tech::FUTURE {
            f64::from(settings.no_research_priority)
        } else {
            f64::from(settings.trade_priority) * f64::from(settings.research_priority_percent)
                / 100.0
        };
        let weighted = |(food, shields, trade): (i32, i32, i32), reservation: i32| {
            let weighted =
                f64::from(food * settings.food_priority + shields * settings.shield_priority)
                    + f64::from(trade) * science;
            // cityresult_fill stores the weighted total as int, balances it
            // by integer PERFECTION / 2, then doubles food tiles at 2+ food.
            let mut value = weighted as i32 * (settings.perfection / 2);
            if food >= settings.growth_food_threshold {
                value *= 2;
            }
            if value > 0 {
                value -= (reservation * settings.growth_priority).min(value - 1);
            }
            value
        };
        let reserved = |tx, ty| context.reservations[self.map_wrap.index(tx, ty)];
        let center =
            self.city_tile_yields_under_government(&city, x, y, true, None, context.government);
        let mut best = None;
        let mut remaining = 0;
        let mut radius_tiles_scored = 0_u64;
        // daisettler.c:cityresult_fill uses native city indices and only
        // replaces best_other on a strictly greater want. Equal output
        // workers therefore use city.c:compare_iter_index, not row order.
        let _radius_profile = self
            .trace
            .profiler()
            .scope("settlement.site_scoring.radius");
        for (_, _, tx, ty) in self.map_wrap.city_radius_ordered(x, y) {
            if (tx, ty) == (x, y) || reserved(tx, ty) < 0 {
                continue;
            }
            let output = self.advisor_virtual_city_tile_yield(&city, tx, ty, context.government);
            radius_tiles_scored += 1;
            let value = weighted(output, reserved(tx, ty));
            if best.is_none_or(|(score, _, _)| value > score) {
                if let Some((score, _, _)) = best {
                    remaining += score.max(0) / settings.growth_potential_deemphasis;
                }
                best = Some((value, output, (tx, ty)));
            } else {
                remaining += value.max(0) / settings.growth_potential_deemphasis;
            }
        }
        self.trace
            .count_operation("settlement.site_radius_tiles_scored", radius_tiles_scored);
        let worker = best.map(|(_, _, tile)| tile);
        let (best_value, best_output, _) = best.unwrap_or((0, (0, 0, 0), (x, y)));
        if center.0 + best_output.0 <= Self::citizen_food_cost() || center.1 + best_output.1 == 0 {
            return None;
        }
        let gross_shields = center.1 + best_output.1;
        let gross_trade = center.2 + best_output.2;
        let (net_shields, net_trade) =
            self.city_output_after_waste(&city, gross_shields, gross_trade, context.government);
        let total = (weighted(center, reserved(x, y)) + best_value
            - settings.shield_priority * (gross_shields - net_shields)
            - (science * f64::from(gross_trade - net_trade)) as i32)
            .max(0);
        let mut total = total as f32;
        // daisettler.c preserves integer division order, including its float
        // defense tie-breaker and integer per-tile growth rounding.
        let mut defense = 10 + tile.terrain.defense_bonus() / 10;
        // daisettler.c adds each extra's defense; CivCraft's bases defend
        // through effect-table DefendBonus, so read those for a Ground
        // attacker (the class fort_defense and fortress_defense address).
        defense += defense * self.base_defend_bonus_at(x, y, crate::sim::UnitKind::Warrior) / 100;
        total += 100.0 / (total + 1.0) * (100 / defense * settings.defense_emphasis) as f32;
        if self
            .map_wrap
            .eight_way_neighbors(x, y)
            .any(|(nx, ny)| self.tile(nx, ny).terrain.is_water())
        {
            total += total * settings.naval_emphasis as f32 / 100.0;
        }
        Some(CitySite {
            value: f64::from(total + remaining as f32),
            worker,
        })
    }
}

#[cfg(test)]
mod tests;
