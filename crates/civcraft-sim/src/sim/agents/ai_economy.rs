//! Implements ai economy behavior within the sim subsystem.

#[cfg(test)]
use crate::sim::{Building, Terrain, UnitKind};
use crate::sim::{Government, Simulation, Tech, TradeShare, trace};
mod funding;

// dai/default/daihand.c:dai_manage_taxes, Normal/Civ2Civ3 configuration.
const RESERVE_TURNS: i32 = 10;
const RAPTURE_DELAY: i32 = 1;
const DELTA_TAX_PERCENT: i32 = 50;

struct TaxBudget {
    maxrate: i32,
    saved: [i32; 3],
    trade: i32,
    expenses: i32,
    income: i32,
    gold: i32,
    gold_reserve: i32,
    wants_science: bool,
    war_footing: bool,
}

struct TaxDecision {
    rates: [i32; 3],
    #[cfg(test)]
    delta_tax: i32,
    #[cfg(test)]
    tax_minimum: i32,
    #[cfg(test)]
    tax_balance: Option<i32>,
}

fn remaining(rates: [i32; 3]) -> i32 {
    (100 - rates.iter().sum::<i32>()).max(0)
}

fn allocate_remaining(rates: &mut [i32; 3], maxrate: i32, order: [TradeShare; 3]) {
    for share in order {
        rates[share] = maxrate.min(rates[share] + remaining(*rates));
    }
}

fn native_tax_decision(budget: TaxBudget) -> TaxDecision {
    use TradeShare::{Lux, Science, Tax};
    let maxrate = budget.maxrate.clamp(34, 100);
    // Civ2Civ3 has no Rapture_Grow effect, so the CM celebration branch
    // never runs and adv->celebrate remains FALSE. The native prospective
    // celebration reserve still applies, even though that branch is skipped.
    let reserve_turns = RESERVE_TURNS + (RAPTURE_DELAY + 1) * 3;
    let mut result = Simulation::distribute_trade(budget.trade, budget.saved);
    let delta_tax = result[Tax] - budget.expenses - budget.income;
    let mut tax_minimum = None;
    let mut tax_balance = None;
    let mut rates = [maxrate, (100 - maxrate * 2).max(0), 0];
    rates[Lux] = 100 - rates[Science] - rates[Tax];
    while rates[Tax] <= maxrate && rates[Science] >= 0 && rates[Lux] >= 0 {
        result = Simulation::distribute_trade(budget.trade, rates);
        let balance = result[Tax] - budget.expenses - delta_tax * DELTA_TAX_PERCENT / 100;
        let minimum = -(budget.gold / reserve_turns);
        if tax_minimum.is_none() && balance > minimum {
            tax_minimum = Some(rates[Tax]);
        }
        if budget.expenses == 0 || balance > 0 {
            if budget.gold < budget.gold_reserve && rates[Tax] < maxrate {
                rates[Tax] += 10;
                if rates[Lux] > 0 {
                    rates[Lux] -= 10;
                } else {
                    rates[Science] -= 10;
                }
            }
            tax_balance = Some(rates[Tax]);
            break;
        }
        rates[Tax] += 10;
        if rates[Lux] > 0 {
            rates[Lux] -= 10;
        } else {
            rates[Science] -= 10;
        }
    }
    let tax_minimum = tax_minimum.unwrap_or(maxrate);

    // Without technology upkeep (Civ III), the native science loop accepts
    // its first, lowest rate at once, and that rate always fits beside the
    // tax balance, so neither of its fallbacks can run.
    let science = (100 - maxrate * 2).max(0);
    rates = [0; 3];
    rates[Science] = science;
    rates[Tax] = tax_balance.unwrap_or(maxrate);
    let order = if !budget.wants_science {
        [Tax, Lux, Science]
    } else if budget.war_footing {
        [Tax, Science, Lux]
    } else {
        [Science, Tax, Lux]
    };
    allocate_remaining(&mut rates, maxrate, order);
    debug_assert_eq!(rates.iter().sum::<i32>(), 100);
    debug_assert!(rates.iter().all(|&rate| (0..=maxrate).contains(&rate)));
    let _ = tax_minimum; // Used only by the unreachable Rapture_Grow branch.
    TaxDecision {
        rates,
        #[cfg(test)]
        delta_tax,
        #[cfg(test)]
        tax_minimum,
        #[cfg(test)]
        tax_balance,
    }
}

impl Simulation {
    pub(in crate::sim) fn manage_ai_taxes(&mut self, owner: usize) {
        // Fixed Civ2Civ3 allows changing taxes. Anarchy leaves saved rates
        // alone; production itself distributes all trade to luxury there.
        if self.players[owner].government == Government::during_revolution() {
            return;
        }
        let (mut trade, mut expenses, mut income) = (0, 0, 0);
        for city in self.cities_owned_by(owner) {
            let forecast = self.city_forecast(city);
            trade += forecast.trade;
            // GOLD_UPKEEP_MIXED: city usage pays buildings, national usage
            // adds unit gold; city usage+surplus is actual gross gold income.
            expenses += forecast.building_upkeep + forecast.support.gold;
            income += forecast.gold;
        }
        let strategy = self.strategic_priorities(owner);
        let player = &self.players[owner];
        let military = self.ai_military_funding_need(owner, strategy.preparing);
        let decision = native_tax_decision(TaxBudget {
            // AI_LEVEL_NORMAL explicitly sets H_RATES in ai/difficulty.c.
            maxrate: player.government.max_rate(),
            saved: player.rates,
            trade,
            expenses,
            income,
            gold: player.gold,
            gold_reserve: strategy.gold_reserve,
            // No Tech_Parasite effects exist in Civ2Civ3; Future is the
            // only supported adv_wants_science=false condition.
            wants_science: player.researching != Tech::FUTURE,
            // Funding needs are bounded below using real forecasts. A war or
            // a funded preparation does not maximize discretionary taxation.
            war_footing: false,
        });
        let funding = self.ai_funding_decision(owner, decision.rates, &strategy, military);
        let rates = crate::sim::economy::EconomicRates::from_array(funding.rates)
            .expect("funding policy produces a complete ten-percent split");
        self.apply_funded_rates(owner, rates);
        self.trace.emit(
            self.turn,
            || vec![trace::Entity::Civilization(owner)],
            || funding,
        );
    }
}

impl Simulation {}

impl Simulation {
    #[cfg(test)]
    fn tax_phase_fixture(&mut self, size: i32, warriors: i32, rates: [i32; 3], gold: i32) {
        self.units.clear();
        self.cities.clear();
        self.diplomacy.relations.clear();
        self.ai.memory.government_cache.clear();
        self.ai.memory.war_plans.clear();
        self.ai.memory.purchase_reserve.clear();
        self.ai.memory.guard_targets.clear();
        self.ai.memory.unit_guards.clear();
        self.goto_orders.cancel_all();
        self.city_records.clear_rapture();
        self.players[1].government = Government::DESPOTISM;
        self.players[1].known = vec![Tech::BRONZE_WORKING];
        self.players[1].researching = Tech::WARRIOR_CODE;
        self.players[1].rates = rates;
        self.players[1].gold = gold;
        self.players[1].research = 0;
        self.players[1].last_science = 0;
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Sea;
            tile.resource = None;
            tile.owner = None;
            tile.river = false;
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
        // A fully occupied island removes expansion bids without changing
        // city or military wants. Its workable radius still has ample land.
        for (_, _, x, y) in self.map_city_radius_at(12, 24) {
            let tile = self.tile_mut(x, y);
            tile.terrain = Terrain::Grassland;
            tile.river = true;
        }
        self.create_city(1, 12, 24);
        let home = self.cities[0].id;
        self.cities[0].size = size;
        self.cities[0].food = 10;
        self.cities[0].buildings.push(Building::BARRACKS);
        for _ in 0..warriors {
            let id = self.spawn_unit(1, UnitKind::Warrior, 12, 24);
            let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
            unit.home_city = Some(home);
            unit.home_order = id.get();
        }
        let charge = self.spawn_unit(1, UnitKind::Catapult, 12, 24);
        self.request_ai_guard(charge);
        self.reconcile_city_workers();
    }
}

#[cfg(test)]
mod tests;
