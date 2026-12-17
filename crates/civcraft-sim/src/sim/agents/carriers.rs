//! How a computer nation's Carriers (`0x45e2b0`) and missile ships
//! (`0x462a20`) move.

use crate::sim::ships::SeaRoutes;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::warships::FleetTurn;
use crate::sim::{Simulation, Unit, UnitId};

impl Simulation {
    /// What a Carrier and a missile ship do first: wait for escorts, go on,
    /// heal. `None` if none of it applies.
    fn escorted_ship_goes_on(&mut self, ship: &Unit) -> Option<&'static str> {
        if self.waits_for_ship_escorts(ship) {
            self.fortify_unit(ship.id);
            return Some("awaits_escort");
        }
        if self.sails_stored_way(ship) == Some(true) {
            return Some("sails");
        }
        if ship.hp < ship.max_hit_points() && self.ship_heals(ship, &SeaRoutes::new(self, ship)) {
            return Some("heals");
        }
        if self.waits_for_hurt_escorts(ship) {
            self.fortify_unit(ship.id);
            return Some("awaits_escort");
        }
        None
    }

    /// With nothing to carry for, it fights if the nation has no warship, or
    /// goes home.
    fn idle_ship(&mut self, ship: &Unit, fleet: &mut FleetTurn) -> &'static str {
        if self.stands_in_as_warship(ship) {
            return self.warship_order(ship, fleet);
        }
        self.ship_retreats(ship, &mut SeaRoutes::new(self, ship));
        "retreats"
    }

    /// The cheapest tile of the sea within `range` of a city that has no
    /// other own ship of the role.
    fn free_station(
        &self,
        ship: &Unit,
        sea: usize,
        (x, y): (i32, i32),
        range: i32,
        role: Role,
        routes: &SeaRoutes,
    ) -> Option<(i32, i32)> {
        let seas = self.ocean_labels();
        self.nearest_by_sea(
            routes,
            self.map_wrap
                .tiles_within_steps(x, y, range)
                .into_iter()
                .map(|(x, y, _)| (x, y))
                .filter(|&(x, y)| {
                    seas[self.map_wrap.index(x, y)] == sea
                        && !self.any_unit_at(x, y, |unit| {
                            unit.owner == ship.owner
                                && unit.kind.is_naval()
                                && self.unit_has_role(unit, role)
                        })
                })
                .map(|(x, y)| self.map_wrap.index(x, y)),
        )
    }

    pub(super) fn run_ai_carrier(&mut self, ship: &Unit, fleet: &mut FleetTurn) -> &'static str {
        if let Some(label) = self.escorted_ship_goes_on(ship) {
            return label;
        }
        // The shortest reach of any bomber the nation has.
        let range = self
            .units_owned_by(ship.owner)
            .filter(|unit| unit.kind.has_ai_strategy(Role::AirBombard))
            .map(|unit| unit.kind.operational_range())
            .min();
        let (Some(range), Some(sea)) = (range, self.ship_sea(ship)) else {
            return self.idle_ship(ship, fleet);
        };
        let mut goals: Vec<(i32, i32)> = self
            .besieged_cities(ship.owner)
            .iter()
            .map(|city| (city.x, city.y))
            .collect();
        let seas = self.ocean_labels();
        goals.extend(
            self.cities
                .iter()
                .filter(|city| {
                    self.treats_as_enemy(ship.owner, city.owner)
                        && self.seas_beside(city, &seas).contains(&sea)
                })
                .map(|city| {
                    let away = self.civ3_distance(ship.x, ship.y, city.x, city.y);
                    ((away, city.id), (city.x, city.y))
                })
                .min()
                .map(|(_, at)| at),
        );
        if goals.is_empty() {
            return self.idle_ship(ship, fleet);
        }
        let routes = SeaRoutes::new(self, ship);
        for at in goals {
            if self.map_wrap.step_distance(ship.x, ship.y, at.0, at.1) <= range {
                self.fortify_unit(ship.id);
                return "carrier";
            }
            let station = self.free_station(ship, sea, at, range, Role::NavalCarrier, &routes);
            if station.is_some_and(|station| self.sails_for(ship, station)) {
                return "carrier";
            }
        }
        self.idle_ship(ship, fleet)
    }

    pub(super) fn run_ai_missile_ship(
        &mut self,
        ship: &Unit,
        fleet: &mut FleetTurn,
    ) -> &'static str {
        if let Some(label) = self.escorted_ship_goes_on(ship) {
            return label;
        }
        let Some(sea) = self.ship_sea(ship) else {
            return "idle";
        };
        let missiles = self.cargo_of(ship.id);
        let routes = SeaRoutes::new(self, ship);
        let Some(range) = missiles.iter().map(|unit| unit.kind.bombard_range()).min() else {
            let ports = self
                .ports_on(ship.owner, sea)
                .into_iter()
                .filter(|city| {
                    self.any_unit_at(city.x, city.y, |unit| {
                        unit.kind.has_ai_strategy(Role::TacticalNuke) && unit.transport.is_none()
                    }) && !self.any_unit_at(city.x, city.y, |unit| {
                        unit.id != ship.id
                            && unit.kind.is_naval()
                            && self.unit_has_role(unit, Role::NavalMissileTransport)
                    })
                })
                .map(|city| self.map_wrap.index(city.x, city.y));
            let port = self.nearest_by_sea(&routes, ports);
            if port == Some((ship.x, ship.y)) {
                self.fortify_unit(ship.id);
                return "missile_ship";
            }
            if port.is_some_and(|port| self.sails_for(ship, port)) {
                return "missile_ship";
            }
            return self.idle_ship(ship, fleet);
        };
        let Some(station) = self.missile_station(ship, sea, range, &routes) else {
            return self.idle_ship(ship, fleet);
        };
        if station == (ship.x, ship.y) {
            for missile in &missiles {
                self.run_ai_nuclear_strike(missile.id);
            }
            self.fortify_unit(ship.id);
            return "missile_ship";
        }
        if self.sails_for(ship, station) {
            return "missile_ship";
        }
        self.idle_ship(ship, fleet)
    }

    /// Where a loaded missile ship goes: where it is if a city worth a nuke is
    /// in range, else the cheapest free tile from which one is. First it looks
    /// at nations it would use them on, then at any enemy. A better city wins
    /// only if its station is also cheaper to reach than the one held so far
    /// (`0x462da9`).
    fn missile_station(
        &self,
        ship: &Unit,
        sea: usize,
        range: i32,
        routes: &SeaRoutes,
    ) -> Option<(i32, i32)> {
        [true, false].into_iter().find_map(|provoked| {
            let mut best: Option<(i32, i32, (i32, i32))> = None;
            for city in &self.cities {
                let value = self.nuke_value(ship.owner, city, provoked);
                if value <= best.map_or(0, |(value, _, _)| value) {
                    continue;
                }
                let near = self.map_wrap.step_distance(ship.x, ship.y, city.x, city.y) <= range;
                let station = if near {
                    Some((ship.x, ship.y))
                } else {
                    let role = Role::NavalMissileTransport;
                    self.free_station(ship, sea, (city.x, city.y), range, role, routes)
                };
                let Some((at, cost)) = station
                    .and_then(|at| Some((at, routes.cost(self.map_wrap.index(at.0, at.1))?)))
                else {
                    continue;
                };
                if near || best.is_none_or(|(_, least, _)| cost < least) {
                    best = Some((value, cost, at));
                }
            }
            best.map(|(_, _, at)| at)
        })
    }

    /// A Tactical Nuke with nothing to fire at goes aboard the first missile
    /// ship on its tile with room (`0x4626b0`). An ICBM never does (`0x462940`).
    pub(super) fn missile_boards(&mut self, missile: UnitId) -> bool {
        let Some(unit) = self.unit_by_id(missile).filter(|unit| {
            unit.kind.has_ai_strategy(Role::TacticalNuke)
                && unit.transport.is_none()
                && unit.moves_left > 0
        }) else {
            return false;
        };
        let ship = self
            .tile_units_ordered(unit.x, unit.y)
            .find(|ship| {
                ship.kind.is_naval()
                    && self.unit_has_role(ship, Role::NavalMissileTransport)
                    && self.can_board_ship(unit, ship)
            })
            .map(|ship| ship.id);
        ship.is_some_and(|ship| self.board_specific_ship(missile, ship))
    }
}

#[cfg(test)]
mod tests;
