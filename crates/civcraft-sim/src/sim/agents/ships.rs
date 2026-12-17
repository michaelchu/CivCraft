//! What the ships of computer nations are for, who boards them, and how they
//! find their way (`0x463630`, `0x44ee40`, `0x467bf0`, `0x468120`).

use crate::sim::normal_paths::{GotoTask, NormalPaths};
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{
    City, CityId, EIGHT_WAY_DIRS, Production, Simulation, Unit, UnitId, UnitKind, UnitState,
};

/// What a ship can be for, in the order the original asks. A type with two of
/// these is two units to build, and each ship is one of them.
pub(super) const SHIP_ROLES: [Role; 4] = [
    Role::NavalPower,
    Role::NavalTransport,
    Role::NavalCarrier,
    Role::NavalMissileTransport,
];

/// A port to recover in is sought first among this many of the nearest tiles.
const CLOSE: usize = 81;

/// Stock alternate PRTO records have one strategy each. The catalog
/// merges at most two, with the primary in the lower bit (0x575c0e).
fn roles_as_built(kind: UnitKind, second: bool) -> u32 {
    let roles = kind.metadata().ai_strategies;
    let primary = roles.isolate_lowest_one();
    if second && roles != primary {
        roles ^ primary
    } else {
        primary
    }
}

/// How far every tile is for one ship.
pub(super) struct SeaRoutes {
    routes: NormalPaths,
    costs: Vec<i32>,
}

impl SeaRoutes {
    pub(super) fn new(sim: &Simulation, ship: &Unit) -> Self {
        let mut routes = NormalPaths::goto_map(sim, ship, GotoTask::None);
        let mut costs = vec![i32::MAX; sim.tiles.len()];
        for (x, y, cost) in routes.reachable_within(sim, i32::MAX / 4) {
            costs[sim.map_wrap.index(x, y)] = cost;
        }
        costs[sim.map_wrap.index(ship.x, ship.y)] = 0;
        Self { routes, costs }
    }

    pub(super) fn cost(&self, index: usize) -> Option<i32> {
        Some(self.costs[index]).filter(|&cost| cost != i32::MAX)
    }

    pub(super) fn path_to(
        &mut self,
        sim: &Simulation,
        (x, y): (i32, i32),
    ) -> Option<Vec<(i32, i32)>> {
        self.routes.path(sim, x, y).map(|(path, _)| path)
    }
}

impl Simulation {
    pub(in crate::sim) fn is_ai_ferry(kind: UnitKind) -> bool {
        // daiunit.c classifies transports by potential non-suicide cargo.
        // These three types represent the supported big-land, small-land,
        // and fueled aircraft cargo classes (including carriers/helicopters).
        (kind.is_naval() || kind.is_aircraft())
            && [UnitKind::Settler, UnitKind::Warrior, UnitKind::Fighter]
                .into_iter()
                .any(|cargo| kind.can_carry(cargo))
    }

    /// The active prototype's strategy mask, distinct from the catalog capabilities.
    pub(in crate::sim) fn unit_roles(&self, unit: &Unit) -> u32 {
        let second = if self.is_human_controlled(unit.owner) {
            // Human creation prefers defense, air defense or missile transport.
            roles_as_built(unit.kind, true) & 0x20082 != 0
        } else {
            self.ai.memory.second_role_ships.contains(&unit.id)
        };
        roles_as_built(unit.kind, second)
    }

    pub(in crate::sim) fn unit_has_role(&self, unit: &Unit, role: Role) -> bool {
        self.unit_roles(unit) >> role as u8 & 1 != 0
    }

    /// The roles of a unit on order in a city.
    pub(super) fn ordered_roles(&self, city: CityId, kind: UnitKind) -> u32 {
        roles_as_built(kind, self.ai.memory.second_role_orders.contains(&city))
    }

    /// What a ship does in its turn.
    pub(super) fn ship_role(&self, ship: &Unit) -> Option<Role> {
        SHIP_ROLES
            .into_iter()
            .find(|&role| self.unit_has_role(ship, role))
    }

    /// Remembers for which of its roles a computer's city builds a unit.
    pub(super) fn order_for_role(&mut self, city: CityId, order: Production, role: Option<Role>) {
        let second = matches!(order, Production::Unit(kind)
            if role.is_some_and(|r| (1 << r as u8) != roles_as_built(kind, false) && kind.has_ai_strategy(r)));
        if second {
            self.ai.memory.second_role_orders.insert(city);
        } else {
            self.ai.memory.second_role_orders.remove(&city);
        }
    }

    /// A free defender can use an alternate prototype without a production order.
    pub(in crate::sim) fn note_free_defender(&mut self, id: UnitId, kind: UnitKind) {
        if kind.has_ai_strategy(Role::Offense)
            && kind.has_ai_strategy(Role::Defense)
            && self
                .unit_by_id(id)
                .is_some_and(|u| self.is_classic(u.owner))
        {
            self.ai.memory.second_role_ships.insert(id);
        }
    }

    /// A finished unit keeps the role it was ordered for.
    pub(in crate::sim) fn note_built_role(&mut self, city: CityId, id: UnitId, kind: UnitKind) {
        if self.ai.memory.second_role_orders.remove(&city)
            && kind.metadata().ai_strategies.count_ones() == 2
            && self
                .unit_by_id(id)
                .is_some_and(|unit| self.is_classic(unit.owner))
        {
            self.ai.memory.second_role_ships.insert(id);
        }
    }

    /// The sea a ship is on: in a city the largest beside it (`0x4690d0`).
    pub(in crate::sim) fn ship_sea(&self, ship: &Unit) -> Option<usize> {
        let sea = self.ocean_labels()[self.map_wrap.index(ship.x, ship.y)];
        if sea != 0 {
            return Some(sea);
        }
        let city = self.city_at(ship.x, ship.y)?;
        self.city_sea(city).map(|(sea, _)| sea)
    }

    /// The turn in which a unit has spent this much, the present one first.
    pub(super) fn turns_for(&self, unit: &Unit, cost: i32) -> i32 {
        if cost <= 0 {
            return 0;
        }
        let rate = self.unit_move_rate(unit).max(1);
        let spent = rate - unit.moves_left.clamp(0, rate);
        (cost + spent - 1) / rate + 1
    }

    pub(super) fn cargo_of(&self, carrier: UnitId) -> Vec<Unit> {
        self.cargo_units_ordered(carrier).cloned().collect()
    }

    /// Whether the nation is at war or has chosen its next victim.
    pub(super) fn has_an_enemy(&self, owner: usize) -> bool {
        (0..self.players.len()).any(|other| self.treats_as_enemy(owner, other))
    }

    /// The transport in an own city that the unit would board, the last of
    /// them (`0x44ee40`).
    pub(super) fn ship_to_board(&self, unit: &Unit, city: &City) -> Option<UnitId> {
        if city.owner != unit.owner || !self.is_port(city) {
            return None;
        }
        self.tile_units_ordered(city.x, city.y)
            .filter(|ship| {
                ship.kind.is_naval()
                    && self.unit_has_role(ship, Role::NavalTransport)
                    && ship.hp >= ship.max_hit_points()
                    && self.can_board_ship(unit, ship)
                    && self.ship_wants(unit, ship)
            })
            .last()
            .map(|ship| ship.id)
    }

    /// Fighters come for Settlers or a war, defenders never more than the
    /// attackers, and Settlers leave half the room free.
    fn ship_wants(&self, unit: &Unit, ship: &Unit) -> bool {
        let aboard = |test: &dyn Fn(&Unit) -> bool| {
            self.cargo_units_ordered(ship.id)
                .filter(|unit| test(unit))
                .count()
        };
        let settles = |unit: &Unit| unit.kind.stats().can_found;
        if self.is_land_attacker(unit) && unit.kind.has_ai_strategy(Role::Offense) {
            return aboard(&settles) > 0 || self.has_an_enemy(unit.owner);
        }
        if unit.kind.has_ai_strategy(Role::Defense) {
            return aboard(&settles) > 0
                || self.has_an_enemy(unit.owner)
                    && aboard(&|unit| unit.kind.has_ai_strategy(Role::Defense))
                        < aboard(&|unit| self.is_land_attacker(unit));
        }
        if settles(unit) {
            let settlers = if (unit.x, unit.y) == (ship.x, ship.y) {
                aboard(&settles)
            } else {
                self.tile_units_ordered(ship.x, ship.y)
                    .filter(|other| other.owner == unit.owner && settles(other))
                    .count()
            };
            return settlers < self.unit_transport_capacity(ship) / 2;
        }
        true
    }

    /// Boards a ship in the unit's own city.
    pub(in crate::sim) fn boards_ship_here(&mut self, unit: &Unit) -> bool {
        let ship = self
            .city_at(unit.x, unit.y)
            .and_then(|city| self.ship_to_board(unit, city));
        let Some(ship) = ship else {
            return false;
        };
        self.cancel_goto_order(unit.id);
        self.board_specific_ship(unit.id, ship)
    }

    /// Walks to the nearest own city on the landmass with a ship for the unit.
    /// Fighters count turns, up to `within`, and of equals take the last;
    /// Settlers count moves and take the first.
    pub(in crate::sim) fn walks_to_ship(&mut self, unit: &Unit, within: Option<i32>) -> bool {
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return false;
        };
        let mut cities: Vec<(CityId, (i32, i32))> = self
            .own_cities_on(unit.owner, land)
            .filter(|city| (city.x, city.y) != (unit.x, unit.y))
            .filter(|city| self.ship_to_board(unit, city).is_some())
            .map(|city| (city.id, (city.x, city.y)))
            .collect();
        if cities.is_empty() {
            return false;
        }
        cities.sort_unstable_by_key(|&(id, _)| id);
        let settles = unit.kind.stats().can_found;
        let mut routes = NormalPaths::goto_map(self, unit, GotoTask::None);
        let mut best: Option<(i32, (i32, i32))> = None;
        for (_, (x, y)) in cities {
            let Some(cost) = routes.movement_cost(self, x, y) else {
                continue;
            };
            let away = if settles {
                cost
            } else {
                self.turns_for(unit, cost)
            };
            if within.is_none_or(|most| away <= most)
                && best.is_none_or(|(least, _)| away < least || !settles && away == least)
            {
                best = Some((away, (x, y)));
            }
        }
        let Some((path, _)) = best.and_then(|(_, (x, y))| routes.path(self, x, y)) else {
            return false;
        };
        self.goes_along(unit, path)
    }

    /// Whether the unit could stand on a land tile, stepping onto it from
    /// `from`.
    pub(super) fn may_stand_on(&self, unit: &Unit, from: (i32, i32), (x, y): (i32, i32)) -> bool {
        self.pf_native_tile(unit.kind, x, y)
            && !self.wheels_need_road(
                unit.owner,
                unit.kind,
                self.tile(from.0, from.1),
                (x, y),
                self.tile(x, y),
            )
    }

    /// Own ports on a sea.
    pub(super) fn ports_on(&self, owner: usize, sea: usize) -> Vec<&City> {
        let seas = self.ocean_labels();
        let mut ports: Vec<&City> = self
            .cities_owned_by(owner)
            .filter(|city| self.seas_beside(city, &seas).contains(&sea))
            .collect();
        ports.sort_unstable_by_key(|city| city.id);
        ports
    }

    /// Goes to recover in an own port: in danger the cheapest to reach, if it
    /// is no more turns away than the ship has lost hit points; else the
    /// cheapest within four tiles, or any (`0x467bf0`).
    pub(super) fn ship_heals(&mut self, ship: &Unit, routes: &SeaRoutes) -> bool {
        let here = self.map_wrap.index(ship.x, ship.y);
        let Some(sea) = self.ship_sea(ship) else {
            return false;
        };
        let ports: Vec<(i32, usize)> = self
            .ports_on(ship.owner, sea)
            .into_iter()
            .map(|city| self.map_wrap.index(city.x, city.y))
            .filter_map(|index| Some((routes.cost(index)?, index)))
            .collect();
        let Some(&cheapest) = ports.iter().min_by_key(|&&(cost, _)| cost) else {
            return false;
        };
        let damage = ship.max_hit_points() - ship.hp;
        let flees = (damage > 1 || self.enemies_close_by(ship))
            && self.turns_for(ship, cheapest.0) <= damage;
        let close: Vec<usize> = self
            .tiles_round((ship.x, ship.y), CLOSE)
            .map(|(_, index)| index)
            .collect();
        let (_, port) = ports
            .iter()
            .filter(|(_, index)| !flees && close.contains(index))
            .min_by_key(|&&(cost, _)| cost)
            .copied()
            .unwrap_or(cheapest);
        if port == here {
            return self.fortify_unit(ship.id);
        }
        self.sails_for(ship, self.map_wrap.position(port))
    }

    /// Goes to the nearest own port, or stays where it is (`0x468120`).
    pub(super) fn ship_retreats(&mut self, ship: &Unit, routes: &mut SeaRoutes) {
        if !self.sails_to_port(ship, routes) {
            self.fortify_unit(ship.id);
        }
    }

    /// To the nearest own port; false with none in reach. The way is sailed
    /// again each turn.
    fn sails_to_port(&mut self, ship: &Unit, routes: &mut SeaRoutes) -> bool {
        let Some(sea) = self.ship_sea(ship) else {
            return false;
        };
        let nearest = self
            .ports_on(ship.owner, sea)
            .into_iter()
            .filter_map(|city| {
                let cost = routes.cost(self.map_wrap.index(city.x, city.y))?;
                Some((cost, city.id, (city.x, city.y)))
            })
            .min();
        let Some((_, _, port)) = nearest else {
            return false;
        };
        if port == (ship.x, ship.y) {
            self.fortify_unit(ship.id);
            return true;
        }
        routes
            .path_to(self, port)
            .is_some_and(|path| self.goes_along(ship, path))
    }

    /// The direction of a neighbouring tile.
    pub(super) fn step_towards(&self, from: (i32, i32), to: (i32, i32)) -> Option<usize> {
        EIGHT_WAY_DIRS.iter().position(|&(dx, dy)| {
            self.map_wrap.eight_way_offset(from.0, from.1, dx, dy) == Some(to)
        })
    }

    /// Whether the last pass of a turn still moves the unit.
    pub(super) fn is_still_movable(&self, unit: &Unit) -> bool {
        unit.moves_left > 0
            && (unit.kind.is_fixed_wing_aircraft()
                || unit.transport.is_none()
                    && unit.work_left == 0
                    && unit.order.is_none()
                    && (unit.state == UnitState::Idle
                        || unit.kind.has_ai_strategy(Role::Artillery)))
    }
}

#[cfg(test)]
mod tests;
