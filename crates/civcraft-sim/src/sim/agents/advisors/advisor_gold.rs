//! Advisor evaluation of spending, reserves, and gold priorities.

use super::super::ai_strategy;
use super::{AiBuildChoice, Building, City, Production, Simulation, Tech};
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

    /// Freeciv's grave-danger path sells one eligible improvement, skipping
    /// any building with Defend_Bonus, then retries the urgent defender buy.
    fn ai_sell_one_for_emergency_defense(&mut self, owner: usize, city_id: CityId) -> bool {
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
                && !Self::ai_building_has_effect(&city, building, EffectKind::DefendBonus)
        }) else {
            return false;
        };
        self.sell_building(owner, city_id, building)
    }

    fn ai_sell_redundant_city_buildings(&mut self, owner: usize) {
        let cities: Vec<_> = self
            .player_cities_ordered(owner)
            .map(|city| city.id)
            .collect();
        for city_id in cities {
            self.ai_sell_city_building(owner, city_id, true);
        }
    }

    fn ai_sell_for_solvency(&mut self, owner: usize) -> bool {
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
        let style = crate::sim::economy::ruleset::CityEconomySettings::campaign().gold_upkeep_style;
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
            income -= forecast.support.gold;
        }
        if style != crate::sim::economy::ruleset::GoldUpkeepStyle::City {
            income -= self
                .homeless_unit_gold_upkeep(owner)
                .paid
                .iter()
                .map(|(_, upkeep)| upkeep)
                .sum::<i32>();
        }
        income += self.diplomacy.net_deal_gold(owner);
        (income, science)
    }

    /// Raise operating cash with shields when tax advice leaves too little
    /// room for upkeep. Coordinate conversions across cities so one funded
    /// shortfall does not interrupt every production queue.
    pub(in crate::sim) fn fund_ai_upkeep_with_coinage(
        &mut self,
        owner: usize,
        choices: &mut std::collections::BTreeMap<CityId, AiBuildChoice>,
    ) {
        let player = &self.players[owner];
        let gold = player.gold;
        let buffer = self.strategic_upkeep_buffer(owner);
        if gold >= buffer || buffer == 0 {
            return;
        }
        let unit_cost = player
            .government
            .rule_name()
            .and_then(|name| crate::rules::native::governments().get(name))
            .map_or(0, |rule| rule.cost_per_excess_unit_gold);
        let coinage = Production::Building(Building::COINAGE);
        let mut income = self.ai_projected_income(owner);
        let mut candidates = Vec::new();
        for city in self.player_cities_ordered(owner) {
            let forecast = self.city_forecast(city);
            let surplus = forecast.shield_surplus();
            // A completed unit can be billed in the same turn. Near the cash
            // floor, budget for it at the excess-unit rate.
            let queued_upkeep = match city.production {
                Production::Unit(kind)
                    if kind.conquests_rule().require_support != 0
                        && self.unit_buildable(city, kind)
                        && city.shields + surplus
                            >= self.production_cost(city.owner, city.production) =>
                {
                    unit_cost
                }
                _ => 0,
            };
            income -= queued_upkeep;
            if surplus <= 0
                || city.production == coinage
                || !self.can_change_production(city, coinage)
            {
                continue;
            }
            let assessment = self.advisor_guard_city_assessment(city);
            if assessment.urgency > 0
                || assessment.grave > 0
                || matches!(city.production, Production::Unit(kind)
                    if kind.is_military() && assessment.defense == 0)
                || matches!(city.production, Production::Building(building)
                    if building == Building::APOLLO_PROGRAM
                        || crate::sim::buildings::spaceship_part(building).is_some())
            {
                continue;
            }
            // Use recurring conversion output. Any banked shields that
            // survive the switch are extra cash, not a recurring surplus.
            let benefit = surplus + queued_upkeep;
            let want = choices.get(&city.id).map_or(0.0, |choice| choice.want);
            candidates.push((
                (want + f64::from(city.shields)) / f64::from(benefit),
                city.id,
                benefit,
            ));
        }
        // Leave room for one additional support charge if the city's actual
        // output or free support changes during the accounting phase.
        let required = unit_cost - gold;
        if income >= required {
            return;
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (_, city, benefit) in candidates {
            if self.change_production(city, coinage) {
                choices.remove(&city);
                income += benefit;
                if income >= required {
                    break;
                }
            }
        }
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

    /// Runs Freeciv's redundant-building and solvency sales before city
    /// production choices are calculated.
    pub(in crate::sim) fn manage_ai_city_sales(&mut self, owner: usize) {
        self.ai_sell_redundant_city_buildings(owner);
        self.ai_sell_for_solvency(owner);
    }

    #[cfg(test)]
    pub(crate) fn spend_ai_defense_gold(&mut self, owner: usize) {
        let choices = self
            .player_cities_ordered(owner)
            .filter_map(|city| self.ai_build_choice(city).map(|choice| (city.id, choice)))
            .collect();
        self.spend_ai_defense_gold_with_choices(owner, &choices);
    }

    pub(in crate::sim) fn spend_ai_defense_gold_with_choices(
        &mut self,
        owner: usize,
        choices: &std::collections::BTreeMap<CityId, AiBuildChoice>,
    ) {
        // Gold promised each turn is not there to spend, or a deal breaks.
        let held = self
            .diplomacy
            .gold_promised(owner)
            .min(self.players[owner].gold.max(0));
        self.with_gold_held(owner, held, |sim| sim.spend_ai_free_gold(owner, choices));
        // Forced-labor governments cannot buy with gold; they hurry with
        // population instead (custom policy, see advisor_pop_rush).
        self.spend_ai_population(owner, choices);
    }

    fn spend_ai_free_gold(
        &mut self,
        owner: usize,
        choices: &std::collections::BTreeMap<CityId, AiBuildChoice>,
    ) {
        let owned: Vec<_> = self.player_cities_ordered(owner).collect();
        let expenses: i32 = owned
            .iter()
            .map(|city| self.building_upkeep(city))
            .sum::<i32>()
            + self
                .national_unit_gold_upkeep(owner)
                .paid
                .iter()
                .map(|(_, cost)| cost)
                .sum::<i32>();
        let reserve = self.strategic_priorities(owner).gold_reserve;
        let operating_buffer = self.strategic_upkeep_buffer(owner);
        let mut priorities: Vec<_> = owned
            .into_iter()
            .filter_map(|city| {
                let chosen = *choices.get(&city.id)?;
                // dai_spend_gold consumes the final cached city choice, across
                // all advisor categories. CivCraft stores that choice as the
                // city's current production after prepare_ai_city_defenses.
                if city.production != chosen.production {
                    return None;
                }
                Some((chosen.want, city.id, chosen.production))
            })
            .collect();
        // Stable ties retain the native player-city list order.
        priorities.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.ai.memory.purchase_reserve.remove(&owner);
        let emergency_cities: Vec<_> = priorities
            .iter()
            .filter_map(|&(_, city_id, _)| {
                let city = self.city_by_id(city_id)?;
                let assessment = self.advisor_guard_city_assessment(city);
                (self.city_has_grave_danger(city) || assessment.urgency > 1).then_some(city_id)
            })
            .collect();
        for (want, id, target) in priorities {
            let city = self.city_by_id(id).unwrap();
            let position = (city.x, city.y);
            let urgency = self.advisor_guard_city_assessment(city).urgency;
            let emergency_upgrade = urgency > 1 || self.city_has_grave_danger(city);
            let upgrade_floor = if emergency_upgrade {
                expenses
            } else {
                expenses.max(operating_buffer)
            };
            self.spend_ai_upgrade_gold(owner, Some(position), upgrade_floor);
            let city = self.city_by_id(id).unwrap();
            // Upgrading a garrison may change speculative new advice. Native
            // spending still uses its cached choice from city management.
            if city.production != target {
                continue;
            }
            let city = self.city_by_id(id).unwrap();
            if city.shields + self.city_forecast(city).shield_surplus()
                >= self.production_cost(city.owner, city.production)
            {
                continue;
            }
            let Some(price) = self.rush_cost(city) else {
                continue;
            };
            let founder = matches!(target, Production::Unit(kind) if kind.stats().can_found);
            if let Production::Unit(kind) = target
                && kind.stats().can_found
                && (city.size <= kind.stats().pop_cost
                    || self.player_cities_ordered(owner).count() > 6
                    || self.ai_on_war_footing(owner))
            {
                continue;
            }
            let limit = if founder { reserve } else { 2 * reserve };
            let remaining = self.players[owner].gold - price;
            let expensive = city.shields == 0 || remaining < limit;
            let assessment = self.advisor_guard_city_assessment(city);
            let grave_danger = self.city_has_grave_danger(city);
            let emergency_override = grave_danger && assessment.defense == 0;
            // Freeciv buys "stuff in cities that are in danger": there the
            // choice is a defence. A space project at maximum want protects
            // nothing, so it waits for the ordinary cash floor.
            let space_project = matches!(target, Production::Building(building)
                if building == Building::APOLLO_PROGRAM
                    || crate::sim::buildings::spaceship_part(building).is_some());
            let urgent_want = want > 200.0 && urgency > 1 && !space_project;
            if remaining >= expenses && (!expensive || emergency_override || urgent_want) {
                self.rush_production(owner, id);
            } else if grave_danger
                && matches!(target, Production::Unit(kind)
                    if crate::sim::action_rules::unit_has_role(kind, "DefendGood")
                        || crate::sim::action_rules::unit_has_role(kind, "DefendOk"))
                && assessment.defense == 0
            {
                if self.ai_sell_one_for_emergency_defense(owner, id)
                    && self.players[owner].gold - expenses >= price
                {
                    self.rush_production(owner, id);
                } else {
                    self.record_ai_purchase_cost(owner, price);
                }
            }
        }
        let strategy = self.strategic_priorities(owner);
        let reserve = reserve.max(strategy.gold_reserve);
        let at_war = strategy.wars > 0 || strategy.preparing;
        self.spend_ai_routine_gold(owner, reserve, expenses, at_war, &emergency_cities, choices);
        if !at_war {
            self.spend_ai_upgrade_gold(owner, None, reserve.max(expenses));
        }
    }

    fn spend_ai_routine_gold(
        &mut self,
        owner: usize,
        reserve: i32,
        expenses: i32,
        at_war: bool,
        emergency_cities: &[CityId],
        choices: &std::collections::BTreeMap<CityId, AiBuildChoice>,
    ) {
        let city_count = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .count();
        let gold = self.players[owner].gold;
        let strategy = self.strategic_priorities(owner);
        let mut purchases = Vec::new();
        for city in self.cities.iter().filter(|city| {
            city.owner == owner && city.shields > 0 && !emergency_cities.contains(&city.id)
        }) {
            let Some(price) = self.rush_cost(city) else {
                continue;
            };
            let mut cash_floor = 2 * reserve;
            if let Production::Unit(kind) = city.production {
                let stats = kind.stats();
                if city.size <= stats.pop_cost {
                    continue;
                }
                if stats.can_found {
                    if at_war || city_count > 6 {
                        continue;
                    }
                    cash_floor = reserve;
                } else if !at_war
                    && price > 2 * stats.cost
                    && kind.is_military()
                    && (stats.attack > stats.defense
                        || self.offensive_production(city) == Some(kind))
                {
                    continue;
                }
            }
            let cash_floor = cash_floor.max(expenses);
            if gold - price < cash_floor {
                continue;
            }

            let missing = self.production_cost(city.owner, city.production) - city.shields;
            let surplus = self.city_forecast(city).shield_surplus();
            if missing <= surplus {
                continue;
            }
            let want = choices
                .get(&city.id)
                .filter(|choice| choice.production == city.production)
                .map_or(0.0, |choice| choice.want);
            let weight = self.ai_routine_purchase_weight(city.production, &strategy);
            purchases.push((want * weight as f64 / 100.0, price, city.id, cash_floor));
        }
        purchases.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        for (_, price, city, cash_floor) in purchases {
            if self.players[owner].gold - price >= cash_floor {
                self.rush_production(owner, city);
            }
        }
    }

    fn ai_routine_purchase_weight(
        &self,
        production: Production,
        strategy: &ai_strategy::StrategicPriorities,
    ) -> i32 {
        match production {
            Production::Unit(kind) if kind.is_military() => strategy.military,
            Production::Building(building) => {
                let effects =
                    Self::ai_building_source_effects(building, RulesetData::campaign_default());
                let science = effects.iter().any(|effect| {
                    matches!(
                        effect.kind,
                        EffectKind::SsStructural
                            | EffectKind::SsComponent
                            | EffectKind::SsModule
                            | EffectKind::EnableSpace
                    ) || (matches!(
                        effect.kind,
                        EffectKind::OutputBonus | EffectKind::OutputBonus2
                    ) && effect.requirements.iter().any(|requirement| {
                        requirement.present
                            && requirement.kind == RequirementKind::OutputType
                            && matches!(&requirement.name, RequirementValue::String(name)
                                        if name.eq_ignore_ascii_case("Science"))
                    }))
                });
                if science {
                    strategy.science
                } else if effects
                    .iter()
                    .any(|effect| effect.kind == EffectKind::DefendBonus)
                {
                    strategy.military
                } else {
                    strategy.economy
                }
            }
            _ => strategy.economy,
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
mod strategy_spending_tests {
    use super::*;

    #[test]
    fn routine_purchases_follow_civ_priorities_when_only_one_rush_is_affordable() {
        let mut base = Simulation::new(crate::test_support::seeded_map());
        base.units.clear();
        base.cities.clear();
        base.diplomacy.relations.clear();
        base.ai.memory.war_plans.clear();
        base.players[1].government = crate::Government::MONARCHY;
        base.players[1]
            .known
            .extend(Tech::all().filter(|tech| matches!(tech.name(), "Currency" | "Literature")));
        for (x, y) in [(12, 24), (18, 30)] {
            base.create_city(1, x, y);
        }
        base.turn += 1;
        let mut choices = std::collections::BTreeMap::new();
        for (city, building) in base
            .cities
            .iter_mut()
            .zip([Building::MARKETPLACE, Building::LIBRARY])
        {
            city.production = Production::Building(building);
            city.shields = 1;
            choices.insert(
                city.id,
                AiBuildChoice {
                    production: city.production,
                    want: 100.0,
                },
            );
        }
        base.players[1].gold = base
            .cities
            .iter()
            .map(|city| base.rush_cost(city).unwrap())
            .max()
            .unwrap();
        for (identity, expected_city) in [("rome", 0), ("korea", 1)] {
            let mut game = base.clone();
            game.players[1].civilization_id = Some(identity.into());
            game.spend_ai_routine_gold(1, 0, 0, false, &[], &choices);
            assert!(game.cities[expected_city].bought_production, "{identity}");
            assert!(
                !game.cities[1 - expected_city].bought_production,
                "{identity}"
            );
        }
    }
}

#[cfg(test)]
mod payment_tests {
    use super::*;
    use crate::sim::HUMAN;

    #[test]
    fn spending_leaves_the_gold_promised_each_turn() {
        let mut base = Simulation::new(crate::test_support::seeded_map());
        base.units.clear();
        base.cities.clear();
        base.diplomacy.relations.clear();
        base.ai.memory.war_plans.clear();
        base.players[1].government = crate::Government::MONARCHY;
        base.players[1]
            .known
            .extend(Tech::all().filter(|tech| matches!(tech.name(), "Currency" | "Literature")));
        for (x, y) in [(12, 24), (18, 30)] {
            base.create_city(1, x, y);
        }
        base.turn += 1;
        base.cities[0].production = Production::Building(Building::MARKETPLACE);
        base.cities[0].shields = 1;
        let choices = std::collections::BTreeMap::from([(
            base.cities[0].id,
            AiBuildChoice {
                production: base.cities[0].production,
                want: 100.0,
            },
        )]);
        // The least treasury that makes it buy.
        let gold = (1..5000)
            .find(|&gold| {
                let mut game = base.clone();
                game.players[1].gold = gold;
                game.spend_ai_defense_gold_with_choices(1, &choices);
                game.cities[0].bought_production
            })
            .expect("some treasury buys the marketplace");
        let mut game = base.clone();
        game.players[1].gold = gold;
        game.promise_gold_per_turn(1, HUMAN, 5);
        game.spend_ai_defense_gold_with_choices(1, &choices);
        assert!(!game.cities[0].bought_production);
        assert_eq!(game.players[1].gold, gold);
        assert!(game.diplomatic_trade_reserve(1) >= base.diplomatic_trade_reserve(1) + 5);
    }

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
