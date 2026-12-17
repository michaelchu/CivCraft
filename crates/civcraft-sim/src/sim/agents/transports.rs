//! How a computer nation's transports move (`0x45c380`). They wait in port
//! for units to board, sail at their next turn however few did, and land them
//! all together.

use crate::sim::settlement::SiteSearch;
use crate::sim::ships::SeaRoutes;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::warships::FleetTurn;
use crate::sim::{BARBARIANS, City, CityId, Simulation, Unit, UnitId, campaign_move_fragments};
use std::collections::BTreeMap;

/// A landing on a landmass of fewer tiles counts twice as far.
const SMALL_LANDMASS: usize = 21;
/// Sites this many turns away beat any farther.
const SITE_TURNS: [i32; 3] = [1, 8, i32::MAX];

/// The weakest enemy city of each landmass, found once a turn.
pub(super) type WeakestCities = Option<BTreeMap<usize, CityId>>;

/// What became of the units told to land.
#[derive(PartialEq, Eq)]
enum Landing {
    Done,
    /// Someone aboard has no moves left and lands next turn.
    Waits,
    Blocked,
}

/// Where a ship would land its units.
struct Beach {
    tile: (i32, i32),
    cost: i32,
}

impl Simulation {
    /// Moves one transport for as long as that changes anything.
    pub(super) fn run_ai_transport(
        &mut self,
        id: UnitId,
        weakest: &mut WeakestCities,
        fleet: &mut FleetTurn,
    ) -> &'static str {
        let mut label = "idle";
        while let Some(ship) = self
            .unit_by_id(id)
            .filter(|ship| ship.moves_left > 0)
            .cloned()
        {
            let aboard = self.cargo_count(id);
            label = self.transport_order(&ship, weakest, fleet);
            if self.cargo_count(id) == aboard
                && self.unit_by_id(id).is_none_or(|now| {
                    (now.x, now.y, now.moves_left) == (ship.x, ship.y, ship.moves_left)
                })
            {
                break;
            }
            self.call_escorts(id);
        }
        label
    }

    fn transport_order(
        &mut self,
        ship: &Unit,
        weakest: &mut WeakestCities,
        fleet: &mut FleetTurn,
    ) -> &'static str {
        if self.recovers_here(ship) {
            self.end_voyage(ship.id);
            self.fortify_unit(ship.id);
            return "heals";
        }
        if self.waits_for_ship_escorts(ship) {
            self.fortify_unit(ship.id);
            return "awaits_escort";
        }
        if let Some(label) = self.sails_on(ship) {
            return label;
        }
        if self.waits_for_hurt_escorts(ship) {
            self.fortify_unit(ship.id);
            return "awaits_escort";
        }
        let Some(sea) = self.ship_sea(ship) else {
            return "idle";
        };
        let damaged = ship.hp < ship.max_hit_points();
        let aboard = self.cargo_of(ship.id);
        let in_city = self.city_at(ship.x, ship.y).is_some();
        let mut routes = None;
        if !aboard.is_empty() {
            let routes = routes.get_or_insert_with(|| SeaRoutes::new(self, ship));
            let settlers: Vec<&Unit> = aboard
                .iter()
                .filter(|unit| unit.kind.stats().can_found)
                .collect();
            let mut beach = None;
            if let Some(&settler) = settlers.first() {
                let site = self.best_landing_site(ship, sea, &aboard, routes);
                if let Some((site, score)) = site {
                    self.reserve_settlement_site(settler, site.tile, score);
                    beach = Some(site);
                } else if in_city {
                    self.put_ashore(&settlers);
                    return "unloads";
                }
            } else {
                let cities = weakest
                    .get_or_insert_with(|| self.weakest_enemy_cities(ship.owner))
                    .clone();
                let war = self.best_war_landing(ship, sea, &aboard, routes, &cities);
                if let Some((site, city)) = war {
                    self.ai.memory.ground_targets.insert(ship.id, city);
                    beach = Some(site);
                }
            }
            if let Some(beach) = beach
                && (!damaged || self.turns_for(ship, beach.cost) <= 1)
            {
                self.set_goto_order(ship.id, beach.tile);
                if let Some(label) = self.sails_on(ship) {
                    return label;
                }
            }
            self.end_voyage(ship.id);
            if in_city {
                self.put_ashore(&aboard.iter().collect::<Vec<_>>());
                return "unloads";
            }
        }
        if damaged {
            let routes = routes.get_or_insert_with(|| SeaRoutes::new(self, ship));
            if self.ship_heals(ship, routes) {
                return "heals";
            }
        }
        if self.waits_in_port(ship, sea, false, &mut routes) {
            return "port";
        }
        if self.stands_in_as_warship(ship) {
            return self.warship_order(ship, fleet);
        }
        if self.waits_in_port(ship, sea, true, &mut routes) {
            return "port";
        }
        let mut routes = routes.unwrap_or_else(|| SeaRoutes::new(self, ship));
        self.ship_retreats(ship, &mut routes);
        "retreats"
    }

    fn end_voyage(&mut self, ship: UnitId) {
        self.cancel_goto_order(ship);
        self.ai.memory.ground_targets.remove(&ship);
    }

    /// Follows the way the ship is on, and lands its units once beside the
    /// tile it was sent to. `None` if it is on none, or can go no farther.
    fn sails_on(&mut self, ship: &Unit) -> Option<&'static str> {
        let goal = self.goto_orders.get(ship.id)?;
        // A landing may be in a city of its own as well.
        let own_port = !self.ai.memory.ground_targets.contains_key(&ship.id)
            && self
                .city_at(goal.0, goal.1)
                .is_some_and(|city| city.owner == ship.owner);
        if own_port {
            let path = (goal != (ship.x, ship.y))
                .then(|| SeaRoutes::new(self, ship).path_to(self, goal))
                .flatten();
            if path.is_some_and(|path| self.goes_along(ship, path)) {
                return Some("sails");
            }
            self.end_voyage(ship.id);
            return None;
        }
        let beside =
            |sim: &Self, (x, y): (i32, i32)| sim.map_wrap.step_distance(x, y, goal.0, goal.1) == 1;
        let mut sailed = false;
        if self.tile(goal.0, goal.1).terrain.is_water() || self.cargo_count(ship.id) == 0 {
            self.end_voyage(ship.id);
            return None;
        }
        if !beside(self, (ship.x, ship.y)) {
            let sea = self.ship_sea(ship);
            let mut routes = SeaRoutes::new(self, ship);
            let path = self
                .approach(ship, sea, goal, &routes)
                .and_then(|(_, water)| routes.path_to(self, water));
            sailed = path.is_some_and(|path| self.goes_along(ship, path));
            if !sailed {
                self.end_voyage(ship.id);
                return None;
            }
        }
        let now = self.unit_by_id(ship.id).cloned();
        let Some(now) = now.filter(|now| beside(self, (now.x, now.y))) else {
            return Some("sails");
        };
        match self.land_all(&now, goal) {
            Landing::Waits => Some("awaits_landing"),
            Landing::Done => {
                self.end_voyage(ship.id);
                Some("lands")
            }
            Landing::Blocked => {
                self.end_voyage(ship.id);
                sailed.then_some("sails")
            }
        }
    }

    /// The water tile beside `land` that costs the ship least, and its cost.
    fn approach(
        &self,
        ship: &Unit,
        sea: Option<usize>,
        land: (i32, i32),
        routes: &SeaRoutes,
    ) -> Option<(i32, (i32, i32))> {
        if self.map_wrap.step_distance(ship.x, ship.y, land.0, land.1) == 1 {
            return Some((0, (ship.x, ship.y)));
        }
        let seas = self.ocean_labels();
        self.map_wrap
            .eight_way_neighbors(land.0, land.1)
            .filter_map(|at| {
                let index = self.map_wrap.index(at.0, at.1);
                (Some(seas[index]) == sea).then_some(())?;
                Some((routes.cost(index)?, at))
            })
            .min_by_key(|&(cost, _)| cost)
    }

    fn land_all(&mut self, ship: &Unit, goal: (i32, i32)) -> Landing {
        let Some(direction) = self.step_towards((ship.x, ship.y), goal) else {
            return Landing::Blocked;
        };
        let aboard = self.cargo_of(ship.id);
        let mut acted = false;
        for unit in &aboard {
            if unit.moves_left > 0
                && self
                    .unit_by_id(unit.id)
                    .is_some_and(|now| now.transport == Some(ship.id))
            {
                self.try_move_unit(unit.id, direction);
                acted |= self.unit_by_id(unit.id).is_none_or(|now| {
                    now.transport != Some(ship.id) || now.moves_left != unit.moves_left
                });
            }
        }
        // One may have been led ashore by its escort.
        let tired = |unit: &&Unit| unit.moves_left <= 0;
        if self.cargo_units_ordered(ship.id).any(|unit| tired(&unit)) {
            Landing::Waits
        } else if acted {
            Landing::Done
        } else {
            Landing::Blocked
        }
    }

    fn put_ashore(&mut self, units: &[&Unit]) {
        for unit in units {
            self.board_or_deboard(unit.id);
        }
    }

    /// The best city site the ship can put its Settlers ashore on, and its
    /// worth: of those within a turn, else within eight, else any
    /// (`0x45cc02`). It takes a fighter aboard as well.
    fn best_landing_site(
        &self,
        ship: &Unit,
        sea: usize,
        aboard: &[Unit],
        routes: &SeaRoutes,
    ) -> Option<(Beach, i32)> {
        if !aboard.iter().any(|unit| {
            unit.kind.has_ai_strategy(Role::Offense) || unit.kind.has_ai_strategy(Role::Defense)
        }) {
            return None;
        }
        let blocked = self.settler_blocked_tiles(ship.owner);
        let mut sites = Vec::new();
        for (index, &blocked) in blocked.iter().enumerate() {
            let tile = self.map_wrap.position(index);
            if blocked
                || self.tiles[index].terrain.is_water()
                || !(1..self.map_wrap.height() - 1).contains(&tile.1)
            {
                continue;
            }
            let Some((cost, from)) = self.approach(ship, Some(sea), tile, routes) else {
                continue;
            };
            if aboard
                .iter()
                .all(|unit| self.may_stand_on(unit, from, tile))
            {
                sites.push((self.turns_for(ship, cost), cost, tile));
            }
        }
        let search = SiteSearch::leaving_out(self, ship.owner, |id| {
            aboard.iter().any(|unit| unit.id == id)
        });
        let mut least = i32::MIN;
        for most in SITE_TURNS {
            let mut best: Option<(Beach, i32)> = None;
            for &(turns, cost, tile) in &sites {
                if turns > least
                    && turns <= most
                    && let Some(score) = search.score(self, tile)
                    && best.as_ref().is_none_or(|&(_, worth)| score > worth)
                {
                    best = Some((Beach { tile, cost }, score));
                }
            }
            if best.is_some() {
                return best;
            }
            least = most;
        }
        None
    }

    /// On each landmass the enemy city with the weakest garrison (`0x44a6f0`).
    fn weakest_enemy_cities(&self, owner: usize) -> BTreeMap<usize, CityId> {
        let mut cities: Vec<&City> = self
            .cities
            .iter()
            .filter(|city| city.owner != BARBARIANS && self.at_war(owner, city.owner))
            .collect();
        cities.sort_unstable_by_key(|city| city.id);
        let mut weakest: BTreeMap<usize, (i32, CityId)> = BTreeMap::new();
        for city in cities {
            let Some(land) = self.landmass(city.x, city.y) else {
                continue;
            };
            let strength = self.garrison_strength(city);
            if weakest
                .get(&land)
                .is_none_or(|&(least, _)| strength < least)
            {
                weakest.insert(land, (strength, city.id));
            }
        }
        weakest
            .into_iter()
            .map(|(land, (_, city))| (land, city))
            .collect()
    }

    /// The cheapest landing near the weakest enemy city of any landmass. Only
    /// the one shore tile nearest to the city is tried (`0x45d1b6`).
    fn best_war_landing(
        &self,
        ship: &Unit,
        sea: usize,
        aboard: &[Unit],
        routes: &SeaRoutes,
        weakest: &BTreeMap<usize, CityId>,
    ) -> Option<(Beach, CityId)> {
        if weakest.is_empty() {
            return None;
        }
        let (labels, seas) = (self.continent_labels(), self.ocean_labels());
        let storms = aboard
            .iter()
            .any(|unit| unit.kind.has_marine_attack() && unit.kind.attack_strength() > 0);
        let mut sizes: BTreeMap<usize, usize> = BTreeMap::new();
        let mut shores: BTreeMap<usize, (i32, (i32, i32))> = BTreeMap::new();
        for (index, land) in labels.iter().enumerate() {
            let Some(city) = weakest.get(land).and_then(|&city| self.city_by_id(city)) else {
                continue;
            };
            *sizes.entry(*land).or_default() += 1;
            let (x, y) = self.map_wrap.position(index);
            let away = self.civ3_distance(x, y, city.x, city.y);
            if shores.get(land).is_some_and(|&(least, _)| away >= least) {
                continue;
            }
            let Some(from) = self
                .map_wrap
                .eight_way_neighbors(x, y)
                .find(|&(x, y)| seas[self.map_wrap.index(x, y)] == sea)
            else {
                continue;
            };
            let open = self.occupier(x, y).is_none_or(|holder| {
                holder == ship.owner || storms && self.at_war(ship.owner, holder)
            });
            if open
                && aboard
                    .iter()
                    .all(|unit| self.may_stand_on(unit, from, (x, y)))
            {
                shores.insert(*land, (away, (x, y)));
            }
        }
        let mut best: Option<(Beach, CityId)> = None;
        for (land, (_, tile)) in shores {
            let Some((mut cost, _)) = self.approach(ship, Some(sea), tile, routes) else {
                continue;
            };
            if sizes[&land] < SMALL_LANDMASS {
                cost *= 2;
            }
            if best.as_ref().is_none_or(|(beach, _)| cost < beach.cost) {
                best = Some((Beach { tile, cost }, weakest[&land]));
            }
        }
        best
    }

    /// Goes to the port it should wait in, or stays there: one transport to a
    /// port, and to a landmass unless `crowded` (`0x45d843`).
    fn waits_in_port(
        &mut self,
        ship: &Unit,
        sea: usize,
        crowded: bool,
        routes: &mut Option<SeaRoutes>,
    ) -> bool {
        let Some(port) = self.home_port(ship, sea, crowded, routes) else {
            return false;
        };
        if port == (ship.x, ship.y) {
            self.cancel_goto_order(ship.id);
            self.fortify_unit(ship.id);
            return true;
        }
        self.set_goto_order(ship.id, port);
        self.sails_on(ship).is_some()
    }

    /// The cheapest port by way, then by how many own cities share its
    /// landmass; twice as dear off the capital's trade network, and again off
    /// its landmass. `crowded` allows landmasses that have a transport.
    fn home_port(
        &self,
        ship: &Unit,
        sea: usize,
        crowded: bool,
        routes: &mut Option<SeaRoutes>,
    ) -> Option<(i32, i32)> {
        let here = (ship.x, ship.y);
        let others: Vec<(i32, i32)> = self
            .units_owned_by(ship.owner)
            .filter(|unit| {
                unit.id != ship.id
                    && unit.kind.is_naval()
                    && self.unit_has_role(unit, Role::NavalTransport)
            })
            .map(|unit| (unit.x, unit.y))
            .collect();
        let taken = |land: usize| {
            !crowded
                && others
                    .iter()
                    .any(|&(x, y)| self.landmass(x, y) == Some(land))
        };
        let ports: Vec<&City> = self
            .ports_on(ship.owner, sea)
            .into_iter()
            .filter(|city| {
                !others.contains(&(city.x, city.y))
                    && self
                        .landmass(city.x, city.y)
                        .is_some_and(|land| !taken(land))
            })
            .collect();
        if ports.iter().any(|city| (city.x, city.y) == here) {
            return Some(here);
        }
        if ports.is_empty() {
            return None;
        }
        let routes = routes.get_or_insert_with(|| SeaRoutes::new(self, ship));
        let capital = self.capital_of(ship.owner);
        ports
            .into_iter()
            .filter_map(|city| {
                let land = self.landmass(city.x, city.y)?;
                let way = routes.cost(self.map_wrap.index(city.x, city.y))?;
                let shared = self.own_cities_on(ship.owner, land).count() as i32;
                let linked = capital.is_some_and(|capital| self.trade_network_joins(capital, city));
                let at_home = capital
                    .is_some_and(|capital| self.landmass(capital.x, capital.y) == Some(land));
                let cost = port_cost(way, shared, linked, at_home);
                Some(((cost, land, city.id), (city.x, city.y)))
            })
            .min_by_key(|&(cost, _)| cost)
            .map(|(_, at)| at)
    }
}

fn port_cost(way: i32, cities: i32, linked: bool, at_home: bool) -> i32 {
    // The original counts moves in thirds.
    (3 * way / campaign_move_fragments() + 100 / cities.max(1))
        * if linked { 1 } else { 2 }
        * if at_home { 1 } else { 2 }
}

#[cfg(test)]
mod tests;
