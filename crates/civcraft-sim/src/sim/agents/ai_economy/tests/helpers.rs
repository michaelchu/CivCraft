//! Private-rule checks and fixtures used by ordinary Rust unit tests.

use super::super::{Terrain, UnitKind};
use super::*;
use crate::sim::{HUMAN, diplomacy};

impl super::Simulation {
    pub fn ai_tax_manager_test(&mut self) {
        self.units.clear();
        self.cities.clear();
        self.ai.memory.war_plans.clear();
        self.ai.memory.purchase_reserve.clear();
        self.ai.memory.government_cache.clear();
        self.city_records.clear_rapture();
        self.players[1].known.clear();
        self.players[1].government = Government::DESPOTISM;
        self.players[1].researching = Tech::BRONZE_WORKING;
        self.players[1].last_science = 0;
        self.players[1].research = 0;
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Grassland;
            tile.resource = None;
            tile.river = true;
            tile.road = true;
            tile.railroad = false;
            tile.irrigation = false;
            tile.farmland = false;
            tile.mine = false;
            tile.oil_well = false;
            tile.pollution = false;
            tile.fallout = false;
            tile.hut = false;
        }
        self.create_city(1, 12, 24);
        let home = self.cities[0].id;
        // C2C3 Despotism supports two gold-upkeep units per city. Warriors
        // convert one shield upkeep to one gold, so five reproduce the
        // three-gold expense this scenario needs.
        for _ in 0..7 {
            let id = self.spawn_unit(1, UnitKind::Warrior, 12, 24);
            let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
            unit.home_city = Some(home);
            unit.home_order = id.get();
        }
        self.players[1].rates = [60, 40, 0];
        // Keep ordinary reserves funded; deficit protection is tested by
        // the shared-strategy scenario rather than this native balance vector.
        self.players[1].gold = self.strategic_priorities(1).gold_reserve;
        self.choose_ai_rates(1);
        let ordinary = self.players[1].rates == [60, 40, 0];
        self.ai.memory.purchase_reserve.insert(1, 100);
        self.players[1].rates = [60, 40, 0];
        self.choose_ai_rates(1);
        let refill = self.players[1].rates[1] >= 50 && self.ai_projected_income(1) >= 0;
        self.players[1].gold = 1000;
        self.players[1].rates = [60, 40, 0];
        self.choose_ai_rates(1);
        let rich = self.players[1].rates == [60, 40, 0];
        self.spawn_unit(HUMAN, UnitKind::Warrior, 35, 35);
        self.make_diplomatic_contact(1, HUMAN);
        self.ai.memory.war_plans.insert(
            (1, HUMAN),
            diplomacy::WarPlan {
                countdown: 1,
                reason: diplomacy::WarReason::Spoils,
                objective: None,
                readiness_waited: 0,
            },
        );
        self.players[1].rates = [60, 40, 0];
        self.choose_ai_rates(1);
        // A funded preparation without an outstanding purchase keeps science.
        let war = self.players[1].rates == [60, 40, 0];
        self.ai.memory.war_plans.clear();
        self.players[1].researching = Tech::FUTURE;
        self.players[1].rates = [60, 40, 0];
        self.choose_ai_rates(1);
        // With nothing left to research and no rate cap, all of it goes to tax.
        let future = self.players[1].rates == [0, 100, 0];
        let saved = self.players[1].rates;
        self.players[1].government = Government::ANARCHY;
        self.choose_ai_rates(1);
        let anarchy = self.players[1].rates == saved;
        assert!(ordinary);
        assert!(refill);
        assert!(rich);
        assert!(war);
        assert!(future);
        assert!(anarchy);
    }
}
