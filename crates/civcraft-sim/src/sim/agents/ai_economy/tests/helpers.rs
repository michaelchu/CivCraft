//! Private-rule checks and fixtures used by ordinary Rust unit tests.

use super::super::super::{HUMAN, Production, diplomacy};
use super::super::{Building, Terrain, UnitKind};
use super::*;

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

    pub fn ai_tax_phase_test(&mut self) -> (bool, bool) {
        // Ten homed units create the same upkeep bill under the Civ III
        // Despotism allowance; the native manager
        // raises tax from 40 to 70. With a scientist already assigned, Library
        // initially wins, but higher tax makes Marketplace win city advice.
        // Running advice first would leave Library in the production queue.
        // Cover the one-unit upkeep cushion so emergency Coinage cannot
        // override the advisor's choice in this phase-order test.
        self.tax_phase_fixture(3, 10, [60, 40, 0], 1);
        self.cities[0].worked_tiles.pop();
        self.cities[0].specialists = [1, 0, 0];
        self.units.retain(|unit| unit.kind == UnitKind::Warrior);
        self.ai.memory.guard_targets.clear();
        self.ai.memory.unit_guards.clear();
        self.players[1].known.extend(
            Tech::all()
                .filter(|tech| matches!(tech.name(), "Alphabet" | "Literature" | "Currency")),
        );
        let old_choice = self.ai_build_choice(&self.cities[0]);
        let mut expected = self.clone();
        expected.choose_ai_government(1);
        expected.choose_ai_rates(1);
        expected.arrange_ai_emergency_workers(1);
        let new_choice = expected.ai_build_choice(&expected.cities[0]);
        self.run_ai_last_activities(1);
        let rates_before_advice = old_choice
            .is_some_and(|choice| choice.production == Production::Building(Building::LIBRARY))
            && new_choice.is_some_and(|choice| {
                choice.production == Production::Building(Building::MARKETPLACE)
                    && choice.want > old_choice.unwrap().want
            })
            && self.players[1].government == Government::DESPOTISM
            && self.players[1].rates == [30, 70, 0]
            && self.cities[0].production == Production::Building(Building::MARKETPLACE);

        // Removing luxury creates disorder. Emergency citizen rearrangement
        // must happen before the city production advisor chooses a build.
        self.tax_phase_fixture(8, 7, [0, 60, 40], 5000);
        let mut without_rearrange = self.clone();
        without_rearrange.choose_ai_government(1);
        without_rearrange.choose_ai_rates(1);
        let no_cm_disorder = without_rearrange
            .city_forecast(&without_rearrange.cities[0])
            .disorder;
        let no_cm_advice = without_rearrange
            .ai_build_choice(&without_rearrange.cities[0])
            .is_none();
        let mut with_rearrange = without_rearrange.clone();
        with_rearrange.arrange_ai_emergency_workers(1);
        let expected_production =
            with_rearrange.choose_ai_production(1, with_rearrange.cities[0].id);
        self.run_ai_last_activities(1);
        let cm_before_advice = no_cm_disorder
            && no_cm_advice
            && self.players[1].government == Government::DESPOTISM
            && self.players[1].rates == [100, 0, 0]
            && !self.city_forecast(&self.cities[0]).disorder
            && self.cities[0].specialists.iter().sum::<i32>() > 0
            && self.cities[0].production == expected_production;
        (rates_before_advice, cm_before_advice)
    }
}
