//! How a computer nation's bombers (`0x458a50`) and fighters (`0x459bb0`) fly.

use crate::rules::Building;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{
    BARBARIANS, City, MoveResult, Simulation, Unit, UnitId, UnitOrder, military_observation,
};

/// Turns a nation stays an observed air threat after it raided or
/// intercepted (the danger assessment).
pub(in crate::sim) const OBSERVED_AIR_RAID_TURNS: i32 = 12;
/// Defenders an Airfield needs, and a city at least.
const GUARDS: i32 = 2;
/// A city looks for enemies this far off.
const ENEMY_NEAR: i32 = 3;
/// Bombers a base closer to the enemy may hold already.
const FULL: i32 = 2;
/// Fighters a base wants for each enemy aircraft in reach, and for each of a
/// nation it only plans to fight.
const AT_WAR: i32 = 16;
const PLANNED: i32 = 1;

type At = (i32, i32);

/// Whether an aircraft that can pick its targets in a city does so.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Aim {
    Wide,
    Precise,
}

impl Simulation {
    /// What an aircraft meets over a tile besides the units there: 1 for an
    /// enemy city with a SAM Battery, and every enemy fighter on patrol that
    /// covers it (`0x44d240`).
    pub(super) fn air_defense_over(&self, owner: usize, (x, y): At) -> i32 {
        let battery = self.city_at_cached(x, y).is_some_and(|city| {
            self.at_war(owner, city.owner)
                && city.has_building(Building::SAM_BATTERY)
                && !self.building_is_obsolete(city, Building::SAM_BATTERY, None)
        });
        let patrols = self.units.iter().filter(|unit| {
            matches!(unit.order, Some(UnitOrder::AirSuperiority { .. }))
                && self.at_war(owner, unit.owner)
                && self.spots(owner, unit)
                && self.map_wrap.step_distance(unit.x, unit.y, x, y) <= unit.kind.patrol_range()
        });
        i32::from(battery) + patrols.count() as i32
    }

    /// How much a base wants fighters: the foreign aircraft seen that can
    /// bomb it (`0x44d0a0`).
    fn air_threat_at(&self, owner: usize, (x, y): At) -> i32 {
        self.units
            .iter()
            .filter(|unit| {
                unit.kind.is_air_domain()
                    && unit.kind.bombard_strength() > 0
                    && unit.owner != owner
                    && self.map_wrap.step_distance(unit.x, unit.y, x, y)
                        <= unit.kind.operational_range()
                    && self.spots(owner, unit)
            })
            .map(|unit| {
                if self.at_war(owner, unit.owner) {
                    AT_WAR
                } else if self.treats_as_enemy(owner, unit.owner) {
                    PLANNED
                } else {
                    0
                }
            })
            .sum()
    }

    /// Whether a city is safe enough for aircraft: it has the defenders it
    /// wants, or one fewer with no enemy near, and never less than two
    /// (`0x436d50`).
    pub(super) fn shelters_aircraft(&self, city: &City) -> bool {
        let land = self.landmass(city.x, city.y);
        let enemy_near = self.units.iter().any(|unit| {
            unit.kind.conquests_rule().attack > 0
                && unit.owner != BARBARIANS
                && self.at_war(city.owner, unit.owner)
                && self.map_wrap.step_distance(unit.x, unit.y, city.x, city.y) <= ENEMY_NEAR
                && self.landmass(unit.x, unit.y) == land
        });
        let cities = self.cities_owned_by(city.owner).count() as i32;
        let wanted = self.wanted_garrison(city, cities) - i32::from(!enemy_near);
        self.free_units_at((city.x, city.y), city.owner, Role::Defense, None) >= wanted.max(GUARDS)
    }

    fn is_guarded_airfield(&self, unit: &Unit, (x, y): At) -> bool {
        self.city_at(x, y).is_none()
            && self.refuel_site(unit.owner, unit.kind, x, y)
            && self.free_units_at((x, y), unit.owner, Role::Defense, None) >= GUARDS
    }

    /// The bases the aircraft is on or can reach: safe cities, Carriers with
    /// an escort, and guarded Airfields.
    fn air_bases(&self, plane: &Unit) -> [Vec<At>; 3] {
        let in_reach = |at: &At| *at == (plane.x, plane.y) || self.can_rebase_to(plane, at.0, at.1);
        let cities = self
            .cities_owned_by(plane.owner)
            .filter(|city| in_reach(&(city.x, city.y)) && self.shelters_aircraft(city))
            .map(|city| (city.x, city.y))
            .collect();
        let carriers = self
            .units_owned_by(plane.owner)
            .filter(|ship| {
                self.carrier_refuels(ship, plane.owner, plane.kind)
                    && self.escorts_beside(ship).next().is_some()
            })
            .map(|ship| (ship.x, ship.y))
            .filter(|at| self.city_at(at.0, at.1).is_none() && in_reach(at))
            .collect();
        let airfields = self
            .ai
            .planning
            .airfields(&self.tiles, self.map_wrap)
            .iter()
            .copied()
            .filter(|&at| in_reach(&at) && self.is_guarded_airfield(plane, at))
            .collect();
        [cities, carriers, airfields]
    }

    /// Own aircraft of a role on the tile, leaving out `plane`.
    fn others_based_at(&self, plane: &Unit, at: At, role: Role) -> i32 {
        self.units_owned_by(plane.owner)
            .filter(|unit| {
                unit.id != plane.id && (unit.x, unit.y) == at && unit.kind.has_ai_strategy(role)
            })
            .count() as i32
    }

    /// The base with the most to do for a bomber: near a city its troops stand
    /// before, on a landmass where the nation has many cities or an enemy has
    /// landed, and with few bombers.
    fn bomber_base(&self, plane: &Unit, bases: &[Vec<At>; 3]) -> Option<At> {
        let targets: Vec<(At, i32)> = self
            .besieged_cities(plane.owner)
            .into_iter()
            .filter_map(|city| {
                let land = self.landmass(city.x, city.y)?;
                let own = self.own_cities_on(plane.owner, land).count() as i32;
                let invaded = self.is_invaded(plane.owner, land);
                Some(((city.x, city.y), (own + 2) << i32::from(invaded)))
            })
            .collect();
        bases.iter().find_map(|bases| {
            let mut best: Option<(i32, At)> = None;
            for &at in bases {
                let Some(worth) = targets
                    .iter()
                    .filter(|&&((x, y), _)| {
                        self.map_wrap.step_distance(at.0, at.1, x, y)
                            <= plane.kind.operational_range()
                    })
                    .map(|&(_, worth)| worth)
                    .max()
                else {
                    continue;
                };
                let worth = (worth - self.others_based_at(plane, at, Role::AirBombard)).max(1);
                if best.is_none_or(|(most, _)| worth > most) {
                    best = Some((worth, at));
                }
            }
            best.map(|(_, at)| at)
        })
    }

    /// The base closest to any enemy city that is not full of bombers.
    fn base_nearest_the_enemy(&self, plane: &Unit, bases: &[Vec<At>; 3]) -> Option<At> {
        let mut best: Option<(i32, At)> = None;
        for (kind, bases) in bases.iter().enumerate() {
            for &at in bases {
                // Carriers only take what they have room for.
                if kind != 1 && self.others_based_at(plane, at, Role::AirBombard) > FULL {
                    continue;
                }
                let away = (0..self.players.len())
                    .filter(|&other| other != BARBARIANS && self.at_war(plane.owner, other))
                    .filter_map(|other| {
                        self.cities_owned_by(other)
                            .min_by_key(|city| self.civ3_distance(at.0, at.1, city.x, city.y))
                    })
                    .map(|city| self.map_wrap.step_distance(at.0, at.1, city.x, city.y))
                    .min();
                if let Some(away) = away
                    && best.is_none_or(|(least, _)| away < least)
                {
                    best = Some((away, at));
                }
            }
        }
        best.map(|(_, at)| at)
    }

    pub(super) fn flies_to_base(&mut self, plane: &Unit, (x, y): At) -> bool {
        let rebased = self.rebase_aircraft(plane.id, x, y);
        if self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                to: Some((x, y)),
                succeeded: rebased,
                ..military_observation::AirMissionEvent::new(plane, "rebase", (plane.x, plane.y))
            });
        }
        rebased
    }

    /// Bombs the tile: a building or the people of a city, with aircraft that
    /// can pick them, unless its side marches on that city.
    fn bombs(&mut self, plane: &Unit, (x, y): At, aim: Aim) -> bool {
        let precise = aim == Aim::Precise
            && self.can_precision_bomb(plane)
            && self.city_at(x, y).is_some_and(|city| {
                let marched_on = self
                    .landmass(x, y)
                    .and_then(|land| self.land_target(plane.owner, land))
                    .is_some_and(|target| target.id == city.id);
                !marched_on && (city.size > 1 || Self::has_ordinary_building(city))
            });
        let struck = precise && self.try_precision_bombard(plane.id, x, y) == MoveResult::Fought;
        let fought = struck || self.bombards(plane, (x, y));
        if fought && self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                to: Some((x, y)),
                ..military_observation::AirMissionEvent::new(plane, "bombard", (plane.x, plane.y))
            });
        }
        fought
    }

    /// Bombs the target it has, or stays.
    fn bombs_or_rests(&mut self, plane: &Unit, target: Option<At>, aim: Aim) -> &'static str {
        if target.is_some_and(|at| self.bombs(plane, at, aim)) {
            return "bombard";
        }
        self.fortify_unit(plane.id);
        "idle_on_base"
    }

    fn run_ai_bomber(&mut self, plane: &Unit) -> &'static str {
        let here = (plane.x, plane.y);
        let target = self.best_bombardment(plane);
        let bases = self.air_bases(plane);
        if let Some(base) = self.bomber_base(plane, &bases) {
            if base != here && self.flies_to_base(plane, base) {
                return "rebase";
            }
            // At the front it never picks its targets.
            return self.bombs_or_rests(plane, target, Aim::Wide);
        }
        let safe = bases.iter().flatten().any(|&base| base == here);
        if target.is_none() || !safe {
            let base = self
                .base_nearest_the_enemy(plane, &bases)
                .filter(|&base| base != here);
            if base.is_some_and(|base| self.flies_to_base(plane, base)) {
                return "rebase";
            }
        }
        self.bombs_or_rests(plane, target, Aim::Precise)
    }

    /// Fighters on patrol at the base.
    fn patrols_at(&self, plane: &Unit, at: At) -> i32 {
        self.units_owned_by(plane.owner)
            .filter(|unit| {
                (unit.x, unit.y) == at
                    && matches!(unit.order, Some(UnitOrder::AirSuperiority { .. }))
            })
            .count() as i32
    }

    fn patrols(&mut self, plane: &Unit) -> &'static str {
        let at = (plane.x, plane.y);
        if !self.start_air_superiority(plane.id) {
            return "idle_on_base";
        }
        if self.trace.wants::<military_observation::AirMissionEvent>() {
            self.trace_air_mission(military_observation::AirMissionEvent {
                to: Some(at),
                ..military_observation::AirMissionEvent::new(plane, "air_superiority", at)
            });
        }
        "air_superiority"
    }

    fn run_ai_fighter(&mut self, plane: &Unit) -> &'static str {
        let here = (plane.x, plane.y);
        let bases = self.air_bases(plane);
        let patrols = self.patrols_at(plane, here);
        // 0x459c05–0x459c47: stay on patrol until desired patrols (min 1) are filled.
        let desired = self.air_threat_at(plane.owner, here).max(1);
        if bases[0].contains(&here) && patrols < desired {
            return self.patrols(plane);
        }
        let mut best: Option<(i32, At)> = None;
        for &at in bases.iter().flatten() {
            let fighters = self.others_based_at(plane, at, Role::AirDefense);
            let worth = (self.air_threat_at(plane.owner, at) + 1) / (fighters + 1);
            if worth > best.map_or(0, |(most, _)| most) {
                best = Some((worth, at));
            }
        }
        if let Some((_, base)) = best.filter(|&(_, base)| base != here)
            && self.flies_to_base(plane, base)
        {
            return "rebase";
        }
        if self.air_threat_at(plane.owner, here) > patrols {
            return self.patrols(plane);
        }
        match self.best_bombardment(plane) {
            Some(at) if self.bombs(plane, at, Aim::Precise) => "bombard",
            _ => self.patrols(plane),
        }
    }

    /// One aircraft's turn. A damaged one rests.
    pub(super) fn run_ai_aircraft(&mut self, id: UnitId) -> &'static str {
        self.cancel_unit_order(id);
        let Some(plane) = self.unit_by_id(id).cloned() else {
            return "idle_on_base";
        };
        if plane.kind.has_ai_strategy(Role::AirTransport) {
            return self.run_ai_helicopter(&plane);
        }
        if plane.hp < plane.max_hit_points() {
            self.fortify_unit(id);
            return "heals";
        }
        if !self.aircraft_on_base(&plane) || plane.moves_left <= 0 {
            return "idle_on_base";
        }
        if plane.kind.has_ai_strategy(Role::AirBombard) {
            self.run_ai_bomber(&plane)
        } else {
            self.run_ai_fighter(&plane)
        }
    }
}

#[cfg(test)]
mod tests;
