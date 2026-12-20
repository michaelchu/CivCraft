//! What each building is worth to a city (`0x430eb2-0x432a9c`).

use super::facts::{Facts, LARGE};
use crate::rules::city_build::{
    BuildRecord, CULTURE, Effect, HAPPINESS, PRODUCTION, build_record, effect_categories,
};
use crate::rules::engine_rules::GreatLeaderSettings;
use crate::rules::native::CivTrait;
use crate::rules::{Building, Genus};
use crate::sim::disband_choice::is_combat_unit;
use crate::sim::economy::luxury_faces;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{City, Production, Simulation, TradeShare};

/// A city whose culture a turn is above this may lead the world in culture.
const CULTURE_LEADER_ABOVE: i64 = 2;

impl Simulation {
    pub(super) fn building_score(
        &mut self,
        city: &City,
        facts: &Facts,
        record: &'static BuildRecord,
    ) -> i32 {
        let building = record.building;
        let data = building.data();
        let wonder = matches!(data.genus, Genus::GreatWonder | Genus::SmallWonder);
        // A wonder that supplies a building is worth what that building is.
        let supplied = data.gain_on_continent;
        let judged = supplied.map_or(record, build_record);
        let mut score: i32 = judged
            .effects
            .iter()
            .map(|&effect| self.effect_value(city, facts, effect))
            .sum();
        score += self.culture_value(city, facts, judged.building);
        score += 2 * facts.net_shields * judged.production;
        score += self.mood_score(facts, judged, city.entertainers() > 0);

        score = if score > 0 {
            score + self.score_luck()
        } else {
            0
        };
        if supplied.is_some() {
            score *= (facts.landmass_cities / 2).max(1);
        }
        if !wonder
            && data.culture_per_turn > 0
            && facts.defenders() > 0
            && self.city_culture_per_turn(city) == 0
        {
            score += if facts.rivals > 0 && !facts.at_peace() {
                8
            } else {
                64
            };
        }

        // The capital of a settled nation in safety builds wonders however
        // long they take, and gladly in peace.
        if wonder && facts.capital && facts.cities >= 3 && facts.defenders() >= 2 && facts.safe() {
            if facts.at_peace() {
                score *= 2;
            }
        } else {
            let order = Production::Building(building);
            let delay = self.order_delay(city, facts.forecast.shield_surplus(), order);
            score = (score - delay).max(0);
        }
        if facts.safe() {
            score = self.peacetime_score(facts, record, judged, score);
        }

        if record.has(Effect::PowerPlant) && data.pollution == 0 {
            score = score * 3 / 2;
        }
        if record.has(Effect::VeteranUnits)
            && facts.missing > 0
            && facts.defenders() >= facts.desired
        {
            score *= 2;
        }
        score = match facts.defenders() {
            ..=0 => 0,
            1 => score / 2,
            _ => score,
        };
        if wonder
            && (facts.missing == facts.desired
                || (city.size == 1 && facts.food_surplus < 2)
                || facts.net_shields < 2)
        {
            score = 0;
        }
        let first_settler_due = facts.cities == 1 && facts.nation[Role::Settle] == 0;
        let helps_growth = record.has(Effect::Granary)
            && facts.food_surplus <= 1
            && self.city_border_radius(city) != 1;
        if first_settler_due && !record.has(Effect::Wealth) && !helps_growth {
            score = 0;
        }
        if record.has(Effect::PowerPlant) && !self.best_power_plant_yet(city, record) {
            score = 0;
        }
        score = self.preferred(facts, building_categories(record, judged), score);
        score + self.free_units_score(city, building)
    }

    /// 0x431e20 values a building under an active wonder. 0x431f12
    /// values the wonder itself by the buildings already owned.
    pub(super) fn mood_score(
        &self,
        facts: &Facts,
        judged: &BuildRecord,
        entertainers: bool,
    ) -> i32 {
        let reached = if judged.has(Effect::ContinentalMood) {
            facts.landmass_cities
        } else {
            facts.cities
        };
        let mut faces = judged.happy * i32::from(entertainers) + judged.happy_all * reached;
        for (wonder, affected) in [
            (Building::ORACLE, Building::TEMPLE),
            (Building::SISTINE_CHAPEL, Building::CATHEDRAL),
        ] {
            if judged.building == wonder {
                let count = self
                    .cities_owned_by(facts.owner)
                    .filter(|city| city.has_building(affected))
                    .count() as i32;
                faces += count * build_record(affected).happy;
            } else if judged.building == affected && self.has_active_wonder(facts.owner, wonder) {
                faces *= 2;
            }
        }
        8 * faces
    }

    /// What a city in safety adds: wonders that supply a building, that last,
    /// or that bring the Golden Age nearer.
    fn peacetime_score(
        &self,
        facts: &Facts,
        record: &BuildRecord,
        judged: &BuildRecord,
        mut score: i32,
    ) -> i32 {
        let data = record.building.data();
        if data.gain_on_continent.is_some() {
            if judged.has(Effect::VeteranUnits) {
                score *= 2;
            }
            if judged.has(Effect::Granary) {
                score *= 2;
            }
            score = score * (judged.production + 2) / 2;
        }
        if data.genus != Genus::GreatWonder {
            return score;
        }
        if data.obsolete.is_empty() {
            score = score * 3 / 2;
        }
        if !self.players[facts.owner].had_golden_age
            && facts.cities > 2
            && facts.defenders() > 1
            && let Some(nation) = self.ai_civilization(facts.owner)
        {
            for civ_trait in CivTrait::ALL {
                if nation.has_trait(civ_trait) && data.traits.contains(&civ_trait) {
                    score = score * 3 / 2;
                }
            }
        }
        score
    }

    fn culture_value(&self, city: &City, facts: &Facts, building: Building) -> i32 {
        let culture = building.data().culture_per_turn;
        if culture <= 0 {
            return 0;
        }
        let mut value = 4 * culture;
        for doubled in [
            facts.safe(),
            self.leads_in_culture(city),
            facts.defenders() > 1,
            facts.rivals == 0 || facts.at_peace(),
        ] {
            value *= if doubled { 2 } else { 1 };
        }
        let foreign = self
            .map_city_radius(city)
            .filter(|&(_, _, x, y)| {
                self.tile(x, y)
                    .owner
                    .is_some_and(|owner| owner != city.owner)
            })
            .count() as i32;
        value + foreign
    }

    /// Whether the city is the world's first in culture, or the first of the
    /// nations that do not hold that one (`0x4fe3b0`).
    fn leads_in_culture(&self, city: &City) -> bool {
        let best = |skip: Option<usize>| {
            self.cities
                .iter()
                .filter(|city| Some(city.owner) != skip)
                .filter(|city| self.city_culture_per_turn(city) > CULTURE_LEADER_ABOVE)
                .max_by_key(|city| (self.city_culture_score(city), std::cmp::Reverse(city.id)))
        };
        let Some(first) = best(None) else {
            return false;
        };
        first.id == city.id || best(Some(first.owner)).is_some_and(|second| second.id == city.id)
    }

    pub(super) fn effect_value(&self, city: &City, facts: &Facts, effect: Effect) -> i32 {
        let owner = facts.owner;
        let rates = self.players[owner].rates;
        let size = city.size;
        let water = || {
            self.map_city_radius(city)
                .filter(|&(_, _, x, y)| self.tile(x, y).terrain.is_water())
                .count() as i32
        };
        let soldiers = || {
            self.units
                .iter()
                .filter(|unit| unit.owner == owner && is_combat_unit(unit.kind))
                .count() as i32
        };
        let ships = facts.nation[Role::NavalPower]
            + facts.nation[Role::NavalTransport]
            + facts.nation[Role::NavalCarrier]
            + facts.nation[Role::NavalMissileTransport];
        let unhurried = facts.at_peace() && facts.defenders() >= 2;
        let weary = self.players[owner].government.war_weariness() != 0;
        let link = |effect| {
            // Only the trade effects ask, so only they fetch the labels.
            let lands = self.landmasses();
            let partner = self.cities_owned_by(owner).any(|other| {
                other.id != city.id
                    && lands.at(other.x, other.y) == lands.at(city.x, city.y)
                    && self.city_has_effect(other, effect)
            });
            (facts.linked && !facts.capital, partner)
        };
        match effect {
            Effect::VeteranUnits => {
                let each = size + 8;
                let barracks_town = match size {
                    ..=6 => 2,
                    7..=12 => 3,
                    _ => 4,
                };
                facts.missing * each
                    + if facts.rivals > 0 { each } else { 1 }
                    + if facts.at_peace() { 1 } else { each }
                    + size * barracks_town
            }
            Effect::Research if rates[TradeShare::Science] <= 0 => 0,
            Effect::Research if facts.slow_research => 2 * facts.net_commerce,
            Effect::Research => facts.net_commerce / 2,
            Effect::Taxes if rates[TradeShare::Tax] <= 0 => 0,
            Effect::Taxes => facts.net_commerce * if facts.poor { 4 } else { 1 },
            Effect::PopulationPollution | Effect::BuildingPollution => {
                let pollution = Self::city_pollution(city);
                let source = if effect == Effect::PopulationPollution {
                    pollution.population
                } else {
                    pollution.buildings
                };
                if source > 1 { source } else { 0 }
            }
            Effect::Bribery => size / 4,
            Effect::Corruption => 2 * (facts.wasted_shields + facts.lost_commerce),
            Effect::Granary if facts.needs_room => 0,
            Effect::Granary => match facts.food_surplus {
                ..=0 => 0,
                1 => 16,
                _ => 4,
            },
            Effect::LuxuryTrade => {
                let luxuries = self
                    .connected_resources(city)
                    .iter()
                    .filter(|resource| resource.is_luxury())
                    .count() as i32;
                4 * (luxury_faces(luxuries, true) - luxury_faces(luxuries, false))
            }
            Effect::CityLevel2 | Effect::CityLevel3 => 128 * i32::from(facts.needs_room),
            Effect::Meltdown => -size / 2,
            Effect::VeteranShips => 2 * i32::from(facts.sea_foreign > 0),
            Effect::VeteranAircraft => 2,
            Effect::Wealth => {
                let others = self
                    .cities_owned_by(owner)
                    .filter(|other| {
                        other.id != city.id
                            && other.production == Production::Building(Building::COINAGE)
                    })
                    .count() as i32;
                if facts.income < 0 && facts.poor && others + 1 < facts.cities / 4 {
                    32
                } else {
                    1
                }
            }
            Effect::WaterTrade => match link(effect) {
                (true, true) => 8,
                _ => 32,
            },
            Effect::AirTrade => match link(effect) {
                (true, _) => 8,
                _ => 32,
            },
            Effect::WarWeariness => 4 * (size / 4) * i32::from(weary),
            Effect::WaterShields | Effect::WaterCommerce => water(),
            Effect::WaterFood if facts.needs_room => 0,
            Effect::WaterFood => 2 * water(),
            Effect::SafeSeaTravel => {
                let island = facts.landmass_cities == facts.cities
                    && facts.landmass_tiles < 21 * facts.landmass_cities;
                16 + ships + 32 * i32::from(island)
            }
            Effect::SharedAdvances if facts.known < 2 => 0,
            Effect::SharedAdvances => facts.known * if facts.poor { 32 } else { 16 },
            Effect::ShipMovement => ships,
            Effect::DoubledResearch => (rates[TradeShare::Science] * facts.net_commerce + 50) / 100,
            Effect::Commerce => size,
            Effect::CheaperUpgrades | Effect::FieldHealing => soldiers() / 2,
            Effect::PaidMaintenance => self.national_building_upkeep(owner) / 2,
            Effect::CityGrowth => 4,
            Effect::FreeAdvances | Effect::SpyMissions => 2,
            Effect::NationalWarWeariness => (facts.cities + 8) * i32::from(weary),
            Effect::DiplomaticVictory => 128 << i32::from(unhurried),
            Effect::LeaderChance => soldiers() / 8,
            Effect::Armies if facts.landmass_tiles < LARGE => 0,
            Effect::Armies => {
                8 * (facts.cities / GreatLeaderSettings::campaign().cities_per_army as i32)
            }
            Effect::LargerArmies => {
                let academy = self
                    .cities_owned_by(owner)
                    .any(|city| self.city_has_effect(city, Effect::Armies));
                4 * i32::from(academy) + 4 * facts.nation[Role::Army]
            }
            Effect::Interest => 50 + (self.players[owner].gold / 20).min(50),
            Effect::SpaceshipParts | Effect::SpaceshipPart => 64 << i32::from(unhurried),
            Effect::SecondPalace => self.second_palace_value(city, facts),
            Effect::MissileDefense => {
                let theirs = self.largest_human_arsenal(owner, Role::TacticalNuke)
                    + self.largest_human_arsenal(owner, Role::Icbm);
                16 + 16 * (facts.cities / 4) + 16 * theirs
            }
            Effect::Walls | Effect::CivilDefense if facts.defenders() < 2 => 0,
            Effect::Walls => 2 << i32::from(facts.capital),
            Effect::CivilDefense => 16 << i32::from(facts.capital),
            Effect::CoastalGuns => 4,
            Effect::AirDefense => 8 + facts.bombers.min(16),
            Effect::BarbarianCombat | Effect::NuclearWeapons | Effect::CoastalDefense => 1,
            Effect::Palace | Effect::PowerPlant | Effect::ContinentalMood => 0,
        }
    }

    /// The Forbidden Palace, the better the farther from the capital, where
    /// another city lies under eight tiles away (`0x431a96`).
    fn second_palace_value(&self, city: &City, facts: &Facts) -> i32 {
        let distance = |other: &City| self.civ3_distance(city.x, city.y, other.x, other.y);
        let near = self
            .cities_owned_by(facts.owner)
            .any(|other| other.id != city.id && distance(other) < 8);
        let Some(capital) = self.capital_of(facts.owner).filter(|_| near) else {
            return 0;
        };
        // The map stores one column of every staggered pair.
        let span = (2 * self.map_wrap.width() + self.map_wrap.height()) / 4 / 10;
        let beyond = distance(capital) - span;
        if beyond > 0 {
            32 + 8 * beyond
        } else if facts.cities < 2 * self.optimal_cities(facts.owner) {
            4 * beyond
        } else {
            32
        }
    }

    /// Hoover Dam supplies the only automatic plant in the stock catalog.
    fn granted_plant(&self, city: &City) -> Option<&'static BuildRecord> {
        let wonder = Building::HOOVER_DAM;
        let plant = wonder.data().gain_on_continent?;
        (!city.has_building(plant)
            && self.has_active_wonder_on_continent(city.owner, wonder, city.x, city.y))
        .then(|| build_record(plant))
    }

    /// The production contest compares with both supplied and built plants.
    pub(super) fn best_power_plant_yet(&self, city: &City, record: &BuildRecord) -> bool {
        city.buildings
            .iter()
            .map(|&built| build_record(built))
            .filter(|built| built.has(Effect::PowerPlant))
            .chain(self.granted_plant(city))
            .filter(|built| !self.building_is_obsolete(city, built.building, None))
            .all(|built| plant_rank(record) > plant_rank(built))
    }

    /// The sale pass (0x4357d0) compares physical plants only against
    /// automatic replacements. Equal output, upkeep and pollution suffice.
    pub(super) fn outdone_plants(&self, city: &City) -> Vec<Building> {
        let Some(granted) = self.granted_plant(city) else {
            return Vec::new();
        };
        crate::rules::city_build::RECORDS
            .iter()
            .filter(|record| {
                record.has(Effect::PowerPlant)
                    && city.has_building(record.building)
                    && plant_rank(record) <= plant_rank(granted)
            })
            .map(|record| record.building)
            .collect()
    }

    /// The Statue of Zeus and the Knights Templar, for the units they give.
    fn free_units_score(&self, city: &City, building: Building) -> i32 {
        let Some(rule) = crate::sim::wonder_gifts::rule_for(building) else {
            return 0;
        };
        let supplied = rule
            .resource
            .is_none_or(|resource| self.resource_connected_to_city(city, resource));
        self.free_unit_value(city.owner, rule.kind) * if supplied { 8 } else { 1 } / rule.period
    }
}

/// More production, then less upkeep, then less pollution.
fn plant_rank(record: &BuildRecord) -> (i32, i32, i32) {
    let data = record.building.data();
    (record.production, -data.upkeep, -data.pollution)
}

fn building_categories(record: &BuildRecord, judged: &BuildRecord) -> u32 {
    [record, judged]
        .into_iter()
        .map(|record| {
            let effects = record
                .effects
                .iter()
                .fold(0, |all, &effect| all | effect_categories(effect));
            let culture = record.building.data().culture_per_turn > 0;
            effects
                | if culture { CULTURE } else { 0 }
                | if record.happy > 0 || record.happy_all > 0 {
                    HAPPINESS
                } else {
                    0
                }
                | if record.production > 0 { PRODUCTION } else { 0 }
        })
        .fold(0, |all, categories| all | categories)
}
