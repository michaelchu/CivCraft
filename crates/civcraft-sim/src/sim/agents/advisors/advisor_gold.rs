//! Advisor evaluation of spending, reserves, and gold priorities.

use super::{Building, City, Production, Simulation, Tech};
use crate::rules::engine_rules::RequirementKind;
use crate::rules::engine_rules::{
    EffectRecord, Requirement, RequirementContext, RequirementValue, RulesetData,
};
use crate::rules::native::NativeRequirementKind;
use crate::sim::CityId;
use crate::sim::EffectKind;

impl Simulation {
    pub fn ai_gold_reserve(&self, owner: usize) -> i32 {
        let citizens = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .map(|city| city.size)
            .sum::<i32>();
        (2 * citizens).max(
            self.ai
                .memory
                .purchase_reserve
                .get(&owner)
                .copied()
                .unwrap_or(0),
        )
    }

    fn record_ai_purchase_cost(&mut self, owner: usize, price: i32) {
        let highest = self.ai.memory.purchase_reserve.entry(owner).or_default();
        *highest = (*highest).max(price);
    }

    /// Freeciv dai_manage_cities first sells one redundant, noncritical
    /// improvement per city, then sells other noncritical improvements only
    /// when its expected income cannot cover the current treasury deficit.
    fn ai_sell_city_building(
        &mut self,
        owner: usize,
        city_id: CityId,
        redundant_only: bool,
    ) -> bool {
        let Some(city) = self
            .cities
            .iter()
            .find(|city| city.owner == owner && city.id == city_id)
            .cloned()
        else {
            return false;
        };
        let Some(building) = Building::all().find(|&building| {
            Self::building_sale_price(&city, building).is_some()
                && !self.ai_building_is_crucial(&city, building)
                && (!redundant_only || self.ai_building_is_redundant(&city, building))
        }) else {
            return false;
        };
        self.sell_building(owner, city_id, building)
    }

    /// Freeciv's solvency sales.
    pub(in crate::sim) fn ai_sell_for_solvency(&mut self, owner: usize) -> bool {
        if self.players[owner].rates[crate::sim::TradeShare::Tax] < 30
            || self.ai_projected_income(owner) >= -self.players[owner].gold
        {
            return false;
        }

        // daicity.c randomizes seller order with one fc_rand(count) draw for
        // each city, swapping each slot with the selected city.
        let mut sellers: Vec<_> = self
            .player_cities_ordered(owner)
            .map(|city| city.id)
            .collect();
        for index in 0..sellers.len() {
            let replace = self.rand_below(sellers.len() as i32) as usize;
            sellers.swap(index, replace);
        }

        let mut sold_any = false;
        for city_id in sellers {
            if self.ai_sell_city_building(owner, city_id, false) {
                sold_any = true;
                if self.ai_projected_income(owner) >= -self.players[owner].gold {
                    break;
                }
            }
        }
        sold_any
    }

    /// Projected per-turn income follows common/player.c's accounting split:
    /// city gold pays city-style unit upkeep, while mixed/nation styles charge
    /// the nation for paid unit upkeep. C2C3 selects Mixed.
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
            if let Production::Building(building) = city.production {
                let converts_to_gold =
                    Self::ai_ruleset_building_record(building).is_some_and(|record| {
                        record
                            .flags
                            .iter()
                            .any(|flag| flag.eq_ignore_ascii_case("Gold"))
                    });
                if converts_to_gold {
                    income += city.shields + forecast.shield_surplus();
                }
            }
        }
        income -= self.national_unit_gold(owner);
        income += self.diplomacy.net_deal_gold(owner);
        (income, self.with_age_of_science(owner, science))
    }

    fn ai_building_is_crucial(&self, city: &City, building: Building) -> bool {
        Self::ai_building_has_effect(city, building, EffectKind::DefendBonus)
            || self.ai_building_is_productive(city, building)
    }

    fn ai_building_is_productive(&self, city: &City, building: Building) -> bool {
        if Self::ai_building_is_obsolete(self, city, building) {
            return false;
        }
        let rules = RulesetData::campaign_default();
        let Some(record) = Self::ai_ruleset_building_record(building) else {
            // Missing identity data cannot establish that the improvement is
            // harmless, so preserve it during solvency sales.
            return true;
        };
        if Self::ai_building_has_gold_or_infra_flag(record)
            || Self::ai_building_has_side_effect(city, building, record)
        {
            return true;
        }
        Self::ai_building_source_effects(building, rules)
            .iter()
            .any(|effect| !Self::ai_effect_is_replaced(self, city, effect))
    }

    fn ai_building_is_redundant(&self, city: &City, building: Building) -> bool {
        if Self::ai_building_is_obsolete(self, city, building) {
            return true;
        }
        let Some(record) = Self::ai_ruleset_building_record(building) else {
            // Unknown ruleset content is not safe to call redundant.
            return false;
        };
        if Self::ai_building_has_gold_or_infra_flag(record)
            || Self::ai_building_has_side_effect(city, building, record)
        {
            return false;
        }
        let effects = Self::ai_building_source_effects(building, RulesetData::campaign_default());
        effects.is_empty()
            || effects
                .iter()
                .all(|effect| Self::ai_effect_is_replaced(self, city, effect))
    }

    fn ai_building_is_obsolete(simulation: &Simulation, city: &City, building: Building) -> bool {
        let Some(rule) = Self::ai_ruleset_building_record(building) else {
            return false;
        };
        rule.obsolete.iter().any(|requirement| {
            requirement.present
                && match requirement.kind {
                    NativeRequirementKind::Tech => Tech::all()
                        .find(|tech| tech.0 == requirement.value as usize)
                        .is_some_and(|tech| simulation.has_tech(city.owner, tech)),
                    NativeRequirementKind::Improvement => usize::try_from(requirement.value)
                        .ok()
                        .is_some_and(|index| city.buildings.contains(&Building(index))),
                    _ => false,
                }
        })
    }

    fn ai_building_has_effect(city: &City, building: Building, kind: EffectKind) -> bool {
        Self::ai_building_source_effects(building, RulesetData::campaign_default())
            .iter()
            .any(|effect| effect.kind == kind)
            && city.buildings.contains(&building)
    }

    fn ai_building_index() -> &'static [(Vec<&'static EffectRecord>, bool)] {
        static INDEX: std::sync::OnceLock<Vec<(Vec<&'static EffectRecord>, bool)>> =
            std::sync::OnceLock::new();
        INDEX.get_or_init(|| {
            let rules = RulesetData::campaign_default();
            let count = crate::rules::native::buildings().rules.len();
            (0..count)
                .map(|index| {
                    let building = Building(index);
                    let flags = Self::ai_ruleset_building_record(building)
                        .map(|record| record.flags.as_slice())
                        .unwrap_or_default();
                    let matches_building = |requirement: &Requirement| {
                        (requirement.kind == RequirementKind::Building
                            && Self::ai_requirement_names_building(requirement, building))
                            || (requirement.kind == RequirementKind::BuildingFlag
                                && matches!(&requirement.name, RequirementValue::String(flag)
                                    if flags.iter().any(|candidate| candidate.eq_ignore_ascii_case(flag))))
                    };
                    let effects: Vec<&'static EffectRecord> = rules
                        .effects
                        .iter()
                        .filter(|effect| {
                            effect
                                .requirements
                                .iter()
                                .any(|req| req.present && matches_building(req))
                        })
                        .collect();
                    let has_side_effect = rules.action_enablers.iter().any(|enabler| {
                        enabler
                            .actor_requirements
                            .iter()
                            .chain(&enabler.target_requirements)
                            .any(matches_building)
                    });
                    (effects, has_side_effect)
                })
                .collect()
        })
    }

    fn ai_building_source_effects(
        building: Building,
        _rules: &'static RulesetData,
    ) -> &'static [&'static EffectRecord] {
        Self::ai_building_index()
            .get(building.0)
            .map_or(&[], |(effects, _)| effects.as_slice())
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

    fn ai_building_has_gold_or_infra_flag(
        record: &crate::rules::native::NativeBuildingRule,
    ) -> bool {
        record
            .flags
            .iter()
            .any(|flag| flag.eq_ignore_ascii_case("Gold") || flag.eq_ignore_ascii_case("Infra"))
    }

    fn ai_building_has_side_effect(
        _city: &City,
        building: Building,
        _record: &crate::rules::native::NativeBuildingRule,
    ) -> bool {
        Self::ai_building_index()
            .get(building.0)
            .is_some_and(|(_, has_side_effect)| *has_side_effect)
    }

    fn ai_effect_is_replaced(simulation: &Simulation, city: &City, effect: &EffectRecord) -> bool {
        let context = crate::sim::action_rules::SimulationRequirementContext::for_city_at(
            simulation,
            city,
            Some((city.x, city.y)),
        );
        effect.requirements.iter().any(|requirement| {
            !requirement.present
                && RequirementContext::is_present(&context, requirement).unwrap_or(false)
        })
    }

    /// Upgrades garrisons, and in peace other units, above what upkeep needs.
    /// No Civ III rule for when a computer pays for upgrades has been read.
    pub(in crate::sim) fn upgrade_ai_units(&mut self, owner: usize) {
        let strategy = self.strategic_priorities(owner);
        let expenses = self.national_building_upkeep(owner) + self.national_unit_gold(owner);
        let calm_floor = expenses.max(self.strategic_upkeep_buffer(owner));
        self.ai.memory.purchase_reserve.remove(&owner);
        let cities: Vec<_> = self
            .player_cities_ordered(owner)
            .map(|city| {
                let urgent = self.advisor_guard_city_assessment(city).urgency > 1
                    || self.city_has_grave_danger(city);
                ((city.x, city.y), if urgent { expenses } else { calm_floor })
            })
            .collect();
        for (position, floor) in cities {
            self.spend_ai_upgrade_gold(owner, Some(position), floor);
        }
        if strategy.wars == 0 && !strategy.preparing {
            self.spend_ai_upgrade_gold(owner, None, strategy.gold_reserve.max(expenses));
        }
    }

    fn spend_ai_upgrade_gold(
        &mut self,
        owner: usize,
        defense_city: Option<(i32, i32)>,
        limit: i32,
    ) {
        let upgrades: Vec<_> = self
            .units
            .iter()
            .filter(|unit| {
                unit.owner == owner
                    && match defense_city {
                        Some(position) => unit.kind.is_military() && (unit.x, unit.y) == position,
                        None => !unit.kind.is_military(),
                    }
            })
            .filter_map(|unit| {
                self.paid_upgrade(unit)
                    .map(|(target, price)| (unit.id, target, price))
            })
            .collect();
        for (unit, target, price) in upgrades {
            if self.players[owner].gold - price > limit {
                self.upgrade_unit(unit, target, price);
            } else {
                self.record_ai_purchase_cost(owner, price);
            }
        }
    }
}

#[cfg(test)]
mod city_sale_tests {
    use super::super::Genus;
    use super::*;

    /// The Civ III catalog has no building made obsolete by another, so pick an
    /// improvement whose effects are all replaced or absent in the city.
    fn obsolete_redundant_building(game: &mut Simulation) -> Building {
        let city = game.cities[0].clone();
        Building::all()
            .filter(|&building| building.data().genus == Genus::Improvement)
            .filter(|&building| !matches!(building, Building::CITY_WALLS | Building::LIBRARY))
            .find(|&building| game.ai_building_is_redundant(&city, building))
            .expect("catalog has a redundant improvement")
    }

    fn test_game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(1, 10, 24);
        game.players[1].gold = 0;
        game
    }

    #[test]
    fn sale_pass_keeps_defensive_and_productive_buildings_and_sells_at_most_one() {
        let mut game = test_game();
        let candidate = obsolete_redundant_building(&mut game);
        game.cities[0]
            .buildings
            .extend([Building::CITY_WALLS, Building::LIBRARY, candidate]);
        let city_id = game.cities[0].id;

        assert!(Simulation::ai_building_has_effect(
            &game.cities[0],
            Building::CITY_WALLS,
            EffectKind::DefendBonus
        ));
        assert!(game.ai_building_is_crucial(&game.cities[0], Building::CITY_WALLS));
        assert!(game.ai_building_is_crucial(&game.cities[0], Building::LIBRARY));
        assert!(game.ai_sell_city_building(1, city_id, true));

        let city = game.city_by_id(city_id).unwrap();
        assert!(!city.buildings.contains(&candidate));
        assert!(city.buildings.contains(&Building::CITY_WALLS));
        assert!(city.buildings.contains(&Building::LIBRARY));
        assert!(city.sold_building);
        assert!(!game.ai_sell_city_building(1, city_id, false));
    }

    #[test]
    fn solvency_sales_wait_for_thirty_percent_tax_and_require_a_real_deficit() {
        let mut game = test_game();
        let candidate = obsolete_redundant_building(&mut game);
        // Large upkeep makes the forecast negative while keeping the Library
        // productive, so the sale pass has only the selected candidate.
        game.cities[0].buildings.extend([candidate]);
        game.cities[0]
            .buildings
            .extend(std::iter::repeat_n(Building::LIBRARY, 20));
        game.players[1].rates = [0, 29, 71];
        assert!(game.ai_projected_income(1) < -game.players[1].gold);
        assert!(!game.ai_sell_for_solvency(1));
        assert!(game.cities[0].buildings.contains(&candidate));

        game.players[1].rates[crate::sim::TradeShare::Tax] = 30;
        game.players[1].gold = 1_000;
        assert!(game.ai_projected_income(1) >= -game.players[1].gold);
        assert!(!game.ai_sell_for_solvency(1));
        assert!(game.cities[0].buildings.contains(&candidate));

        game.players[1].gold = 0;
        assert!(game.ai_projected_income(1) < -game.players[1].gold);
        assert!(game.ai_sell_for_solvency(1));
        assert!(!game.cities[0].buildings.contains(&candidate));
        assert!(game.cities[0].buildings.contains(&Building::LIBRARY));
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
