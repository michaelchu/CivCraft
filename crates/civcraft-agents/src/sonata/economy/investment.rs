//! Incremental building capacity. Keep the ordinary military and emergency
//! budgets separate. Do not capitalize Wealth or assume future city growth.
use super::{
    Ledger, Memory, RESERVE_REFILL_TURNS, RESERVE_TURNS, RUSH_RESERVE_GOLD, SeatView,
    TREASURY_FLOOR, build_tax, research_commitment, split,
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
    /// Additional recurring gold for discretionary land orders, including
    /// all the other queues. None preserves undirected Sonata's policy.
    pub(crate) troop_room: Option<i32>,
}

impl Forecast {
    pub(crate) fn after(mut self, pending: i32) -> Self {
        self.floor -= pending;
        self.backed -= pending;
        self.troop_room = self.troop_room.map(|room| room - pending);
        self
    }
    pub(crate) fn permits_troops(self, total: i32) -> bool {
        self.troop_room.is_none_or(|room| total <= room)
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

/// Save room for one science step above the normal floor only if the
/// current advance actually finishes earlier. The research planner alone
/// can spend cash to reach a still higher rate.
fn research_margin(normal: i32, turns: Option<i32>, faster: Option<(i32, i32)>) -> i32 {
    faster
        .filter(|&(_, eta)| eta < turns.unwrap_or(i32::MAX))
        .map_or(normal, |(net, _)| normal.min(net))
}

/// Project the *new* reserve after all queued maintenance. Over the refill
/// horizon, (net - orders) must both restore today's reserve and cover
/// RESERVE_TURNS of the enlarged payroll. No windfall funds a permanent
/// commitment. Cash already excludes the current research pledge.
fn troop_room(net: i32, cash: i32, reserve: i32, upkeep: i32, finish: Option<(i32, i32)>) -> i32 {
    let horizon = RESERVE_REFILL_TURNS;
    let buffer = cash - RESERVE_TURNS * upkeep;
    let room = net
        .min((net * horizon + cash - reserve) / horizon)
        .min((net * horizon + buffer) / (horizon + RESERVE_TURNS));
    // If the current advance is already funded at a faster rate, cover
    // only the extra deficit until it finishes, without reusing its cash.
    let Some((income, turns)) = finish.filter(|&(_, t)| t > 0 && cash >= reserve) else {
        return room.max(0);
    };
    let surplus = income.max(0);
    let bridge = (surplus + (cash - reserve) / turns)
        .min((surplus * turns + buffer) / (turns + RESERVE_TURNS));
    room.min(surplus.max(bridge)).max(0)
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
    };
    let net = |b| super::recurring(b, memory.director.enabled);
    let normal = project(tax);
    let floor = normal.map_or(0, |b| net(b) - refill);
    let backed = if view.government() == Government::ANARCHY || normal.is_none() {
        0
    } else {
        project(tax + 10)
            .map_or(floor, |b| net(b) - refill)
            .max(floor)
    };
    let troop_room = memory.director.enabled.then(|| {
        let Some(base) = normal.filter(|_| view.government() != Government::ANARCHY) else {
            return 0;
        };
        let turns = |b: BudgetForecast| view.research_turns_left(view.researching(), b.science);
        let eta = turns(base);
        let faster = if eta == Some(1) || tax < 10 {
            None
        } else {
            project(tax - 10).and_then(|b| Some((net(b), turns(b)?)))
        };
        let margin = research_margin(net(base), eta, faster);
        let upkeep = current.unit_upkeep + current.building_upkeep + (-current.deal_gold).max(0);
        let finish = turns(current).map(|t| (net(current), t.min(policy.deficit_cover_turns)));
        troop_room(margin, cash, reserve, upkeep, finish)
    });
    Forecast {
        current,
        reserve,
        cash,
        floor,
        backed,
        tax,
        refill,
        bridge: (cash - reserve).max(0) / policy.deficit_cover_turns,
        troop_room,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_faster_advance_has_an_opportunity_cost_but_a_slider_tie_does_not() {
        // Moving one step from +24 to -16 is useful at 11 -> 9 turns.
        // At a four-turn minimum it simply wastes the same gold.
        assert_eq!(research_margin(24, Some(11), Some((-16, 9))), -16);
        assert_eq!(research_margin(24, Some(4), Some((-16, 4))), 24);
        assert_eq!(research_margin(24, None, None), 24);
        assert_eq!(research_margin(24, Some(7), Some((5, 6))), 5);
    }

    #[test]
    fn discretionary_orders_share_rollover_and_funded_research() {
        // Existing upkeep is 10. Each new gold also needs another 10
        // in reserve. With no banked surplus the next 4 gold carry two.
        let room = |cash, finish| troop_room(4, cash, 100, 10, finish);
        assert_eq!(room(100, None), 2);
        assert_eq!(room(140, None), 4);
        // Cash is already net of the current research deficit. An extra
        // 2/turn through the next 10 turns consumes the entire buffer.
        assert_eq!(room(140, Some((0, 10))), 2);
        assert_eq!(room(140, Some((4, 10))), 4);
        assert_eq!(room(60, None), 0);
        assert_eq!(troop_room(-16, 1000, 100, 10, None), 0);
        let f = Forecast {
            troop_room: Some(2),
            ..Default::default()
        };
        assert!(f.permits_troops(2));
        assert!(!f.permits_troops(3));
        assert!(!f.after(1).permits_troops(2));
        assert!(Forecast::default().permits_troops(3));
    }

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
