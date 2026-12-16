//! Advisor evaluation of spending, reserves, and gold priorities.

use super::{Building, Simulation};
use crate::rules::engine_rules::{Requirement, RequirementValue};
use crate::sim::CityId;

impl Simulation {
    pub fn ai_gold_reserve(&self, owner: usize) -> i32 {
        let citizens = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .map(|city| city.size)
            .sum::<i32>();
        2 * citizens
    }

    /// What a turn adds to the treasury: taxes, Wealth, treaties and Wall
    /// Street's interest less all upkeep (`0x569df0`).
    pub fn ai_projected_income(&self, owner: usize) -> i32 {
        self.ai_projected_income_at_rates(owner, self.players[owner].rates)
    }

    pub fn ai_projected_income_at_rates(&self, owner: usize, rates: [i32; 3]) -> i32 {
        self.ai_projected_budget_at_rates(owner, rates).0
    }

    pub(in crate::sim) fn ai_projected_budget_at_rates(
        &self,
        owner: usize,
        rates: [i32; 3],
    ) -> (i32, i32) {
        self.ai_projected_budget_with(owner, rates, None)
    }

    /// `forecasts`, when given, must hold `city_forecast_at_rates(city, rates)`
    /// for the owner's cities; missing cities are forecast here.
    pub(in crate::sim) fn ai_projected_budget_with(
        &self,
        owner: usize,
        rates: [i32; 3],
        forecasts: Option<&std::collections::HashMap<CityId, crate::sim::economy::CityForecast>>,
    ) -> (i32, i32) {
        let mut income = 0;
        let mut science = 0;
        let mut wall_street = false;
        for city in self.cities.iter().filter(|city| city.owner == owner) {
            let computed;
            let forecast = match forecasts.and_then(|forecasts| forecasts.get(&city.id)) {
                Some(forecast) => forecast,
                None => {
                    computed = self.city_forecast_at_rates(city, rates);
                    &computed
                }
            };
            science += forecast.science;
            income += forecast.gold - forecast.building_upkeep;
            income += self.forecast_coinage(city, forecast);
            wall_street |= city.has_building(Building::WALL_STREET);
        }
        income -= self.national_unit_gold(owner);
        income += self.diplomacy.net_deal_gold(owner);
        if wall_street {
            income +=
                crate::sim::finance::treasury_news::wall_street_interest(self.players[owner].gold);
        }
        (income, self.with_age_of_science(owner, science))
    }

    fn ai_ruleset_building_record(
        building: Building,
    ) -> Option<&'static crate::rules::native::NativeBuildingRule> {
        crate::rules::native::building_rule(building.0)
    }

    pub(super) fn ai_requirement_names_building(
        requirement: &Requirement,
        building: Building,
    ) -> bool {
        let RequirementValue::String(name) = &requirement.name else {
            return false;
        };
        Self::ai_ruleset_building_record(building)
            .is_some_and(|record| record.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod payment_tests {
    use super::*;
    use crate::sim::HUMAN;

    #[test]
    fn the_income_forecast_counts_deal_payments() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.diplomacy.relations.clear();
        game.create_city(1, 12, 24);
        let before = game.ai_projected_income(1);
        game.promise_gold_per_turn(1, HUMAN, 5);
        assert_eq!(game.ai_projected_income(1), before - 5);
        game.promise_gold_per_turn(HUMAN, 1, 2);
        assert_eq!(game.ai_projected_income(1), before - 3);
    }
}
