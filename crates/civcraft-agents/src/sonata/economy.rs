//! E15, every turn: the luxury, tax and science rates, entertainers in
//! cities the luxury cannot calm, and a guard against forced upkeep losses;
//! with the gold forecast they need and E8's disorder trigger.
//!
//! The view gives each city's trade but not the seat's income or upkeep, so
//! gold is forecast here: each city's trade at the tax rate, raised by its
//! Marketplace, Bank, Stock Exchange and (under Despotism and Monarchy)
//! Palace, less the buildings' upkeep and the units' gold upkeep beyond the
//! government's free support. What that misses (free upkeep, rounding,
//! taxmen) is learnt from the treasury: each
//! turn the gap between the forecast and the real change is folded into a
//! residual kept in memory.

use super::Actor;
use super::builds::{self, CityState, EmpireState, Genus};
use super::constants::{
    ANARCHY_SPARE_TURNS, ARRANGE_FOOD, ARRANGE_MARGIN, ARRANGE_MOVES, ARRANGE_STARVING_FOOD,
    ENTERTAINER_COST, GROW_FOOD_FLOOR, GUARD_MARGIN, MAX_DISBANDS_PER_TURN, MAX_SALES_PER_TURN,
    RESERVE_REFILL_TURNS, RESERVE_TURNS, RESIDUAL_LEARN, RUSH_RESERVE_GOLD, TAXMAN_GOLD,
    TREASURY_FLOOR, UNIT_CARRY_TURNS, UNIT_SUPPORT,
};
use super::geometry::{self, Grid};
use super::memory::{Memory, Role};
use super::profile::Economy;
use super::sites::tile_weights;
use super::strategy;
use civcraft_sim::agent_api::{Building, CityId, Command, Government, OwnUnit, SeatView};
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
        let palace = if government == Government::DESPOTISM {
            75
        } else if government == Government::MONARCHY {
            50
        } else {
            0
        };
        let mut cities = Vec::new();
        let mut building_upkeep = 0;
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
            let bonus = 50
                * [
                    Building::MARKETPLACE,
                    Building::BANK,
                    Building::STOCK_EXCHANGE,
                ]
                .into_iter()
                .filter(|&building| has(building))
                .count() as i32
                + if has(Building::PALACE) { palace } else { 0 };
            building_upkeep += details
                .buildings
                .iter()
                .map(|building| building.data().upkeep.max(0))
                .sum::<i32>();
            let trade = if details.mood.disorder {
                0
            } else {
                details.trade
            };
            cities.push((trade, bonus));
        }
        Self {
            cities,
            building_upkeep,
            unit_upkeep: unit_gold(view, government),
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
        (self.charged_building_upkeep() + self.unit_upkeep + residual).max(0)
    }

    /// The buildings' upkeep the game charges: none in anarchy (wave 14;
    /// the rules' `building_upkeep_anarchy`).
    fn charged_building_upkeep(&self) -> i32 {
        if self.anarchy {
            0
        } else {
            self.building_upkeep
        }
    }

    /// The buildings' gold upkeep per turn (none of it is charged in
    /// anarchy).
    pub(crate) fn building_upkeep(&self) -> i32 {
        self.building_upkeep
    }

    /// The upkeep under `government` instead, with its unit support.
    pub(crate) fn upkeep_under(
        &self,
        view: &SeatView<'_>,
        government: Government,
        residual: i32,
    ) -> i32 {
        (self.building_upkeep + unit_gold(view, government) + residual).max(0)
    }

    pub(crate) fn net(&self, tax: i32, residual: i32) -> i32 {
        self.gold(tax) + self.taxmen - self.upkeep(residual)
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

/// The gold the seat's units would cost each turn under `government`: one
/// `UNIT_SUPPORT` charge for each unit beyond the cities' free support.
pub(crate) fn unit_gold(view: &SeatView<'_>, government: Government) -> i32 {
    unit_gold_with(view, government, 0)
}

/// The units' gold upkeep under `government` with `extra` more units.
pub(crate) fn unit_gold_with(view: &SeatView<'_>, government: Government, extra: i32) -> i32 {
    let Some(&(_, town, city, metropolis, cost)) =
        UNIT_SUPPORT.iter().find(|row| row.0 == government)
    else {
        return 0;
    };
    let free: i32 = view
        .cities()
        .iter()
        .map(|own| match own.size {
            ..=6 => town,
            7..=12 => city,
            _ => metropolis,
        })
        .sum();
    (view.units().len() as i32 + extra - free).max(0) * cost
}

/// Wave 6B: how many units the seat can keep without raising taxes past
/// E9's affordability: the cities' free support, and as many more as the
/// spare gold pays for, or the treasury beyond `RUSH_RESERVE_GOLD` for
/// `UNIT_CARRY_TURNS` (E7's test for one more defender). `None` under a
/// government the support table does not name (no limit is known).
pub(crate) fn unit_capacity(view: &SeatView<'_>, memory: &Memory) -> Option<i32> {
    let &(_, town, city, metropolis, cost) =
        UNIT_SUPPORT.iter().find(|row| row.0 == view.government())?;
    let free: i32 = view
        .cities()
        .iter()
        .map(|own| match own.size {
            ..=6 => town,
            7..=12 => city,
            _ => metropolis,
        })
        .sum();
    let paid = if cost > 0 {
        (spare_gold(view, memory).max(0) / cost)
            .max((view.treasury() - RUSH_RESERVE_GOLD).max(0) / (cost * UNIT_CARRY_TURNS))
    } else {
        0
    };
    Some(free + paid)
}

/// A split of the trade (science, tax, luxury) the government allows.
pub(crate) fn split(luxury: i32, tax: i32, max: i32) -> Option<[i32; 3]> {
    let rates = [100 - luxury - tax, tax, luxury];
    rates
        .iter()
        .all(|rate| (0..=max).contains(rate) && rate % 10 == 0)
        .then_some(rates)
}

/// The highest tax with this luxury that leaves science at `SCIENCE_FLOOR`
/// or more, within the government's maximum rate and in its 10-point steps;
/// `None` when no such split exists.
pub(crate) fn floor_tax(policy: &Economy, luxury: i32, max: i32) -> Option<i32> {
    (0..=100 - luxury)
        .rev()
        .step_by(10)
        .find(|&tax| split(luxury, tax, max).is_some_and(|rates| rates[0] >= policy.science_floor))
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
pub(crate) fn upkeep_room(
    policy: &Economy,
    ledger: &Ledger,
    luxury: i32,
    max: i32,
    treasury: i32,
    residual: i32,
) -> i32 {
    let need = ledger.reserve_need(treasury, residual).max(0);
    let floor = ledger.net(build_tax(policy, luxury, max), residual);
    let full = ledger.net(
        tax_cap(luxury, max)
            .unwrap_or(0)
            .min(policy.build_tax_cap()),
        residual,
    ) - need;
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

/// Gold per turn left for new upkeep (E9's affordability test): the net at
/// the tax E9 may count on, beyond the reserve's need. The reserve here
/// leaves out E10's revolution fund (wave 8A): saving for a better
/// government raises the tax (E15) but does not stop E7 or E9 from paying
/// for the units a defence or a planned strike needs.
pub(crate) fn spare_gold(view: &SeatView<'_>, memory: &Memory) -> i32 {
    let mut ledger = Ledger::for_seat(view, memory);
    ledger.fund = 0;
    upkeep_room(
        &memory.profile.economy,
        &ledger,
        view.rates()[2],
        view.max_rate(),
        view.treasury(),
        memory.economy.gold_residual,
    )
}

/// What last turn taught, before the review: the forecast's error goes
/// into the residual, and E8's count of turns with a city rioting.
pub(crate) fn observe(view: &SeatView<'_>, memory: &mut Memory) {
    if view.cities().is_empty() {
        return;
    }
    learn(view, memory);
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
        arrange_cities(actor);
        set_rates(actor, memory);
        calm_cities(actor);
        pay_anarchy(actor, memory);
        guard_treasury(actor, memory);
    }
    let view = actor.view();
    let ledger = Ledger::new(&view);
    memory.economy.ledger_turn = turn;
    memory.economy.last_treasury = view.treasury();
    memory.economy.predicted_net = ledger.net(view.rates()[1], memory.economy.gold_residual);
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
fn arrange_cities(actor: &mut Actor<'_, '_>) {
    let grid = Grid::new(&actor.view());
    let seat = actor.view().seat();
    let capital = capital(&actor.view());
    for city in actor.view().cities() {
        let mut refused: BTreeSet<(i32, i32)> = BTreeSet::new();
        for _ in 0..ARRANGE_MOVES {
            let view = actor.view();
            let Some(details) = view.city_details(city.id) else {
                break;
            };
            let state = CityState::from_details(&view, grid, &city, &details, capital);
            let has = |building| details.buildings.contains(&building);
            let capped = (details.size >= 12 && !has(Building::HOSPITAL))
                || (details.size >= 6 && !has(Building::AQUEDUCT) && !state.fresh_water);
            // Wave 7B: a starving city weighs food most, so it works its
            // way out of the deficit before it loses a citizen.
            let food_weight = if details.food_surplus < 0 {
                ARRANGE_STARVING_FOOD
            } else if capped {
                1.0
            } else {
                ARRANGE_FOOD
            };
            let score = |(f, s, t): (i32, i32, i32)| {
                food_weight * f64::from(f) + 2.0 * f64::from(s) + f64::from(t)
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
    let need = ledger.reserve_need(view.treasury(), residual);
    let policy = rate_policy(*policy, ledger.fund, view.treasury());
    let Some(tax) = rates_tax(&policy, luxury, max, view.treasury(), need, |tax| {
        ledger.net(tax, residual)
    }) else {
        return;
    };
    // Compare the rate decision on this same ledger, including turns on
    // which the chosen rates were already in force.
    let baseline = Economy::default();
    if (policy.science_floor, policy.deficit_cover_turns)
        != (baseline.science_floor, baseline.deficit_cover_turns)
        && let Some(usual) = rates_tax(&baseline, luxury, max, view.treasury(), need, |tax| {
            ledger.net(tax, residual)
        })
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
        && rates != view.rates()
    {
        let note = format!(
            "science {} tax {} luxury {} need {} fund {} gold {} building upkeep {} unit upkeep {} residual {} trade gold {} units {}",
            rates[0],
            rates[1],
            rates[2],
            need,
            ledger.fund,
            view.treasury(),
            ledger.building_upkeep,
            ledger.unit_upkeep,
            residual,
            ledger.gold(100),
            view.units().len()
        );
        if actor.apply(Command::SetRates(rates)) {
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

/// Wave 8C: whether the treasury can pay a net of `net` gold a turn (a
/// loss when negative) for `DEFICIT_COVER_TURNS` turns and keep
/// `RUSH_RESERVE_GOLD` and `TREASURY_FLOOR`.
fn floor_carried(policy: &Economy, treasury: i32, net: i32) -> bool {
    treasury + net.min(0) * policy.deficit_cover_turns >= RUSH_RESERVE_GOLD + TREASURY_FLOOR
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
        let Some(moods) = view.mood_forecast(rates) else {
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

/// Sells a building (the least worth per gold of upkeep, at most
/// `MAX_SALES_PER_TURN`), or failing that disbands a reserve unit or a
/// city's spare soldier (at most `MAX_DISBANDS_PER_TURN`), while the
/// treasury would end the turn below `TREASURY_FLOOR + GUARD_MARGIN` at the
/// rates set (the margin covers the forecast's error): a sale we choose instead of the
/// game's random forced loss.
fn guard_treasury(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let residual = memory.economy.gold_residual;
    let mut sold: BTreeSet<CityId> = BTreeSet::new();
    let mut freed = 0;
    let mut sales = 0;
    for _ in 0..MAX_SALES_PER_TURN + MAX_DISBANDS_PER_TURN {
        let view = actor.view();
        // Wave 14: in anarchy the forecast is the units' gold less the
        // taxmen's, with no tax to misjudge, so no margin is kept (with it
        // the guard disbanded 12 of 23 units in a scenario anarchy).
        let (residual, margin) = if view.government() == Government::ANARCHY {
            (0, 0)
        } else {
            (residual, GUARD_MARGIN)
        };
        let projected = view.treasury() + Ledger::new(&view).net(view.rates()[1], residual) + freed;
        if projected >= TREASURY_FLOOR + margin {
            return;
        }
        if let Some((city, building)) = (sales < MAX_SALES_PER_TURN)
            .then(|| sale(&view, memory, &sold))
            .flatten()
        {
            sold.insert(city);
            sales += 1;
            if actor.apply(Command::SellBuilding(city, building)) {
                continue;
            }
        }
        // Nothing to sell: a reserve unit (or an explorer) and its upkeep,
        // if units cost gold at all.
        let view = actor.view();
        let saving = if Ledger::new(&view).unit_upkeep > 0 {
            UNIT_SUPPORT
                .iter()
                .find(|row| row.0 == view.government())
                .map_or(1, |row| row.4)
        } else {
            return;
        };
        let units = view.units();
        let reserve = units.iter().find(|unit| {
            unit.kind.is_military()
                && memory
                    .assignment(unit.id)
                    .is_some_and(|job| matches!(job.role, Role::Reserve | Role::Explore))
        });
        // No reserve: the weakest soldier of the city holding the most,
        // never its last. A loss we choose beats the game's random one.
        let unit = reserve.or_else(|| {
            let cities = view.cities();
            let in_city = |unit: &&OwnUnit| {
                unit.kind.is_military()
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
        freed += saving;
    }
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
        .filter_map(|city| Some((city, CityState::read(view, grid, city, capital)?)))
        .flat_map(|(city, state)| {
            state
                .buildings
                .iter()
                .copied()
                .filter(|&building| {
                    builds::genus(building) == Genus::Improvement && building.data().upkeep > 0
                })
                .map(|building| {
                    let worth = builds::value(building, &state, &empire).map_or(0.0, |(_, v)| v);
                    (worth / f64::from(building.data().upkeep), city.id, building)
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
    fn splits_respect_the_maximum_rate_and_steps() {
        assert_eq!(split(0, 60, 60), Some([40, 60, 0]));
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
                assert_eq!(rates[0], SCIENCE_FLOOR, "luxury {luxury} max {max}");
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
        for luxury in [0, 20, 40] {
            let tax = build_tax(&Economy::default(), luxury, 60);
            assert_eq!(split(luxury, tax, 60).unwrap()[0], SCIENCE_FLOOR);
        }
        // A treasury below the rush reserve and the treasury floor (33)
        // carries nothing, and owes the reserve's refill (100 - 30 over 10
        // turns, 7): the net at the floor tax less 7.
        assert_eq!(ledger.reserve_need(30, 0), 7);
        assert_eq!(upkeep_room(&Economy::default(), &ledger, 0, 60, 30, 0), 43);
        assert_eq!(upkeep_room(&Economy::default(), &ledger, 20, 60, 30, 0), 23);
        assert_eq!(upkeep_room(&Economy::default(), &ledger, 40, 60, 30, 0), 3);
        // A full reserve (100) carries 67 / 20 = 3 more a turn at the floor
        // for 20 turns, so E15 still holds the floor.
        assert_eq!(ledger.reserve_need(100, 0), 0);
        assert_eq!(upkeep_room(&Economy::default(), &ledger, 0, 60, 100, 0), 50);
        assert_eq!(
            upkeep_room(&Economy::default(), &ledger, 20, 60, 100, 0),
            33
        );
        assert_eq!(
            upkeep_room(&Economy::default(), &ledger, 40, 60, 100, 0),
            13
        );
        // More treasury carries more, but never past the net at the
        // highest legal tax up to the build tax ceiling (60 here, net 50).
        assert_eq!(
            upkeep_room(&Economy::default(), &ledger, 40, 60, 433, 0),
            30
        );
        assert_eq!(
            upkeep_room(&Economy::default(), &ledger, 20, 60, 433, 0),
            50
        );
        assert_eq!(
            upkeep_room(&Economy::default(), &ledger, 40, 60, 10_000, 0),
            50
        );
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
    fn the_science_floor_holds_while_the_treasury_carries_it() {
        // Breaking even at the floor: only with the 33 kept in hand.
        assert!(floor_carried(&Economy::default(), 33, 0));
        assert!(!floor_carried(&Economy::default(), 32, 4));
        // A loss of 5 a turn for 20 turns needs 100 beyond the 33 kept.
        assert!(floor_carried(&Economy::default(), 133, -5));
        assert!(!floor_carried(&Economy::default(), 132, -5));
    }
}
