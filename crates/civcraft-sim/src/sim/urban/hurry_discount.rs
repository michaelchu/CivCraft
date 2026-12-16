//! Why a computer seat hurries an order, and what it pays. Conquests charges
//! a computer nation `price * N / (difficulty + 3)`, never more than the full
//! price, where N comes from the reason it gives for hurrying (`0x4bc0a0`).
//! Here the reasons are read from the city and its order, so every price
//! shown, forecast and paid agrees.
//!
//! Each turn (`0x435960`) it hurries an order that would take longer than one
//! of its reasons allows.

use crate::rules::Genus;
use crate::sim::state::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{Building, City, Production, Simulation, UnitKind};

/// A reason to hurry an order.
struct Reason {
    /// The N of the price.
    factor: i32,
    /// Hurry what would take more turns than this; `None` where only the
    /// price follows from the reason.
    patience: Option<i32>,
    /// Only with gold to spare.
    needs_gold: bool,
}

impl Reason {
    fn after(patience: i32, factor: i32) -> Self {
        Self {
            factor,
            patience: Some(patience),
            needs_gold: false,
        }
    }

    fn price_only(factor: i32) -> Self {
        Self {
            factor,
            patience: None,
            needs_gold: false,
        }
    }
}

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

    /// The N of the original's reason for `city`'s order; `None` where it is
    /// not known to hurry one.
    fn hurry_factor(&self, city: &City) -> Option<i32> {
        self.hurry_reasons(city).first().map(|reason| reason.factor)
    }

    /// Whether the original hurries `city`'s order, which needs `turns` more.
    pub(in crate::sim) fn worth_hurrying(
        &self,
        city: &City,
        turns: i32,
        gold_to_spare: bool,
    ) -> bool {
        self.hurry_reasons(city).iter().any(|reason| {
            reason.patience.is_some_and(|patience| turns > patience)
                && (gold_to_spare || !reason.needs_gold)
        })
    }

    /// Every reason for `city`'s order, in the original's order.
    fn hurry_reasons(&self, city: &City) -> Vec<Reason> {
        match city.production {
            Production::Unit(kind) => self.unit_hurry_reasons(city, kind),
            Production::Building(building) => self.improvement_hurry_reasons(city, building),
        }
    }

    fn unit_hurry_reasons(&self, city: &City, kind: UnitKind) -> Vec<Reason> {
        let role = |role| kind.has_ai_strategy(role);
        if role(Role::Offense) || role(Role::Defense) {
            // Reason 1, a city short of defenders or in sight of an enemy;
            // otherwise reason 8, a war just declared.
            let short = self.short_of_defenders(city);
            let best = self
                .best_city_defender(city)
                .is_none_or(|best| best == kind);
            return vec![if short && best {
                let defended = self.city_defenders(city).next().is_some();
                Reason::after(if defended { 4 } else { 1 }, 2)
            } else if short || self.enemy_in_sight(city, 3) {
                Reason::price_only(2)
            } else {
                Reason::price_only(3)
            }];
        }
        if !role(Role::NavalTransport) && !role(Role::NavalPower) {
            return Vec::new();
        }
        let Some(sea) = self.main_sea_beside(city) else {
            return Vec::new();
        };
        let seas = self.ocean_labels();
        let afloat = |role| {
            self.units.iter().any(|unit| {
                unit.owner == city.owner
                    && unit.kind.has_ai_strategy(role)
                    && seas[self.map_wrap.index(unit.x, unit.y)] == sea
            })
        };
        let mut reasons = Vec::new();
        // Reason 7, the first transport there.
        if role(Role::NavalTransport) && !afloat(Role::NavalTransport) {
            reasons.push(Reason::after(2, 4));
        }
        // Reason 0, a warship for a transport or a carrier.
        if role(Role::NavalPower) && (afloat(Role::NavalTransport) || afloat(Role::NavalCarrier)) {
            reasons.push(Reason::after(1, 3));
        }
        reasons
    }

    /// The map's largest sea, if `city` lies on it.
    pub(in crate::sim) fn main_sea_beside(&self, city: &City) -> Option<usize> {
        let seas = self.ocean_labels();
        let mut sizes = vec![0; seas.iter().max().map_or(0, |&most| most + 1)];
        for &sea in seas.iter().filter(|&&sea| sea != 0) {
            sizes[sea] += 1;
        }
        let main = (1..sizes.len()).max_by_key(|&sea| (sizes[sea], std::cmp::Reverse(sea)))?;
        self.map_wrap
            .eight_way_neighbors(city.x, city.y)
            .any(|(x, y)| seas[self.map_wrap.index(x, y)] == main)
            .then_some(main)
    }

    fn improvement_hurry_reasons(&self, city: &City, building: Building) -> Vec<Reason> {
        let data = building.data();
        if data.genus != Genus::Improvement {
            return Vec::new();
        }
        let mut reasons = Vec::new();
        // Reason 8, Barracks in war.
        let at_war = || {
            (0..self.civilization_count).any(|other| {
                self.player_alive(other)
                    && (self.contacted_pact(city.owner, other) == Some(crate::sim::Pact::War)
                        || self.ai_war_countdown(city.owner, other) >= 0)
            })
        };
        if building == Building::BARRACKS && at_war() {
            reasons.push(Reason::after(2, 3));
        }
        // Reason 4, a city's first culture.
        let culture = i64::from(data.culture_per_turn);
        let made = self.city_culture_per_turn(city);
        if culture > 0 && made == 0 {
            reasons.push(Reason::after(2, 5));
        }
        // Reason 3, the improvement a full city needs to grow.
        let limit = self.city_size_limit(city);
        if city.size >= limit && super::cities::population_cap_building(limit) == Some(building) {
            reasons.push(Reason::after(3, 4));
        }
        // Reason 5, a trade link for the capital or a city cut off from it.
        if matches!(building, Building::HARBOR | Building::AIRPORT) && self.lacks_trade_link(city) {
            reasons.push(Reason::after(3, 5));
        }
        // Reason 4 again, culture for a city with little of it.
        if culture > 0 && made <= 2 * culture {
            reasons.push(Reason::after(4, 5));
        }
        // Reason 6, happy faces for a city with somebody unhappy.
        if crate::rules::city_build::build_record(building).happy > 0
            && self.city_feelings(city, self.city_forecast(city).luxury).1 > 0
        {
            reasons.push(Reason::after(4, 3));
        }
        // Reason 0, any useful improvement, with gold to spare.
        if culture > 0 || USEFUL_IMPROVEMENTS.contains(&building) {
            reasons.push(Reason {
                needs_gold: true,
                ..Reason::after(6, 3)
            });
        }
        reasons
    }

    fn lacks_trade_link(&self, city: &City) -> bool {
        let Some(capital) = self.capital_of(city.owner) else {
            return true;
        };
        capital.id == city.id || !self.trade_network_joins(capital, city)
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
        assert_eq!(factor(&mut game, unit(UnitKind::Galley)), None, "inland");
        let (x, y) = game.east_by((12, 24), 1);
        game.tile_mut(x, y).terrain = crate::sim::Terrain::Coast;
        assert_eq!(factor(&mut game, unit(UnitKind::Galley)), Some(4));
        game.spawn_unit(1, UnitKind::Galley, x, y);
        // A Galley only carries; a Trireme of ours would guard it.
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
