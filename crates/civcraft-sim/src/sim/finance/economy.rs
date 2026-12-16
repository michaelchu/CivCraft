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

#[cfg(test)]
use crate::sim::HUMAN;
use crate::sim::{
    Building, City, EffectKind, Government, Production, Simulation, Specialist, Tech, TradeShare,
    trace,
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
    /// Food left for `city`'s store. In disorder the city eats exactly what it
    /// makes, so the store neither grows nor shrinks (`0x4c60fd`).
    pub fn food_surplus(&self, city: &City) -> i32 {
        if self.disorder {
            0
        } else {
            self.food - city.food_eaten() - self.support.food
        }
    }

    pub fn shield_surplus(&self) -> i32 {
        let output = if self.disorder { 0 } else { self.shields };
        output - self.support.shields
    }

    /// Shields a turn towards `production` in `city`: the surplus, and its Civil
    /// Engineers' points when they help. Disorder does not stop those.
    pub fn build_rate(&self, city: &City, production: Production) -> i32 {
        self.shield_surplus()
            + if production.takes_engineers() {
                city.engineer_output()
            } else {
                0
            }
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

    /// Points the Civil Engineers add to their store each turn.
    pub fn engineer_output(&self) -> i32 {
        self.civil_engineers() * Specialist::CIVIL_ENGINEER_SHIELDS
    }

    /// Shields that count towards `production`: the box, and the Civil
    /// Engineers' store when it helps.
    pub fn progress_on(&self, production: Production) -> i32 {
        self.shields
            + if production.takes_engineers() {
                self.engineer_shields
            } else {
                0
            }
    }

    /// Fills the box so that the current build has the `needed` shields.
    pub(in crate::sim) fn fill_production(&mut self, needed: i32) {
        self.shields += needed - self.build_progress();
        // What was paid for is kept as stock by a later switch.
        self.production_before_switch = None;
    }

    /// Shields that count towards the current build.
    pub fn build_progress(&self) -> i32 {
        self.progress_on(self.production)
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
        forecast.happy &= forecast.food_surplus(city) >= 0;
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
            // Buildings do not multiply what specialists make (`0x4b7770`).
            output[index] += citizens[index];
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
        output[TradeShare::Tax] += cache.happiness_to_gold;
        for (index, value) in output.iter_mut().enumerate() {
            *value += cache.output_additions[index];
            *value = (i64::from(*value) * i64::from(cache.output_bonuses[index]) / 100)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            *value += citizens[index];
        }
        output[TradeShare::Science] += religion_outputs[0];
        output[TradeShare::Tax] += religion_outputs[1];
        output
    }

    /// The whole nation's upkeep, paid once a turn after its cities' income.
    /// Conquests pays for buildings first three times in four, else for units.
    pub(in crate::sim) fn pay_upkeep(&mut self, owner: usize) {
        let bill = self.national_building_upkeep(owner) + self.national_unit_gold(owner);
        // The order only matters, and is only drawn, when the gold cannot cover both.
        let units_first = self.players[owner].gold < bill && self.rand_below(4) == 0;
        if units_first {
            self.pay_unit_upkeep(owner);
        }
        self.pay_building_upkeep(owner);
        if !units_first {
            self.pay_unit_upkeep(owner);
        }
    }

    /// Take `bill` from the treasury. If it holds less it is emptied and the
    /// rest forgiven, and true is returned when the nation must also give up a
    /// building or unit: always, except for a human on Chieftain.
    pub(in crate::sim) fn upkeep_costs_a_loss(&mut self, owner: usize, bill: i32) -> bool {
        self.players[owner].gold -= bill;
        let before = self.players[owner].gold;
        if before >= 0 {
            return false;
        }
        self.players[owner].gold = 0;
        self.trace_upkeep_shortfall(owner, "treasury_writeoff", None, None, before);
        !(self.is_human_controlled(owner)
            && self.game_rules.difficulty == crate::rules::game_rules::Difficulty::Chieftain)
    }

    fn pay_building_upkeep(&mut self, owner: usize) {
        let bill = self.national_building_upkeep(owner);
        if self.upkeep_costs_a_loss(owner, bill)
            && let Some((index, building)) = self.building_to_sell_for_upkeep(owner)
        {
            self.sell_building_for_upkeep(index, building);
        }
    }

    /// Conquests starts at a random city of the world and takes the owner's
    /// first one with a sellable building, then does the same over the types.
    fn building_to_sell_for_upkeep(&mut self, owner: usize) -> Option<(usize, Building)> {
        let cities = self.cities.len();
        let first_city = self.rand_below(cities as i32) as usize;
        let index = (0..cities)
            .map(|step| (first_city + step) % cities)
            .find(|&index| {
                let city = &self.cities[index];
                city.owner == owner
                    && Building::all().any(|building| self.sellable_for_upkeep(city, building))
            })?;
        let first_building = self.rand_below(Building::count() as i32) as usize;
        let building = Building::all()
            .skip(first_building)
            .chain(Building::all().take(first_building))
            .find(|&building| self.sellable_for_upkeep(&self.cities[index], building))?;
        Some((index, building))
    }

    /// Wonders (the Palace is one) and the buildings that let a city grow are
    /// never sold for upkeep, nor is one that costs nothing.
    fn sellable_for_upkeep(&self, city: &City, building: Building) -> bool {
        city.has_building(building)
            && building.data().genus == crate::rules::Genus::Improvement
            && building != Building::AQUEDUCT
            && building != Building::HOSPITAL
            && self.building_upkeep_now(city, building) > 0
    }

    fn sell_building_for_upkeep(&mut self, index: usize, building: Building) {
        let city = &mut self.cities[index];
        let (owner, city_id) = (city.owner, city.id);
        city.buildings.retain(|&built| built != building);
        city.forget_culture_building(building);
        self.ai.advisor_cache.memos().clear_connected_resources();
        let before = self.players[owner].gold;
        self.players[owner].gold += (building.data().cost / 4).max(1);
        if owner == self.viewer() {
            let (city_name, improvement) = (self.cities[index].name.clone(), building.data().name);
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
            Some(trace::Entity::City(city_id)),
            Some(building.data().name),
            before,
        );
    }

    pub(in crate::sim) fn building_upkeep_now(&self, city: &City, building: Building) -> i32 {
        let free = self.building_upkeep_free_limit(city, self.players[city.owner].government);
        self.building_upkeep_of(city, building, free)
    }

    /// What the nation's buildings cost per turn.
    pub(in crate::sim) fn national_building_upkeep(&self, owner: usize) -> i32 {
        self.cities_owned_by(owner)
            .map(|city| self.building_upkeep(city))
            .sum()
    }

    /// The upkeep of every building type in `city`, built or not, by index.
    pub(in crate::sim) fn building_prices_under(
        &self,
        city: &City,
        government: Government,
    ) -> Vec<i32> {
        let free = self.building_upkeep_free_limit(city, government);
        Building::all()
            .map(|building| self.building_upkeep_of(city, building, free))
            .collect()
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
    /// Smith's pays the upkeep of every improvement carrying it. An improvement
    /// the owner's active wonder gives this landmass (`gainOnContinent`) costs
    /// nothing either, a copy really built included.
    fn building_upkeep_of(&self, city: &City, building: Building, free: i32) -> i32 {
        let data = building.data();
        if data.upkeep <= free
            || (data.trade_installation
                && self.has_active_wonder(city.owner, Building::A_SMITHS_TRADING_CO))
            || Building::all().any(|wonder| {
                wonder.data().gain_on_continent == Some(building)
                    && self.has_active_wonder_on_continent(city.owner, wonder, city.x, city.y)
            })
        {
            0
        } else {
            data.upkeep
        }
    }
}

#[cfg(test)]
mod city_manager_tests;
#[cfg(test)]
mod specialist_tests;
#[cfg(test)]
mod upkeep_tests;
