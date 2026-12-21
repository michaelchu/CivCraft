//! The strategy layer: posture (E8), research direction (E16) and
//! government (E10), decided at a review every `REVIEW_TURNS` or early on a
//! trigger: a city lost, a new government available, a campaign ended, a
//! war begun or ended, debt, or a city rioting `RECOVER_DISORDER_TURNS`
//! turns running.

use super::Actor;
use super::constants::{
    ANARCHY_SPARE_TURNS, ANARCHY_TAXMAN_SHARE, GOLD_HURRY_GOVERNMENTS, GOLD_HURRY_SHARE,
    HORIZON_MIN, OPENING_CITIES, RECOVER_DISORDER_TURNS, REVIEW_TURNS, REVOLT_STRIKE_WANTED,
    SWITCH_MARGIN, TAXMAN_FOOD, TAXMAN_GOLD, TREASURY_FLOOR, WAR_ANARCHY_FACTOR, WEARINESS_SHARE,
    WEARY_GOVERNMENTS,
};
use super::economy::{Ledger, floor_tax};
use super::memory::{Dropped, Memory, Posture};
use super::plans::frontier_near;
use super::plans::is_land_military;
use super::research::{Knowledge, Research};
use super::sites::good_site_remains;
use super::{audit, defense, diplomacy, rivals, war};
use civcraft_sim::agent_api::{
    BudgetForecast, Command, Government, GovernmentEstimate, Pact, Pending, SeatView, Tech,
};

/// Wave 8A, E8: at war, or at peace with a rival that took cities from us
/// in a war whose memory has not yet faded (`lost_in_war`, halved at each
/// review in peace). The classic AI broke most peace treaties Sonata asked
/// for within ten turns; a seat that went back to expanding at once met
/// the next attack with its garrisons thinned (seed 31 lost eight cities
/// across three short wars).
pub(crate) fn war_footing(view: &SeatView<'_>, memory: &Memory) -> bool {
    view.relations().iter().any(|relation| {
        relation.pact == Pact::War
            || memory
                .diplomacy
                .book(relation.rival)
                .is_some_and(|book| book.lost_in_war > 0)
    })
}

/// How far from our cities E8 looks for a site good enough to keep
/// expanding.
const EXPAND_RADIUS: i32 = 7;

/// Whether the seat is at war with a nation it has met.
pub(crate) fn at_war(view: &SeatView<'_>) -> bool {
    view.relations()
        .iter()
        .any(|relation| relation.pact == Pact::War)
}

/// Runs a review if one is due, after noting this turn's triggers.
pub(crate) fn review(actor: &mut Actor<'_, '_>, memory: &mut Memory, dropped: Dropped) {
    let view = actor.view();
    let turn = view.turn();
    let cities = u16::try_from(view.cities().len()).unwrap_or(u16::MAX);
    let available = government_mask(&view.available_governments());
    if cities < memory.city_count {
        memory.city_lost = true;
        memory.review_due = true;
    }
    if available & !memory.governments_seen != 0 {
        memory.review_due = true;
    }
    if dropped.campaigns > 0 {
        memory.review_due = true;
    }
    // Recover's conditions call a review at once, and so does their end;
    // so does a war that begins or ends.
    if (memory.posture == Posture::Recover) != recover_due(&view, memory) {
        memory.review_due = true;
    }
    if (memory.posture == Posture::War) != war_footing(&view, memory) {
        memory.review_due = true;
    }
    memory.city_count = cities;
    memory.governments_seen = available;
    if turn < memory.next_review && !memory.review_due {
        // A revolution chosen at the last review and waiting only for its
        // anarchy's gold need not wait for the next review (E10 decides
        // only at a review).
        switch_government(actor, memory, turn, false);
        return;
    }
    // E14 learns from what each rival did since the last review; E13
    // proposes an offensive before choosing posture. Campaign review
    // rechecks the same objective after assigning the home guard.
    rivals::learn(&view, memory);
    war::decide(actor, memory);
    let view = actor.view();
    let posture = decide_posture(&view, memory);
    let previous = memory.posture;
    if posture != previous {
        memory.posture = posture;
        memory.posture_since = turn;
    }
    memory.next_review = turn + REVIEW_TURNS;
    memory.review_due = false;
    memory.city_lost = false;
    // A goal holds until it is reached: changing course loses the bulbs
    // put into an advance off the new path. Wave 8A: except for a goal that
    // allows a better government, which replaces a held goal that does not
    // (a held Construction goal kept seed 17 from Monarchy for 60 turns).
    let held = memory
        .research_goal
        .filter(|&goal| !Knowledge::new(&view).knows(goal));
    let research = Research::new(&view, memory);
    let report = research.specialization(&view);
    let goal = if memory.director.enabled {
        let (selected, reasoning) = research.directed_goal(&view, held);
        actor.turn.trace("research_route", &reasoning);
        selected
    } else {
        match (held, research.goal(&view)) {
            (Some(held), Some(fresh))
                if research.unlocks_better_government(fresh)
                    && !research.unlocks_better_government(held) =>
            {
                Some(fresh)
            }
            (Some(held), _) => Some(held),
            (None, fresh) => fresh,
        }
    };
    actor.turn.trace("civilization_strategy", &report);
    let new_goal = (goal != memory.research_goal).then_some(goal);
    memory.research_goal = goal;
    if posture != previous {
        actor
            .turn
            .trace("posture", &format!("{previous:?} to {posture:?}"));
    }
    if let Some(goal) = new_goal {
        let name = goal.map_or("none", |goal| goal.name());
        actor.turn.trace("research_goal", name);
    }
    // Wave 11: the harness's founding check reads this.
    audit::expansion(actor, memory, posture, EXPAND_RADIUS);
    switch_government(actor, memory, turn, true);
    // E11: deals proposed once the stance for the coming turns is set.
    // Do not sign a deal with the proposed target or spend its reserve
    // before current garrisons and campaign feasibility have been checked.
    if memory.proposed_war.is_none() {
        diplomacy::propose(actor, memory);
    }
}

/// Starts E10's revolution when one is due. At a review the wanted
/// government is chosen afresh and remembered; between reviews only that
/// one is started, once its anarchy's gold is in hand.
fn switch_government(actor: &mut Actor<'_, '_>, memory: &mut Memory, turn: u32, at_review: bool) {
    if at_review {
        let view = actor.view();
        let ledger = Ledger::new(&view);
        memory.diplomacy.government_wanted = wanted_government(&view, memory, &ledger);
        let note = government_note(&view, memory);
        let budget_note = memory
            .diplomacy
            .government_wanted
            .filter(|_| memory.profile.planning.government_budget || memory.director.enabled)
            .and_then(|g| {
                let (rates, budget) = sustainable_budget(&view, memory, g)?;
                Some(format!(
                    "{} science {} tax {} luxury {} net {} support {}",
                    g.name(),
                    rates[0],
                    rates[1],
                    rates[2],
                    budget.net_gold(),
                    budget.unit_upkeep
                ))
            });
        let gains = (view.government() == Government::DESPOTISM).then(|| {
            government_gains(&view, memory)
                .iter()
                .map(|(g, v)| format!("{} {:.0}", g.name(), v))
                .collect::<Vec<_>>()
                .join(", ")
        });
        if let Some(note) = note {
            actor.turn.trace("government_values", &note);
        }
        if let Some(gains) = gains {
            actor.turn.trace("government_gains", &gains);
        }
        if let Some(note) = budget_note {
            actor.turn.trace("profile_government", &note);
        }
    }
    let view = actor.view();
    let Some(government) = government_switch(&view, memory)
        .filter(|&government| memory.diplomacy.government_wanted == Some(government))
    else {
        return;
    };
    let from = view.government().name();
    let note = format!(
        "{from} to {} (bill {}, gold {}, units {})",
        government.name(),
        anarchy_bill(&view, memory),
        view.treasury(),
        view.unit_gold_under(Government::ANARCHY)
    );
    if actor.apply(Command::Government(government)) {
        actor.turn.trace("government", &note);
        memory.asked_government = Some(government);
        memory.government_since = turn;
        memory.diplomacy.government_wanted = None;
    }
}

/// E8's Recover conditions: debt, a city rioting two turns running, or a
/// city lost since the last review. A city lost while we are at war is the
/// war's (this step's own): the War posture answers it with soldiers, where
/// Recover would stop them, and alternating the two every turn of a losing
/// war left its cities short of defenders. Rioting still calls Recover at
/// war: a 12-game run that kept War through war-weariness riots lost more
/// cities, not fewer.
fn recover_due(view: &SeatView<'_>, memory: &Memory) -> bool {
    view.treasury() < 0
        || memory.economy.disorder_turns >= RECOVER_DISORDER_TURNS
        || ((memory.city_lost || (memory.director.enabled && memory.director.recovering))
            && !war_footing(view, memory))
}

/// E8.
fn decide_posture(view: &SeatView<'_>, memory: &Memory) -> Posture {
    if recover_due(view, memory) {
        Posture::Recover
    } else if memory.proposed_war.is_some() || war_footing(view, memory) {
        Posture::War
    } else if memory.director.enabled
        && memory.director.priorities.expansion < 30
        && !view.cities().is_empty()
    {
        Posture::Build
    } else if view.cities().is_empty()
        || good_site_remains(
            view,
            memory,
            EXPAND_RADIUS,
            memory.profile.expansion.site_min_score,
        )
        || opening(view)
    {
        Posture::Expand
    } else {
        Posture::Build
    }
}

/// Wave 11, E8: the opening, while the seat holds fewer than
/// `OPENING_CITIES` cities and unexplored land lies near them; its sites
/// are still to be seen.
fn opening(view: &SeatView<'_>) -> bool {
    let cities = view.cities();
    cities.len() < OPENING_CITIES && frontier_near(view, &cities, &view.units())
}

fn government_mask(governments: &[Government]) -> u16 {
    governments
        .iter()
        .filter(|government| government.index() < 16)
        .fold(0, |mask, government| mask | 1 << government.index())
}

fn overthrown(memory: &Memory, government: Government) -> bool {
    government.index() < 16 && memory.overthrown & (1 << government.index()) != 0
}

/// The war weariness rating of a government (zero for most).
fn weariness(government: Government) -> f64 {
    WEARY_GOVERNMENTS
        .iter()
        .find(|(weary, _)| *weary == government)
        .map_or(0.0, |&(_, rating)| rating)
}

/// Civ III's expected anarchy, as the view gives it (wave 8A): two turns
/// for a Religious civilization, otherwise the mean of the random length
/// (`(2 · (2 + min(cities / 4, 3)) + 5 + 1) / 2`, at least 3 and at most
/// 9), capped by the difficulty's maximum transition time for a computer
/// seat. Before wave 8A the agent worked the mean out itself and missed the
/// cap.
fn anarchy_turns(view: &SeatView<'_>) -> f64 {
    f64::from(view.expected_anarchy_turns().max(0))
}

/// Whether `government` lets gold hurry production (BIQ GOVT `hurrying`).
fn gold_hurry(government: Government) -> bool {
    GOLD_HURRY_GOVERNMENTS.contains(&government)
}

/// E10's per-turn `V` of one estimate: food + shields + trade, less the
/// gold our units would cost under it beyond its free support (wave 6B:
/// under Republic, with one free unit a town, a seat holding two or three
/// soldiers a city taxed at 100% and researched nothing), plus
/// `GOLD_HURRY_SHARE` of the shields where gold may hurry production (wave
/// 8A: under Despotism the treasury buys nothing, and 100 to 400 gold sat
/// idle while besieged cities fell). Counted on shields, not trade, so the
/// trade bonus of The Republic does not count twice.
fn estimate_value(view: &SeatView<'_>, estimate: &GovernmentEstimate) -> f64 {
    let hurry = if gold_hurry(estimate.government) {
        GOLD_HURRY_SHARE * f64::from(estimate.shields)
    } else {
        0.0
    };
    f64::from(
        estimate.food + estimate.shields + estimate.trade
            - view.unit_gold_under(estimate.government),
    ) + hurry
}

/// Wave 8A: E10's `V` of the anarchy on the way: its food and shields (its
/// trade buys nothing: no tax and no science), less the units' gold (none:
/// Anarchy supports every unit free), plus the building upkeep it does not
/// charge.
fn anarchy_value(view: &SeatView<'_>, ledger: &Ledger) -> f64 {
    let estimate = view.government_estimate(Government::ANARCHY);
    f64::from(
        estimate.food + estimate.shields - view.unit_gold_under(Government::ANARCHY)
            + ledger.building_upkeep(),
    )
}

/// Wave 8A, E10's test: a switch from `now` to `then` repays its anarchy
/// within the terms' horizon (the gain over it beats what the anarchy
/// loses, `anarchy` per turn for `turns` turns, by `SWITCH_MARGIN`), and the
/// gain is above zero and at least the terms' share of `now`, so noise does
/// not call a revolution ([`repay_terms`]). Before wave 8A the anarchy was charged all of `now` for each
/// of its turns, though food and shields go on through it, and the gain
/// counted over 30 turns, though it lasts the rest of the game.
fn repays(now: f64, then: f64, anarchy: f64, turns: f64, terms: RepayTerms) -> bool {
    let gain = then - now;
    let loss = (now - anarchy).max(0.0);
    gain > 0.0
        && gain >= terms.min_gain * now
        && gain * terms.horizon > turns * loss * (1.0 + SWITCH_MARGIN)
}

/// Wave 14: the terms of [`repays`]: the turns the gain is counted over
/// and the least gain worth a revolution.
#[derive(Clone, Copy)]
struct RepayTerms {
    horizon: f64,
    min_gain: f64,
}

/// Wave 14, E10: the gain counts over the turns left in the game, at least
/// `HORIZON_MIN` (a government kept to the end serves all of them; before
/// wave 14 a fixed 60, then 100, left Sonata in Despotism in half its
/// games); leaving Despotism asks no `GOV_MIN_GAIN`, as the estimate holds
/// today's tiles and units, and Despotism's tile penalty and Monarchy's
/// support both move Monarchy's way as cities grow.
fn repay_terms(view: &SeatView<'_>, memory: &Memory) -> RepayTerms {
    let left = view.turn_limit().saturating_sub(view.turn());
    RepayTerms {
        horizon: f64::from(left).max(HORIZON_MIN),
        min_gain: if view.government() == Government::DESPOTISM {
            0.0
        } else {
            memory.profile.economy.gov_min_gain
        },
    }
}

/// E10's `V` for each government the view estimates ([`weighed_value`]).
fn government_values(view: &SeatView<'_>, memory: &Memory) -> Vec<(Government, f64)> {
    view.government_estimates()
        .into_iter()
        .map(|estimate| (estimate.government, weighed_value(view, memory, &estimate)))
        .collect()
}

/// `V` of one estimate ([`estimate_value`]) less `WEARINESS_SHARE` per war
/// weariness point. Wave 8A: always, not only at war: Sonata was at war in
/// 11 of the 12 games, and a government chosen in a quiet spell must serve
/// through the next war too (seed 5 took The Republic at peace on turn 95
/// and lost 19 cities in the wars that followed).
fn weighed_value(view: &SeatView<'_>, memory: &Memory, estimate: &GovernmentEstimate) -> f64 {
    let value = estimate_value(view, estimate).max(1.0);
    // On the budget policy, keep the penalty through wars and their
    // recovery period. In settled peace let the actual budget decide.
    if memory.profile.planning.government_budget && !war_footing(view, memory) {
        value
    } else {
        value * (1.0 - weariness(estimate.government) * WEARINESS_SHARE)
    }
}

/// Wave 8A, for E16: what each government other than ours and Anarchy,
/// known or not, would add to E10's `V` now (negative when less). The
/// view estimates any government from our own cities by the rules a person
/// can read, so research no longer leans on a stand-in table, which rated
/// Republic 60% above Despotism where its unit gold left it below.
pub(crate) fn government_gains(view: &SeatView<'_>, memory: &Memory) -> Vec<(Government, f64)> {
    let current = view.government();
    let now = weighed_value(view, memory, &view.government_estimate(current));
    Government::all()
        .filter(|&government| government != current && government != Government::ANARCHY)
        .map(|government| {
            let then = weighed_value(view, memory, &view.government_estimate(government));
            let gain = then - now;
            if (memory.profile.planning.government_budget || memory.director.enabled)
                && gain > 0.0
                && sustainable_budget(view, memory, government).is_none()
            {
                (government, 0.0)
            } else {
                (government, gain)
            }
        })
        .collect()
}

/// Whether the cities could stand `government`: at war, never a government
/// with war weariness (a cautious choice: luxury can offset it); and
/// never while a city is still rioting after this turn's rates and
/// entertainers, or would need more entertainers than it has workers to
/// spare.
fn bearable(view: &SeatView<'_>, government: Government) -> bool {
    if weariness(government) > 0.0 && at_war(view) {
        return false;
    }
    view.cities().iter().all(|city| {
        view.city_details(city.id).is_some_and(|details| {
            !details.mood.disorder && details.specialists[2] * 2 <= details.size.max(1)
        })
    })
}

/// Test the candidate's own legal tax ceiling at the planned science
/// floor. Higher luxury may restore output by preventing disorder. Avoid
/// funding a permanent switch with one-time cash or a temporary Wealth build.
fn sustainable_budget(
    view: &SeatView<'_>,
    memory: &Memory,
    government: Government,
) -> Option<([i32; 3], BudgetForecast)> {
    let policy = &memory.profile.economy;
    let max = government.max_rate();
    (0..=policy.luxury_cap.min(max))
        .step_by(10)
        .find_map(|luxury| {
            let tax = floor_tax(policy, luxury, max)?;
            let rates = [100 - luxury - tax, tax, luxury];
            let budget = view.recurring_budget_under(government, rates)?;
            (budget.disordered_cities == 0 && budget.net_gold() >= 0).then_some((rates, budget))
        })
}

/// A rejected first choice should not preclude a viable second one.
/// Stable ties use the same lower government index as the baseline.
fn first_viable(
    mut candidates: Vec<(Government, f64)>,
    preferences: Option<(Government, Government)>,
    mut check: impl FnMut(Government, f64) -> Result<(), &'static str>,
) -> Result<Government, &'static str> {
    // Catalog preferences can break close calls only. Payback and the
    // ability to support today's population and units use unmodified values.
    let rank = |&(g, value): &(Government, f64)| match preferences {
        Some((favorite, _)) if g == favorite => value * 1.015,
        Some((_, shunned)) if g == shunned => value * 0.985,
        _ => value,
    };
    candidates.sort_by(|a, b| {
        rank(b)
            .total_cmp(&rank(a))
            .then(a.0.index().cmp(&b.0.index()))
    });
    let mut reason = None;
    for (government, value) in candidates {
        match check(government, value) {
            Ok(()) => return Ok(government),
            Err(why) => {
                reason.get_or_insert(why);
            }
        }
    }
    Err(reason.unwrap_or("none_better"))
}

/// E10: the government worth a revolution, before asking whether the gold
/// for its anarchy is in hand: one that repays its anarchy ([`repays`]:
/// `(V_g − V_now) · horizon > anarchy_turns · (V_now − V_anarchy) · (1 +
/// SWITCH_MARGIN)`), that the cities could bear and whose upkeep (its unit
/// support included) the tax could carry. None during anarchy or within
/// `GOV_COMMIT_TURNS` of the last switch; never one that was overthrown,
/// and (wave 8A) never back to Despotism, which gains on no other
/// government but its free units (seed 5 left Republic for it at war, and
/// paid a second anarchy for Monarchy later).
pub(crate) fn wanted_government(
    view: &SeatView<'_>,
    memory: &Memory,
    ledger: &Ledger,
) -> Option<Government> {
    government_verdict(view, memory, ledger).ok()
}

/// [`wanted_government`], or the test that turned the best government down
/// (for the trace).
fn government_verdict(
    view: &SeatView<'_>,
    memory: &Memory,
    ledger: &Ledger,
) -> Result<Government, &'static str> {
    let current = view.government();
    if current == Government::ANARCHY
        || (memory.asked_government.is_some()
            && view.turn() < memory.government_since + memory.profile.economy.gov_commit_turns)
    {
        return Err("committed");
    }
    let estimates = view.government_estimates();
    let now = estimates
        .iter()
        .find(|estimate| estimate.government == current)
        .map(|estimate| weighed_value(view, memory, estimate))
        .ok_or("unknown")?;
    if now <= 0.0 {
        return Err("no_value");
    }
    let candidates: Vec<_> = estimates
        .iter()
        .filter(|estimate| {
            let government = estimate.government;
            government != current
                && government != Government::DESPOTISM
                && !overthrown(memory, government)
        })
        .map(|estimate| (estimate.government, weighed_value(view, memory, estimate)))
        .collect();
    if candidates.is_empty() {
        return Err("none_better");
    }
    // Wave 8A: at war the anarchy's loss counts `WAR_ANARCHY_FACTOR` times:
    // it stops the tax and the hurrying a war needs (seed 17 revolted for
    // Monarchy at war and lost a city as the anarchy ended). Wave 14: at
    // war with a nation, not on E8's war footing after a war lost; and no
    // revolution at all while an enemy at war could reach a city short of
    // its defenders ([`critical`]).
    if let Some(moment) = critical(view, memory) {
        return Err(moment);
    }
    let turns = anarchy_turns(view)
        * if at_war(view) {
            WAR_ANARCHY_FACTOR
        } else {
            1.0
        };
    let anarchy = anarchy_value(view, ledger);
    let terms = repay_terms(view, memory);
    if memory.profile.planning.government_budget || memory.director.enabled {
        let preferences = if memory.director.enabled {
            view.national_preferences().map(|n| (n.favorite, n.shunned))
        } else {
            None
        };
        return first_viable(candidates, preferences, |government, value| {
            if !repays(now, value, anarchy, turns, terms) {
                Err("no_repay")
            } else if !bearable(view, government) {
                Err("unbearable")
            } else if sustainable_budget(view, memory, government).is_none() {
                Err("unaffordable")
            } else {
                Ok(())
            }
        });
    }
    let (best, value) = candidates
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.index().cmp(&a.0.index())))
        .ok_or("none_better")?;
    let repays = repays(now, value, anarchy, turns, terms);
    // The income under `best`: today's top tax, scaled by its trade.
    let trade = |government| {
        estimates
            .iter()
            .find(|estimate| estimate.government == government)
            .map_or(0, |estimate| estimate.trade)
    };
    let cap = view.max_rate().min(100) / 10 * 10;
    let income = if trade(current) > 0 {
        i64::from(ledger.gold(cap)) * i64::from(trade(best)) / i64::from(trade(current))
    } else {
        0
    };
    let residual = memory.economy.gold_residual;
    let affordable = income >= i64::from(ledger.upkeep_under(view, best, residual));
    if !repays {
        Err("no_repay")
    } else if !affordable {
        Err("unaffordable")
    } else if !bearable(view, best) {
        Err("unbearable")
    } else {
        Ok(best)
    }
}

/// Wave 14, E10: a critical moment of a war, when no revolution starts: a
/// campaign under way, a strike force wanting at most
/// `REVOLT_STRIKE_WANTED` more attackers, or an enemy at war with us (barbarians included) could reach a city holding
/// fewer land defenders than E7 asks of it. The anarchy stops the hurrying
/// (Despotism's citizens included) that such a city needs.
fn critical(view: &SeatView<'_>, memory: &Memory) -> Option<&'static str> {
    // An offensive under way, or a strike force all but built: the anarchy
    // would stop its tax and leave it unpaid (the `sonata-buildup-siege`
    // force never went out after a revolution at turn 78).
    if memory
        .strike
        .is_some_and(|note| note.wanted <= REVOLT_STRIKE_WANTED)
    {
        return Some("strike");
    }
    let cities = view.cities();
    let units = view.units();
    defense::assess(view, memory, &cities)
        .iter()
        .filter(|threat| threat.war_arrival.is_some())
        .any(|threat| {
            let Some(city) = cities.iter().find(|city| city.id == threat.city) else {
                return false;
            };
            let standing = units
                .iter()
                .filter(|unit| is_land_military(unit.kind) && (unit.x, unit.y) == (city.x, city.y))
                .count();
            standing < threat.need
        })
        .then_some("defence")
}

/// The gold a revolution needs in hand: the anarchy's turns of unit
/// upkeep (none since 2026-12-15: Anarchy supports every unit free), when
/// the cities pay no tax, with
/// `ANARCHY_BILL_MARGIN` for the forecast's error. Wave 8A: buildings cost
/// nothing in anarchy (the rules' `building_upkeep_anarchy`), so they are
/// not charged; with them the bill came to 192 to 475 gold, more than most
/// treasuries held, and no revolution started. Wave 14: for
/// `ANARCHY_SPARE_TURNS` more than the mean (the length is random), less
/// `ANARCHY_TAXMAN_SHARE` of what taxmen could pay through it
/// ([`anarchy_taxmen_gold`]); the whole bill (seven
/// turns of 20 to 90 units) was never in hand in 11 of the 24 wave-13
/// games.
pub(crate) fn anarchy_bill(view: &SeatView<'_>, memory: &Memory) -> i32 {
    let turns = anarchy_turns(view).ceil() as i32 + ANARCHY_SPARE_TURNS;
    let taxmen =
        (ANARCHY_TAXMAN_SHARE * f64::from(anarchy_taxmen_gold(view, turns))).floor() as i32;
    let unpaid = (view.unit_gold_under(Government::ANARCHY) - taxmen).max(0);
    turns * unpaid + TREASURY_FLOOR + memory.profile.economy.anarchy_bill_margin
}

/// Wave 14: the gold a turn our cities' taxmen could make through an
/// anarchy of `turns` turns, each city keeping as many as its food in store
/// and surplus carry without starving (a taxman leaves a tile of about
/// `TAXMAN_FOOD` food), and at least one citizen on a tile. Anarchy wastes
/// every shield and all trade, but not a taxman's gold (E15 `pay_anarchy`).
fn anarchy_taxmen_gold(view: &SeatView<'_>, turns: i32) -> i32 {
    let turns = turns.max(1);
    view.cities()
        .iter()
        .filter_map(|city| view.city_details(city.id))
        .map(|details| {
            let food = details.food_surplus.max(0) * turns + details.food_stored.max(0);
            let workers = i32::try_from(details.worked_tiles.len()).unwrap_or(0);
            (food / (turns * TAXMAN_FOOD)).clamp(0, (workers - 1).max(0)) * TAXMAN_GOLD
        })
        .sum()
}

/// E15's revolution fund: the anarchy bill while a revolution is wanted.
/// Wave 14: wanted at the last review, so the saving holds between reviews
/// (recomputed each turn it came and went with a riot or a tax step, and
/// the treasury never filled).
pub(crate) fn revolution_fund(view: &SeatView<'_>, memory: &Memory) -> i32 {
    memory
        .diplomacy
        .government_wanted
        .filter(|_| view.government() != Government::ANARCHY)
        .map_or(0, |_| anarchy_bill(view, memory))
}

/// E10: the wanted government, once the treasury can pay for its anarchy.
fn government_switch(view: &SeatView<'_>, memory: &Memory) -> Option<Government> {
    memory.diplomacy.government_wanted?;
    let ledger = Ledger::new(view);
    wanted_government(view, memory, &ledger)
        .filter(|_| view.treasury() >= anarchy_bill(view, memory))
}

/// A trace of E10's numbers at a review: `V` now, the best other
/// government's `V`, the anarchy's `V` and turns, and the bill.
fn government_note(view: &SeatView<'_>, memory: &Memory) -> Option<String> {
    let current = view.government();
    if current == Government::ANARCHY {
        return None;
    }
    let ledger = Ledger::new(view);
    let values = government_values(view, memory);
    let now = values.iter().find(|(g, _)| *g == current)?.1;
    let best = values
        .iter()
        .filter(|&&(g, _)| g != current && g != Government::DESPOTISM && !overthrown(memory, g))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    Some(format!(
        "{} {:.0} best {} {:.0} anarchy {:.0} x {:.0} units {} taxmen {} bill {} gold {} wanted {} why {}",
        current.name(),
        now,
        best.0.name(),
        best.1,
        anarchy_value(view, &ledger),
        anarchy_turns(view),
        view.unit_gold_under(Government::ANARCHY),
        anarchy_taxmen_gold(view, anarchy_turns(view).ceil() as i32),
        anarchy_bill(view, memory),
        view.treasury(),
        memory
            .diplomacy
            .government_wanted
            .map_or("none", |g| g.name()),
        government_verdict(view, memory, &ledger)
            .err()
            .unwrap_or("yes"),
    ))
}

/// The government after an overthrow: the government last asked for is
/// marked as overthrown, then the best of the rest by E10's `V` is taken,
/// one the cities could bear first.
pub(crate) fn after_overthrow(view: &SeatView<'_>, memory: &mut Memory) -> Government {
    if let Some(asked) = memory.asked_government
        && asked.index() < 16
        && asked != Government::DESPOTISM
    {
        memory.overthrown |= 1 << asked.index();
    }
    let values = government_values(view, memory);
    let available = view.available_governments();
    let choice = values
        .iter()
        .filter(|(government, _)| {
            available.contains(government) && !overthrown(memory, *government)
        })
        .map(|&(government, value)| {
            let sustainable = !(memory.profile.planning.government_budget
                || memory.director.enabled)
                || sustainable_budget(view, memory, government).is_some();
            ((bearable(view, government), sustainable), value, government)
        })
        .max_by(|a, b| {
            a.0.cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(b.2.index().cmp(&a.2.index()))
        })
        .map(|(.., government)| government)
        .or_else(|| available.first().copied())
        .unwrap_or_else(|| view.government());
    memory.asked_government = Some(choice);
    memory.government_since = view.turn();
    choice
}

/// The advance to research next by E16.
pub(crate) fn research_pick(view: &SeatView<'_>, memory: &Memory) -> Option<Tech> {
    let choices = view.research_choices();
    Research::new(view, memory).best(view, memory.research_goal, &choices)
}

/// Steers research towards E16's goal (or, with none, the best choice).
/// The game researches the goal's prerequisites in turn and picks one at
/// random once a goal is reached, so the goal is sent again whenever the
/// advance under way is off its path; switching costs the bulbs already
/// put in, so it is not sent while the current advance is on the path.
pub(crate) fn choose_research(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let view = actor.view();
    let choices = view.research_choices();
    if choices.is_empty() {
        return;
    }
    let knowledge = Knowledge::new(&view);
    let goal = memory
        .research_goal
        .filter(|&goal| !knowledge.knows(goal))
        .or_else(|| research_pick(&view, memory));
    let Some(goal) = goal else {
        return;
    };
    if view.research_path(goal).contains(&view.researching()) {
        return;
    }
    if memory.director.enabled
        && choices.contains(&view.researching())
        && view
            .budget_at_rates(view.rates())
            .and_then(|b| view.research_turns_left(view.researching(), b.science))
            .is_some_and(|n| n <= 2)
    {
        return;
    }
    actor.apply(Command::Research(goal));
}

/// A free advance among `choices`: the best by E16, valued without its
/// cost (it is free), so the dearest of equal worth.
pub(crate) fn free_advance(view: &SeatView<'_>, memory: &Memory, choices: &[Tech]) -> Option<Tech> {
    let research = Research::new(view, memory);
    choices
        .iter()
        .map(|&tech| (research.unlocked_value(tech), view.tech_cost(tech), tech))
        .max_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then(a.1.cmp(&b.1))
                .then(b.2.0.cmp(&a.2.0))
        })
        .map(|(.., tech)| tech)
}

/// The free advance waiting in the view, if any.
pub(crate) fn pending_free_advance(view: &SeatView<'_>, memory: &Memory) -> Option<Tech> {
    view.pending()
        .into_iter()
        .find_map(|pending| match pending {
            Pending::FreeAdvance(choices) => free_advance(view, memory, &choices),
            Pending::Capture(_) => None,
        })
}

#[cfg(test)]
mod tests {
    use super::super::constants::GOV_MIN_GAIN;
    use super::*;

    #[test]
    fn unaffordable_or_unbearable_governments_do_not_hide_the_next_choice() {
        let candidates = vec![
            (Government::MONARCHY, 110.0),
            (Government::REPUBLIC, 125.0),
            (Government::DEMOCRACY, 120.0),
        ];
        assert_eq!(
            first_viable(candidates.clone(), None, |g, _| {
                if g == Government::REPUBLIC {
                    Err("unaffordable")
                } else if g == Government::DEMOCRACY {
                    Err("unbearable")
                } else {
                    Ok(())
                }
            }),
            Ok(Government::MONARCHY)
        );
        assert_eq!(
            first_viable(candidates, None, |_, _| Err("no_repay")),
            Err("no_repay")
        );
    }

    #[test]
    fn a_favorite_can_break_a_close_call_but_never_skip_payback() {
        let favorite = Government::MONARCHY;
        let better = Government::REPUBLIC;
        let preference = Some((favorite, Government::COMMUNISM));
        let pairs = |score| vec![(favorite, 100.), (better, score)];
        assert_eq!(
            first_viable(pairs(101.), preference, |_, _| Ok(())),
            Ok(favorite)
        );
        assert_eq!(
            first_viable(pairs(106.), preference, |_, _| Ok(())),
            Ok(better)
        );
        assert_eq!(
            first_viable(pairs(101.), preference, |g, _| if g == favorite {
                Err("no_repay")
            } else {
                Ok(())
            }),
            Ok(better)
        );
    }

    #[test]
    fn war_weariness_ratings_follow_the_rules() {
        assert_eq!(weariness(Government::DEMOCRACY), 2.0);
        assert_eq!(weariness(Government::REPUBLIC), 1.0);
        assert_eq!(weariness(Government::MONARCHY), 0.0);
    }

    #[test]
    fn a_switch_must_repay_its_anarchy() {
        const TERMS: RepayTerms = RepayTerms {
            horizon: 100.0,
            min_gain: GOV_MIN_GAIN,
        };
        // Seed 1's Monarchy, 3% above Despotism, with an anarchy that keeps
        // two thirds of `V` (food and shields) for four turns: worth it.
        assert!(repays(219.0, 226.0, 146.0, 4.0, TERMS));
        // The same gain through an anarchy that loses everything is not.
        assert!(!repays(219.0, 226.0, 0.0, 4.0, TERMS));
        // Noise below `GOV_MIN_GAIN` never calls a revolution, however
        // cheap the anarchy.
        assert!(!repays(219.0, 222.0, 219.0, 2.0, TERMS));
        // A worse government never repays.
        assert!(!repays(219.0, 210.0, 219.0, 0.0, TERMS));
        // Wave 14: leaving Despotism at turn 100 of 540, a 1.4% gain over
        // the 440 turns left repays the same anarchy; with `GOV_MIN_GAIN`
        // or the old 100-turn horizon it did not.
        let despotism = RepayTerms {
            horizon: 440.0,
            min_gain: 0.0,
        };
        assert!(repays(219.0, 222.0, 146.0, 4.0, despotism));
        assert!(!repays(219.0, 222.0, 146.0, 4.0, TERMS));
        assert!(!repays(219.0, 219.0, 146.0, 4.0, despotism));
    }
}
