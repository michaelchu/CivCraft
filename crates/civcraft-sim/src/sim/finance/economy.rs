//! City output, citizen mood, tax allocation, upkeep, and economy advice inputs.
//!
//! Economy calculations connect worked tiles and specialists to food,
//! production, trade, and science, then apply government, building, and other
//! effects. `CityForecast` provides a common view of expected output for UI and
//! advisor code. The child modules handle worker assignment and mood rules;
//! authoritative turn-time collection remains coordinated by the simulation.
//!
//! Keep forecast and actual-resolution paths aligned when changing effects.
//! Integer rounding, effect order, and worker selection can change growth,
//! production completion, or research even when displayed totals look close.

use crate::sim::CityId;
#[cfg(test)]
use crate::sim::HUMAN;
use crate::sim::{
    Building, City, EffectKind, Government, Simulation, Specialist, Tech, TradeShare, trace,
};
mod observation;
mod rates;
pub use rates::{EconomicRates, TradeAllocation};

mod city_manager;
mod city_mood;
mod worker_assignment;
#[cfg(any(test, feature = "desktop"))]
pub(in crate::sim) use city_mood::luxury_faces;
pub(in crate::sim) mod ruleset;
#[cfg(test)]
use city_manager::*;

pub struct CityForecast {
    pub food: i32,
    pub shields: i32,
    pub trade: i32,
    pub science: i32,
    pub(in crate::sim) gross_science: i32,
    pub(in crate::sim) gross_gold: i32,
    pub gold: i32,
    pub luxury: i32,
    pub support: crate::sim::upkeep::UnitUpkeep,
    pub building_upkeep: i32,
    pub disorder: bool,
    pub(in crate::sim) happy: bool,
}

pub(in crate::sim) struct CityManagerCandidateOutputs {
    pub(in crate::sim) food: i32,
    pub(in crate::sim) shields: i32,
    pub(in crate::sim) trade: i32,
    pub(in crate::sim) science: i32,
    pub(in crate::sim) gold: i32,
    pub(in crate::sim) luxury: i32,
    pub(in crate::sim) disorder: bool,
    pub(in crate::sim) happy: bool,
}

#[derive(Clone, Copy)]
pub(in crate::sim) struct CityManagerCandidateTrade {
    pub(in crate::sim) rates: [i32; 3],
    pub(in crate::sim) citizens: [i32; 3],
    pub(in crate::sim) rules: ruleset::CityTradeRuleCache,
    pub(in crate::sim) religion_outputs: [i32; 2],
}

use city_mood::CityMoodProfile;

impl CityForecast {
    pub fn food_surplus(&self, size: i32, support_food: i32) -> i32 {
        let surplus =
            self.food - size * ruleset::CityEconomySettings::campaign().food_cost - support_food;
        if self.disorder {
            surplus.min(0)
        } else {
            surplus
        }
    }

    pub fn shield_surplus(&self) -> i32 {
        let output = if self.disorder { 0 } else { self.shields };
        output - self.support.shields
    }

    pub(crate) fn gold_surplus(&self, unit_gold: i32) -> i32 {
        let settings = ruleset::CityEconomySettings::campaign();
        let building_upkeep = if settings.gold_upkeep_style == ruleset::GoldUpkeepStyle::Nation {
            0
        } else {
            self.building_upkeep
        };
        let unit_upkeep = if settings.gold_upkeep_style == ruleset::GoldUpkeepStyle::City {
            unit_gold
        } else {
            0
        };
        self.gold - building_upkeep - unit_upkeep
    }
}

impl City {
    pub(crate) const SPECIALIST_COUNT: usize = 5;

    pub fn has_building(&self, building: Building) -> bool {
        self.buildings.contains(&building)
    }

    /// Citizens in governor specialist slot `index` (see [`Specialist::index`]).
    pub(crate) fn specialist_count(&self, index: usize) -> i32 {
        Specialist::from_index(index).map_or(0, |specialist| self.specialist(specialist))
    }

    pub(in crate::sim) fn specialist_count_mut(&mut self, index: usize) -> Option<&mut i32> {
        Specialist::from_index(index).map(|specialist| self.specialist_mut(specialist))
    }

    pub(crate) fn total_specialists(&self) -> i32 {
        self.specialists.iter().sum::<i32>() + self.extra_specialists.iter().sum::<i32>()
    }

    pub(crate) fn policemen(&self) -> i32 {
        self.specialist(Specialist::Policeman)
    }

    pub(crate) fn civil_engineers(&self) -> i32 {
        self.specialist(Specialist::CivilEngineer)
    }
}

impl Simulation {
    pub(crate) fn citizen_food_cost() -> i32 {
        ruleset::CityEconomySettings::campaign().food_cost
    }

    pub fn city_forecast(&self, city: &City) -> CityForecast {
        self.city_forecast_with_tech(city, None)
    }

    pub(in crate::sim) fn city_forecast_with_tech(
        &self,
        city: &City,
        granted: Option<Tech>,
    ) -> CityForecast {
        let yields = self.city_yields_with_tech(city, granted);
        self.city_forecast_from_final_yields(city, yields)
    }

    fn city_manager_candidate_outputs(
        &self,
        city: &City,
        raw: (i32, i32, i32),
        route_income: i32,
        trade: CityManagerCandidateTrade,
        output_rules: &ruleset::CityOutputRuleCache,
        mood_profile: CityMoodProfile,
    ) -> CityManagerCandidateOutputs {
        // Freeciv's common/city.c caches each city's tile outputs for the
        // duration of city-manager search. CivCraft's lattice already summed
        // those outputs into `raw`; route income is computed once per query,
        // leaving city-wide effects to produce a candidate forecast.
        let mut gross = raw;
        gross.2 += route_income;
        let yields = self.finalize_city_outputs_cached(city, gross, output_rules);
        let [science, gold, luxury] = {
            let _profile = self
                .trace
                .profiler()
                .scope("city_manager.query.leaf_trade_split");
            self.split_city_trade_from_citizens_cached(
                city,
                yields.2,
                trade.rates,
                trade.citizens,
                &trade.rules,
                trade.religion_outputs,
            )
        };
        let (disorder, happy) = mood_profile.mood(city.total_specialists(), luxury);
        CityManagerCandidateOutputs {
            food: yields.0,
            shields: yields.1,
            trade: yields.2,
            science: if disorder { 0 } else { science },
            gold: if disorder { 0 } else { gold },
            luxury,
            disorder,
            happy,
        }
    }

    fn city_forecast_from_final_yields(
        &self,
        city: &City,
        (food, shields, trade): (i32, i32, i32),
    ) -> CityForecast {
        self.city_forecast_from_outputs_at_rates(
            city,
            (food, shields, trade),
            self.players[city.owner].rates,
        )
    }

    pub(in crate::sim) fn city_forecast_at_rates(
        &self,
        city: &City,
        rates: [i32; 3],
    ) -> CityForecast {
        self.city_forecast_from_outputs_at_rates(
            city,
            self.city_yields_with_tech(city, None),
            rates,
        )
    }

    fn city_forecast_from_outputs_at_rates(
        &self,
        city: &City,
        (food, shields, trade): (i32, i32, i32),
        rates: [i32; 3],
    ) -> CityForecast {
        let [science, gold, luxury] = self.split_city_trade(city, trade, rates);
        let (disorder, happy) = self.city_mood(city, luxury);
        let mut forecast = CityForecast {
            food,
            shields,
            trade,
            luxury,
            disorder,
            happy,
            gross_science: science,
            gross_gold: gold,
            science: if disorder { 0 } else { science },
            gold: if disorder { 0 } else { gold },
            support: self.city_unit_upkeep(city),
            building_upkeep: self.building_upkeep(city),
        };
        // A starving city does not celebrate.
        forecast.happy &= forecast.food_surplus(city.size, forecast.support.food) >= 0;
        forecast
    }

    /// Replaces the player's rates. Like Freeciv's rate packet, the split must
    /// total 100 with every share a multiple of ten within the government's
    /// maximum; revolutions lock the rates.
    pub(in crate::sim) fn set_rates(&mut self, owner: usize, rates: [i32; 3]) -> bool {
        let player = &mut self.players[owner];
        let max = player.government.max_rate();
        let Some(split) = EconomicRates::from_array(rates) else {
            return false;
        };
        if player.government == Government::during_revolution() || !split.within_cap(max) {
            return false;
        }
        player.rates = split.as_array();
        true
    }

    /// Runs `spend` with `held` gold set aside from the treasury, then puts it back.
    pub(in crate::sim) fn with_gold_held<R>(
        &mut self,
        owner: usize,
        held: i32,
        spend: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.players[owner].gold -= held;
        let result = spend(self);
        self.players[owner].gold += held;
        result
    }

    /// Stores the rates a computer player's funding decision chose. The funding
    /// policy bounds them already, so unlike `set_rates` they are not re-checked.
    pub(in crate::sim) fn apply_funded_rates(&mut self, owner: usize, rates: EconomicRates) {
        self.players[owner].rates = rates.as_array();
    }

    pub(crate) fn city_trade(&self, city: &City, trade: i32) -> [i32; 3] {
        self.split_city_trade(city, trade, self.players[city.owner].rates)
    }

    pub(in crate::sim) fn science_building_bonus(&self, city: &City) -> i32 {
        self.city_output_bonus_percent(city, "Science", self.players[city.owner].government, None)
            - 100
    }

    pub(in crate::sim) fn distribute_trade(trade: i32, rates: [i32; 3]) -> [i32; 3] {
        let scaled = rates.map(|rate| trade * rate);
        let mut output = scaled.map(|value| value / 100);
        let mut order = [0, 1, 2];
        // Freeciv assigns ties to the smallest integer share, then science, tax, luxury.
        order.sort_by_key(|&i| (-(scaled[i] % 100), output[i], i));
        for &index in order
            .iter()
            .take((trade - output.iter().sum::<i32>()) as usize)
        {
            output[index] += 1;
        }
        output
    }

    pub(in crate::sim) fn split_city_trade(
        &self,
        city: &City,
        trade: i32,
        rates: [i32; 3],
    ) -> [i32; 3] {
        self.split_city_trade_under(city, trade, rates, self.players[city.owner].government)
    }

    pub(in crate::sim) fn split_city_trade_under(
        &self,
        city: &City,
        trade: i32,
        mut rates: [i32; 3],
        government: Government,
    ) -> [i32; 3] {
        let specialist_output = |specialist: Specialist, rule_name, output_type| {
            city.specialist(specialist)
                * self.city_rule_effect(
                    city,
                    EffectKind::SpecialistOutput,
                    None,
                    Some(output_type),
                    Some(rule_name),
                    false,
                    government,
                    None,
                )
        };
        let citizens = [
            specialist_output(Specialist::Scientist, "Scientist", "Science"),
            specialist_output(Specialist::Taxman, "Taxman", "Gold"),
            specialist_output(Specialist::Entertainer, "Elvis", "Luxury"),
        ];
        if government == Government::during_revolution() {
            // common/city.c::add_tax_income forces all trade to luxury during
            // the ruleset's temporary government without changing saved rates.
            rates = [0, 0, 100];
        }
        let mut output = Self::distribute_trade(trade, rates);
        for index in 0..3 {
            output[index] += citizens[index];
        }

        if self.city_rule_effect(
            city,
            EffectKind::HappinessToGold,
            None,
            None,
            None,
            false,
            government,
            None,
        ) > 0
        {
            output[TradeShare::Tax] += self.city_rule_effect(
                city,
                EffectKind::MakeContent,
                None,
                None,
                None,
                false,
                government,
                None,
            ) + self.city_rule_effect(
                city,
                EffectKind::ForceContent,
                None,
                None,
                None,
                false,
                government,
                None,
            );
        }

        for (index, output_type) in ["Science", "Gold", "Luxury"].into_iter().enumerate() {
            // Freeciv evaluates Output_Add_Tile on the city center and each
            // worked tile before applying city-wide output bonuses.
            output[index] += self.city_output_additions(city, output_type, government);
            let bonus = self.city_output_bonus_percent(city, output_type, government, None);
            output[index] = (i64::from(output[index]) * i64::from(bonus) / 100)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        }
        output[TradeShare::Science] += self.religion.religion_output(city, "Science");
        output[TradeShare::Tax] += self.religion.religion_output(city, "Gold");
        output
    }

    pub(in crate::sim) fn split_city_trade_from_citizens_cached(
        &self,
        city: &City,
        trade: i32,
        mut rates: [i32; 3],
        citizens: [i32; 3],
        cache: &ruleset::CityTradeRuleCache,
        religion_outputs: [i32; 2],
    ) -> [i32; 3] {
        let government = self.players[city.owner].government;
        if government == Government::during_revolution() {
            rates = [0, 0, 100];
        }
        let mut output = Self::distribute_trade(trade, rates);
        for (value, citizen_output) in output.iter_mut().zip(citizens) {
            *value += citizen_output;
        }
        output[TradeShare::Tax] += cache.happiness_to_gold;
        for (index, value) in output.iter_mut().enumerate() {
            *value += cache.output_additions[index];
            *value = (i64::from(*value) * i64::from(cache.output_bonuses[index]) / 100)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        }
        output[TradeShare::Science] += religion_outputs[0];
        output[TradeShare::Tax] += religion_outputs[1];
        output
    }

    pub(in crate::sim) fn balance_building_upkeep(&mut self, owner: usize, city_id: CityId) {
        self.balance_building_upkeep_for_cities(owner, Some(city_id));
    }

    pub(in crate::sim) fn balance_national_building_upkeep(&mut self, owner: usize) {
        let total = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .map(|city| self.building_upkeep(city))
            .sum::<i32>();
        self.players[owner].gold -= total;
        self.balance_building_upkeep_for_cities(owner, None);
    }

    /// Claim the one forced upkeep loss a nation can suffer in a turn (a sold
    /// building or a disbanded unit). Community report, owner decision
    /// 2026-12-11. Returns false when this turn's loss has already happened.
    pub(in crate::sim) fn claim_upkeep_loss(&mut self, owner: usize) -> bool {
        if self.players[owner].upkeep_loss_turn == Some(self.turn) {
            return false;
        }
        self.players[owner].upkeep_loss_turn = Some(self.turn);
        true
    }

    /// What is still owed after the turn's one forced loss is written off:
    /// the treasury returns to zero, the same settlement a nation with nothing
    /// left to lose already gets. No debt carries into the next turn.
    pub(in crate::sim) fn write_off_treasury_debt(&mut self, owner: usize) {
        let before = self.players[owner].gold;
        if before >= 0 {
            return;
        }
        self.players[owner].gold = 0;
        self.trace_upkeep_shortfall(owner, "treasury_writeoff", None, None, before);
    }

    fn balance_building_upkeep_for_cities(&mut self, owner: usize, city_id: Option<CityId>) {
        if self.players[owner].gold >= 0 {
            return;
        }
        if self.players[owner].upkeep_loss_turn == Some(self.turn) {
            // This turn's loss is spent.
            self.write_off_treasury_debt(owner);
            return;
        }
        let this = &*self;
        let candidates: Vec<_> = this
            .cities
            .iter()
            .enumerate()
            .filter(|(_, city)| city.owner == owner && city_id.is_none_or(|id| city.id == id))
            .flat_map(|(index, city)| {
                let free = this.free_building_upkeep(city);
                city.buildings
                    .iter()
                    .copied()
                    .filter(move |building| {
                        building.data().genus == crate::rules::Genus::Improvement
                            && this.building_upkeep_of(city, *building, free) > 0
                    })
                    .map(move |building| (index, building))
            })
            .collect();
        if candidates.is_empty() {
            return;
        }
        self.claim_upkeep_loss(owner);
        let (index, building) = candidates[self.rand_below(candidates.len() as i32) as usize];
        let before = self.players[owner].gold;
        let viewer = self.viewer();
        let city = &mut self.cities[index];
        let affected_city = city.id;
        city.buildings.retain(|&built| built != building);
        city.forget_culture_building(building);
        self.ai.advisor_cache.memos().clear_connected_resources();
        self.players[owner].gold += (building.data().cost / 4).max(1);
        if owner == viewer {
            let (city_name, improvement) = (city.name.clone(), building.data().name);
            let message = format!("{city_name} sold its {improvement} to cover upkeep.");
            self.add_event(message);
            self.in_script_words(
                "MAINTSHORT",
                &[
                    ("$IMPROVEMENT0", improvement.to_owned()),
                    ("$CITY1", city_name),
                ],
            );
        }
        self.trace_upkeep_shortfall(
            owner,
            "building_sale",
            Some(trace::Entity::City(affected_city)),
            Some(building.data().name),
            before,
        );
        self.write_off_treasury_debt(owner);
    }

    fn free_building_upkeep(&self, city: &City) -> i32 {
        self.building_upkeep_free_limit(city, self.players[city.owner].government)
    }

    pub(crate) fn building_upkeep(&self, city: &City) -> i32 {
        self.building_upkeep_under(city, self.players[city.owner].government)
    }

    pub(in crate::sim) fn building_upkeep_under(&self, city: &City, government: Government) -> i32 {
        let free = self.building_upkeep_free_limit(city, government);
        city.buildings
            .iter()
            .map(|&building| self.building_upkeep_of(city, building, free))
            .sum()
    }

    /// The gold `building` costs `city` per turn. conquests.biq BLDG flag
    /// `tradeInstallation` ("Smith's Trading Company"): the owner of an active
    /// Smith's pays the upkeep of every improvement carrying it.
    fn building_upkeep_of(&self, city: &City, building: Building, free: i32) -> i32 {
        let data = building.data();
        if data.upkeep <= free
            || (data.trade_installation
                && self.has_active_wonder(city.owner, Building::A_SMITHS_TRADING_CO))
        {
            0
        } else {
            data.upkeep
        }
    }

    pub(crate) fn city_size_limit(&self, city: &City) -> i32 {
        self.city_size_limit_from_ruleset(city)
    }
}

#[cfg(test)]
mod city_manager_tests;
