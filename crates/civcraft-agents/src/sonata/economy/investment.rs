//! Incremental building capacity. Keep the ordinary military and emergency
//! budgets separate. Do not capitalize Wealth or assume future city growth.
use super::{
    Ledger, Memory, RESERVE_TURNS, RUSH_RESERVE_GOLD, SeatView, TREASURY_FLOOR, build_tax,
    research_commitment, split,
};
use civcraft_sim::agent_api::{BudgetForecast, Government};

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Forecast {
    pub(crate) current: BudgetForecast,
    pub(crate) reserve: i32,
    pub(crate) cash: i32,
    pub(crate) floor: i32,
    pub(crate) backed: i32,
    pub(crate) tax: i32,
    pub(crate) refill: i32,
    pub(crate) bridge: i32,
}

impl Forecast {
    pub(crate) fn after(mut self, pending: i32) -> Self {
        self.floor -= pending;
        self.backed -= pending;
        self
    }
    pub(crate) fn condition(self) -> &'static str {
        if self.cash < self.reserve && self.backed < 0 {
            "crisis"
        } else if self.floor <= 0 || self.cash < self.reserve {
            "constrained"
        } else if self.floor >= 3 && self.cash >= self.reserve.saturating_mul(2) {
            "prosperous"
        } else {
            "stable"
        }
    }
    // Only bridge a shortfall for an investment whose weighted yield after
    // maintenance covers at least another upkeep equivalent. The emergency
    // tax split must sustain it and cash must carry the normal split.
    pub(crate) fn permits(self, price: i32, net_value: f64) -> bool {
        self.cash >= self.reserve
            && self.backed >= price
            && self.floor + self.bridge >= price
            && net_value >= f64::from(price)
    }
}

pub(crate) fn forecast(view: &SeatView<'_>, memory: &Memory) -> Forecast {
    let policy = &memory.profile.economy;
    let rates = view.rates();
    let current = view.budget_at_rates(rates).unwrap_or_default();
    let ledger = Ledger::for_seat(view, memory);
    let earmarked = research_commitment(view, memory);
    let cash = view.treasury().saturating_sub(earmarked);
    // Cash already excludes the current research order. The common
    // reserve includes it, so protect only the remaining balance here.
    let shared = if memory.director.enabled {
        memory.director.reserve.saturating_sub(earmarked)
    } else {
        0
    };
    let reserve = (RESERVE_TURNS * (current.building_upkeep + current.unit_upkeep))
        .max(shared)
        .max(ledger.fund)
        .max(TREASURY_FLOOR + RUSH_RESERVE_GOLD);
    let refill = ledger
        .reserve_need(cash, memory.economy.gold_residual)
        .max(0);
    let tax = build_tax(policy, rates[2], view.max_rate());
    let project = |tax| {
        split(rates[2], tax, view.max_rate())
            .and_then(|r| view.budget_at_rates(r.as_array()))
            .filter(|b| b.disordered_cities <= current.disordered_cities)
            .map(|b| super::recurring(b, memory.director.enabled) - refill)
    };
    let normal = project(tax);
    let floor = normal.unwrap_or(0);
    let backed = if view.government() == Government::ANARCHY || normal.is_none() {
        0
    } else {
        project(tax + 10).unwrap_or(floor).max(floor)
    };
    Forecast {
        current,
        reserve,
        cash,
        floor,
        backed,
        tax,
        refill,
        bridge: (cash - reserve).max(0) / policy.deficit_cover_turns,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn investment_needs_cash_and_recurring_cover() {
        let f = Forecast {
            cash: 150,
            reserve: 100,
            floor: -1,
            backed: 4,
            bridge: 2,
            ..Default::default()
        };
        assert!(f.permits(1, 2.0));
        assert!(!f.permits(2, 4.0));
        assert!(!f.permits(1, 0.5));
        assert!(!f.after(1).permits(1, 2.0));
        assert!(!Forecast { cash: 99, ..f }.permits(1, 2.0));
        assert!(!Forecast { backed: 0, ..f }.permits(1, 2.0));
    }

    #[test]
    fn wealth_and_positive_treaty_flows_are_not_permanent_income() {
        let budget = BudgetForecast {
            city_gold: 9,
            coinage: 6,
            deal_gold: 4,
            unit_upkeep: 5,
            building_upkeep: 3,
            ..BudgetForecast::default()
        };
        assert_eq!(super::super::recurring(budget, false), 5);
        assert_eq!(super::super::recurring(budget, true), 1);
        let paying = BudgetForecast {
            deal_gold: -4,
            ..budget
        };
        assert_eq!(super::super::recurring(paying, true), -3);
    }
}
