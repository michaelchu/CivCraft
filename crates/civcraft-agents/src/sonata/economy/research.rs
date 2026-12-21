//! Reprice the current advance after disorder and specialists have settled.
//! The ordinary budget is always an option. Only pay for an earlier finish.
use super::{
    Actor, BudgetForecast, Command, Government, Memory, RESERVE_TURNS, RUSH_RESERVE_GOLD, SeatView,
    TREASURY_FLOOR, split, strategy,
};

#[derive(Clone, Copy, Debug)]
struct OptionAtRate {
    tax: i32,
    turns: i32,
    net: i32,
    recurring: i32,
}

impl OptionAtRate {
    fn forecast(view: &SeatView<'_>, tax: i32, budget: BudgetForecast, directed: bool) -> Self {
        Self {
            tax,
            turns: view
                .research_turns_left(view.researching(), budget.science)
                .unwrap_or(i32::MAX),
            net: budget.net_gold(),
            recurring: super::recurring(budget, directed),
        }
    }

    // Wealth can disappear with the next production decision. Reassess
    // daily, and never promise the same cash to a second use.
    fn commitment(self, horizon: i32) -> i32 {
        if self.turns == i32::MAX {
            return 0;
        }
        self.recurring
            .saturating_neg()
            .max(0)
            .saturating_mul(self.turns.min(horizon))
    }
}

fn choose(
    normal: OptionAtRate,
    candidates: impl Iterator<Item = OptionAtRate>,
    available: i32,
    horizon: i32,
    emergency: bool,
) -> OptionAtRate {
    candidates
        .filter(|p| {
            if p.turns == normal.turns {
                // Equal projected times can conceal a loss of progress if the
                // economy changes. Bank spare gold only on the finishing turn.
                return p.turns == 1 && p.net > normal.net;
            }
            p.turns < normal.turns && !emergency && p.commitment(horizon) <= available
        })
        .fold(normal, |best, p| {
            if (p.turns, -p.net) < (best.turns, -best.net) {
                p
            } else {
                best
            }
        })
}

pub(super) fn fund(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let view = actor.view();
    let tech = view.researching();
    if view.government() == Government::ANARCHY
        || !tech.is_researchable_advance()
        || view.knows_advance(tech)
    {
        return;
    }
    let [_, tax, luxury] = view.rates();
    let Some(current) = view.budget_at_rates(view.rates()) else {
        return;
    };
    let director = &memory.director;
    let normal = OptionAtRate::forecast(&view, tax, current, director.enabled);
    let policy = memory.profile.economy;
    let horizon = policy.deficit_cover_turns;
    let reserve = (RUSH_RESERVE_GOLD + TREASURY_FLOOR)
        .max(strategy::revolution_fund(&view, memory))
        .max(RESERVE_TURNS * (current.building_upkeep + current.unit_upkeep));
    let reserve = if director.enabled {
        reserve.max(director.reserve.saturating_sub(normal.commitment(horizon)))
    } else {
        reserve
    };
    let emergency = (strategy::at_war(&view) && !memory.home_guard.is_empty())
        || (director.enabled && director.crisis);
    let candidates = (0..=100 - luxury).step_by(10).filter_map(|t| {
        if t == tax || (t > tax && normal.turns != 1) {
            return None;
        }
        let rates = split(luxury, t, view.max_rate())?;
        let budget = view.budget_at_rates(rates.as_array())?;
        (budget.disordered_cities <= current.disordered_cities)
            .then(|| OptionAtRate::forecast(&view, t, budget, director.enabled))
    });
    let best = choose(
        normal,
        candidates,
        view.treasury() - reserve,
        horizon,
        emergency,
    );
    if best.tax != tax
        && let Some(rates) = split(luxury, best.tax, view.max_rate())
        && actor.apply(Command::set_rates(rates))
    {
        actor.turn.trace(
            "research_budget",
            &format!(
                "tech={} tax={tax}/{} eta={}/{} net={}/{} reserve={reserve} commitment={}",
                tech.0,
                best.tax,
                if normal.turns == i32::MAX {
                    0
                } else {
                    normal.turns
                },
                best.turns,
                normal.net,
                best.net,
                best.commitment(horizon)
            ),
        );
    }
}

/// Cash already needed beyond normal income, bounded by the budget horizon.
/// Callers separately protect emergency cash and the revolution fund.
pub(crate) fn committed(view: &SeatView<'_>, memory: &Memory) -> i32 {
    if view.government() == Government::ANARCHY || !view.researching().is_researchable_advance() {
        return 0;
    }
    view.budget_at_rates(view.rates()).map_or(0, |budget| {
        OptionAtRate::forecast(view, view.rates()[1], budget, memory.director.enabled)
            .commitment(memory.profile.economy.deficit_cover_turns)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn option(tax: i32, turns: i32, net: i32) -> OptionAtRate {
        OptionAtRate {
            tax,
            turns,
            net,
            recurring: net,
        }
    }
    #[test]
    fn accelerate_only_with_a_funded_finish_and_no_emergency() {
        let base = option(50, 7, 4);
        let faster = option(40, 5, -2);
        let best = option(30, 5, -5);
        let pick =
            |cash, emergency| choose(base, [best, faster].into_iter(), cash, 20, emergency).tax;
        assert_eq!(pick(30, false), 40);
        assert_eq!(pick(10, false), 40);
        assert_eq!(pick(9, false), 50);
        assert_eq!(pick(30, true), 50);
    }
    #[test]
    fn final_turn_banks_unused_science_without_delaying_an_advance() {
        let base = option(30, 1, 2);
        assert_eq!(
            choose(
                base,
                [option(40, 1, 5), option(50, 2, 10)].into_iter(),
                -20,
                20,
                true
            )
            .tax,
            40
        );
        let temporary = OptionAtRate {
            recurring: -5,
            ..option(20, 4, 1)
        };
        assert_eq!(temporary.commitment(20), 20);
        assert_eq!(temporary.commitment(2), 10);
        assert_eq!(
            choose(option(30, 8, 1), [temporary].into_iter(), 19, 20, false).tax,
            30
        );
    }
}
