//! Where computer nations send their Settlers.

use crate::sim::UnitId;
use crate::sim::movement::WorkerRouteMovementProfile;
use crate::sim::pathfinding::reconstruct_path_to_root;
use crate::sim::settler_danger::{Barbarians, CLOSE_DANGER, DANGER};
use crate::sim::site_score::{SiteRules, SiteScores};
pub(in crate::sim) mod observations;

use crate::sim::{EIGHT_WAY_DIRS, Simulation, Unit, UnitState, trace};

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct SettlementReservation {
    pub(in crate::sim) owner: usize,
    pub(in crate::sim) destination: (i32, i32),
    /// Older games held the new city's first tile here. Always empty now.
    pub(in crate::sim) worker: Option<(i32, i32)>,
}

/// The original stops settling at this many cities (`0x447efc`).
const MOST_CITIES: usize = 512;

/// A site must be this far from where another Settler is going (`0x44f62b`).
const SITE_SPACING: i32 = 5;

/// A site a Settler can walk to.
pub(in crate::sim) struct CitySite {
    pub(in crate::sim) at: (i32, i32),
    pub(in crate::sim) path: Vec<(i32, i32)>,
    pub(in crate::sim) score: i32,
}

/// What one Settler weighs sites with.
pub(in crate::sim) struct SiteSearch {
    scores: SiteScores,
    /// Where the nation's other Settlers are going.
    claims: Vec<(i32, i32)>,
}

/// How far each tile is from a Settler over land.
pub(super) struct SettlerRoutes {
    pub(super) costs: Vec<i32>,
    pub(super) previous: Vec<Option<(usize, (i32, i32))>>,
}

impl SiteSearch {
    pub(in crate::sim) fn new(sim: &Simulation, founder: &Unit) -> Self {
        let claims = sim
            .ai
            .memory
            .settlement_targets
            .iter()
            .filter(|&(&id, claim)| claim.owner == founder.owner && id != founder.id)
            .map(|(_, claim)| claim.destination)
            .collect();
        Self {
            scores: SiteScores::new(sim, founder.owner),
            claims,
        }
    }

    /// The worth of a site the Settler may go to.
    pub(in crate::sim) fn score(&self, sim: &Simulation, (x, y): (i32, i32)) -> Option<i32> {
        if self
            .claims
            .iter()
            .any(|claim| sim.civ3_distance(x, y, claim.0, claim.1) < SITE_SPACING)
        {
            return None;
        }
        self.scores.score(sim, (x, y))
    }
}

impl Simulation {
    pub(in crate::sim) fn prune_settlement_reservations(&mut self) {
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
            self.forget_settlement_site(id);
        }
    }

    fn forget_settlement_site(&mut self, founder: UnitId) {
        self.ai.memory.settlement_targets.remove(&founder);
        self.goto_orders.cancel(founder);
        self.ai.memory.worker_tasks.remove(&founder);
    }

    /// Sends a Settler to a site, which the nation's other Settlers then
    /// keep away from.
    pub(in crate::sim) fn reserve_settlement_site(
        &mut self,
        founder: &Unit,
        destination: (i32, i32),
        score: i32,
    ) {
        use std::collections::HashSet;
        if self
            .ai
            .memory
            .settlement_targets
            .get(&founder.id)
            .is_some_and(|claim| claim.destination == destination)
        {
            return;
        }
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
                    .filter(|(_, _, x, y)| candidate_radius.contains(&self.map_wrap.index(*x, *y)))
                    .count()
            })
            .sum();
        let travel_distance = self.map_distance(founder.x, founder.y, destination.0, destination.1);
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
                score,
                travel_distance,
                nearest_city_id: nearest_city.map(|(_, id)| id),
                nearest_city_distance: nearest_city.map(|(distance, _)| distance),
                city_radius_overlap_tiles,
            },
        );
        self.ai.memory.worker_tasks.remove(&founder.id);
        self.goto_orders.set(founder.id, destination);
        self.ai.memory.settlement_targets.insert(
            founder.id,
            SettlementReservation {
                owner: founder.owner,
                destination,
                worker: None,
            },
        );
    }

    /// Moves one Settler of a computer nation (`0x4619a0`).
    pub(in crate::sim) fn run_ai_founder(&mut self, founder: &Unit) {
        let here = (founder.x, founder.y);
        if self.cities_owned_by(founder.owner).next().is_none()
            && self.founding_blocker(founder).is_none()
        {
            self.found_settlement(founder.id);
            return;
        }
        if self.tile(founder.x, founder.y).terrain.is_water() {
            return; // The ship decides.
        }
        if self.enough_cities(founder.owner) {
            self.retire_settler(founder);
            return;
        }
        self.call_escort(founder.id);
        if self.is_fleeing(founder) && self.escort_beside(founder).is_none() {
            if self.settler_in_danger(founder, DANGER, Barbarians::All) {
                self.flee_to_city(founder);
                return;
            }
            self.goto_orders.cancel(founder.id);
        }
        // One bound overseas waits in its city for the ship. Any other weighs
        // the land afresh every turn (`0x4699b3`).
        if let Some(claim) = self.ai.memory.settlement_targets.get(&founder.id)
            && self.city_at(founder.x, founder.y).is_some()
            && self.lies_overseas(founder, claim.destination)
            && self.can_found_at(claim.destination.0, claim.destination.1)
        {
            return;
        }
        let (site, reached) = self.search_city_site(founder);
        self.trace.emit(
            self.turn,
            || {
                vec![
                    trace::Entity::Unit(founder.id),
                    trace::Entity::Civilization(founder.owner),
                ]
            },
            || observations::SiteSearchCompleted {
                expanded_tiles: reached,
                selected: site.is_some(),
            },
        );
        let found_now = site.as_ref().is_some_and(|site| site.at == here)
            && !self.settler_in_danger(founder, DANGER, Barbarians::None);
        if !found_now && self.mind_the_danger(founder) {
            return;
        }
        let Some(site) = site else {
            self.forget_settlement_site(founder.id);
            self.shelter_in_city(founder);
            return;
        };
        if founder.transport.is_none() {
            self.release_ai_ferry(founder.id);
        }
        self.reserve_settlement_site(founder, site.at, site.score);
        self.walk_to_site(founder, site.at, site.path);
    }

    /// Whether the Settler stays or flees instead of going on (`0x461ce3`).
    fn mind_the_danger(&mut self, founder: &Unit) -> bool {
        let escort = self.escort_beside(founder);
        let recovering = escort.is_some_and(|escort| self.escort_is_recovering(escort));
        let ready = escort.is_some_and(|escort| escort.moves_left > 0) && !recovering;
        if ready || !self.settler_in_danger(founder, DANGER, Barbarians::NotQuietCamps) {
            // Out of danger, it still waits for its escort to recover.
            return recovering;
        }
        let alone = escort.is_none();
        self.forget_settlement_site(founder.id);
        self.release_ai_ferry(founder.id);
        if alone && self.settler_in_danger(founder, CLOSE_DANGER, Barbarians::NotQuietCamps) {
            self.flee_to_city(founder);
        }
        true
    }

    #[cfg(test)]
    pub(in crate::sim) fn best_city_site(&self, founder: &Unit) -> Option<CitySite> {
        self.search_city_site(founder).0
    }

    /// Where the Settler would walk now, and how many tiles it could walk
    /// to: a site close by, or failing that and a ship to take it, the
    /// nearest on its landmass.
    fn search_city_site(&self, founder: &Unit) -> (Option<CitySite>, u64) {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("settlement.best_city_site");
        self.trace.count_operation("settlement.site_searches", 1);
        let search = SiteSearch::new(self, founder);
        let routes = self.settler_routes(founder);
        let site = self
            .nearby_city_site(founder, &search, &routes)
            .or_else(|| {
                if self.best_settlement_ferry(founder, |_| false).is_some() {
                    return None;
                }
                self.nearest_city_site(founder, &search, &routes)
            })
            .and_then(|(at, score)| {
                let goal = self.map_wrap.index(at.0, at.1);
                let (_, path) = reconstruct_path_to_root(&routes.previous, goal)?;
                Some(CitySite { at, path, score })
            });
        let reached = routes.costs.iter().filter(|&&cost| cost != i32::MAX);
        (site, reached.count() as u64)
    }

    /// Whether the Settler has a site it can walk to within a few turns, and
    /// so needs no ship.
    pub(in crate::sim) fn has_city_site_nearby(&self, founder: &Unit) -> bool {
        self.nearby_city_site(
            founder,
            &SiteSearch::new(self, founder),
            &self.settler_routes(founder),
        )
        .is_some()
    }

    /// The best site within four tiles and four turns on the nation's own
    /// land, or three elsewhere (`0x461a9d`). Of equals the first stands,
    /// and the Settler's own tile is the first of all.
    fn nearby_city_site(
        &self,
        founder: &Unit,
        search: &SiteSearch,
        routes: &SettlerRoutes,
    ) -> Option<((i32, i32), i32)> {
        let here = (founder.x, founder.y);
        let land = self.landmass(here.0, here.1)?;
        let labels = self.continent_labels();
        let at_home = self.tile(here.0, here.1).owner == Some(founder.owner);
        let reach = if at_home { 4 } else { 3 };
        let full = self.unit_move_rate(founder).max(1);
        let left = founder.moves_left.clamp(0, full);
        let mut best: Option<((i32, i32), i32)> = None;
        for (_, index) in self.tiles_round(here, ((2 * reach + 1) * (2 * reach + 1)) as usize) {
            let cost = routes.costs[index];
            if labels[index] != land || cost == i32::MAX {
                continue;
            }
            let turns = if cost <= 0 {
                0
            } else {
                (cost + full - left - 1) / full + 1
            };
            let at = self.map_wrap.position(index);
            if turns <= reach
                && let Some(score) = search.score(self, at)
                && best.is_none_or(|(_, most)| score > most)
            {
                best = Some((at, score));
            }
        }
        best
    }

    /// The site on the landmass that takes least walking (`0x462008`); of
    /// those as near, the best.
    fn nearest_city_site(
        &self,
        founder: &Unit,
        search: &SiteSearch,
        routes: &SettlerRoutes,
    ) -> Option<((i32, i32), i32)> {
        let land = self.landmass(founder.x, founder.y)?;
        let labels = self.continent_labels();
        let mut best: Option<(i32, i32, (i32, i32))> = None;
        for (index, &cost) in routes.costs.iter().enumerate() {
            if labels[index] != land
                || cost == i32::MAX
                || best.is_some_and(|(least, _, _)| cost > least)
            {
                continue;
            }
            let at = self.map_wrap.position(index);
            if let Some(score) = search.score(self, at)
                && best.is_none_or(|(least, most, _)| cost < least || score > most)
            {
                best = Some((cost, score, at));
            }
        }
        best.map(|(_, score, at)| (at, score))
    }

    fn settler_routes(&self, founder: &Unit) -> SettlerRoutes {
        self.settler_routes_past(founder, &self.settler_blocked_tiles(founder.owner))
    }

    pub(super) fn settler_routes_past(
        &self,
        founder: &Unit,
        blocked_land: &[bool],
    ) -> SettlerRoutes {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let movement_profile = self.worker_route_movement_profile(founder.kind);
        let allowance = self.unit_move_rate(founder).max(1);
        let start = self.map_wrap.index(founder.x, founder.y);
        let mut costs = vec![i32::MAX; self.tiles.len()];
        let mut previous = vec![None; self.tiles.len()];
        costs[start] = 0;
        let mut queue = BinaryHeap::from([Reverse((0, start))]);
        let mut traveler = founder.clone();
        while let Some(Reverse((cost, index))) = queue.pop() {
            if cost != costs[index] {
                continue;
            }
            (traveler.x, traveler.y) = self.map_wrap.position(index);
            let remaining =
                crate::sim::movement::remaining_moves_after(cost, founder.moves_left, allowance);
            traveler.moves_left = remaining;
            for (nx, ny, step, direction) in
                self.settler_land_steps(&traveler, blocked_land, &movement_profile)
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
        SettlerRoutes { costs, previous }
    }

    fn lies_overseas(&self, founder: &Unit, (x, y): (i32, i32)) -> bool {
        self.landmass(founder.x, founder.y) != self.landmass(x, y)
            && self
                .map_wrap
                .eight_way_neighbors(x, y)
                .any(|(x, y)| self.tile(x, y).terrain.is_water())
    }

    fn walk_to_site(&mut self, founder: &Unit, at: (i32, i32), path: Vec<(i32, i32)>) {
        for step in path {
            if !self.step_with_escort(founder.id, step) {
                break;
            }
        }
        self.call_escort(founder.id);
        if self
            .unit_by_id(founder.id)
            .is_some_and(|unit| unit.moves_left > 0 && (unit.x, unit.y) == at)
        {
            self.found_settlement(founder.id);
        }
    }

    /// One step of a Settler. An escort beside it that could fight goes
    /// first, and the Settler follows only if it got there (`0x469570`).
    fn step_with_escort(&mut self, settler: UnitId, step: (i32, i32)) -> bool {
        let Some(unit) = self.unit_by_id(settler).filter(|unit| unit.moves_left > 0) else {
            return false;
        };
        let Some(next) = self
            .map_wrap
            .eight_way_offset(unit.x, unit.y, step.0, step.1)
        else {
            return false;
        };
        let leader = self
            .escort_beside(unit)
            .filter(|escort| escort.moves_left > 0 && escort.kind.conquests_rule().attack > 0)
            .map(|escort| escort.id);
        if let Some(leader) = leader {
            self.set_unit_state(leader, UnitState::Idle);
            self.follow_grid_path(leader, [step]);
            if self
                .unit_by_id(leader)
                .is_none_or(|leader| (leader.x, leader.y) != next)
            {
                return false;
            }
        }
        self.follow_grid_path(settler, [step]);
        self.unit_by_id(settler)
            .is_some_and(|unit| (unit.x, unit.y) == next)
    }

    pub(in crate::sim) fn found_settlement(&mut self, founder: UnitId) {
        self.found_city(founder);
        self.ai.memory.settlement_targets.remove(&founder);
    }

    /// A nation with twice the map's optimal number of cities, or with
    /// nowhere to put another, settles no more (`0x461a33`).
    pub(in crate::sim) fn enough_cities(&self, owner: usize) -> bool {
        let cities = self.cities_owned_by(owner).count() as i32;
        cities >= 2 * self.optimal_cities(owner) || !self.free_city_sites(owner, None).1
    }

    /// A Settler with nowhere to go joins a city, or disbands if the city
    /// will not have it (`0x4621f7`).
    fn retire_settler(&mut self, founder: &Unit) {
        self.forget_settlement_site(founder.id);
        self.release_ai_ferry(founder.id);
        let sheltered = self.shelter_in_city(founder);
        let Some(unit) = self.unit_by_id(founder.id).cloned() else {
            return;
        };
        let city = self
            .city_at(unit.x, unit.y)
            .filter(|city| city.owner == unit.owner)
            .map(|city| city.id);
        if let Some(city) = city {
            if unit.moves_left > 0 && !self.join_city(unit.id, city) {
                self.disband_unit(unit.id, Some(city));
            }
        } else if !sheltered {
            self.disband_unit(unit.id, None);
        }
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

    /// Tiles that hold another nation's units or cities.
    pub(in crate::sim) fn settler_blocked_tiles(&self, owner: usize) -> Vec<bool> {
        let mut blocked = vec![false; self.tiles.len()];
        let units = self.units.iter().map(|unit| (unit.owner, unit.x, unit.y));
        let cities = self.cities.iter().map(|city| (city.owner, city.x, city.y));
        for (_, x, y) in units
            .chain(cities)
            .filter(|&(holder, _, _)| holder != owner)
        {
            blocked[self.map_wrap.index(x, y)] = true;
        }
        blocked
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
        let rules = SiteRules::new(self, owner);
        let labels = self.continent_labels();
        let site_among = |wanted: &dyn Fn(usize) -> bool| {
            labels.iter().enumerate().any(|(index, &label)| {
                label != 0 && wanted(label) && rules.allow(self, self.map_wrap.position(index))
            })
        };
        let here = land.is_some_and(|land| site_among(&|label| label == land));
        (here, here || site_among(&|label| Some(label) != land))
    }
}

#[cfg(test)]
mod tests;
