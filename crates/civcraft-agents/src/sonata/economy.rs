//! E15, every turn: the luxury, tax and science rates, entertainers in
//! cities the luxury cannot calm, and a guard against forced upkeep losses;
//! with the gold forecast they need and E8's disorder trigger.
//!
//! The baseline forecasts gold here: each city's trade at the tax rate, raised by its
//! Marketplace, Bank and Stock Exchange, less the buildings' upkeep and the units' gold upkeep beyond the
//! government's free support. What that misses (free upkeep, rounding,
//! taxmen) is learnt from the treasury: each
//! turn the gap between the forecast and the real change is folded into a
//! residual kept in memory. The rounded policy changes only the tax split.
//! The engine policy uses the seat's own budget projection directly, without
//! applying the baseline model's learned correction a second time.

pub(super) mod investment;
mod research;
pub(super) mod work;
pub(crate) use research::committed as research_commitment;

use super::Actor;
use super::builds::{self, CityState, EmpireState, Genus};
use super::constants::{
    ANARCHY_SPARE_TURNS, ARRANGE_FOOD, ARRANGE_MARGIN, ARRANGE_MOVES, ARRANGE_STARVING_FOOD,
    ENTERTAINER_COST, GROW_FOOD_FLOOR, GUARD_MARGIN, MAX_DISBANDS_PER_TURN, MAX_SALES_PER_TURN,
    RESERVE_REFILL_TURNS, RESERVE_TURNS, RESIDUAL_LEARN, RUSH_RESERVE_GOLD, TAXMAN_GOLD,
    TREASURY_FLOOR, UNIT_CARRY_TURNS,
};
use super::geometry::{self, Grid};
use super::memory::{Memory, Role};
use super::profile::{Economy, Forecast};
use super::sites::tile_weights;
use super::strategy;
use civcraft_sim::agent_api::{
    BudgetForecast, Building, CityId, Command, EconomicRates, Government, OwnUnit, SeatView,
    UnitSupport,
};
use std::collections::BTreeSet;

/// `CityDetails::specialists` and `Command::Specialist` index of the
/// entertainer (`Specialist::ALL` order).
const ENTERTAINER: usize = 2;
/// The same index of the taxman.
const TAXMAN: usize = 1;

/// The seat's gold per turn as E15 forecasts it.
pub(crate) struct Ledger {
    /// Each city's trade and its tax bonus in percent.
    cities: Vec<(i32, i32)>,
    building_upkeep: i32,
    unit_upkeep: i32,
    anarchy: bool,
    /// Wave 14: gold the taxmen make in anarchy, which pays the units
    /// through it (no tax comes in).
    taxmen: i32,
    /// Gold to hold beyond the reserve: a planned revolution's anarchy.
    pub(crate) fund: i32,
}

impl Ledger {
    pub(crate) fn new(view: &SeatView<'_>) -> Self {
        let government = view.government();
        let mut cities = Vec::new();
        let mut taxmen = 0;
        let anarchy = government == Government::ANARCHY;
        for city in view.cities() {
            let Some(details) = view.city_details(city.id) else {
                continue;
            };
            if anarchy {
                taxmen += details.specialists[TAXMAN] * TAXMAN_GOLD;
            }
            let has = |building| details.buildings.contains(&building);
            let bonus: i32 = [
                Building::MARKETPLACE,
                Building::BANK,
                Building::STOCK_EXCHANGE,
            ]
            .into_iter()
            .filter(|&building| has(building))
            .map(|building| {
                civcraft_sim::agent_api::published_building_effects(building, Some(government))
                    .gold_bonus_pct
            })
            .sum();
            let trade = if details.mood.disorder {
                0
            } else {
                details.trade
            };
            cities.push((trade, bonus));
        }
        Self {
            cities,
            building_upkeep: view.building_gold_under(government),
            unit_upkeep: view.unit_gold_under(government),
            anarchy,
            taxmen,
            fund: 0,
        }
    }

    /// The ledger with the gold a wanted revolution needs saved.
    pub(crate) fn for_seat(view: &SeatView<'_>, memory: &Memory) -> Self {
        let mut ledger = Self::new(view);
        ledger.fund = strategy::revolution_fund(view, memory);
        ledger
    }

    /// Gold the cities make at `tax` percent.
    pub(crate) fn gold(&self, tax: i32) -> i32 {
        if self.anarchy {
            return 0;
        }
        self.cities
            .iter()
            .map(|&(trade, bonus)| trade * tax / 100 * (100 + bonus) / 100)
            .sum()
    }

    /// Gold paid each turn: buildings, units, and what the residual has
    /// learnt.
    pub(crate) fn upkeep(&self, residual: i32) -> i32 {
        (self.building_upkeep + self.unit_upkeep + residual).max(0)
    }

    /// The buildings' gold upkeep per turn (none in anarchy).
    pub(crate) fn building_upkeep(&self) -> i32 {
        self.building_upkeep
    }

    /// The upkeep under `government` instead.
    pub(crate) fn upkeep_under(
        &self,
        view: &SeatView<'_>,
        government: Government,
        residual: i32,
    ) -> i32 {
        (view.building_gold_under(government) + view.unit_gold_under(government) + residual).max(0)
    }

    pub(crate) fn net(&self, tax: i32, residual: i32) -> i32 {
        self.gold(tax) + self.taxmen - self.upkeep(residual)
    }

    /// Rate decision and following-turn prediction use the same model.
    fn projected_net(
        &self,
        view: &SeatView<'_>,
        model: Forecast,
        rates: [i32; 3],
        residual: i32,
    ) -> i32 {
        match model {
            Forecast::Engine => view
                .budget_at_rates(rates)
                .expect("legal or current rates")
                .net_gold(),
            Forecast::Rounded if !self.anarchy => self.rounded_gold(rates) - self.upkeep(residual),
            _ => self.net(rates[1], residual),
        }
    }

    fn rounded_gold(&self, rates: [i32; 3]) -> i32 {
        let rates = EconomicRates::from_array(rates).expect("valid economic rates");
        self.cities
            .iter()
            .map(|&(trade, bonus)| {
                let gold = rates.allocate(trade).expect("valid city trade").tax;
                gold * (100 + bonus) / 100
            })
            .sum()
    }

    /// E15's floor on the net: enough to hold `RESERVE_TURNS` of upkeep (or
    /// the revolution fund, if more), refilled over `RESERVE_REFILL_TURNS`
    /// (negative when the reserve is more than full).
    pub(crate) fn reserve_need(&self, treasury: i32, residual: i32) -> i32 {
        let short = (RESERVE_TURNS * self.upkeep(residual)).max(self.fund) - treasury;
        if short > 0 {
            (short + RESERVE_REFILL_TURNS - 1) / RESERVE_REFILL_TURNS
        } else {
            short / RESERVE_REFILL_TURNS
        }
    }
}

pub(crate) fn support(view: &SeatView<'_>) -> UnitSupport {
    view.unit_support_under(view.government())
}

/// Income that survives replacing Wealth. The Director also discounts
/// foreign receipts that may expire or stop during a declaration of war.
/// Our own net payments remain obligations under either policy.
pub(super) fn recurring(budget: BudgetForecast, directed: bool) -> i32 {
    budget.net_gold() - budget.coinage - if directed { budget.deal_gold.max(0) } else { 0 }
}

/// Total force affordable for precautionary garrisons. Urgent defenders
/// are chosen separately. None means support is unlimited.
pub(crate) fn unit_capacity(view: &SeatView<'_>, memory: &Memory) -> Option<i32> {
    let slots = support(view);
    let free = slots.free?;
    let cost = slots.price;
    if cost <= 0 {
        return None;
    }
    let spare = spare_gold(view, memory);
    let cash = (view.treasury() - research_commitment(view, memory) - RUSH_RESERVE_GOLD).max(0)
        / UNIT_CARRY_TURNS;
    if memory.profile.planning.government_budget {
        let exempt = view.units().len() as i32 - slots.eligible;
        // Spare is *after* paying for the current army. Convert it back
        // to a total budget before counting the slots that it supports.
        let paid = (slots.gold_with(0) + spare).max(cash) / cost;
        Some(exempt + free + paid)
    } else {
        Some(free + spare.max(cash) / cost)
    }
}

/// A split of the trade (science, tax, luxury) the government allows.
fn split(luxury: i32, tax: i32, max: i32) -> Option<EconomicRates> {
    EconomicRates::from_tax_and_luxury(tax, luxury).filter(|rates| rates.within_cap(max))
}

/// The highest tax with this luxury that leaves science at `SCIENCE_FLOOR`
/// or more, within the government's maximum rate and in its 10-point steps;
/// `None` when no such split exists.
pub(crate) fn floor_tax(policy: &Economy, luxury: i32, max: i32) -> Option<i32> {
    (0..=100 - luxury).rev().step_by(10).find(|&tax| {
        split(luxury, tax, max).is_some_and(|rates| rates.science() >= policy.science_floor)
    })
}

/// Wave 12: the tax that keeps science at `SCIENCE_FLOOR` once the current
/// luxury is paid for (`floor_tax`); where no legal split keeps the floor,
/// the least legal tax (the most science the rules allow). At most
/// the profile's derived tax ceiling.
pub(crate) fn build_tax(policy: &Economy, luxury: i32, max: i32) -> i32 {
    floor_tax(policy, luxury, max)
        .or_else(|| {
            (0..=100 - luxury)
                .step_by(10)
                .find(|&tax| split(luxury, tax, max).is_some())
        })
        .unwrap_or(0)
        .min(policy.build_tax_cap())
}

/// Wave 12 (review finding 3): gold per turn left for new recurring upkeep
/// (E9's affordability test), shared by production (`Survey::spare_gold`)
/// and `spare_gold`. New upkeep keeps the science floor wherever it can:
/// it is paid from the net at `build_tax` beyond the reserve's need, or,
/// past that, only as far as E15 would still hold the floor, the treasury
/// carrying the deficit for `DEFICIT_COVER_TURNS` beyond the rush reserve
/// (`floor_carried`). It never exceeds the net at the highest legal tax up
/// to the build tax ceiling, the room before wave 12. Above the floor only E15's
/// low-treasury exception (`rates_tax`) raises the tax.
fn upkeep_room(
    policy: &Economy,
    luxury: i32,
    max: i32,
    treasury: i32,
    need: i32,
    net: impl Fn(i32) -> i32,
) -> i32 {
    let need = need.max(0);
    let floor_tax = build_tax(policy, luxury, max);
    let floor = net(floor_tax);
    let cap = tax_cap(luxury, max)
        .unwrap_or(0)
        .min(policy.build_tax_cap());
    let full = if cap == floor_tax { floor } else { net(cap) } - need;
    let spare = treasury - RUSH_RESERVE_GOLD - TREASURY_FLOOR;
    if spare < 0 {
        return floor - need;
    }
    (floor - need).max((floor + spare / policy.deficit_cover_turns).min(full))
}

/// The highest tax with this luxury the government allows.
fn tax_cap(luxury: i32, max: i32) -> Option<i32> {
    (0..=100 - luxury)
        .rev()
        .step_by(10)
        .find(|&tax| split(luxury, tax, max).is_some())
}

/// Recurring spending capacity at the science floor. Account for cash
/// financing current research and the cost of a planned revolution.
pub(crate) fn spare_gold(view: &SeatView<'_>, memory: &Memory) -> i32 {
    let ledger = Ledger::for_seat(view, memory);
    let cash = (view.treasury() - research_commitment(view, memory)).max(0);
    let residual = memory.economy.gold_residual;
    let luxury = view.rates()[2];
    let max = view.max_rate();
    upkeep_room(
        &memory.profile.economy,
        luxury,
        max,
        cash,
        ledger.reserve_need(cash, residual),
        |tax| {
            if memory.profile.planning.forecast == Forecast::Engine {
                // A new obligation lasts after a Wealth build ends. Never
                // promise its shields or a temporary rate during a revolution.
                let rates =
                    split(luxury, tax, max).map_or_else(|| view.rates(), EconomicRates::as_array);
                return view
                    .budget_at_rates(rates)
                    .map_or(0, |b| recurring(b, memory.director.enabled));
            }
            ledger.net(tax, residual)
        },
    )
}

/// What last turn taught, before the review: the forecast's error goes
/// into the residual, and E8's count of turns with a city rioting.
pub(crate) fn observe(view: &SeatView<'_>, memory: &mut Memory) {
    if view.cities().is_empty() {
        return;
    }
    if memory.profile.planning.forecast == Forecast::Engine {
        memory.economy.gold_residual = 0;
    } else {
        learn(view, memory);
    }
    let rioting = view.cities().iter().any(|city| {
        view.city_details(city.id)
            .is_some_and(|details| details.mood.disorder)
    });
    memory.economy.disorder_turns = if rioting {
        memory.economy.disorder_turns.saturating_add(1)
    } else {
        0
    };
}

/// E15 for this turn, after the review: citizens, rates, entertainers and
/// the treasury guard; then the forecast `observe` checks next turn.
pub(crate) fn manage(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let (turn, has_cities) = {
        let view = actor.view();
        (view.turn(), !view.cities().is_empty())
    };
    if has_cities {
        release_taxmen(actor);
        release_entertainers(actor);
        arrange_cities(actor, memory);
        set_rates(actor, memory);
        calm_cities(actor);
        if memory.profile.planning.flexible_science {
            recover_science(actor, memory);
        }
        research::fund(actor, memory);
        pay_anarchy(actor, memory);
        guard_treasury(actor, memory);
    }
    let view = actor.view();
    let ledger = Ledger::new(&view);
    memory.economy.ledger_turn = turn;
    memory.economy.last_treasury = view.treasury();
    memory.economy.predicted_net = ledger.projected_net(
        &view,
        memory.profile.planning.forecast,
        view.rates(),
        memory.economy.gold_residual,
    );
}

/// Wave 14 (E10): in anarchy, taxmen pay the units' gold the treasury
/// cannot carry for the rest of the expected anarchy and
/// `ANARCHY_SPARE_TURNS` more, keeping `TREASURY_FLOOR` and `GUARD_MARGIN`
/// (the guard's margin once the new government's tax comes in). Anarchy wastes every shield and all trade (so Coinage makes nothing) and
/// charges every unit a gold; a taxman's gold is not wasted. A city takes a
/// taxman only while its stored food lasts through the anarchy at the
/// lower surplus. Before the guard looks, so it disbands none.
fn pay_anarchy(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let view = actor.view();
    if view.government() != Government::ANARCHY {
        return;
    }
    let deficit = view.unit_gold_under(Government::ANARCHY);
    let elapsed = i32::try_from(view.turn().saturating_sub(memory.government_since)).unwrap_or(0);
    let remaining = (view.expected_anarchy_turns() - elapsed).max(0) + ANARCHY_SPARE_TURNS;
    let spare = view.treasury() - TREASURY_FLOOR - GUARD_MARGIN;
    let need = deficit - spare.div_euclid(remaining.max(1));
    let mut made: i32 = view
        .cities()
        .iter()
        .filter_map(|city| view.city_details(city.id))
        .map(|details| details.specialists[TAXMAN] * TAXMAN_GOLD)
        .sum();
    let mut full: BTreeSet<CityId> = BTreeSet::new();
    let cities = view.cities();
    while made < need {
        let mut added = false;
        for city in &cities {
            if made >= need {
                break;
            }
            if full.contains(&city.id) {
                continue;
            }
            if !actor.apply(Command::Specialist {
                city_id: city.id,
                index: TAXMAN,
                delta: 1,
            }) {
                full.insert(city.id);
                continue;
            }
            let lasts = actor.view().city_details(city.id).is_some_and(|details| {
                details.food_stored + remaining * details.food_surplus.min(0) >= 0
            });
            if lasts {
                made += TAXMAN_GOLD;
                added = true;
            } else {
                actor.apply(Command::Specialist {
                    city_id: city.id,
                    index: TAXMAN,
                    delta: -1,
                });
                full.insert(city.id);
            }
        }
        if !added {
            break;
        }
    }
}

/// Wave 14: puts every taxman back to work; `pay_anarchy` takes back the
/// ones an anarchy needs, so none outlives it.
fn release_taxmen(actor: &mut Actor<'_, '_>) {
    for city in actor.view().cities() {
        let count = actor
            .view()
            .city_details(city.id)
            .map_or(0, |details| details.specialists[TAXMAN]);
        for _ in 0..count {
            if !actor.apply(Command::Specialist {
                city_id: city.id,
                index: TAXMAN,
                delta: -1,
            }) {
                break;
            }
        }
    }
}

/// Folds last turn's forecast error into the residual. A change far from
/// the forecast (a gift, a hut, a sale in a treaty) is a windfall, not
/// upkeep, and is ignored.
fn learn(view: &SeatView<'_>, memory: &mut Memory) {
    let notes = &mut memory.economy;
    // Wave 14: not in anarchy, whose gold (no tax, no building upkeep,
    // taxmen) would teach the residual nothing of the government after.
    if notes.ledger_turn == 0
        || notes.ledger_turn + 1 != view.turn()
        || view.government() == Government::ANARCHY
    {
        return;
    }
    let actual = view.treasury() - notes.last_treasury;
    let error = notes.predicted_net - actual;
    let ledger = Ledger::new(view);
    let scale = ledger
        .gold(100)
        .max(ledger.upkeep(notes.gold_residual))
        .max(10);
    if error.abs() > scale {
        return;
    }
    let residual = f64::from(notes.gold_residual) + RESIDUAL_LEARN * f64::from(error);
    notes.gold_residual =
        (residual.round() as i32).clamp(-(ledger.building_upkeep + ledger.unit_upkeep), 10_000);
}

/// Puts every entertainer back to work where a tile is free; `calm_cities`
/// takes back the ones still needed. So a city tries to work them again
/// each turn.
fn release_entertainers(actor: &mut Actor<'_, '_>) {
    for city in actor.view().cities() {
        let Some(mut count) = actor
            .view()
            .city_details(city.id)
            .map(|details| details.specialists[ENTERTAINER])
        else {
            continue;
        };
        while count > 0 {
            if !actor.apply(Command::Specialist {
                city_id: city.id,
                index: ENTERTAINER,
                delta: -1,
            }) {
                break;
            }
            let now = actor
                .view()
                .city_details(city.id)
                .map_or(count, |details| details.specialists[ENTERTAINER]);
            // No free tile: the game made it an entertainer again.
            if now >= count {
                break;
            }
            count = now;
        }
    }
}

/// Moves citizens from their worst worked tile to the best free one while
/// that gains enough: the game places a citizen only when the city grows,
/// so tiles improved since are otherwise never taken up. Food counts
/// `ARRANGE_FOOD` while the city can grow, as a shield once it cannot, and
/// `ARRANGE_STARVING_FOOD` while it starves (wave 7B); a move never leaves a
/// growing city short of food, nor a city at its size limit starving.
fn arrange_cities(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let grid = Grid::new(&actor.view());
    let seat = actor.view().seat();
    for city in actor.view().cities() {
        let mut refused: BTreeSet<(i32, i32)> = BTreeSet::new();
        for _ in 0..ARRANGE_MOVES {
            let view = actor.view();
            let Some(details) = view.city_details(city.id) else {
                break;
            };
            let capped = details.size >= details.growth.size_limit;
            // Wave 7B: a starving city weighs food most, so it works its
            // way out of the deficit before it loses a citizen.
            let food_weight = if details.food_surplus < 0 {
                ARRANGE_STARVING_FOOD
            } else if capped {
                1.0
            } else {
                ARRANGE_FOOD
            };
            let (wf, ws, wt) = if memory.director.enabled {
                work::weights(&details, memory, food_weight)
            } else {
                (food_weight, 2.0, 1.0)
            };
            let score = |(f, s, t): (i32, i32, i32)| {
                wf * f64::from(f) + ws * f64::from(s) + wt * f64::from(t)
            };
            let taken: BTreeSet<(i32, i32)> = view
                .cities()
                .iter()
                .filter_map(|other| view.city_details(other.id))
                .flat_map(|other| other.worked_tiles)
                .chain(view.cities().iter().map(|other| (other.x, other.y)))
                .collect();
            let yields = |(x, y): (i32, i32)| view.tile_yield(x, y).map(|tile| tile.now);
            let worst = details
                .worked_tiles
                .iter()
                .filter_map(|&tile| Some((score(yields(tile)?), tile, yields(tile)?)))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let best = geometry::fat_cross((city.x, city.y))
                .into_iter()
                .skip(1)
                .filter_map(|tile| grid.normalize(tile))
                .filter(|tile| !taken.contains(tile) && !refused.contains(tile))
                .filter(|&(x, y)| view.tile(x, y).is_some_and(|tile| tile.owner == Some(seat)))
                .filter_map(|tile| Some((score(yields(tile)?), tile, yields(tile)?)))
                .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
            // Wave 13: a city that can still grow and makes less than
            // `GROW_FOOD_FLOOR` food first trades its least-fed worked tile
            // for the best-fed free one, if the city keeps a shield.
            if !capped && details.food_surplus >= 0 && details.food_surplus < GROW_FOOD_FLOOR {
                let feed = |tile: (i32, i32)| {
                    let yields = yields(tile)?;
                    Some(((yields.0, score(yields)), tile, yields))
                };
                let hungry = details
                    .worked_tiles
                    .iter()
                    .filter_map(|&tile| feed(tile))
                    .min_by(|a, b| {
                        (a.0.0)
                            .cmp(&b.0.0)
                            .then(a.0.1.total_cmp(&b.0.1))
                            .then(a.1.cmp(&b.1))
                    });
                let fed = geometry::fat_cross((city.x, city.y))
                    .into_iter()
                    .skip(1)
                    .filter_map(|tile| grid.normalize(tile))
                    .filter(|tile| !taken.contains(tile) && !refused.contains(tile))
                    .filter(|&(x, y)| view.tile(x, y).is_some_and(|tile| tile.owner == Some(seat)))
                    .filter_map(feed)
                    .max_by(|a, b| {
                        (a.0.0)
                            .cmp(&b.0.0)
                            .then(a.0.1.total_cmp(&b.0.1))
                            .then(b.1.cmp(&a.1))
                    });
                if let (Some((_, from, lost)), Some((_, to, gained))) = (hungry, fed)
                    && gained.0 > lost.0
                    && details.shield_surplus - lost.1 + gained.1 >= 1
                {
                    if !swap_worked_tile(actor, city.id, from, to) {
                        refused.insert(to);
                    }
                    continue;
                }
            }
            let (Some((low, from, lost)), Some((high, to, gained))) = (worst, best) else {
                break;
            };
            let food_after = details.food_surplus + gained.0 - lost.0;
            // Wave 7B: a city at its size limit may trade food for shields
            // only down to no surplus; below it, it starved back a size
            // (12-seed games: cities at 6 without an Aqueduct shrank to 5).
            let short = if capped {
                food_after < details.food_surplus.min(0)
            } else {
                food_after < details.food_surplus.min(2)
            };
            if high < low + ARRANGE_MARGIN || short {
                break;
            }
            if !swap_worked_tile(actor, city.id, from, to) {
                refused.insert(to);
            }
        }
    }
}

/// Moves the citizen working `from` to `to`; false (and the citizen back
/// on `from`) when the game refuses `to`.
fn swap_worked_tile(
    actor: &mut Actor<'_, '_>,
    city_id: CityId,
    from: (i32, i32),
    to: (i32, i32),
) -> bool {
    if !actor.apply(Command::WorkCityTile {
        city_id,
        x: from.0,
        y: from.1,
    }) {
        return false;
    }
    if actor.apply(Command::WorkCityTile {
        city_id,
        x: to.0,
        y: to.1,
    }) {
        return true;
    }
    actor.apply(Command::WorkCityTile {
        city_id,
        x: from.0,
        y: from.1,
    });
    false
}

/// A temporary exception for the rate choice alone. The build budget still
/// uses the regular science floor, so the exception cannot fund more units.
fn rate_policy(mut policy: Economy, fund: i32, treasury: i32) -> Economy {
    if fund > 0 && fund > treasury {
        policy.science_floor -= policy.revolution_tax_room;
    }
    policy
}

/// Save for a chosen revolution by the next strategic review. Spreading
/// the shrinking balance over a fresh ten turns on every turn leaves the
/// last few gold unpaid as support costs change. This target is only for
/// setting rates. It cannot increase the budget for recurring upkeep.
fn funding_need(usual: i32, fund: i32, treasury: i32, until_review: u32) -> i32 {
    if fund <= treasury {
        return usual;
    }
    let turns = until_review.clamp(1, RESERVE_REFILL_TURNS as u32) as i32;
    usual.max((fund - treasury + turns - 1) / turns)
}

/// Ordinary offensives must fit the standing science floor. Only urgent
/// defense can borrow two slider steps. Insolvency still overrides the floor.
fn campaign_policy(mut policy: Economy, active: bool, emergency: bool) -> Economy {
    if active && emergency {
        let room = 20;
        policy.science_floor = policy
            .science_floor
            .min((policy.science_floor - room).max(20));
    }
    policy
}

/// A temporary shortfall must be covered for the policy horizon, even
/// after Wealth stops. Retain cash for a rush, upgrades and a planned revolt.
fn war_room(policy: Economy, budget: BudgetForecast, treasury: i32, fund: i32) -> i32 {
    let reserve = (RUSH_RESERVE_GOLD + TREASURY_FLOOR)
        .max(fund)
        .max(RESERVE_TURNS / 2 * (budget.building_upkeep + budget.unit_upkeep));
    let carry = (treasury - reserve).max(0) / policy.deficit_cover_turns;
    (budget.net_gold() - budget.coinage + carry).max(0)
}

/// A real campaign can spend above the discretionary limit. Count only
/// reliable revenue, though, and keep the common operating reserve unless
/// we are responding to a loss or a short home guard.
fn campaign_budget(
    memory: &Memory,
    mut budget: BudgetForecast,
    earmarked: i32,
    revolt: i32,
    emergency: bool,
) -> (BudgetForecast, i32) {
    if !memory.director.enabled {
        return (budget, revolt);
    }
    budget.deal_gold = budget.deal_gold.min(0);
    let reserve = if emergency {
        revolt
    } else {
        revolt
            .max(memory.director.reserve.saturating_sub(earmarked))
            .max(RESERVE_TURNS * (budget.unit_upkeep + budget.building_upkeep - budget.deal_gold))
    };
    (budget, reserve)
}

pub(crate) fn campaign_room(view: &SeatView<'_>, memory: &Memory, emergency: bool) -> i32 {
    if view.government() == Government::ANARCHY {
        return 0;
    }
    let policy = campaign_policy(memory.profile.economy, true, emergency);
    let luxury = view.rates()[2];
    let max = view.max_rate();
    let tax = build_tax(&policy, luxury, max);
    let Some(budget) =
        split(luxury, tax, max).and_then(|rates| view.budget_at_rates(rates.as_array()))
    else {
        return 0;
    };
    let earmarked = research_commitment(view, memory);
    let (budget, fund) = campaign_budget(
        memory,
        budget,
        earmarked,
        strategy::revolution_fund(view, memory),
        emergency,
    );
    war_room(policy, budget, (view.treasury() - earmarked).max(0), fund)
}

/// E15 steps 1-3: the luxury that calms the cities most cheaply (up to
/// `LUXURY_CAP`), the least tax that keeps the reserve, the rest science.
fn set_rates(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let view = actor.view();
    if view.government() == Government::ANARCHY {
        return;
    }
    let max = view.max_rate();
    let policy = &memory.profile.economy;
    let luxury = choose_luxury(&view, max, policy);
    let ledger = Ledger::for_seat(&view, memory);
    let residual = memory.economy.gold_residual;
    let mut regular_need = ledger.reserve_need(view.treasury(), residual);
    let director = &memory.director;
    if director.enabled && director.reserve > view.treasury() {
        // Rebuild the common reserve at the regular pace. A government
        // transition can still require a faster refill below.
        let short = director.reserve.saturating_sub(view.treasury());
        regular_need = regular_need.max(1 + (short - 1) / RESERVE_REFILL_TURNS);
    }
    let emergency = memory.city_lost || !memory.home_guard.is_empty();
    let active =
        (memory.campaigns.demand.is_some() || !memory.campaigns.notes.is_empty() || emergency)
            && strategy::at_war(&view);
    let policy = rate_policy(
        campaign_policy(*policy, active, emergency),
        ledger.fund,
        view.treasury(),
    );
    let model = memory.profile.planning.forecast;
    let need = if model == Forecast::Engine || memory.profile.planning.government_budget {
        funding_need(
            regular_need,
            ledger.fund,
            view.treasury(),
            memory.next_review.saturating_sub(view.turn()),
        )
    } else {
        regular_need
    };
    let Some(tax) = rates_tax(&policy, luxury, max, view.treasury(), need, |tax| {
        ledger.projected_net(&view, model, [100 - tax - luxury, tax, luxury], residual)
    }) else {
        return;
    };
    // Compare the rate decision on this same ledger, including turns on
    // which the chosen rates were already in force.
    let baseline = Economy::default();
    if (model != Forecast::Legacy
        || regular_need != need
        || (policy.science_floor, policy.deficit_cover_turns)
            != (baseline.science_floor, baseline.deficit_cover_turns))
        && let Some(usual) = rates_tax(
            &baseline,
            luxury,
            max,
            view.treasury(),
            regular_need,
            |tax| ledger.net(tax, residual),
        )
        && usual != tax
    {
        actor.turn.trace(
            "profile_rates",
            &format!(
                "tax {tax} baseline {usual} luxury {luxury} fund {}",
                ledger.fund
            ),
        );
    }
    let view = actor.view();
    if let Some(rates) = split(luxury, tax, max)
        && rates.as_array() != view.rates()
    {
        let note = format!(
            "science {} tax {} luxury {} need {} fund {} gold {} building upkeep {} unit upkeep {} residual {} trade gold {} units {}",
            rates.science(),
            rates.tax(),
            rates.luxury(),
            need,
            ledger.fund,
            view.treasury(),
            ledger.building_upkeep,
            ledger.unit_upkeep,
            residual,
            ledger.gold(100),
            view.units().len()
        );
        if actor.apply(Command::set_rates(rates)) {
            actor.turn.trace("rates", &note);
        }
    }
}

/// E15 step 2: the least tax whose net (`net`) meets the reserve's `need`,
/// at most the government's cap. Wave 8C: the reserve is refilled only
/// above `SCIENCE_FLOOR`, while the treasury can carry the loss at the floor
/// (`floor_carried`); a treasury too low for that takes the full tax.
fn rates_tax(
    policy: &Economy,
    luxury: i32,
    max: i32,
    treasury: i32,
    need: i32,
    net: impl Fn(i32) -> i32,
) -> Option<i32> {
    let cap = tax_cap(luxury, max)?;
    let full = (0..=cap)
        .step_by(10)
        .filter(|&tax| split(luxury, tax, max).is_some())
        .find(|&tax| net(tax) >= need)
        .unwrap_or(cap);
    let floor = floor_tax(policy, luxury, max).map(|floor| floor.min(full));
    Some(match floor {
        Some(floor) if floor < full && floor_carried(policy, treasury, net(floor)) => floor,
        _ => full,
    })
}

/// The ordinary rates establish luxury before entertainers are assigned.
/// Only then can the budget include the restored output of calmed cities.
/// Hold that workforce and luxury share fixed through the research choice.
fn recover_science(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let view = actor.view();
    if view.government() == Government::ANARCHY {
        return;
    }
    let [_, normal, luxury] = view.rates();
    let Some((tax, forecast)) = flexible_tax(
        &memory.profile.economy,
        luxury,
        view.max_rate(),
        normal,
        view.treasury(),
        strategy::revolution_fund(&view, memory),
        |tax| {
            view.budget_at_rates([100 - tax - luxury, tax, luxury])
                .expect("legal rate split")
        },
    ) else {
        return;
    };
    if let Some(rates) = split(luxury, tax, view.max_rate())
        && actor.apply(Command::set_rates(rates))
    {
        actor.turn.trace(
            "profile_science",
            &format!(
                "tax {tax} normal {normal} luxury {luxury} science {} net {} wealth {}",
                forecast.science,
                forecast.net_gold(),
                forecast.coinage,
            ),
        );
    }
}

/// After the normal decision falls below the science floor, try the legal
/// shares in between. This only changes today's sliders. It cannot increase
/// the build budget or spend a revolution fund. Compare the actual output
/// after city rounding, including any science from specialists.
fn flexible_tax(
    policy: &Economy,
    luxury: i32,
    max: i32,
    normal: i32,
    treasury: i32,
    fund: i32,
    mut budget: impl FnMut(i32) -> BudgetForecast,
) -> Option<(i32, BudgetForecast)> {
    let science = 100 - luxury - normal;
    if fund > 0
        || treasury < RUSH_RESERVE_GOLD + TREASURY_FLOOR
        || science + 10 >= policy.science_floor
    {
        return None;
    }
    let current = budget(normal);
    (0..normal)
        .step_by(10)
        .filter_map(|tax| {
            let rates = split(luxury, tax, max)?;
            if rates.science() >= policy.science_floor {
                return None;
            }
            let candidate = budget(tax);
            (candidate.science > current.science
                && candidate.disordered_cities <= current.disordered_cities
                && science_affordable(policy, treasury, candidate))
            .then_some((tax, candidate))
        })
        .max_by_key(|(tax, b)| (b.science, b.net_gold() - b.coinage, *tax))
}

/// Wealth can pay for research today, but never count it repeatedly to
/// carry a deficit. If ordinary income cannot cover the configured horizon,
/// require a balanced turn and enough cash to lose all of today's Wealth
/// without touching the emergency reserve. Rates are chosen again tomorrow.
fn science_affordable(policy: &Economy, treasury: i32, budget: BudgetForecast) -> bool {
    let net = budget.net_gold();
    let without_wealth = net - budget.coinage;
    floor_carried(policy, treasury, without_wealth)
        || (net >= 0
            && treasury.saturating_add(without_wealth.min(0)) >= RUSH_RESERVE_GOLD + TREASURY_FLOOR)
}

/// Wave 8C: whether the treasury can pay a net of `net` gold a turn (a
/// loss when negative) for `DEFICIT_COVER_TURNS` turns and keep
/// `RUSH_RESERVE_GOLD` and `TREASURY_FLOOR`.
fn floor_carried(policy: &Economy, treasury: i32, net: i32) -> bool {
    i64::from(treasury) + i64::from(net.min(0)) * i64::from(policy.deficit_cover_turns)
        >= i64::from(RUSH_RESERVE_GOLD + TREASURY_FLOOR)
}

/// Entertainers a rioting city needs, roughly: each takes a worker off the
/// unhappy and adds luxury, so it closes about two of the deficit.
fn entertainers_needed(happy: i32, unhappy: i32, angry: i32) -> i32 {
    let deficit = unhappy + 2 * angry - happy;
    if deficit <= 0 { 0 } else { (deficit + 1) / 2 }
}

/// The luxury share with the least cost: the trade it takes plus
/// `ENTERTAINER_COST` per entertainer still needed. The least such share on
/// a tie, so with no unrest it is zero.
fn choose_luxury(view: &SeatView<'_>, max: i32, policy: &Economy) -> i32 {
    let trade: i32 = view
        .cities()
        .iter()
        .filter_map(|city| view.city_details(city.id))
        .map(|details| details.trade)
        .sum();
    let mut best: Option<(f64, i32)> = None;
    for luxury in (0..=policy.luxury_cap.min(max)).step_by(10) {
        let Some(rates) = tax_cap(luxury, max).and_then(|tax| split(luxury, tax, max)) else {
            continue;
        };
        let Some(moods) = view.mood_forecast(rates.as_array()) else {
            continue;
        };
        let needed: i32 = moods
            .iter()
            .filter(|mood| mood.disorder)
            .map(|mood| entertainers_needed(mood.happy, mood.unhappy, mood.angry).max(1))
            .sum();
        let cost = f64::from(trade * luxury) / 100.0 + ENTERTAINER_COST * f64::from(needed);
        if best.is_none_or(|(least, _)| cost < least) {
            best = Some((cost, luxury));
        }
        if needed == 0 {
            break;
        }
    }
    best.map_or(0, |(_, luxury)| luxury)
}

/// Turns worked tiles into entertainers, the lowest-value tile by E3's
/// weights first, in each city still in disorder at the rates set.
fn calm_cities(actor: &mut Actor<'_, '_>) {
    let weights = tile_weights(&actor.view());
    let score = |(f, s, t): (i32, i32, i32)| {
        weights.0 * f64::from(f) + weights.1 * f64::from(s) + weights.2 * f64::from(t)
    };
    for city in actor.view().cities() {
        for _ in 0..city.size {
            let view = actor.view();
            let Some(details) = view.city_details(city.id) else {
                break;
            };
            if !details.mood.disorder {
                break;
            }
            let worst = details
                .worked_tiles
                .iter()
                .map(|&(x, y)| {
                    let yields = view.tile_yield(x, y).map_or((0, 0, 0), |tile| tile.now);
                    (score(yields), (x, y))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let Some((_, (x, y))) = worst else {
                break;
            };
            if !actor.apply(Command::WorkCityTile {
                city_id: city.id,
                x,
                y,
            }) {
                break;
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum GuardAction {
    Sell(CityId, Building),
    Disband,
    Stop,
}

fn guard_action(
    projected: i32,
    margin: i32,
    upkeep: i32,
    sales: usize,
    disbands: usize,
    candidate: impl FnOnce() -> Option<(CityId, Building)>,
) -> GuardAction {
    if projected >= TREASURY_FLOOR + margin {
        return GuardAction::Stop;
    }
    if sales < MAX_SALES_PER_TURN
        && let Some((city, building)) = candidate()
    {
        return GuardAction::Sell(city, building);
    }
    if disbands < MAX_DISBANDS_PER_TURN && upkeep > 0 {
        GuardAction::Disband
    } else {
        GuardAction::Stop
    }
}

/// Sells a building (the least worth per gold of upkeep, at most
/// `MAX_SALES_PER_TURN`), or failing that disbands a reserve unit or a
/// city's spare soldier (at most `MAX_DISBANDS_PER_TURN`), while the
/// treasury would end the turn below `TREASURY_FLOOR + GUARD_MARGIN` at the
/// rates set (the margin covers the forecast's error): a sale we choose instead of the
/// game's forced loss.
fn guard_treasury(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let residual = memory.economy.gold_residual;
    let mut sold: BTreeSet<CityId> = BTreeSet::new();
    let mut disbands = 0;
    loop {
        let view = actor.view();
        // Wave 14: in anarchy the forecast is the units' gold less the
        // taxmen's, with no tax to misjudge, so no margin is kept (with it
        // the guard disbanded 12 of 23 units in a scenario anarchy).
        let (residual, margin) = if view.government() == Government::ANARCHY {
            (0, 0)
        } else {
            (residual, GUARD_MARGIN)
        };
        let ledger = Ledger::new(&view);
        let net = if memory.profile.planning.forecast == Forecast::Engine {
            ledger.projected_net(&view, Forecast::Engine, view.rates(), residual)
        } else {
            ledger.net(view.rates()[1], residual)
        };
        // Rebuilding the ledger already credits every successful disband.
        let projected = view.treasury() + net;
        match guard_action(
            projected,
            margin,
            ledger.unit_upkeep,
            sold.len(),
            disbands,
            || sale(&view, memory, &sold),
        ) {
            GuardAction::Stop => return,
            GuardAction::Sell(city, building) => {
                // Never retry a rejected sale in the same city this turn.
                sold.insert(city);
                actor.apply(Command::SellBuilding(city, building));
                continue;
            }
            GuardAction::Disband => {}
        }
        let units = view.units();
        let cities = view.cities();
        let eligible = |unit: &OwnUnit| {
            if !unit.kind.is_military() || !unit.uses_support {
                return false;
            }
            let city = cities.iter().find(|c| (c.x, c.y) == (unit.x, unit.y));
            if !memory.director.enabled {
                return city.is_none() || spare_in_city(unit, &units);
            }
            if super::defense::retirement::protected(memory, unit)
                || view.transport_of(unit.id).is_some()
                || (unit.kind.is_naval() && !view.cargo(unit.id).is_empty())
            {
                return false;
            }
            city.is_none_or(|c| {
                let plan = super::plans::garrison_plan(memory, c.id);
                !super::defense::city_defender(unit.kind)
                    || (!memory
                        .home_guard
                        .iter()
                        .any(|guard| guard.tile == (c.x, c.y))
                        && units.iter().any(|other| {
                            other.id != unit.id
                                && (other.x, other.y) == (c.x, c.y)
                                && super::defense::holds_city(memory, other, c, plan)
                                && view.transport_of(other.id).is_none()
                        }))
            })
        };
        let reserve = units.iter().find(|unit| {
            eligible(unit)
                && memory
                    .assignment(unit.id)
                    .is_some_and(|job| matches!(job.role, Role::Reserve | Role::Explore))
        });
        // No reserve: the weakest soldier of the city holding the most,
        // never its last. A loss we choose beats the game's forced one.
        let unit = reserve.or_else(|| {
            let in_city = |unit: &&OwnUnit| {
                eligible(unit)
                    && cities
                        .iter()
                        .any(|city| (city.x, city.y) == (unit.x, unit.y))
            };
            let held = |unit: &OwnUnit| {
                units
                    .iter()
                    .filter(|other| {
                        other.kind.is_military() && (other.x, other.y) == (unit.x, unit.y)
                    })
                    .count()
            };
            units
                .iter()
                .filter(in_city)
                .filter(|unit| held(unit) >= 2)
                .max_by_key(|unit| {
                    (
                        held(unit),
                        std::cmp::Reverse(unit.kind.stats().defense),
                        std::cmp::Reverse(unit.id),
                    )
                })
        });
        let Some(unit) = unit else {
            return;
        };
        if !actor.apply(Command::Disband {
            unit_id: unit.id,
            city_id: None,
        }) {
            return;
        }
        disbands += 1;
    }
}

// A reserve or explorer can be the only actual defender in town.
fn spare_in_city(unit: &OwnUnit, units: &[OwnUnit]) -> bool {
    !super::defense::city_defender(unit.kind)
        || units.iter().any(|other| {
            other.id != unit.id
                && (other.x, other.y) == (unit.x, unit.y)
                && super::defense::city_defender(other.kind)
        })
}

/// The building whose sale costs least per gold of upkeep saved.
fn sale(
    view: &SeatView<'_>,
    memory: &Memory,
    sold: &BTreeSet<CityId>,
) -> Option<(CityId, Building)> {
    let grid = Grid::new(view);
    let cities = view.cities();
    let capital = capital(view);
    let empire = EmpireState {
        investment: Default::default(),
        victory: memory.victory,
        posture: memory.posture,
        rates: view.rates(),
        spare_gold: 0,
        wonder_allowed: false,
        exposed: false,
        front: 0,
        outclassed: false,
    };
    cities
        .iter()
        .filter(|city| !sold.contains(&city.id))
        .filter_map(|city| {
            Some((
                city,
                CityState::read(
                    view,
                    grid,
                    city,
                    capital,
                    memory.profile.planning.corruption_weight,
                )?,
            ))
        })
        .flat_map(|(city, state)| {
            state
                .buildings
                .iter()
                .copied()
                .filter(|&building| builds::genus(building) == Genus::Improvement)
                .map(|building| (building, state.upkeep(building)))
                .filter(|&(_, upkeep)| upkeep > 0)
                .map(|(building, upkeep)| {
                    let worth = builds::value(building, &state, &empire).map_or(0.0, |(_, v)| v);
                    (worth / f64::from(upkeep), city.id, building)
                })
                .collect::<Vec<_>>()
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.2.0.cmp(&b.2.0)))
        .map(|(_, city, building)| (city, building))
}

/// The capital: the city with the Palace, else the first.
pub(crate) fn capital(view: &SeatView<'_>) -> Option<(i32, i32)> {
    let cities = view.cities();
    cities
        .iter()
        .find(|city| {
            view.city_details(city.id)
                .is_some_and(|details| details.buildings.contains(&Building::PALACE))
        })
        .or_else(|| cities.first())
        .map(|city| (city.x, city.y))
}

#[cfg(test)]
mod tests {
    use super::super::constants::SCIENCE_FLOOR;
    use super::*;

    #[test]
    fn active_mobilization_respects_shared_cash_and_temporary_receipts() {
        let mut memory = Memory::default();
        let budget = BudgetForecast {
            unit_upkeep: 10,
            city_gold: 11,
            deal_gold: 8,
            ..Default::default()
        };
        assert_eq!(
            campaign_budget(&memory, budget, 30, 40, false),
            (budget, 40)
        );
        memory.director.enabled = true;
        memory.director.reserve = 150;
        let (b, reserve) = campaign_budget(&memory, budget, 30, 40, false);
        assert_eq!(b.net_gold(), 1);
        assert_eq!(reserve, 120);
        assert_eq!(campaign_budget(&memory, budget, 30, 40, true).1, 40);
        let debt = BudgetForecast {
            deal_gold: -6,
            ..budget
        };
        let (b, reserve) = campaign_budget(&memory, debt, 30, 40, false);
        assert_eq!(b.net_gold(), -5);
        assert_eq!(reserve, 160);
    }

    #[test]
    fn war_spending_excludes_wealth_and_keeps_an_emergency_reserve() {
        let budget = BudgetForecast {
            city_gold: 10,
            coinage: 80,
            unit_upkeep: 10,
            ..Default::default()
        };
        let policy = Economy::default();
        assert_eq!(war_room(policy, budget, 33, 0), 0);
        assert_eq!(war_room(policy, budget, 250, 0), 10);
        assert_eq!(war_room(policy, budget, 250, 250), 0);
        assert_eq!(
            war_room(
                policy,
                BudgetForecast {
                    unit_upkeep: 20,
                    ..budget
                },
                250,
                0
            ),
            0
        );
    }

    #[test]
    fn war_rates_are_temporary_and_respect_a_lower_profile_floor() {
        let normal = Economy::default();
        assert_eq!(campaign_policy(normal, false, false).science_floor, 40);
        assert_eq!(campaign_policy(normal, true, false).science_floor, 40);
        assert_eq!(campaign_policy(normal, true, true).science_floor, 20);
        assert_eq!(
            campaign_policy(
                Economy {
                    science_floor: 10,
                    ..normal
                },
                true,
                true
            )
            .science_floor,
            10
        );
    }

    #[test]
    fn treasury_disbands_are_capped_independently_of_sales() {
        for available in [0, 1, 3, 9] {
            let (mut sales, mut disbands) = (0, 0);
            for _ in 0..12 {
                match guard_action(-100, GUARD_MARGIN, 9, sales, disbands, || {
                    (sales < available).then_some((CityId::new(1), Building::BANK))
                }) {
                    GuardAction::Sell(..) => sales += 1,
                    GuardAction::Disband => disbands += 1,
                    GuardAction::Stop => break,
                }
            }
            assert_eq!((sales, disbands), (available.min(3), 6));
        }
        let action = |gold, margin, upkeep| guard_action(gold, margin, upkeep, 0, 1, || None);
        assert_eq!(action(22, GUARD_MARGIN, 1), GuardAction::Disband);
        assert_eq!(action(23, GUARD_MARGIN, 1), GuardAction::Stop);
        assert_eq!(action(22, GUARD_MARGIN, 0), GuardAction::Stop);
        assert_eq!(action(3, 0, 1), GuardAction::Stop);
    }

    #[test]
    fn treasury_keeps_the_last_city_defender_even_with_a_ship_in_port() {
        use civcraft_sim::agent_api::{UnitId, UnitKind};
        let guard = OwnUnit {
            id: UnitId::new(1),
            kind: UnitKind::Spearman,
            x: 4,
            y: 6,
            hp: 3,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        };
        let mut other = OwnUnit {
            id: UnitId::new(2),
            kind: UnitKind::Galley,
            ..guard.clone()
        };
        assert!(!spare_in_city(&guard, &[guard.clone(), other.clone()]));
        other.kind = UnitKind::Warrior;
        assert!(spare_in_city(&guard, &[guard.clone(), other.clone()]));
        other.x += 1;
        assert!(!spare_in_city(&guard, &[guard.clone(), other]));
    }

    #[test]
    fn splits_respect_the_maximum_rate_and_steps() {
        assert_eq!(split(0, 60, 60), EconomicRates::new(40, 60, 0));
        assert_eq!(split(0, 30, 60), None);
        assert_eq!(split(15, 30, 60), None);
        assert_eq!(tax_cap(20, 60), Some(60));
        assert_eq!(tax_cap(0, 100), Some(100));
        assert_eq!(tax_cap(30, 60), Some(60));
    }

    #[test]
    fn entertainers_close_about_two_of_the_deficit() {
        assert_eq!(entertainers_needed(0, 3, 0), 2);
        assert_eq!(entertainers_needed(1, 2, 0), 1);
        assert_eq!(entertainers_needed(2, 1, 0), 0);
        assert_eq!(entertainers_needed(0, 0, 2), 2);
    }

    #[test]
    fn a_revolution_has_a_fixed_savings_deadline_without_eating_the_reserve() {
        assert_eq!(funding_need(7, 149, 86, 8), 8);
        assert_eq!(funding_need(2, 149, 136, 1), 13);
        assert_eq!(funding_need(2, 149, 136, 0), 13);
        assert_eq!(funding_need(20, 149, 136, 1), 20);
        assert_eq!(funding_need(-2, 149, 150, 1), -2);
        assert_eq!(funding_need(-3, 0, 50, 2), -3);
    }

    #[test]
    fn rounding_recovers_single_trade_cities_before_bonuses() {
        let ledger = Ledger {
            cities: vec![(1, 0), (1, 0), (2, 50)],
            building_upkeep: 2,
            unit_upkeep: 0,
            anarchy: false,
            fund: 0,
            taxmen: 0,
        };
        assert_eq!(ledger.gold(90), 1);
        assert_eq!(ledger.rounded_gold([0, 90, 10]), 5);
        assert_eq!(ledger.rounded_gold([50, 50, 0]), 1);
    }

    #[test]
    fn the_reserve_is_refilled_over_its_turns() {
        let ledger = Ledger {
            cities: vec![(10, 50), (6, 0)],
            building_upkeep: 3,
            unit_upkeep: 1,
            anarchy: false,
            fund: 0,
            taxmen: 0,
        };
        // 10 * 50% = 5 raised half again to 7, and 3: 10 gold at 50%.
        assert_eq!(ledger.gold(50), 10);
        assert_eq!(ledger.net(50, 1), 5);
        // Ten turns of 5 upkeep is 50: from 20 in hand, 30 short over 10 turns.
        assert_eq!(ledger.reserve_need(20, 1), 3);
        // A full reserve lets the treasury run down slowly.
        assert_eq!(ledger.reserve_need(80, 1), -3);
        // A revolution fund larger than the reserve raises the target.
        let saving = Ledger {
            fund: 100,
            ..ledger
        };
        assert_eq!(saving.reserve_need(20, 1), 8);
    }

    #[test]
    fn extra_revolution_tax_only_while_saving_and_only_as_needed() {
        let policy = Economy {
            revolution_tax_room: 20,
            ..Economy::default()
        };
        let rate = |fund, treasury, need| {
            rates_tax(
                &rate_policy(policy, fund, treasury),
                0,
                100,
                treasury,
                need,
                |tax| tax - 60,
            )
        };
        assert_eq!(rate(0, 1000, 10), Some(60));
        assert_eq!(rate(1000, 1000, 10), Some(60));
        assert_eq!(rate(1100, 1000, 10), Some(70));
        assert_eq!(rate(1500, 1000, 50), Some(80));
        assert_eq!(build_tax(&policy, 0, 100), 60);
    }

    #[test]
    fn a_profile_changes_the_upkeep_budget_and_rates_together() {
        for floor in [30, 40, 50] {
            let policy = Economy {
                science_floor: floor,
                ..Economy::default()
            };
            let tax = 100 - floor - 20;
            assert_eq!(build_tax(&policy, 20, 80), tax);
            assert_eq!(rates_tax(&policy, 20, 80, 2000, 10, |t| t - 70), Some(tax));
            // Raising the floor still lets the seat respond to a shortfall.
            assert_eq!(rates_tax(&policy, 20, 80, 0, 10, |t| t - 70), Some(80));
        }
    }

    #[test]
    fn new_upkeep_counts_on_the_tax_that_keeps_the_science_floor() {
        // Wave 12 (review finding 3): the luxury comes out of the tax, not
        // out of science. 0%, 20% and 40% luxury leave 60, 40 and 20 for
        // tax with science at its floor of 40, under any maximum rate.
        for max in [60, 70, 80, 100] {
            assert_eq!(build_tax(&Economy::default(), 0, max), 60, "max {max}");
            assert_eq!(build_tax(&Economy::default(), 20, max), 40, "max {max}");
            assert_eq!(build_tax(&Economy::default(), 40, max), 20, "max {max}");
            for luxury in [0, 20, 40] {
                let rates =
                    split(luxury, build_tax(&Economy::default(), luxury, max), max).unwrap();
                assert_eq!(rates.science(), SCIENCE_FLOOR, "luxury {luxury} max {max}");
            }
        }
        // Only legal 10-point steps: an odd luxury leaves no legal split.
        assert_eq!(floor_tax(&Economy::default(), 15, 80), None);
        // A maximum rate that caps science pushes the tax up, not the
        // science down: at 30% luxury and a 50% maximum, 30 / 20 / 50 and
        // 40 / 30 / 30 are legal; the floor tax is 30.
        assert_eq!(floor_tax(&Economy::default(), 30, 50), Some(30));
        // Where no legal split keeps the floor (luxury 70), the least
        // legal tax: as much science as the rules allow.
        assert_eq!(floor_tax(&Economy::default(), 70, 100), None);
        assert_eq!(build_tax(&Economy::default(), 70, 100), 0);
        assert_eq!(build_tax(&Economy::default(), 70, 60), 0);
        assert_eq!(build_tax(&Economy::default(), 100, 100), 0);
    }

    #[test]
    fn new_upkeep_keeps_the_floor_unless_the_treasury_carries_it() {
        // Review finding 3: 100 trade in one city, upkeep 10, a 60%
        // maximum. The floor tax is 60 / 40 / 20 at 0% / 20% / 40%
        // luxury (net 50 / 30 / 10), and E15 pays upkeep within it at the
        // floor: science stays at 40.
        let ledger = Ledger {
            cities: vec![(100, 0)],
            building_upkeep: 6,
            unit_upkeep: 4,
            anarchy: false,
            fund: 0,
            taxmen: 0,
        };
        let room = |luxury, treasury| {
            upkeep_room(
                &Economy::default(),
                luxury,
                60,
                treasury,
                ledger.reserve_need(treasury, 0),
                |tax| ledger.net(tax, 0),
            )
        };
        for luxury in [0, 20, 40] {
            let tax = build_tax(&Economy::default(), luxury, 60);
            assert_eq!(split(luxury, tax, 60).unwrap().science(), SCIENCE_FLOOR);
        }
        // A treasury below the rush reserve and the treasury floor (33)
        // carries nothing, and owes the reserve's refill (100 - 30 over 10
        // turns, 7): the net at the floor tax less 7.
        assert_eq!(ledger.reserve_need(30, 0), 7);
        assert_eq!(room(0, 30), 43);
        assert_eq!(room(20, 30), 23);
        assert_eq!(room(40, 30), 3);
        // A full reserve (100) carries 67 / 20 = 3 more a turn at the floor
        // for 20 turns, so E15 still holds the floor.
        assert_eq!(ledger.reserve_need(100, 0), 0);
        assert_eq!(room(0, 100), 50);
        assert_eq!(room(20, 100), 33);
        assert_eq!(room(40, 100), 13);
        // More treasury carries more, but never past the net at the
        // highest legal tax up to the build tax ceiling (60 here, net 50).
        assert_eq!(room(40, 433), 30);
        assert_eq!(room(20, 433), 50);
        assert_eq!(room(40, 10_000), 50);
    }

    #[test]
    fn the_rates_keep_the_floor_unless_the_treasury_is_too_low() {
        // A gold for every ten tax points, upkeep 8: the reserve's need of 5
        // wants a tax of 130, so the full tax is the cap (80 at 0% luxury),
        // which the floor stops at 60 (science 40).
        let net = |tax: i32| tax / 10 - 8;
        assert_eq!(rates_tax(&Economy::default(), 0, 80, 500, 5, net), Some(60));
        // At 20% luxury the floor is a tax of 40 (net -4): 500 gold carries
        // it for 20 turns, so the rates stop there.
        assert_eq!(
            rates_tax(&Economy::default(), 20, 80, 500, 5, net),
            Some(40)
        );
        // A treasury too low to carry -4 for 20 turns takes the full tax
        // (the existing low-treasury exception): 80 at 20% luxury.
        assert_eq!(rates_tax(&Economy::default(), 20, 80, 60, 5, net), Some(80));
        // At 40% luxury: floor 20 with a carried treasury, else the cap 60.
        assert_eq!(
            rates_tax(&Economy::default(), 40, 80, 500, 5, net),
            Some(20)
        );
        assert_eq!(rates_tax(&Economy::default(), 40, 80, 60, 5, net), Some(60));
        // A need the floor already meets: the least such tax.
        assert_eq!(
            rates_tax(&Economy::default(), 20, 80, 500, -10, net),
            Some(0)
        );
    }

    #[test]
    fn flexible_science_keeps_the_best_share_that_the_treasury_can_cover() {
        // Same city and reserve need as the low-treasury control above.
        let policy = Economy::default();
        let budget = |tax| BudgetForecast {
            city_gold: tax / 10,
            building_upkeep: 8,
            science: (80 - tax) / 10,
            ..BudgetForecast::default()
        };
        let choose = |gold| {
            let normal = rates_tax(&policy, 20, 80, gold, 5, |tax| budget(tax).net_gold()).unwrap();
            let choice = flexible_tax(&policy, 20, 80, normal, gold, 0, budget);
            (normal, choice.map_or(normal, |(tax, _)| tax))
        };
        assert_eq!(choose(60), (80, 70)); // 10% science, 40 gold left in 20 turns
        assert_eq!(choose(52), (80, 80)); // would drop below the 33-gold reserve
        assert_eq!(choose(53), (80, 70));
        assert_eq!(choose(73), (80, 60));
        assert_eq!(choose(93), (80, 50));
        assert_eq!(choose(113), (40, 40)); // ordinary decision meets the target
        let shorter = Economy {
            deficit_cover_turns: 10,
            ..policy
        };
        assert_eq!(
            flexible_tax(&shorter, 20, 80, 80, 60, 0, budget).unwrap().0,
            60
        );
    }

    #[test]
    fn flexible_science_leaves_revolutions_emergencies_and_met_targets_alone() {
        let policy = Economy::default();
        for (tax, gold, fund) in [
            (80, 100, 130),
            (80, 100, 80),
            (80, 32, 0),
            (40, 60, 0),
            (50, 60, 0),
        ] {
            assert_eq!(
                flexible_tax(&policy, 20, 80, tax, gold, fund, |_| {
                    panic!("no extra city forecasts needed")
                }),
                None
            );
        }
    }

    #[test]
    fn flexible_science_requires_more_output_without_new_disorder() {
        let policy = Economy::default();
        let budget = |tax| BudgetForecast {
            // A specialist generates one even with the slider at zero.
            science: 1 + i32::from(tax < 70),
            building_upkeep: 5,
            coinage: 0,
            ..BudgetForecast::default()
        };
        assert_eq!(flexible_tax(&policy, 20, 80, 80, 60, 0, budget), None);
        assert_eq!(
            flexible_tax(&policy, 20, 80, 80, 60, 0, |tax| BudgetForecast {
                building_upkeep: 0,
                disordered_cities: usize::from(tax < 70),
                ..budget(tax)
            }),
            None
        );
        // The 10% step would be affordable but yields no more science.
        assert_eq!(
            flexible_tax(&policy, 20, 80, 80, 60, 0, |tax| BudgetForecast {
                building_upkeep: (80 - tax) / 10,
                ..budget(tax)
            }),
            None
        );
    }

    #[test]
    fn flexible_science_uses_wealth_restored_by_entertainers() {
        // Zululand, seed 73014, turn 319. Before assigning entertainers,
        // even full tax projected a loss. The same cities after calming
        // support 30% science, with 10% luxury throughout.
        let choose = |options: [(i32, i32, i32, usize); 4]| {
            flexible_tax(&Economy::default(), 10, 100, 90, 218, 0, |tax| {
                let (science, city_gold, coinage, disordered_cities) =
                    options[((90 - tax) / 10) as usize];
                BudgetForecast {
                    science,
                    city_gold,
                    coinage,
                    building_upkeep: 53,
                    unit_upkeep: 104,
                    disordered_cities,
                    ..BudgetForecast::default()
                }
            })
        };
        let before = [
            (0, 72, 47, 8),
            (5, 64, 44, 9),
            (17, 55, 47, 8),
            (19, 52, 47, 8),
        ];
        let after = [
            (0, 142, 76, 0),
            (9, 103, 68, 3),
            (31, 109, 76, 0),
            (40, 97, 76, 0),
        ];
        assert_eq!(choose(before), None);
        let (tax, budget) = choose(after).unwrap();
        assert_eq!((tax, budget.science, budget.net_gold()), (60, 40, 16));
        assert_eq!(choose(after.map(|(s, g, _, d)| (s, g, 0, d))), None);
    }

    #[test]
    fn flexible_science_wealth_can_pay_for_one_safe_turn_but_cannot_fund_an_ongoing_deficit() {
        let policy = Economy::default();
        let budget = |coinage| BudgetForecast {
            building_upkeep: 95,
            coinage,
            ..BudgetForecast::default()
        };
        assert!(science_affordable(&policy, 128, budget(95)));
        assert!(!science_affordable(&policy, 127, budget(95)));
        assert!(!science_affordable(&policy, 128, budget(94)));
        assert!(!science_affordable(&policy, 127, budget(1000)));
        // When the cash already covers 20 turns, surplus Wealth is immaterial.
        assert!(science_affordable(&policy, 1933, budget(0)));
    }

    #[test]
    fn flexible_science_respects_rate_caps_and_saves_gold_on_rounding_ties() {
        let policy = Economy {
            science_floor: 70,
            ..Economy::default()
        };
        let (tax, _) = flexible_tax(&policy, 10, 50, 50, 100, 0, |tax| {
            assert!(split(10, tax, 50).is_some());
            BudgetForecast {
                science: 90 - tax,
                ..BudgetForecast::default()
            }
        })
        .unwrap();
        assert_eq!(tax, 40);
        let (tax, _) = flexible_tax(&Economy::default(), 20, 80, 80, 100, 0, |tax| {
            BudgetForecast {
                science: i32::from(tax < 80),
                city_gold: tax / 10,
                ..BudgetForecast::default()
            }
        })
        .unwrap();
        assert_eq!(tax, 70);
    }

    #[test]
    fn the_science_floor_holds_while_the_treasury_carries_it() {
        // Breaking even at the floor: only with the 33 kept in hand.
        assert!(floor_carried(&Economy::default(), 33, 0));
        assert!(!floor_carried(&Economy::default(), 32, 4));
        // A loss of 5 a turn for 20 turns needs 100 beyond the 33 kept.
        assert!(floor_carried(&Economy::default(), 133, -5));
        assert!(!floor_carried(&Economy::default(), 132, -5));
    }

    #[test]
    fn ledger_gold_preserves_stacking_rounding_and_anarchy_semantics() {
        let bonus = |buildings: &[Building], gov: Government| -> i32 {
            buildings
                .iter()
                .map(|&b| {
                    civcraft_sim::agent_api::published_building_effects(b, Some(gov)).gold_bonus_pct
                })
                .sum()
        };
        assert_eq!(bonus(&[Building::PALACE], Government::DESPOTISM), 0);
        assert_eq!(bonus(&[Building::PALACE], Government::MONARCHY), 0);
        assert_eq!(bonus(&[Building::PALACE], Government::REPUBLIC), 0);
        assert_eq!(
            bonus(
                &[
                    Building::MARKETPLACE,
                    Building::BANK,
                    Building::STOCK_EXCHANGE,
                    Building::PALACE,
                ],
                Government::DESPOTISM
            ),
            150
        );

        let ledger = Ledger {
            cities: vec![
                (
                    17,
                    bonus(
                        &[Building::MARKETPLACE, Building::PALACE],
                        Government::DESPOTISM,
                    ),
                ),
                (9, bonus(&[Building::BANK], Government::DESPOTISM)),
                (0, bonus(&[Building::MARKETPLACE], Government::DESPOTISM)), // disorder
            ],
            building_upkeep: 4,
            unit_upkeep: 2,
            anarchy: false,
            taxmen: 0,
            fund: 0,
        };
        // Integer truncation at each step: (17*40/100=6) * 150/100 = 9; (9*40/100=3) * 150/100 = 4.
        assert_eq!(ledger.gold(40), 13);

        let anarchy = Ledger {
            anarchy: true,
            taxmen: 6,
            ..ledger
        };
        assert_eq!(anarchy.gold(100), 0);
    }
}
