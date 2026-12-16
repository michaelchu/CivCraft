//! What a computer seat pays to hurry. Conquests charges a computer nation
//! `price * N / (difficulty + 3)`, never more than the full price, where N
//! comes from the reason it gives for hurrying (function 0x4bc0a0 of the
//! original program). Here the reason is read from the city and its order, so
//! every price shown, forecast and paid agrees.
//!
//! The original names nine reasons. Reason 2 (N = 1, a unit order, at
//! 0x436117) is not identified, so nothing here uses it; an order the
//! original is not known to hurry pays the full price.

use crate::rules::Genus;
use crate::sim::state::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{Building, City, Production, Simulation, UnitKind};

/// Improvements the original hurries for their effect alone (N = 3): by BLDG
/// flag veteran units, science, tax, corruption, luxury trade or water
/// tiles, and those with a production bonus. Any with culture count too.
const USEFUL_IMPROVEMENTS: [Building; 18] = [
    Building::BARRACKS,
    Building::MARKETPLACE,
    Building::BANK,
    Building::STOCK_EXCHANGE,
    Building::LIBRARY,
    Building::UNIVERSITY,
    Building::RESEARCH_LAB,
    Building::COURTHOUSE,
    Building::POLICE_STATION,
    Building::HARBOR,
    Building::OFFSHORE_PLATFORM,
    Building::COMMERCIAL_DOCK,
    Building::FACTORY,
    Building::MFG_PLANT,
    Building::POWER_PLANT,
    Building::HYDRO_PLANT,
    Building::NUCLEAR_PLANT,
    Building::SOLAR_PLANT,
];

impl Simulation {
    /// What `city`'s owner pays to hurry its order, from the full `price` in
    /// gold or citizens. A human always pays the full price.
    pub(super) fn hurry_price(&self, city: &City, price: i32) -> i32 {
        if self.ai_handicaps(city.owner).is_none() {
            return price;
        }
        match self.hurry_factor(city) {
            Some(factor) => price.min(price * factor / (self.game_rules.difficulty as i32 + 3)),
            None => price,
        }
    }

    /// The N of the original's reason for `city`'s order; `None` where no
    /// reason clearly matches.
    fn hurry_factor(&self, city: &City) -> Option<i32> {
        match city.production {
            Production::Unit(kind) => self.unit_hurry_factor(city, kind),
            Production::Building(building) => self.improvement_hurry_factor(city, building),
        }
    }

    fn unit_hurry_factor(&self, city: &City, kind: UnitKind) -> Option<i32> {
        if kind.has_ai_strategy(Role::Offense) || kind.has_ai_strategy(Role::Defense) {
            // Reason 1, a city short of defenders; otherwise reason 8.
            return Some(if self.short_of_defenders(city) { 2 } else { 3 });
        }
        if kind.has_ai_strategy(Role::NavalTransport) {
            // Reason 7, the nation's first transport.
            let first = !self.units.iter().any(|unit| {
                unit.owner == city.owner && unit.kind.has_ai_strategy(Role::NavalTransport)
            });
            return first.then_some(4);
        }
        // Reason 0, a warship.
        kind.has_ai_strategy(Role::NavalPower).then_some(3)
    }

    fn improvement_hurry_factor(&self, city: &City, building: Building) -> Option<i32> {
        let data = building.data();
        if data.genus != Genus::Improvement {
            return None;
        }
        // Reason 4, culture for a city with little of it.
        if data.culture_per_turn > 0
            && self.city_culture_per_turn(city) <= 2 * i64::from(data.culture_per_turn)
        {
            return Some(5);
        }
        // Reason 3, the improvement a full city needs to grow.
        let limit = self.city_size_limit(city);
        if city.size >= limit && super::cities::population_cap_building(limit) == Some(building) {
            return Some(4);
        }
        // Reason 5, a trade link for the capital or a city cut off from it.
        if matches!(building, Building::HARBOR | Building::AIRPORT) && self.lacks_trade_link(city) {
            return Some(5);
        }
        // Reasons 0, 6 and 8 share one price.
        (data.culture_per_turn > 0 || USEFUL_IMPROVEMENTS.contains(&building)).then_some(3)
    }

    fn lacks_trade_link(&self, city: &City) -> bool {
        let Some(capital) = self.capital_of(city.owner) else {
            return true;
        };
        if capital.id == city.id {
            return true;
        }
        let networks = self.connected_trade_city_components();
        networks
            .get(&city.id)
            .is_none_or(|network| networks.get(&capital.id) != Some(network))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::game_rules::Difficulty;
    use crate::sim::{Government, Tech};

    /// Seat 1's inland capital (`cities[0]`) under Monarchy, empty-handed.
    fn rival_city(size: i32) -> Simulation {
        let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
        game.units.clear();
        game.create_city(1, 12, 24);
        game.turn += 1;
        game.players[1].known = Tech::all().collect();
        game.players[1].government = Government::MONARCHY;
        game.cities[0].size = size;
        game
    }

    fn factor(game: &mut Simulation, production: Production) -> Option<i32> {
        game.cities[0].production = production;
        game.hurry_factor(&game.cities[0])
    }

    #[test]
    fn the_list_of_useful_improvements_follows_the_biq_records() {
        #[derive(serde::Deserialize)]
        struct Record {
            name: String,
            flags: Vec<String>,
        }
        let records: Vec<Record> = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/civ3_building_records.json"
        ))
        .unwrap();
        const HURRIED: [&str; 8] = [
            "veteranUnits",
            "increasedResearch",
            "increasedTaxes",
            "reducesCorruption",
            "increasesLuxuryTrade",
            "increasesFoodInWater",
            "increasesShieldsInWater",
            "increasesTradeInWater",
        ];
        for building in Building::all().filter(|b| b.data().genus == Genus::Improvement) {
            let Some(record) = records.iter().find(|r| r.name == building.data().name) else {
                continue;
            };
            let flagged = record.flags.iter().any(|f| HURRIED.contains(&f.as_str()));
            if flagged {
                assert!(USEFUL_IMPROVEMENTS.contains(&building), "{}", record.name);
            }
        }
        for never in [
            Building::GRANARY,
            Building::CITY_WALLS,
            Building::AQUEDUCT,
            Building::HOSPITAL,
            Building::AIRPORT,
            Building::MASS_TRANSIT,
            Building::RECYCLING_CENTER,
            Building::SAM_BATTERY,
            Building::COASTAL_DEFENSE,
            Building::CIVIL_DEFENSE,
        ] {
            assert!(!USEFUL_IMPROVEMENTS.contains(&never));
        }
    }

    #[test]
    fn the_reason_follows_the_city_and_its_order() {
        let mut game = rival_city(3);
        let building = Production::Building;
        assert_eq!(factor(&mut game, building(Building::TEMPLE)), Some(5));
        assert_eq!(factor(&mut game, building(Building::MARKETPLACE)), Some(3));
        assert_eq!(factor(&mut game, building(Building::AQUEDUCT)), None);
        assert_eq!(factor(&mut game, building(Building::GRANARY)), None);
        assert_eq!(factor(&mut game, building(Building::HARBOR)), Some(5));
        game.cities[0].size = 6;
        assert_eq!(factor(&mut game, building(Building::AQUEDUCT)), Some(4));

        let unit = Production::Unit;
        assert_eq!(factor(&mut game, unit(UnitKind::Spearman)), Some(2));
        assert_eq!(factor(&mut game, unit(UnitKind::Settler)), None);
        assert_eq!(factor(&mut game, unit(UnitKind::Catapult)), None);
        for _ in 0..6 {
            game.spawn_unit(1, UnitKind::Spearman, 12, 24);
        }
        assert_eq!(factor(&mut game, unit(UnitKind::Spearman)), Some(3));
        assert_eq!(factor(&mut game, unit(UnitKind::Galley)), Some(4));
        game.spawn_unit(1, UnitKind::Galley, 12, 24);
        assert_eq!(factor(&mut game, unit(UnitKind::Galley)), None);
    }

    /// 50 missing shields, 200 gold in full, for a defender (N = 2): the
    /// worked example's 80 gold at Regent.
    #[test]
    fn a_computer_seat_pays_by_reason_and_difficulty() {
        let mut game = rival_city(3);
        game.cities[0].production = Production::Unit(UnitKind::Spearman);
        for (difficulty, price) in [
            (Difficulty::Chieftain, 133),
            (Difficulty::Regent, 80),
            (Difficulty::Deity, 44),
            (Difficulty::Sid, 40),
        ] {
            game.game_rules.difficulty = difficulty;
            assert_eq!(game.hurry_price(&game.cities[0], 200), price);
        }
        game.game_rules.difficulty = Difficulty::Chieftain;
        game.cities[0].production = Production::Building(Building::TEMPLE);
        assert_eq!(
            game.hurry_price(&game.cities[0], 200),
            200,
            "never more than the full price"
        );
        game.players[1].control = crate::sim::ControlMode::Human;
        game.cities[0].production = Production::Unit(UnitKind::Spearman);
        assert_eq!(game.hurry_price(&game.cities[0], 200), 200);
    }
}
