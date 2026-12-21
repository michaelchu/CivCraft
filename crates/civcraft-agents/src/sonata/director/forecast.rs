//! Short-horizon commitments at today's rates and sustainable support at
//! the science floor. No interest, hypothetical conquests or unseen yields.
use super::Director;
use crate::sonata::{
    constants::{RECOVER_DISORDER_TURNS, RESERVE_REFILL_TURNS, RESERVE_TURNS, REVIEW_TURNS},
    economy,
    geometry::Grid,
    memory::Memory,
    plans, strategy,
};
use civcraft_sim::agent_api::{BudgetForecast, OwnCity, Pact, SeatView, Terrain};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Sample {
    turn: u32,
    towns: u16,
    population: u32,
    beakers: i32,
    troops: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct History {
    anchor: Option<Sample>,
    previous: Option<Sample>,
    frontier: bool,
}

impl History {
    pub(super) fn started(self) -> bool {
        self.anchor.is_some()
    }

    pub(super) fn observe(&mut self, turn: u32, o: &Outlook) {
        self.frontier = o.frontier;
        if self
            .anchor
            .is_none_or(|s| turn.saturating_sub(s.turn) >= REVIEW_TURNS)
        {
            self.previous = self.anchor.replace(o.sample);
        }
    }
}

#[derive(Default)]
pub(super) struct Money {
    pub(super) reserve: i32,
    pub(super) room: i32,
    pub(super) net: i32,
    pub(super) gold10: i32,
    pub(super) beakers: i32,
    pub(super) insolvent: bool,
    pub(super) tight: bool,
}

fn finances(
    now: BudgetForecast,
    floor: Option<BudgetForecast>,
    treasury: i32,
    earmarked: i32,
    revolt: i32,
) -> Money {
    let upkeep = now.unit_upkeep + now.building_upkeep + (-now.deal_gold).max(0);
    // The shared operating reserve covers current liabilities. The
    // investment and purchase planners separately protect emergency cash
    // on one-off purchases without blocking a free support slot.
    let buffer = (RESERVE_TURNS * upkeep).max(revolt);
    let reserve = buffer.saturating_add(earmarked);
    let shortfall = reserve.saturating_sub(treasury).max(0);
    let refill = shortfall.saturating_add(RESERVE_REFILL_TURNS - 1) / RESERVE_REFILL_TURNS;
    let net = economy::recurring(now, true);
    let margin = floor.map_or(0, |b| economy::recurring(b, true));
    let room = (margin - refill).max(0);
    // A deliberate research sprint is allowed to run a covered deficit.
    // Trouble means even the near-term bill is at risk after repricing.
    let insolvent = treasury < 0
        || (now.net_gold() < 0
            && treasury.saturating_add(3 * now.net_gold()) < 0
            && floor.is_none_or(|f| f.net_gold() < 0));
    Money {
        reserve,
        room,
        net,
        gold10: treasury.saturating_add(10 * net),
        beakers: now.science,
        insolvent,
        tight: margin < 0 || (room == 0 && shortfall > 0),
    }
}

#[derive(Default)]
pub(super) struct Outlook {
    pub(super) money: Money,
    pub(super) age: u32,
    pub(super) left: u32,
    pub(super) cities: usize,
    pub(super) ports: usize,
    pub(super) rivers: usize,
    pub(super) contacts: usize,
    pub(super) frontier: bool,
    pub(super) war: bool,
    pub(super) lost_city: bool,
    pub(super) uncovered: bool,
    pub(super) disorder: bool,
    pub(super) shrinking: bool,
    pub(super) stalled: bool,
    pub(super) behind: bool,
    pub(super) exposed: bool,
    pub(super) depleted: bool,
    pub(super) idle_army: bool,
    pub(super) sample: Sample,
}

impl Outlook {
    pub(super) fn read(view: &SeatView<'_>, memory: &Memory, cities: &[OwnCity]) -> Self {
        let age = view.turn();
        let history = memory.director.history;
        let grid = Grid::new(view);
        let mut ports = 0;
        let mut rivers = 0;
        let mut population = 0u32;
        for c in cities {
            let mut water = false;
            for (x, y) in grid.ring((c.x, c.y), 1) {
                if view.tile(x, y).is_some_and(|t| {
                    matches!(t.terrain, Terrain::Coast | Terrain::Sea | Terrain::Ocean)
                }) {
                    water = true;
                    break;
                }
            }
            ports += usize::from(water);
            rivers += usize::from(view.has_fresh_water(c.x, c.y));
            population += c.size.max(0) as u32;
        }
        let relations = view.relations();
        let war = relations.iter().any(|r| r.pact == Pact::War);
        let units = view.units();
        let troops = units
            .iter()
            .filter(|u| plans::is_land_military(u.kind) && u.kind.stats().defense > 0)
            .count();
        let rates = view.rates();
        let now = view.budget_at_rates(rates).unwrap_or_default();
        let floor = economy::floor_tax(&memory.profile.economy, rates[2], view.max_rate())
            .and_then(|tax| {
                if tax == rates[1] {
                    Some(now)
                } else {
                    view.budget_at_rates([100 - rates[2] - tax, tax, rates[2]])
                }
            });
        let money = finances(
            now,
            floor,
            view.treasury(),
            economy::research_commitment(view, memory),
            strategy::revolution_fund(view, memory),
        );
        let sample = Sample {
            turn: age,
            towns: cities.len() as u16,
            population,
            beakers: now.science,
            troops: troops as u32,
        };
        let then = history.previous;
        // Revisit the perimeter on a review rhythm and when a city changes
        // hands. Actual site selection still requires the complete site test.
        let frontier = if cities.is_empty() {
            true
        } else if !history.started()
            || age.is_multiple_of(REVIEW_TURNS)
            || memory.city_count != sample.towns
        {
            cities.iter().any(|c| {
                grid.ring((c.x, c.y), 4).into_iter().any(|(x, y)| {
                    view.tile(x, y)
                        .is_some_and(|tile| tile.owner.is_none() && !tile.terrain.is_water())
                })
            })
        } else {
            history.frontier
        };
        let active = memory.director.fronts.threatened_fronts();
        let depleted =
            then.is_some_and(|s| s.troops >= 4 && sample.troops * 4 < s.troops.saturating_mul(3));
        let shrinking = then.is_some_and(|s| population < s.population && sample.towns <= s.towns);
        let stalled = then.is_some_and(|s| sample.towns == s.towns && population <= s.population);
        let behind =
            then.is_some_and(|s| s.beakers >= 5 && now.science * 4 < s.beakers.saturating_mul(3));
        Self {
            money,
            age,
            left: view.turn_limit().saturating_sub(age),
            cities: cities.len(),
            ports,
            rivers,
            contacts: relations.len(),
            frontier,
            war,
            lost_city: memory.city_lost || sample.towns < memory.city_count,
            uncovered: troops < cities.len() + usize::from(active) || (depleted && active > 0),
            disorder: memory.economy.disorder_turns >= RECOVER_DISORDER_TURNS,
            shrinking,
            stalled,
            behind,
            exposed: active > 0,
            idle_army: !war && troops > 3 * cities.len().max(2),
            depleted,
            sample,
        }
    }

    pub(super) fn reason(&self, d: &Director) -> &'static str {
        if self.lost_city {
            "city_loss"
        } else if self.money.insolvent {
            "cash_crisis"
        } else if self.exposed {
            "incursion"
        } else if d.recovering {
            "rebuild"
        } else if d.rival.is_some() {
            "rival_race"
        } else if d.fronts.lost_at_sea() {
            "naval_loss"
        } else if self.money.tight {
            "low_income"
        } else if self.depleted {
            "attrition"
        } else if self.war {
            "war"
        } else if d.window >= 60 {
            "unique_available"
        } else if self.frontier {
            "open_land"
        } else if self.stalled {
            "stagnation"
        } else {
            "development"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payments_and_wealth_cannot_finance_permanent_expansion() {
        let now = BudgetForecast {
            city_gold: 4,
            building_upkeep: 2,
            coinage: 9,
            deal_gold: 5,
            ..Default::default()
        };
        let m = finances(now, Some(now), 40, 0, 0);
        assert_eq!((m.room, m.net, m.gold10), (2, 2, 60));
        let m = finances(now, Some(now), 5, 10, 20);
        assert_eq!((m.room, m.reserve), (0, 30));
        assert_eq!(finances(now, None, 400, 0, 0).room, 0);
        let debt = BudgetForecast {
            deal_gold: -4,
            coinage: 0,
            ..now
        };
        assert!(finances(debt, Some(debt), 3, 0, 0).insolvent);
        assert!(!finances(debt, Some(now), 3, 0, 0).insolvent);
    }

    #[test]
    fn observations_do_not_move_the_baseline_on_every_turn() {
        let mut h = History::default();
        for turn in 1..=9 {
            let o = Outlook {
                sample: Sample {
                    turn,
                    ..Default::default()
                },
                ..Default::default()
            };
            h.observe(turn, &o);
        }
        assert_eq!(h.previous.unwrap().turn, 1);
        assert_eq!(h.anchor.unwrap().turn, 9);
    }
}
