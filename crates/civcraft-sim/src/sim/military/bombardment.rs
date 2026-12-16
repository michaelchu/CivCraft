//! What a bombardment hits and how likely, as in Civ III: the one target rule
//! and the one set of odds. The bombardment itself (`mobility/aviation/bombard.rs`),
//! the defensive shot, the agent API and every AI estimate read them here, so
//! a predicted chance is the real one.
//!
//! A shot misses in [`round_odds`] of 1024 draws, the bombard strength against
//! a defense raised by the same bonuses as in a fight.

use super::fight::{ODDS_SCALE, round_odds};
use crate::rules::Building;
use crate::rules::engine_rules::BombardDefense;
use crate::sim::{City, POWER_FACTOR, Simulation, Unit, UnitKind};

/// The kind of place a unit fights in, which decides what can hit it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Domain {
    Land,
    Sea,
    Air,
}

fn domain(kind: UnitKind) -> Domain {
    if kind.is_naval() {
        Domain::Sea
    } else if kind.is_air_domain() {
        Domain::Air
    } else {
        Domain::Land
    }
}

/// Whether two units are of the same land, sea or air kind.
pub(in crate::sim) fn same_domain(one: UnitKind, other: UnitKind) -> bool {
    domain(one) == domain(other)
}

/// The shots one bombardment fires at its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) struct Shots {
    pub(in crate::sim) count: i32,
    /// How many of 1024 draws miss.
    pub(in crate::sim) miss: i32,
}

impl Shots {
    pub(in crate::sim) fn hit_chance(self) -> f64 {
        1.0 - f64::from(self.miss) / f64::from(ODDS_SCALE)
    }

    /// The chance of at least one hit, which is all a citizen, a building or
    /// a tile improvement takes.
    pub(in crate::sim) fn any_hit(self) -> f64 {
        1.0 - (1.0 - self.hit_chance()).powi(self.count)
    }

    /// The chance of exactly `0, 1, 2, ...` hits.
    fn distribution(self) -> impl Iterator<Item = f64> {
        let (hit, miss) = (self.hit_chance(), 1.0 - self.hit_chance());
        let mut chance = miss.powi(self.count);
        (0..=self.count).map(move |hits| {
            if hits > 0 {
                chance *= f64::from(self.count - hits + 1) / f64::from(hits) * hit / miss;
            }
            chance
        })
    }

    /// The hit points a unit with `spare` to lose is expected to lose.
    pub(in crate::sim) fn expected_hits(self, spare: i32) -> f64 {
        self.distribution()
            .zip(0..)
            .map(|(chance, hits)| chance * f64::from(spare.min(hits)))
            .sum()
    }

    /// The chance of `wanted` hits or more.
    pub(in crate::sim) fn at_least(self, wanted: i32) -> f64 {
        self.distribution()
            .zip(0..)
            .filter(|&(_, hits)| hits >= wanted)
            .map(|(chance, _)| chance)
            .sum()
    }
}

/// How a bombardment of a city is shared out among its citizens, its
/// buildings and its units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) struct CityShares {
    /// The sides of the die an aircraft rolls first: 0 is a citizen, 1 a
    /// building, anything else a unit. Guns roll none.
    pub(in crate::sim) die: Option<i32>,
    /// Whether any unit there can be damaged.
    pub(in crate::sim) has_unit: bool,
}

impl CityShares {
    /// Land and sea guns damage units while they can, and only then the city;
    /// aircraft always may hit either.
    pub(in crate::sim) fn unit(self) -> f64 {
        match self.die {
            _ if !self.has_unit => 0.0,
            Some(sides) => 1.0 - 2.0 / f64::from(sides),
            None => 1.0,
        }
    }

    /// The share of the citizens, and as much again of the buildings.
    pub(in crate::sim) fn citizens(self) -> f64 {
        (1.0 - self.unit()) / 2.0
    }
}

/// What a bombardment of a tile is expected to do.
pub(in crate::sim) struct BombardForecast<'a> {
    /// The Walls or Coastal Fortress that take every shot while they stand.
    /// The chances below are those once they are gone.
    pub(in crate::sim) fortification: Option<Shots>,
    /// The unit that may be hit, the chance it is the target, and the shots.
    pub(in crate::sim) unit: Option<(&'a Unit, f64, Shots)>,
    /// The chance a citizen is killed.
    pub(in crate::sim) citizen: f64,
    /// The chance a building is destroyed.
    pub(in crate::sim) building: f64,
    /// The chance the tile's improvements are hit.
    pub(in crate::sim) improvement: f64,
}

/// The Walls or Coastal Fortress a bombardment of `city` must destroy first,
/// and its strength: Walls in a town stand against land guns, a Coastal
/// Fortress against ships. Aircraft and missiles pass both.
pub(in crate::sim) fn bombard_fortification(
    city: &City,
    attacker: UnitKind,
) -> Option<(Building, i32)> {
    let rules = BombardDefense::CAMPAIGN;
    let town = city.size <= crate::rules::native::economy().city.town_max_size;
    match domain(attacker) {
        Domain::Sea => city
            .has_building(Building::COASTAL_DEFENSE)
            .then_some((Building::COASTAL_DEFENSE, rules.coastal_fortress_naval)),
        Domain::Land if !attacker.is_missile() => (town && city.has_building(Building::CITY_WALLS))
            .then_some((Building::CITY_WALLS, rules.walls)),
        Domain::Land | Domain::Air => None,
    }
}

impl Simulation {
    /// The strengths a bombardment of `target` on (x, y) opens with. The city
    /// there is read from `known_city` when given.
    #[cfg(test)]
    pub(in crate::sim) fn bombard_strengths(
        &self,
        attacker: &Unit,
        target: &Unit,
        x: i32,
        y: i32,
        known_city: Option<&City>,
    ) -> (i32, i32) {
        self.bombard_strengths_for_seat(attacker, target, x, y, known_city, None)
    }

    pub(in crate::sim) fn bombard_strengths_for_seat(
        &self,
        attacker: &Unit,
        target: &Unit,
        x: i32,
        y: i32,
        known_city: Option<&City>,
        seat: Option<usize>,
    ) -> (i32, i32) {
        (
            attacker.kind.bombard_strength()
                * (POWER_FACTOR
                    + self.barbarian_combat_bonus(attacker.owner, target.owner)
                    + self.radar_tower_bonus(attacker.owner, x, y, seat)),
            self.unit_defense_strength(target)
                * (POWER_FACTOR
                    + self.defense_bonus(target, x, y, Some(attacker.kind), None, known_city)
                    + self.barbarian_combat_bonus(target.owner, attacker.owner)
                    + self.radar_tower_bonus(target.owner, x, y, seat)),
        )
    }

    /// The shots of a bombardment at a unit on (x, y). A ship in port is
    /// missed half as often.
    pub(in crate::sim) fn bombard_unit_shots(
        &self,
        attacker: &Unit,
        target: &Unit,
        x: i32,
        y: i32,
        known_city: Option<&City>,
    ) -> Shots {
        self.bombard_unit_shots_for_seat(attacker, target, x, y, known_city, None)
    }

    pub(in crate::sim) fn bombard_unit_shots_for_seat(
        &self,
        attacker: &Unit,
        target: &Unit,
        x: i32,
        y: i32,
        known_city: Option<&City>,
        seat: Option<usize>,
    ) -> Shots {
        let (attack, defense) =
            self.bombard_strengths_for_seat(attacker, target, x, y, known_city, seat);
        let miss = round_odds(attack, defense);
        let in_port =
            target.kind.is_naval() && !attacker.kind.is_missile() && self.city_at(x, y).is_some();
        Shots {
            count: attacker.kind.bombard_rate(),
            miss: if in_port { (miss + 1) / 2 } else { miss },
        }
    }

    /// The defense of something on (x, y) that is no unit, from its `base`:
    /// raised by the terrain, the city's size, its best defensive building
    /// or a Fortress, as a unit's is.
    pub(in crate::sim) fn object_defense(
        &self,
        base: i32,
        attacker: UnitKind,
        x: i32,
        y: i32,
        known_city: Option<&City>,
    ) -> i32 {
        let owner = self
            .city_at(x, y)
            .map(|city| city.owner)
            .or(self.tile(x, y).owner)
            .unwrap_or(0);
        base * (100
            + self.tile(x, y).terrain.defense_bonus()
            + self.defend_bonus_against_city(owner, attacker, x, y, None, known_city))
            / 100
    }

    fn object_shots(
        &self,
        base: i32,
        attacker: UnitKind,
        x: i32,
        y: i32,
        known_city: Option<&City>,
    ) -> Shots {
        Shots {
            count: attacker.bombard_rate(),
            miss: round_odds(
                attacker.bombard_strength(),
                self.object_defense(base, attacker, x, y, known_city),
            ),
        }
    }

    /// The shots at the Walls or Coastal Fortress in front of the city on
    /// (x, y), when it has them.
    pub(in crate::sim) fn bombard_fortification_shots(
        &self,
        city: &City,
        attacker: UnitKind,
        known_city: Option<&City>,
    ) -> Option<(Building, Shots)> {
        let (building, base) = bombard_fortification(known_city.unwrap_or(city), attacker)?;
        Some((
            building,
            self.object_shots(base, attacker, city.x, city.y, known_city),
        ))
    }

    /// The shots at a citizen of the city on (x, y).
    pub(in crate::sim) fn bombard_citizen_shots(
        &self,
        attacker: UnitKind,
        x: i32,
        y: i32,
        known_city: Option<&City>,
    ) -> Shots {
        let base = BombardDefense::CAMPAIGN.citizen;
        self.object_shots(base, attacker, x, y, known_city)
    }

    /// The shots at a building of the city on (x, y), or at the tile's
    /// improvements when there is no city.
    pub(in crate::sim) fn bombard_building_shots(
        &self,
        attacker: UnitKind,
        x: i32,
        y: i32,
        known_city: Option<&City>,
    ) -> Shots {
        let base = BombardDefense::CAMPAIGN.building;
        self.object_shots(base, attacker, x, y, known_city)
    }

    /// Whether a bombardment by `attacker` can damage `unit` on (x, y): it
    /// has a defense and a hit point to lose, and the attacker sees it. In a
    /// city everything but an Army's members is there to be hit. `seat` is an
    /// agent seat to look through instead of the attacker's nation.
    fn bombard_can_damage(
        &self,
        attacker: &Unit,
        unit: &Unit,
        (x, y): (i32, i32),
        seat: Option<usize>,
    ) -> bool {
        let in_city = self.city_at(x, y).is_some();
        let there = in_city
            || match domain(unit.kind) {
                Domain::Land => !self.tile(x, y).terrain.is_water(),
                Domain::Sea => self.tile(x, y).terrain.is_water(),
                Domain::Air => false,
            };
        there
            && (unit.transport.is_none() || in_city && !self.is_army_member(unit))
            && self.unit_defense_strength(unit) > 0
            && (unit.hp > 1 || attacker.kind.has_lethal_bombard_against(unit.kind))
            && match seat {
                // A seat may weigh a nation it is not at war with yet.
                Some(seat) => unit.owner != attacker.owner && self.unit_visible_to_seat(seat, unit),
                None => {
                    (self.at_war(attacker.owner, unit.owner) || self.is_lone_raider(attacker, unit))
                        && (in_city || self.unit_visible_to(attacker.owner, unit))
                }
            }
    }

    /// Whether `unit` hides its nationality and so counts as a Barbarian to a
    /// person's `attacker` (`0x579ff0`). Beside an ordinary unit, in a city or
    /// on a structure its nation is known, and that takes a war.
    fn is_lone_raider(&self, attacker: &Unit, unit: &Unit) -> bool {
        let (x, y) = (unit.x, unit.y);
        unit.kind.hides_nationality()
            && unit.owner != attacker.owner
            && !self.is_computer_controlled(attacker.owner)
            && !self.diplomacy.military_access(attacker.owner, unit.owner)
            && self.city_at(x, y).is_none()
            && self.structure_owner(x, y).is_none()
            && !self.has_colony_at(x, y)
            && !self.any_unit_at(x, y, |other| {
                !other.kind.hides_nationality() && !self.at_war(attacker.owner, other.owner)
            })
    }

    /// The kinds of unit on (x, y) `attacker` fires at, the preferred first:
    /// land guns hit land units on land and ships at sea; ships and missiles
    /// prefer ships, then aircraft, then land units; aircraft prefer
    /// aircraft, then ships.
    fn bombard_order(&self, attacker: &Unit, x: i32, y: i32) -> &'static [Domain] {
        match domain(attacker.kind) {
            Domain::Sea => &[Domain::Sea, Domain::Air, Domain::Land],
            Domain::Air => &[Domain::Air, Domain::Sea, Domain::Land],
            Domain::Land if attacker.kind.is_missile() => &[Domain::Sea, Domain::Air, Domain::Land],
            Domain::Land if self.tile(x, y).terrain.is_water() => &[Domain::Sea],
            Domain::Land => &[Domain::Land],
        }
    }

    /// Whether a bombardment by `attacker` could ever damage `unit` where it
    /// stands, as `seat` sees it.
    pub(in crate::sim) fn bombard_reaches(
        &self,
        attacker: &Unit,
        unit: &Unit,
        seat: usize,
    ) -> bool {
        let (x, y) = (unit.x, unit.y);
        self.bombard_order(attacker, x, y)
            .contains(&domain(unit.kind))
            && self.bombard_can_damage(attacker, unit, (x, y), Some(seat))
    }

    /// The one unit on (x, y) a bombardment fires at: of those it can damage,
    /// of the first kind in [`Self::bombard_order`], the one that would
    /// defend the tile.
    pub(in crate::sim) fn bombard_unit_target(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
        seat: Option<usize>,
    ) -> Option<&Unit> {
        self.bombard_order(attacker, x, y)
            .iter()
            .find_map(|&wanted| {
                let mut best: Option<(&Unit, [i32; 6])> = None;
                for unit in self.tile_units_ordered(x, y).filter(|unit| {
                    domain(unit.kind) == wanted
                        && self.bombard_can_damage(attacker, unit, (x, y), seat)
                }) {
                    let rank = self.defender_rank(unit);
                    if best.is_none_or(|(_, current)| rank > current) {
                        best = Some((unit, rank));
                    }
                }
                best.map(|(unit, _)| unit)
            })
    }

    /// How a bombardment of the city on (x, y) is shared out once nothing
    /// stands in front of it.
    pub(in crate::sim) fn bombard_city_shares(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
        seat: Option<usize>,
    ) -> CityShares {
        if attacker.kind.is_air_domain() {
            let units = self
                .tile_units_ordered(x, y)
                .filter(|unit| self.bombard_can_damage(attacker, unit, (x, y), seat))
                .count();
            CityShares {
                die: Some(match units {
                    0..=4 => 4,
                    5..=8 => 5,
                    _ => 6,
                }),
                has_unit: units > 0,
            }
        } else {
            CityShares {
                die: None,
                has_unit: self.bombard_unit_target(attacker, x, y, seat).is_some(),
            }
        }
    }

    /// What a bombardment of (x, y) by `attacker` is expected to do, as `seat`
    /// sees it when given, with the city there read from `known_city`.
    pub(in crate::sim) fn bombard_forecast(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
        seat: Option<usize>,
        known_city: Option<&City>,
    ) -> BombardForecast<'_> {
        let target = self.bombard_unit_target(attacker, x, y, seat);
        let shots = |unit| self.bombard_unit_shots_for_seat(attacker, unit, x, y, known_city, seat);
        let building = self.bombard_building_shots(attacker.kind, x, y, known_city);
        let mut forecast = BombardForecast {
            fortification: None,
            unit: target.map(|unit| (unit, 1.0, shots(unit))),
            citizen: 0.0,
            building: 0.0,
            improvement: 0.0,
        };
        let Some(city) = self.city_at(x, y) else {
            if target.is_none()
                && !crate::sim::mobility::aviation::bombardable_terrain_improvements(
                    self,
                    attacker.owner,
                    x,
                    y,
                )
                .is_empty()
            {
                forecast.improvement = building.any_hit();
            }
            return forecast;
        };
        let city = known_city.unwrap_or(city);
        let shares = self.bombard_city_shares(attacker, x, y, seat);
        forecast.fortification = self
            .bombard_fortification_shots(city, attacker.kind, known_city)
            .map(|(_, shots)| shots);
        if let Some((_, chance, _)) = &mut forecast.unit {
            *chance = shares.unit();
        }
        if city.size > 1 {
            forecast.citizen = shares.citizens()
                * self
                    .bombard_citizen_shots(attacker.kind, x, y, known_city)
                    .any_hit();
        }
        if city.buildings.iter().any(|b| b.can_be_bombarded()) {
            forecast.building = shares.citizens() * building.any_hit();
        }
        forecast
    }
}

#[cfg(test)]
mod tests;
