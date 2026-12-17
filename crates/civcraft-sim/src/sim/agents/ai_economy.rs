//! How a computer nation sets its rates, as Civ III does (`0x446ac0`), and
//! the unit it gives up when its units cost more than it earns (`0x447fad`).

use crate::sim::economy::EconomicRates;
use crate::sim::research::MIN_RESEARCH_TURNS;
use crate::sim::{Building, Government, Simulation, Tech, TradeShare, trace};
use serde::Serialize;
mod funding;
mod outdated;
#[cfg(test)]
mod tests;

use TradeShare::{Lux, Science, Tax};

/// One notch of a rate.
const STEP: i32 = 10;
/// The share every nation keeps for science, by how many enemies it has or
/// plans a war on: none, one, or more.
const SCIENCE_FLOORS: [i32; 3] = [40, 30, 20];
/// Gold a nation keeps for each of its cities before it spends freely.
const RESERVE_PER_CITY: i32 = 32;
/// Gold a Wall Street needs to earn its full interest.
const INTEREST_RESERVE: i32 = 1000;
const HIGHEST_LUXURY: i32 = 40;
/// How often a nation losing gold gives up a unit while it can still pay.
const DISBAND_EVERY: i32 = 4;

/// What the choice depends on besides the rates themselves.
struct Situation {
    cap: i32,
    science_floor: i32,
    reserve: i32,
    treasury: i32,
    /// Units, buildings and tribute cost nothing at all.
    nothing_to_pay: bool,
    everything_known: bool,
    luxury_target: i32,
}

/// What a set of rates would bring in a turn.
struct Outlook {
    income: i32,
    slow_research: bool,
}

/// The rates after one turn's thought, starting from the present ones.
fn choose_rates(
    mut rates: [i32; 3],
    situation: &Situation,
    outlook: impl Fn([i32; 3]) -> Outlook,
) -> [i32; 3] {
    let cap = situation.cap;
    let shift = |rates: &mut [i32; 3], from: TradeShare, to: TradeShare| {
        rates[from] -= STEP;
        rates[to] += STEP;
    };
    // Gold is spent on this share. With every advance known it is luxury.
    let spent = if situation.everything_known {
        rates[Science] = STEP;
        Lux
    } else {
        while rates[Science] < situation.science_floor.min(cap) {
            let source = if rates[Lux] > 0 { Lux } else { Tax };
            if rates[source] <= 0 {
                break;
            }
            shift(&mut rates, source, Science);
        }
        Science
    };

    let rich = |income: i32| {
        situation.treasury > situation.reserve && income.saturating_add(situation.treasury) > 0
    };
    let now = outlook(rates);
    if situation.nothing_to_pay {
        while rates[Tax] > 0 && rates[spent] < cap {
            shift(&mut rates, Tax, spent);
        }
    } else if rich(now.income) {
        if now.income > 0
            && rates[Tax] > 0
            && rates[spent] < cap
            && (spent == Lux || now.slow_research)
        {
            shift(&mut rates, Tax, spent);
        }
    } else {
        let least = if spent == Science {
            situation.science_floor
        } else {
            0
        };
        while rates[spent] > least && rates[Tax] < cap && outlook(rates).income < 0 {
            shift(&mut rates, spent, Tax);
        }
    }

    if spent == Science {
        let target = situation.luxury_target;
        if rates[Lux] > target {
            if rates[Science] < cap {
                shift(&mut rates, Lux, Science);
            } else if rates[Tax] < cap {
                shift(&mut rates, Lux, Tax);
            }
        } else if rates[Lux] < target.min(cap) {
            if situation.treasury > situation.reserve && outlook(rates).income > 0 {
                if rates[Tax] > 0 {
                    shift(&mut rates, Tax, Lux);
                }
            } else if rates[Science] > target && rates[Science] > situation.science_floor {
                shift(&mut rates, Science, Lux);
            }
        }
    }
    settle(rates, cap)
}

/// Cuts every rate to the government's limit and gives what is left over to
/// gold, then science, then luxury (`0x56c410`). The notch of science that a
/// nation with nothing left to learn keeps comes out of its gold.
fn settle(rates: [i32; 3], cap: i32) -> [i32; 3] {
    let mut rates = rates.map(|rate| rate.min(cap));
    for share in [Tax, Lux] {
        let excess = rates.iter().sum::<i32>() - 100;
        rates[share] -= excess.clamp(0, rates[share]);
    }
    for share in [Tax, Science, Lux] {
        let missing = 100 - rates.iter().sum::<i32>();
        rates[share] += missing.clamp(0, cap - rates[share]);
    }
    rates
}

/// Luxury the war weariness `points` about one enemy ask for, by how tired
/// its government's citizens get of war.
fn luxury_for(points: i32, class: i32) -> i32 {
    let notches = match points {
        ..=30 => 0,
        31..=60 => class - 1,
        61..=120 => class,
        _ => class + 1,
    };
    if class > 0 { notches * STEP } else { 0 }
}

#[derive(Serialize)]
struct FundingDecision {
    owner: usize,
    previous_rates: [i32; 3],
    rates: [i32; 3],
    gold: i32,
    reserve: i32,
    science_floor: i32,
    luxury_target: i32,
    projected_income: i32,
    science: i32,
}
impl trace::Payload for FundingDecision {
    const KIND: &'static str = "economy.funding_decision";
}

impl Simulation {
    /// Sets the rates of a computer nation for this turn's commerce.
    pub(in crate::sim) fn manage_ai_taxes(&mut self, owner: usize) {
        // All our commerce is luxury during a revolution, whatever the rates.
        if self.players[owner].government == Government::during_revolution() {
            return;
        }
        let situation = self.rate_situation(owner);
        let previous_rates = self.players[owner].rates;
        let rates = choose_rates(previous_rates, &situation, |rates| {
            let (income, science) = self.ai_projected_budget_at_rates(owner, rates);
            Outlook {
                income,
                slow_research: self.research_is_slow(owner, science),
            }
        });
        let (projected_income, science) = self.ai_projected_budget_at_rates(owner, rates);
        self.apply_funded_rates(
            owner,
            EconomicRates::from_array(rates).expect("the rates always fill the whole budget"),
        );
        let gold = self.players[owner].gold;
        self.trace.emit(
            self.turn,
            || vec![trace::Entity::Civilization(owner)],
            || FundingDecision {
                owner,
                previous_rates,
                rates,
                gold,
                reserve: situation.reserve,
                science_floor: situation.science_floor,
                luxury_target: situation.luxury_target,
                projected_income,
                science,
            },
        );
    }

    fn rate_situation(&self, owner: usize) -> Situation {
        let player = &self.players[owner];
        let class = player.government.war_weariness();
        let luxury: i32 = self
            .war_points(owner)
            .map(|points| luxury_for(points, class))
            .sum();
        let cities = self.cities_owned_by(owner).count() as i32;
        let interest = if self.has_wall_street(owner) {
            INTEREST_RESERVE
        } else {
            0
        };
        Situation {
            cap: player.government.max_rate(),
            science_floor: SCIENCE_FLOORS[self.enemies_and_targets(owner).min(2)],
            reserve: RESERVE_PER_CITY * cities + interest,
            treasury: player.gold,
            nothing_to_pay: self.national_unit_gold(owner)
                + self.national_building_upkeep(owner)
                + self.diplomacy.gold_promised(owner)
                == 0,
            everything_known: player.researching == Tech::FUTURE,
            luxury_target: luxury.min(HIGHEST_LUXURY),
        }
    }

    /// Nations `owner` is at war with or plans a war on (`0x50ab90`).
    fn enemies_and_targets(&self, owner: usize) -> usize {
        (0..self.civilization_count)
            .filter(|&other| self.treats_as_enemy(owner, other))
            .count()
    }

    /// Whether the whole price of the advance under way takes longer than the
    /// fewest turns any advance takes. What is already paid does not count.
    fn research_is_slow(&self, owner: usize, science: i32) -> bool {
        let cost = self.target_cost(owner, self.players[owner].researching);
        science <= 0 || cost > MIN_RESEARCH_TURNS.saturating_mul(science)
    }

    fn has_wall_street(&self, owner: usize) -> bool {
        self.cities_owned_by(owner)
            .any(|city| city.has_building(Building::WALL_STREET))
    }

    /// Gives up the unit the nation would miss least when its units cost more
    /// than it can support, it is at peace, and saving on science would not
    /// help. Every fourth turn, or at once if the treasury would run out.
    pub(in crate::sim) fn disband_costly_unit(&mut self, owner: usize) {
        let player = &self.players[owner];
        let (income, science) = self.ai_projected_budget_at_rates(owner, player.rates);
        let due = -income > player.gold || self.turn % DISBAND_EVERY == 0;
        if income >= 0
            || !due
            || player.researching == Tech::FUTURE
            || player.rates[Tax] <= player.rates[Science]
            || !self.research_is_slow(owner, science)
            || self.enemies_and_targets(owner) > 0
            || !self.unit_support_is_used_up(owner)
        {
            return;
        }
        if let Some(id) = self.most_expendable_unit(owner) {
            let unit = self.unit_by_id(id).expect("the chosen unit exists");
            let city = self
                .city_at(unit.x, unit.y)
                .filter(|city| city.owner == owner)
                .map(|city| city.id);
            self.disband_unit(id, city);
        }
    }

    fn unit_support_is_used_up(&self, owner: usize) -> bool {
        let supported = self
            .units
            .iter()
            .filter(|unit| unit.owner == owner && unit.uses_support())
            .count() as i64;
        self.free_unit_support(owner, self.players[owner].government)
            .is_some_and(|free| supported >= free)
    }
}
