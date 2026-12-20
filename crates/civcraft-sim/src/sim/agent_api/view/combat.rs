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
    /// The bombardment's strength.
    pub attack: i32,
    /// The target's defense against the bombarding unit, after every
    /// modifier the seat can know of.
    pub defense: i32,
    /// Shots fired at the chosen target (the rate of fire).
    pub shots: i32,
    /// The chance each shot hits: `attack / (attack + defense)` in whole
    /// 1024ths; a ship in port is missed half as often.
    pub hit_chance: f64,
    /// The chance this unit is the one shot at. All shots go at one unit, of
    /// those the seat sees the one that would defend the tile, so 0 for any
    /// other, and 0 while visible Walls stand in front of it. Land and sea
    /// guns hit a unit while any can be damaged; half or more of an
    /// aircraft's runs at a city do.
    pub target_chance: f64,
    /// Whether the shots can kill it; otherwise they stop at 1 hit point.
    pub lethal: bool,
    /// Hit points it is expected to lose, all of the above combined.
    /// Interception by fighters, SAM Batteries and anti-air units is not
    /// counted.
    pub expected_hp_removed: f64,
}

/// What one bombardment is expected to do to a city itself. Interception
/// and anti-air fire are not counted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BombardCityOdds {
    /// The chance it kills a citizen, when nothing stands in front.
    pub citizen: f64,
    /// The chance it destroys a building, of those the seat knows of, when
    /// nothing stands in front.
    pub building: f64,
    /// The chance it brings down the Walls or Coastal Fortress in front of
    /// everything else; `None` when the seat sees none there.
    pub fortification: Option<f64>,
    /// The chance it brings down the city's Walls, as the fortification in
    /// front or as one of the buildings the seat knows of.
    pub walls: f64,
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
        if !sim.bombard_reaches(bomber, target, self.seat) {
            return None;
        }
        let city = self.city_as_known_at(x, y);
        let forecast = sim.bombard_forecast(bomber, x, y, Some(self.seat), city.as_ref());
        let target_chance = match forecast.unit {
            Some((unit, chance, _)) if unit.id == target.id && forecast.fortification.is_none() => {
                chance
            }
            _ => 0.0,
        };
        let (attack, defense) =
            sim.bombard_strengths_for_seat(bomber, target, x, y, city.as_ref(), Some(self.seat));
        let shots =
            sim.bombard_unit_shots_for_seat(bomber, target, x, y, city.as_ref(), Some(self.seat));
        let lethal = bomber.kind.has_lethal_bombard_against(target.kind);
        Some(BombardOdds {
            attack,
            defense,
            shots: shots.count,
            hit_chance: shots.hit_chance(),
            target_chance,
            lethal,
            expected_hp_removed: target_chance
                * shots.expected_hits(target.hp - i32::from(!lethal)),
        })
    }

    /// What a bombardment of another nation's city in sight by the seat's
    /// `bomber` is expected to do to the city itself; range, moves and war
    /// are not checked.
    pub fn bombard_city_odds(&self, bomber: UnitId, city: CityId) -> Option<BombardCityOdds> {
        let _profile = self.profile();
        let sim = self.sim;
        let bomber = self.own_unit(bomber)?;
        if !sim.has_bombard_capability(bomber.kind) {
            return None;
        }
        let city = sim
            .city_by_id(city)
            .filter(|city| sim.seat_sees_at(self.seat, city.x, city.y))?;
        let known = self.city_as_known_at(city.x, city.y)?;
        let forecast = sim.bombard_forecast(bomber, city.x, city.y, Some(self.seat), Some(&known));
        let fortification = sim.bombard_fortification_shots(city, bomber.kind, Some(&known));
        let walls = match &fortification {
            Some((Building::CITY_WALLS, shots)) => shots.any_hit(),
            _ if known.has_building(Building::CITY_WALLS) => {
                let targets = known.buildings.iter().filter(|b| b.can_be_bombarded());
                forecast.building / targets.count().max(1) as f64
            }
            _ => 0.0,
        };
        Some(BombardCityOdds {
            citizen: forecast.citizen,
            building: forecast.building,
            fortification: fortification.map(|(_, shots)| shots.any_hit()),
            walls,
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

#[cfg(test)]
mod tests;
