//! Combat and bombard forecasts: the powers the game's own combat code gives
//! a fight between two units the seat knows, and the damage a bombard shot
//! is expected to do.
//!
//! Both units must be the seat's own or under its live sight
//! ([`SeatView::seen_units`]). A rival's unit stats, hit points, veteran rank
//! and fortification are read as a person sees them on the map; its city is
//! read as the seat knows it: only the buildings shown on the map (Walls, a
//! Harbor, Barracks, an Airport, a Palace) and the great wonders (the Wonders
//! report names their cities) count. A rival Army is not forecast, since the
//! units it carries are hidden.

use super::SeatView;
use crate::rules::{Building, Genus};
use crate::sim::{City, CityId, Unit, UnitId};

/// The buildings a rival city shows on the map (`RenderedCityView`).
const BUILDINGS_ON_THE_MAP: [Building; 6] = [
    Building::CITY_WALLS,
    Building::HARBOR,
    Building::BARRACKS,
    Building::AIRPORT,
    Building::PALACE,
    Building::FORBIDDEN_PALACE,
];

/// A fight between two units, as the game's combat code would start it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatOdds {
    /// The attacker's power against the defender's tile, after every modifier.
    pub attack: i32,
    /// The defender's power against that attacker, after every modifier the
    /// seat can know of.
    pub defense: i32,
    pub attacker_hp: i32,
    pub defender_hp: i32,
    /// The chance the attacker kills the defender, from the game's own odds
    /// (`attack / (attack + defense)` a round in whole 1024ths, one hit point
    /// lost a round; an Army's later members fight with their own strength).
    pub attacker_wins: f64,
    /// The chance it retreats with 1 hit point instead of dying.
    pub attacker_retreats: f64,
    /// The chance the defender retreats, leaving its tile to the attacker.
    /// Whether it has a tile to flee to is not foreseen.
    pub defender_retreats: f64,
}

/// What one bombard run by a unit is expected to do to one target unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BombardOdds {
    /// Bombard attack power against the target's tile.
    pub attack: i32,
    /// The target's defence against the bombarding unit.
    pub defense: i32,
    /// Shots fired at the chosen target (the bombard rate, lower when hurt).
    pub shots: i32,
    /// The chance each shot hits: `attack / (attack + defense)`.
    pub hit_chance: f64,
    /// The chance this unit is the one shot at: 1 in the field; in a city,
    /// 0 while visible Walls stand in front (land or air bombard of a town),
    /// otherwise the half of runs that pick a unit, shared among the units
    /// the seat sees there.
    pub target_chance: f64,
    /// Whether the shots can kill it; otherwise they stop at 1 hit point.
    pub lethal: bool,
    /// Hit points it is expected to lose, all of the above combined.
    /// Interception by fighters, SAM Batteries and anti-air units is not
    /// counted.
    pub expected_hp_removed: f64,
}

impl<'a> SeatView<'a> {
    /// The fight if `attacker` attacked `defender` where it stands. Either
    /// may be the seat's own or a unit it sees; `None` for an unknown unit,
    /// two units of one owner, or another nation's Army.
    pub fn combat_odds(&self, attacker: UnitId, defender: UnitId) -> Option<CombatOdds> {
        let _profile = self.profile();
        let attacker = self.forecastable_unit(attacker)?;
        let defender = self.forecastable_unit(defender)?;
        if attacker.owner == defender.owner {
            return None;
        }
        let (x, y) = (defender.x, defender.y);
        let sim = self.sim;
        let city = self.city_as_known_at(x, y);
        let fight = sim.fight_if(
            attacker,
            defender,
            x,
            y,
            None,
            city.as_ref(),
            Some(self.seat),
        );
        let (attack, defense) = fight.strengths();
        let forecast = fight.forecast();
        Some(CombatOdds {
            attack,
            defense,
            attacker_hp: attacker.hp,
            defender_hp: defender.hp,
            attacker_wins: forecast.win,
            attacker_retreats: forecast.attacker_retreats,
            defender_retreats: forecast.defender_retreats,
        })
    }

    /// What a bombard run by the seat's `bomber` (artillery, a ship or an
    /// aircraft) is expected to do to `target`, another nation's unit it
    /// sees, wherever the two stand: range, moves and war are not checked.
    /// `None` when `bomber` is not the seat's or cannot bombard, or for an
    /// unknown target or one it could never hit (a unit carried by another,
    /// a class it cannot reach, an aircraft in the field against an
    /// aircraft).
    pub fn bombard_odds(&self, bomber: UnitId, target: UnitId) -> Option<BombardOdds> {
        let _profile = self.profile();
        let sim = self.sim;
        let bomber = self.own_unit(bomber)?;
        if !sim.has_bombard_capability(bomber.kind) {
            return None;
        }
        let target = self.forecastable_unit(target)?;
        let (x, y) = (target.x, target.y);
        if target.owner == self.seat || !self.bombard_can_reach(bomber, target) {
            return None;
        }
        let city = self.city_as_known_at(x, y);
        let target_chance = match &city {
            None => 1.0,
            Some(city) => {
                if crate::sim::mobility::aviation::city_bombard_fortification(city, bomber.kind)
                    .is_some()
                {
                    0.0
                } else {
                    let targets = sim
                        .units
                        .iter()
                        .filter(|unit| (unit.x, unit.y) == (x, y) && unit.owner != self.seat)
                        .filter(|unit| sim.unit_visible_to_seat(self.seat, unit))
                        .filter(|unit| self.bombard_can_reach(bomber, unit))
                        .count();
                    0.5 / targets.max(1) as f64
                }
            }
        };
        let attack = sim.bombard_attack_power(bomber, x, y)
            + sim.radar_bombard_power(bomber, x, y, Some(self.seat));
        let defense = sim.defense_power_against_known_city(
            target,
            x,
            y,
            bomber.kind,
            city.as_ref(),
            self.seat,
        );
        let shots = sim.bombard_shots(bomber);
        let lethal = bomber.kind.has_lethal_bombard_against(target.kind);
        let hit_chance = if attack + defense > 0 {
            f64::from(attack) / f64::from(attack + defense)
        } else {
            0.0
        };
        let cap = if lethal { target.hp } else { target.hp - 1 }.max(0);
        let expected_hp_removed = target_chance * expected_capped_hits(shots, hit_chance, cap);
        Some(BombardOdds {
            attack,
            defense,
            shots,
            hit_chance,
            target_chance,
            lethal,
            expected_hp_removed,
        })
    }

    /// The seat's own unit, or another's under its sight that is not an
    /// Army (whose cargo it cannot see).
    fn forecastable_unit(&self, id: UnitId) -> Option<&'a Unit> {
        let unit = self.sim.unit_by_id(id)?;
        if unit.owner == self.seat {
            return Some(unit);
        }
        (self.sim.unit_visible_to_seat(self.seat, unit) && unit.kind != crate::sim::UnitKind::Army)
            .then_some(unit)
    }

    /// Whether `bomber`'s shots could fall on `target`, by the bombard
    /// rule's own target filter (war aside).
    fn bombard_can_reach(&self, bomber: &Unit, target: &Unit) -> bool {
        let sim = self.sim;
        let (x, y) = (target.x, target.y);
        let in_city = sim.city_at(x, y).is_some();
        target.transport.is_none()
            && (in_city || !(bomber.kind.fuel_capacity() > 0 && target.kind.fuel_capacity() > 0))
            && sim.combat_target_reachable(bomber.kind, target.kind, x, y)
    }

    /// The city on (x, y) as the seat knows it, when it is another nation's:
    /// a copy keeping only the buildings shown on the map and great wonders.
    /// `None` for no city or one of the seat's own (read as it is).
    pub(super) fn city_as_known_at(&self, x: i32, y: i32) -> Option<City> {
        let city = self.sim.city_at(x, y)?;
        if city.owner == self.seat {
            return None;
        }
        let mut known = city.clone();
        known
            .buildings
            .retain(|&building| shown_on_the_map(building));
        Some(known)
    }

    /// The buildings of another nation's city `id` as the seat knows them:
    /// those shown on the map and the great wonders, live while the city is
    /// in sight, otherwise as the seat last saw it. Empty for a city it has
    /// no record of.
    pub(in crate::sim::agent_api) fn known_buildings(&self, id: CityId) -> Vec<Building> {
        let (sim, seat) = (self.sim, self.seat);
        let live = sim
            .city_by_id(id)
            .filter(|city| sim.seat_sees_at(seat, city.x, city.y));
        let buildings = match live {
            Some(city) => &city.buildings,
            None => match sim.observed_map.cities.get(&(seat, id)) {
                Some((_, observed)) => &observed.city.buildings,
                None => return Vec::new(),
            },
        };
        buildings
            .iter()
            .copied()
            .filter(|&building| shown_on_the_map(building))
            .collect()
    }
}

/// Whether a person sees `building` in another nation's city: a building
/// drawn on the map, or a great wonder (the Wonders report names its city).
fn shown_on_the_map(building: Building) -> bool {
    BUILDINGS_ON_THE_MAP.contains(&building) || building.data().genus == Genus::GreatWonder
}

/// `E[min(hits, cap)]` for `hits` ~ Binomial(`shots`, `p`).
fn expected_capped_hits(shots: i32, p: f64, cap: i32) -> f64 {
    let shots = shots.max(0);
    let mut expected = 0.0;
    // Probability of exactly k hits, built up term by term.
    let mut probability = (1.0 - p).powi(shots);
    for k in 0..=shots {
        if k > 0 {
            probability = if p >= 1.0 {
                if k == shots { 1.0 } else { 0.0 }
            } else {
                probability * f64::from(shots - k + 1) / f64::from(k) * p / (1.0 - p)
            };
        }
        expected += probability * f64::from(k.min(cap));
    }
    expected
}

#[cfg(test)]
mod tests;
