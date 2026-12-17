//! How a computer nation's warships move (`0x45a2e0`), and what a ship's
//! bombardment is worth to it (`0x44e330`).

use super::attackers::{NEAR_MOVES, ODDS};
use crate::rules::{Building, Genus};
use crate::sim::normal_paths::NormalPaths;
use crate::sim::ships::SeaRoutes;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{BARBARIANS, City, MoveResult, Production, Simulation, Terrain, Unit, UnitId};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// Prey is sought first among this many of the nearest tiles.
const NEAR: usize = 289;
/// Barbarians further off than this many turns are left alone.
const BARBARIAN_TURNS: i32 = 4;
/// Own troops within three tiles besiege a city: its nearest tiles.
const SIEGE: usize = 49;
/// An enemy city is worth this much at least.
const CITY_WORTH: f64 = 10.0;
/// Worth more than anything else: what guards the city against ships.
const FORTRESS_WORTH: f64 = 1_000_000.0;

/// What the nation's warships have settled between them this turn.
#[derive(Default)]
pub(in crate::sim) struct FleetTurn {
    straits: Option<Arc<[bool]>>,
    /// Warships exploring each sea.
    explorers: HashMap<usize, BTreeSet<UnitId>>,
}

fn is_armed(unit: &Unit) -> bool {
    let rule = unit.kind.conquests_rule();
    rule.attack > 0 || rule.defense > 0
}

fn tiles_within(range: i32) -> usize {
    ((2 * range + 1) * (2 * range + 1)) as usize
}

impl Simulation {
    /// Moves one warship for as long as that changes anything.
    pub(super) fn run_ai_warship(&mut self, id: UnitId, fleet: &mut FleetTurn) -> &'static str {
        let mut label = "idle";
        while let Some(ship) = self
            .unit_by_id(id)
            .filter(|ship| ship.moves_left > 0)
            .cloned()
        {
            label = self.warship_order(&ship, fleet);
            if self.unit_by_id(id).is_none_or(|now| {
                (now.x, now.y, now.moves_left) == (ship.x, ship.y, ship.moves_left)
            }) {
                break;
            }
        }
        label
    }

    pub(super) fn warship_order(&mut self, ship: &Unit, fleet: &mut FleetTurn) -> &'static str {
        let Some(sea) = self.ship_sea(ship) else {
            return "idle";
        };
        let damaged = ship.hp < ship.max_hit_points();
        if !Self::may_attack_again(ship) {
            if self.keeps_station(ship, fleet) {
                self.fortify_unit(ship.id);
                return "holds_station";
            }
            self.ship_retreats(ship, &mut SeaRoutes::new(self, ship));
            return "retreats";
        }
        if self.recovers_here(ship) {
            self.cancel_goto_order(ship.id);
            self.fortify_unit(ship.id);
            return "heals";
        }
        let blocked = match self.sails_stored_way(ship) {
            Some(true) => return "sails",
            blocked => blocked.is_some(),
        };
        if !blocked {
            if self.escorts_a_ship(ship) {
                return "guard";
            }
            if self.attacks_at_sea(ship, sea) {
                return "attack";
            }
            let mut routes = SeaRoutes::new(self, ship);
            if damaged && self.ship_heals(ship, &routes) {
                return "heals";
            }
            if self.ship_bombards(ship) {
                return "bombard";
            }
            if let Some(label) = self.takes_station(ship, sea, &mut routes, fleet) {
                return label;
            }
            if self.explores_the_sea(ship, sea, fleet) {
                return "fallback_explore";
            }
        }
        if self.hunts_at_sea(ship, sea) {
            return "attack";
        }
        self.ship_retreats(ship, &mut SeaRoutes::new(self, ship));
        "retreats"
    }

    /// Follows the way the ship is on: true if it moved, false if it could
    /// not, `None` if it is on none or has arrived.
    pub(super) fn sails_stored_way(&mut self, ship: &Unit) -> Option<bool> {
        let goal = self.goto_orders.get(ship.id)?;
        if goal == (ship.x, ship.y) {
            self.cancel_goto_order(ship.id);
            return None;
        }
        let path = NormalPaths::attack_map(self, ship)
            .path(self, goal.0, goal.1)
            .map(|(path, _)| path);
        let sailed = path.is_some_and(|path| self.goes_along(ship, path));
        if !sailed
            || self
                .unit_by_id(ship.id)
                .is_some_and(|now| (now.x, now.y) == goal || !Self::may_attack_again(now))
        {
            self.cancel_goto_order(ship.id);
        }
        Some(sailed)
    }

    /// Sails to a tile, this turn and those that follow.
    pub(super) fn sails_for(&mut self, ship: &Unit, goal: (i32, i32)) -> bool {
        self.set_goto_order(ship.id, goal);
        if self.sails_stored_way(ship) == Some(true) {
            return true;
        }
        self.cancel_goto_order(ship.id);
        false
    }

    /// Where a ship stays that has attacked: in a strait, or where it
    /// blockades or bombards the city its nation marches on.
    fn keeps_station(&self, ship: &Unit, fleet: &mut FleetTurn) -> bool {
        let at = (ship.x, ship.y);
        let range = self.station_range(ship);
        self.is_strait(at, fleet)
            || self.besieged_cities(ship.owner).iter().any(|city| {
                let away = self.map_wrap.step_distance(at.0, at.1, city.x, city.y);
                away <= 1 && !ship.kind.is_invisible() || away <= range
            })
    }

    /// How far the ship bombards, 0 if it cannot.
    fn station_range(&self, ship: &Unit) -> i32 {
        if self.has_bombard_capability(ship.kind) {
            Self::fixed_wing_bombard_range(ship.kind)
        } else {
            0
        }
    }

    fn is_strait(&self, (x, y): (i32, i32), fleet: &mut FleetTurn) -> bool {
        fleet
            .straits
            .get_or_insert_with(|| self.ai.planning.straits(&self.tiles, self.map_wrap))
            [self.map_wrap.index(x, y)]
    }

    /// The cities the nation's attackers march on, one a landmass.
    fn marched_on(&self, owner: usize) -> Vec<&City> {
        let labels = self.continent_labels();
        let lands: BTreeSet<usize> = self
            .units_owned_by(owner)
            .filter(|unit| unit.kind.has_ai_strategy(Role::Offense))
            .map(|unit| labels[self.map_wrap.index(unit.x, unit.y)])
            .filter(|&land| land != 0)
            .collect();
        lands
            .into_iter()
            .filter_map(|land| self.land_target(owner, land))
            .collect()
    }

    /// Those with own troops near them (`0x44d520`).
    pub(super) fn besieged_cities(&self, owner: usize) -> Vec<&City> {
        self.marched_on(owner)
            .into_iter()
            .filter(|city| self.is_besieged(owner, city))
            .collect()
    }

    fn is_besieged(&self, owner: usize, city: &City) -> bool {
        let land = self.landmass(city.x, city.y);
        self.tiles_round((city.x, city.y), SIEGE)
            .skip(1)
            .map(|(_, index)| self.map_wrap.position(index))
            .any(|(x, y)| {
                self.landmass(x, y) == land
                    && self.any_unit_at(x, y, |unit| unit.owner == owner && is_armed(unit))
            })
    }

    /// Whether a ship that can fight is on the tile, of any nation, as far as
    /// `owner` sees.
    fn armed_ship_at(&self, owner: usize, (x, y): (i32, i32), but: Option<UnitId>) -> bool {
        self.any_unit_at(x, y, |unit| {
            Some(unit.id) != but
                && unit.kind.is_naval()
                && is_armed(unit)
                && (unit.owner == owner || self.unit_visible_to(owner, unit))
        })
    }

    /// Nobody's water, its own or an enemy's.
    fn may_hold(&self, owner: usize, (x, y): (i32, i32)) -> bool {
        self.tile(x, y)
            .owner
            .is_none_or(|other| other == owner || self.at_war(owner, other))
    }

    /// The first visible unit on the tile that the ship may fight.
    fn prey_at(&self, ship: &Unit, x: i32, y: i32) -> Option<usize> {
        self.tile_units_ordered(x, y)
            .find(|unit| self.unit_visible_to(ship.owner, unit))
            .filter(|unit| {
                unit.owner != ship.owner && self.may_fight((ship.owner, ship.kind), unit)
            })
            .map(|unit| unit.owner)
    }

    /// The best prey near enough; a later one must be better and no more
    /// turns away, and past this turn beside own land (`0x45a6e6`).
    fn attacks_at_sea(&mut self, ship: &Unit, sea: usize) -> bool {
        if ship.kind.attack_strength() <= 0 {
            return false;
        }
        let wanted = ODDS + 8 * self.effective_aggression(ship.owner);
        let seas = self.ocean_labels();
        let mut routes = None;
        let mut best: Option<(i32, i32, (i32, i32))> = None;
        for (_, index) in self.tiles_round((ship.x, ship.y), NEAR).skip(1) {
            let (x, y) = self.map_wrap.position(index);
            if seas[index] != sea || self.prey_at(ship, x, y).is_none() {
                continue;
            }
            let chance = self.chance_at(ship, x, y);
            if chance < wanted {
                continue;
            }
            let score = chance / self.prey_divisor(x, y);
            if best.is_some_and(|(most, _, _)| score <= most) {
                continue;
            }
            let routes = routes.get_or_insert_with(|| NormalPaths::attack_map(self, ship));
            let Some(turns) = self.turns_to_attack(ship, routes, (x, y), Some(NEAR_MOVES)) else {
                continue;
            };
            if best.is_none_or(|(_, least, _)| turns <= least)
                && (turns <= 1 || self.beside_own_land(ship.owner, x, y))
            {
                best = Some((score, turns, (x, y)));
            }
        }
        best.is_some_and(|(_, _, at)| self.sails_for(ship, at))
    }

    /// Any prey in the sea it has some chance against: the nearest, unless a
    /// later one is both no worse and nearer still (`0x45b9c0`).
    fn hunts_at_sea(&mut self, ship: &Unit, sea: usize) -> bool {
        if ship.kind.attack_strength() <= 0 {
            return false;
        }
        let seas = self.ocean_labels();
        let held: BTreeSet<usize> = self
            .units
            .iter()
            .filter(|unit| unit.owner != ship.owner && unit.transport.is_none())
            .map(|unit| self.map_wrap.index(unit.x, unit.y))
            .filter(|&index| seas[index] == sea)
            .collect();
        let mut routes = None;
        let mut best: Option<(i32, i32, (i32, i32))> = None;
        for index in held {
            let (x, y) = self.map_wrap.position(index);
            let Some(owner) = self.prey_at(ship, x, y) else {
                continue;
            };
            let mut score = self.chance_at(ship, x, y) / 64;
            if owner == BARBARIANS {
                score /= 2;
            }
            score /= self.prey_divisor(x, y);
            if score <= 0 || best.is_some_and(|(most, _, _)| score < most) {
                continue;
            }
            let limit = best.map_or(i32::MAX / 4, |(_, cost, _)| cost - 1);
            let routes = routes.get_or_insert_with(|| NormalPaths::attack_map(self, ship));
            let Some(cost) = routes.movement_cost_within(self, x, y, limit) else {
                continue;
            };
            if owner != BARBARIANS
                || self
                    .turns_to_attack(ship, routes, (x, y), None)
                    .is_some_and(|turns| turns <= BARBARIAN_TURNS)
            {
                best = Some((score, cost, (x, y)));
            }
        }
        best.is_some_and(|(_, _, at)| self.sails_for(ship, at))
    }

    /// Fires at the tile in range worth most, the first of equals.
    fn ship_bombards(&mut self, ship: &Unit) -> bool {
        if !self.can_begin_bombard(ship) {
            return false;
        }
        let marched_on = self.marched_on(ship.owner);
        let mut best: Option<(f64, (i32, i32))> = None;
        let range = tiles_within(self.station_range(ship));
        for (_, index) in self.tiles_round((ship.x, ship.y), range).skip(1) {
            let (x, y) = self.map_wrap.position(index);
            let worth = self.bombard_worth(ship, (x, y), &marched_on);
            if worth > best.map_or(0.0, |(most, _)| most) && self.can_bombard_tile(ship, x, y) {
                best = Some((worth, (x, y)));
            }
        }
        best.is_some_and(|(_, (x, y))| self.try_ranged_bombard(ship.id, x, y) == MoveResult::Fought)
    }

    /// What a ship's bombardment of a tile is worth: the shields it can hurt
    /// there, against how well they are defended, and the city.
    fn bombard_worth(&self, ship: &Unit, (x, y): (i32, i32), marched_on: &[&City]) -> f64 {
        let city = self.city_at_cached(x, y);
        let there: Vec<&Unit> = self
            .tile_units_ordered(x, y)
            .filter(|unit| {
                unit.transport.is_none() && self.unit_is_visible_from_sources(ship.owner, unit)
            })
            .collect();
        let at_war = city.map_or_else(
            || {
                there.first().is_some_and(|unit| {
                    unit.owner != ship.owner && self.may_fight((ship.owner, ship.kind), unit)
                })
            },
            |city| self.at_war(ship.owner, city.owner),
        );
        if there.is_empty() || !at_war {
            return 0.0;
        }
        let can_hurt = there.iter().any(|unit| {
            unit.kind.is_air_domain()
                || unit.kind.conquests_rule().defense > 0
                    && (unit.hp > 1 || ship.kind.has_lethal_bombard_against(unit.kind))
        });
        // A nation only wrecks land it has a fight on.
        let land = self.landmass(x, y);
        let fought_over = || {
            land.is_none_or(|land| {
                marched_on
                    .iter()
                    .any(|city| self.landmass(city.x, city.y) == Some(land))
                    || self.own_cities_on(ship.owner, land).next().is_some()
                        && self.units.iter().any(|unit| {
                            unit.owner != BARBARIANS
                                && self.at_war(ship.owner, unit.owner)
                                && self.landmass(unit.x, unit.y) == Some(land)
                                && self.tile(unit.x, unit.y).owner == Some(ship.owner)
                        })
            })
        };
        if city.is_none() && (!can_hurt || !fought_over()) {
            return 0.0;
        }
        let rule = ship.kind.conquests_rule();
        let (mut surface, mut air, mut carries) = (0, 0, false);
        for unit in &there {
            let cost = unit.kind.conquests_rule().cost;
            carries |= unit.kind.conquests_rule().capacity > 0;
            if unit.kind.is_air_domain() {
                air += cost;
            } else if if unit.kind.is_naval() {
                rule.has_lethal_sea_bombard()
            } else {
                rule.has_lethal_land_bombard()
            } {
                surface += 10 * cost;
            } else {
                surface += cost;
            }
        }
        let odds = self
            .bombard_unit_target(ship, x, y, None)
            .map_or(1.0, |unit| {
                f64::from(rule.bombard_strength)
                    / f64::from(unit.kind.conquests_rule().defense.max(1))
            });
        let units = f64::from(if carries { 2 * surface } else { surface } + air) * odds;
        let Some(city) = city else {
            return units.trunc();
        };
        let mut worth = units;
        if city.size > 1 {
            worth += 1.0;
        }
        if city
            .buildings
            .iter()
            .any(|building| building.data().genus == Genus::Improvement)
        {
            worth += 1.0;
        }
        if marched_on.iter().any(|target| target.id == city.id)
            && self.is_besieged(ship.owner, city)
        {
            worth += 2.0;
        }
        if city.has_building(Building::COASTAL_DEFENSE)
            && !self.building_is_obsolete(city, Building::COASTAL_DEFENSE, None)
        {
            worth += FORTRESS_WORTH;
        }
        worth.trunc().max(CITY_WORTH)
    }

    /// The places a warship holds, in order: a strait, a blockade, a station
    /// to bombard the city marched on from, and any shore it can bombard.
    fn takes_station(
        &mut self,
        ship: &Unit,
        sea: usize,
        routes: &mut SeaRoutes,
        fleet: &mut FleetTurn,
    ) -> Option<&'static str> {
        let here = (ship.x, ship.y);
        if self.is_strait(here, fleet)
            && self.may_hold(ship.owner, here)
            && !self.any_unit_at(here.0, here.1, |unit| {
                unit.id != ship.id && unit.kind.is_naval() && is_armed(unit)
            })
        {
            self.fortify_unit(ship.id);
            return Some("holds_strait");
        }
        let seas = self.ocean_labels();
        let straits = fleet.straits.clone()?;
        let strait = self.nearest_by_sea(
            routes,
            (0..seas.len()).filter(|&index| {
                let at = self.map_wrap.position(index);
                straits[index]
                    && seas[index] == sea
                    && self.may_hold(ship.owner, at)
                    && !self.armed_ship_at(ship.owner, at, None)
            }),
        );
        if strait.is_some_and(|at| self.sails_for(ship, at)) {
            return Some("holds_strait");
        }
        if !ship.kind.is_invisible() {
            let around = self.blockade_tiles(ship, sea);
            if around.contains(&self.map_wrap.index(here.0, here.1))
                && !self.any_unit_at(here.0, here.1, |unit| unit.id != ship.id)
            {
                self.fortify_unit(ship.id);
                return Some("blockade");
            }
            let free = around.into_iter().filter(|&index| {
                !self.armed_ship_at(ship.owner, self.map_wrap.position(index), None)
            });
            let goal = self.nearest_by_sea(routes, free);
            if goal.is_some_and(|at| self.sails_for(ship, at)) {
                return Some("blockade");
            }
        }
        let range = self.station_range(ship);
        if range == 0 {
            return None;
        }
        let stations: BTreeSet<usize> = self
            .besieged_cities(ship.owner)
            .iter()
            .flat_map(|city| {
                self.tiles_round((city.x, city.y), tiles_within(range))
                    .skip(1)
            })
            .map(|(_, index)| index)
            .filter(|&index| seas[index] == sea)
            .collect();
        let bombarding = |(x, y): (i32, i32)| {
            self.tile_units_ordered(x, y)
                .filter(|unit| unit.kind.is_naval() && self.station_range(unit) > 0)
                .count()
        };
        if stations.contains(&self.map_wrap.index(here.0, here.1)) && bombarding(here) <= 2 {
            self.fortify_unit(ship.id);
            return Some("bombard_station");
        }
        let goal = self.nearest_by_sea(
            routes,
            stations
                .into_iter()
                .filter(|&index| bombarding(self.map_wrap.position(index)) <= 1),
        );
        if goal.is_some_and(|at| self.sails_for(ship, at)) {
            return Some("bombard_station");
        }
        let goal = self.nearest_firing_place(ship, sea, range, routes);
        goal.is_some_and(|at| self.sails_for(ship, at))
            .then_some("bombard_approach")
    }

    /// The cheapest of these tiles to reach, the first of equals.
    pub(super) fn nearest_by_sea(
        &self,
        routes: &SeaRoutes,
        tiles: impl Iterator<Item = usize>,
    ) -> Option<(i32, i32)> {
        tiles
            .filter_map(|index| Some((routes.cost(index)?, index)))
            .min()
            .map(|(_, index)| self.map_wrap.position(index))
    }

    /// The water round the besieged Harbors of this sea. One that opens on
    /// another sea or whose water a fighter of a third nation, or of its own,
    /// holds is left alone (`0x45ae19`).
    fn blockade_tiles(&self, ship: &Unit, sea: usize) -> BTreeSet<usize> {
        let seas = self.ocean_labels();
        let mut tiles = BTreeSet::new();
        for city in self.besieged_cities(ship.owner) {
            if !city.has_building(Building::HARBOR) {
                continue;
            }
            let water: Vec<usize> = self
                .map_wrap
                .eight_way_neighbors(city.x, city.y)
                .map(|(x, y)| self.map_wrap.index(x, y))
                .filter(|&index| seas[index] != 0)
                .collect();
            let open = water.iter().all(|&index| {
                let (x, y) = self.map_wrap.position(index);
                seas[index] == sea
                    && !self.any_unit_at(x, y, |unit| {
                        is_armed(unit)
                            && self.unit_visible_to(ship.owner, unit)
                            && !self.at_war(unit.owner, city.owner)
                    })
            });
            if open {
                tiles.extend(water);
            }
        }
        tiles
    }

    /// The nearest Coast tile from which something is worth a shot.
    fn nearest_firing_place(
        &self,
        ship: &Unit,
        sea: usize,
        range: i32,
        routes: &SeaRoutes,
    ) -> Option<(i32, i32)> {
        let held: BTreeSet<usize> = self
            .units
            .iter()
            .filter(|unit| unit.owner != ship.owner && unit.transport.is_none())
            .map(|unit| self.map_wrap.index(unit.x, unit.y))
            .collect();
        let marched_on = self.marched_on(ship.owner);
        let seas = self.ocean_labels();
        let here = self.map_wrap.index(ship.x, ship.y);
        let places: BTreeSet<usize> = held
            .into_iter()
            .map(|index| self.map_wrap.position(index))
            .filter(|&at| self.bombard_worth(ship, at, &marched_on) > 0.0)
            .flat_map(|at| self.tiles_round(at, tiles_within(range)).skip(1))
            .map(|(_, index)| index)
            .filter(|&index| {
                index != here && seas[index] == sea && self.tiles[index].terrain == Terrain::Coast
            })
            .collect();
        self.nearest_by_sea(routes, places.into_iter())
    }

    /// One warship a sea explores with an enemy, two without (`0x45b858`).
    fn explores_the_sea(&mut self, ship: &Unit, sea: usize, fleet: &mut FleetTurn) -> bool {
        let most = if self.has_an_enemy(ship.owner) { 1 } else { 2 };
        let explorers = fleet.explorers.entry(sea).or_default();
        if !explorers.contains(&ship.id) && explorers.len() >= most {
            return false;
        }
        self.run_auto_explorer(ship.id);
        self.cancel_goto_order(ship.id);
        let moved = self.unit_by_id(ship.id).is_none_or(|now| {
            (now.x, now.y) != (ship.x, ship.y) || now.moves_left != ship.moves_left
        });
        if moved {
            explorers.insert(ship.id);
        }
        moved
    }

    /// Whether the nation has no warship and builds none, so that its other
    /// armed ships do their work while empty.
    pub(super) fn lacks_warships(&self, owner: usize) -> bool {
        !self
            .units_owned_by(owner)
            .any(|unit| unit.kind.is_naval() && self.unit_has_role(unit, Role::NavalPower))
            && !self.cities_owned_by(owner).any(|city| {
                matches!(city.production, Production::Unit(kind) if kind.is_naval()
                    && self.ordered_roles(city.id, kind) >> Role::NavalPower as u8 & 1 != 0)
            })
    }

    /// Whether this one does.
    pub(super) fn stands_in_as_warship(&self, ship: &Unit) -> bool {
        let rule = ship.kind.conquests_rule();
        rule.attack > 0
            && rule.defense > 0
            && self.cargo_count(ship.id) == 0
            && self.lacks_warships(ship.owner)
    }
}

#[cfg(test)]
mod tests;
