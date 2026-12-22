//! Civ III culture flipping: a city's citizens may overthrow its owner and join
//! another nation (docs/civ3-rules-audit/culture.md; `0x4b9850`).

use crate::rules::{Building, Genus};
use crate::sim::state::deeds::Deed;
use crate::sim::{City, CityId, Simulation, UnitId, lifecycle, notifications};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How long a city cannot go over after it was founded or changed hands
/// without a fight, and after it was conquered.
pub(in crate::sim) const SETTLED_IMMUNITY: i32 = 10;
pub(in crate::sim) const CONQUEST_IMMUNITY: i32 = 1;

/// A city that has thrown its owner out and waits for the person at the screen
/// to take it in. It stays with its owner until then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionOffer {
    pub city_id: CityId,
    /// Its owner.
    pub from: usize,
    /// The nation it wants to join.
    pub to: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::sim) struct Conversions {
    offers: Vec<ConversionOffer>,
    /// The capital each nation lost since its cities last had their turn.
    lost_capitals: BTreeMap<usize, CityId>,
}

impl Conversions {
    pub(in crate::sim) fn capital_lost(&mut self, owner: usize, city: CityId) {
        self.lost_capitals.insert(owner, city);
    }

    /// A destroyed city answers no offer, and was not lost to a rival.
    pub(in crate::sim) fn city_gone(&mut self, city: CityId) {
        self.offers.retain(|offer| offer.city_id != city);
        self.lost_capitals.retain(|_, &mut lost| lost != city);
    }

    pub(in crate::sim) fn cities_had_their_turn(&mut self, owner: usize) {
        self.lost_capitals.remove(&owner);
    }

    pub(in crate::sim) fn is_valid(&self, players: usize, city_bound: CityId) -> bool {
        self.offers
            .iter()
            .all(|offer| offer.from < players && offer.to < players && offer.city_id < city_bound)
            && self
                .lost_capitals
                .iter()
                .all(|(&owner, &city)| owner < players && city < city_bound)
    }
}

/// What draws a city's citizens to one other nation.
#[derive(Clone, Copy, Debug, Default)]
struct Pull {
    /// Its citizens in the city, and those of them who resist.
    citizens: i32,
    resisters: i32,
    /// How many of the 20 tiles around the city it owns.
    tiles: i32,
    disorder: bool,
    celebrating: bool,
    /// Whether it earned more culture in the city than the owner.
    leads_city: bool,
    /// The two nations' culture.
    their_culture: i64,
    our_culture: i64,
    garrison: i32,
    /// How far their capital and the owner's are, if both have one.
    capitals: Option<(i32, i32)>,
    /// The owner has just lost its capital to an enemy.
    lost_capital: bool,
}

impl Pull {
    /// The chance that the city goes over this turn, as a share of a range
    /// (`0x4b9928` to `0x4b9d13`). Every division drops the remainder.
    fn chance(self) -> (i32, i32) {
        let mut pull = (self.citizens + self.resisters + (self.tiles - 2).max(0)).min(10);
        if self.disorder {
            pull *= 2;
        }
        if self.leads_city {
            pull *= 2;
        }
        let theirs = self.their_culture.max(0).saturating_add(1);
        let ours = self.our_culture.max(0).saturating_add(1);
        pull = if theirs > ours.saturating_mul(4) {
            pull * 4
        } else {
            (i64::from(pull) * theirs / ours) as i32
        };
        if self.celebrating {
            pull /= 2;
        }
        pull -= self.garrison;
        if pull <= 0 {
            return (0, 1);
        }
        if self.lost_capital {
            // The original's 1.4 is just below 1.4, so 5 becomes 6, not 7.
            pull = (7 * pull - 1) / 5;
        }
        let range = self.capitals.map_or(2_000, |(theirs, ours)| {
            (2_000 * theirs / ours.max(1)).clamp(500, 8_000)
        });
        (pull, range)
    }
}

impl Simulation {
    /// Keeps `city_index` from converting for `turns`, and the cities of other
    /// nations around it for at least as long (`0x4c4450`).
    pub(in crate::sim) fn settle_allegiance(&mut self, city_index: usize, turns: i32) {
        let city = &mut self.cities[city_index];
        city.conversion_immunity = turns;
        let (id, owner, at) = (city.id, city.owner, (city.x, city.y));
        self.conversions.offers.retain(|offer| offer.city_id != id);
        let wrap = self.map_wrap;
        for other in &mut self.cities {
            if other.owner != owner && wrap.in_city_surroundings(at, (other.x, other.y)) {
                other.conversion_immunity = other.conversion_immunity.max(turns);
            }
        }
    }

    /// The first step of a city's turn. True when it left its owner, which ends
    /// the city's turn.
    pub(in crate::sim) fn city_converts(&mut self, city_index: usize) -> bool {
        let city = &self.cities[city_index];
        let id = city.id;
        if city.conversion_immunity > 0 {
            self.cities[city_index].conversion_immunity -= 1;
            return false;
        }
        self.conversions.offers.retain(|offer| offer.city_id != id);
        self.roll_conversions(city_index, 0)
    }

    /// Rolls for each nation from `first` on; the first to succeed is offered
    /// the city. One that refuses leaves the others their chance.
    fn roll_conversions(&mut self, city_index: usize, first: usize) -> bool {
        let city = &self.cities[city_index];
        if !self.game_rules.cultural_conversions || city.has_building(Building::PALACE) {
            return false;
        }
        let (owner, id) = (city.owner, city.id);
        let pressure = self.conversion_pressure(city);
        for rival in self.campaign_civilizations() {
            let drawn = pressure[rival];
            if rival < first
                || rival == owner
                || (drawn.citizens + drawn.resisters == 0 && drawn.tiles <= 2)
            {
                continue;
            }
            let (pull, range) = self.conversion_chance(&self.cities[city_index], rival, drawn);
            if pull == 0 || self.rand_below(range) >= pull {
                continue;
            }
            if self.is_interactive_viewer(rival) {
                self.conversions.offers.push(ConversionOffer {
                    city_id: id,
                    from: owner,
                    to: rival,
                });
                return false;
            }
            if self.takes_converted_city(&self.cities[city_index], rival) {
                self.convert_city(city_index, rival);
                return true;
            }
            self.refuse_conversion(city_index, rival);
        }
        false
    }

    /// Count each local source once, even when many nations are alive.
    fn conversion_pressure(&self, city: &City) -> Vec<Pull> {
        let mut pressure = vec![Pull::default(); self.players.len()];
        for &(owner, count) in city.foreign_citizens.iter().rev() {
            if let Some(pull) = pressure.get_mut(owner) {
                pull.citizens = count;
            }
        }
        // Reverse writes preserve the first matching cohort. As in
        // resister_cohorts, only living foreign citizens can resist.
        for &(owner, count) in city.resisters.iter().rev() {
            if let Some(pull) = pressure.get_mut(owner) {
                pull.resisters = count.min(pull.citizens);
            }
        }
        for (_, _, x, y) in self.map_city_radius(city) {
            if (x, y) != (city.x, city.y)
                && let Some(owner) = self.tile(x, y).owner
                && let Some(pull) = pressure.get_mut(owner)
            {
                pull.tiles += 1;
            }
        }
        pressure
    }

    /// The chance, as a share of a range, that `city` joins `rival` this turn.
    fn conversion_chance(&self, city: &City, rival: usize, drawn: Pull) -> (i32, i32) {
        let summaries = self.caches.city_summaries(self);
        // For a landless rival keep the usual settler and imagined-seat
        // checks, but only if it exerts pressure.
        if summaries[rival].indices.is_empty() && !self.player_alive(rival) {
            return (0, 1);
        }
        let capital = |owner: usize| {
            summaries[owner].capital.map(|i| {
                let capital = &self.cities[i];
                self.civ3_distance(capital.x, capital.y, city.x, city.y)
            })
        };
        let culture = |owner: usize| {
            self.culture_outside_cities(owner)
                .saturating_add(summaries[owner].history)
        };
        Pull {
            disorder: city.anarchy > 0,
            celebrating: self.base_city_celebrating(city),
            leads_city: city.culture_of(rival) > city.culture_of(city.owner),
            their_culture: culture(rival),
            our_culture: culture(city.owner),
            garrison: self.garrison(city),
            capitals: capital(rival).zip(capital(city.owner)),
            lost_capital: self.conversions.lost_capitals.contains_key(&city.owner),
            ..drawn
        }
        .chance()
    }

    /// Whether a computer player takes in a city that wants to join (`0x445870`):
    /// from an enemy, for a great wonder it built or can use, for its own
    /// people, or while it has fewer than twice its optimal number of cities.
    fn takes_converted_city(&self, city: &City, rival: usize) -> bool {
        let mut theirs = city.clone();
        theirs.owner = rival;
        self.at_war(rival, city.owner)
            || city.has_citizens_of(rival)
            || city.buildings.iter().any(|&building| {
                building.data().genus == Genus::GreatWonder
                    && (!self.building_is_obsolete(&theirs, building, None)
                        || city
                            .culture_buildings
                            .iter()
                            .any(|age| age.building == building && age.builder == rival))
            })
            || (self.cities_owned_by(rival).count() as i32) < 2 * self.optimal_cities(rival)
    }

    /// The city goes over to `rival` (`0x570bb0`): its owner's units there are
    /// lost, nobody resists, no gold changes hands, and the new owner gets one
    /// defender.
    fn convert_city(&mut self, city_index: usize, rival: usize) {
        let city = &self.cities[city_index];
        let (id, from, at, name) = (city.id, city.owner, (city.x, city.y), city.name.clone());
        for unit in &mut self.units {
            if unit.owner == from && unit.home_city == Some(id) {
                unit.home_city = None;
            }
        }
        let inside: Vec<UnitId> = self
            .units
            .iter()
            .filter(|unit| unit.owner == from && (unit.x, unit.y) == at)
            .map(|unit| unit.id)
            .collect();
        self.remove_units_with_cargo_because(inside, lifecycle::UnitRemoval::CityLost);
        self.transfer_city_because(city_index, rival, lifecycle::TransferReason::Conversion);

        let city = &mut self.cities[city_index];
        city.shields = 0;
        city.food = 0;
        city.worklist.clear();
        city.anarchy = 0;
        city.was_happy = false;
        city.resisters.clear();
        let production = self.replacement_production(rival, id);
        self.set_production(city_index, production);
        self.station_free_defender(city_index);
        self.refresh_visibility();

        if self.is_viewer(from) || self.is_viewer(rival) {
            let noun = self.civilization_noun(rival);
            self.add_contextual_notification(
                format!("The people of {name} have pledged allegiance to the {noun}."),
                notifications::NotificationCategory::City,
                notifications::NotificationPriority::Important,
                Some(id),
                None,
            );
            if self.is_viewer(from) {
                let mut values = vec![("$CITY1", name), ("$CIVNOUN2", noun)];
                let wonder = self.captured_city_view(id).and_then(|(_, wonder)| wonder);
                let tag = if let Some(wonder) = wonder {
                    values.push(("$WONDER3", wonder));
                    "THEY_CONVERT_CITY_WITH_WONDER"
                } else {
                    "THEY_CONVERT_CITY"
                };
                self.in_script_words(tag, &values);
            }
        }
        self.announce_destroyed_civs(&[rival, from]);
    }

    /// The unit a converted city greets its new owner with (`0x436840`): of the
    /// offensive and defensive land units it can build, the one that defends
    /// best, then the cheapest, then a defensive one.
    fn station_free_defender(&mut self, city_index: usize) {
        let city = &self.cities[city_index];
        let defender = self.free_city_fighter(city, true);
        let (owner, x, y, id) = (city.owner, city.x, city.y, city.id);
        let Some(kind) = defender else {
            return;
        };
        let unit_id =
            self.spawn_unit_with_origin(owner, kind, x, y, lifecycle::UnitOrigin::Spawned);
        self.note_free_defender(unit_id, kind);
        let unit = self
            .units
            .iter_mut()
            .find(|unit| unit.id == unit_id)
            .expect("the unit has just been placed");
        unit.set_experience_rank(1);
        unit.hp = unit.max_hit_points();
        unit.home_city = Some(id);
        unit.home_order = unit_id.get();
    }

    /// `rival` does not take the city: its owner thinks the better of it.
    fn refuse_conversion(&mut self, city_index: usize, rival: usize) {
        let city = &self.cities[city_index];
        self.diplomacy
            .remember(city.owner, rival, Deed::DeclinedCity);
        if !self.is_viewer(city.owner) {
            return;
        }
        let (id, name) = (city.id, city.name.clone());
        let (noun, adjective) = (
            self.civilization_noun(rival),
            self.civilization_adjective(rival),
        );
        self.add_contextual_notification(
            format!(
                "The people of {name} pledged allegiance to the {noun}, but the {adjective} government refused them."
            ),
            notifications::NotificationCategory::City,
            notifications::NotificationPriority::Important,
            Some(id),
            None,
        );
        self.in_script_words(
            "THEY_REFUSED_TO_CONVERT_CITY",
            &[
                ("$CITY1", name),
                ("$CIVNOUN3", noun),
                ("$CIVADJ2", adjective),
            ],
        );
    }

    /// The city that waits for the actor to take it in or turn it away.
    pub fn conversion_offer(&self) -> Option<ConversionOffer> {
        if self.game_over.is_some() {
            return None;
        }
        let seat = self.actor();
        self.conversions
            .offers
            .iter()
            .copied()
            .find(|offer| offer.to == seat && self.city_is_held_by(offer.city_id, offer.from))
    }

    /// `Command::AnswerConversion`: takes the city in, or turns it away and
    /// leaves it to the nations after us.
    pub(in crate::sim) fn answer_conversion(&mut self, accept: bool) -> bool {
        let Some(offer) = self.conversion_offer() else {
            return false;
        };
        self.conversions
            .offers
            .retain(|other| other.city_id != offer.city_id);
        let index = self
            .city_index_by_id(offer.city_id)
            .expect("an offered city stands");
        if accept {
            self.convert_city(index, offer.to);
            self.check_game_over_by(&[offer.to]);
        } else {
            self.refuse_conversion(index, offer.to);
            self.roll_conversions(index, offer.to + 1);
        }
        true
    }
}

#[cfg(test)]
mod tests;
