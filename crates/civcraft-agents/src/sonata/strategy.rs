//! The strategy layer: posture (E8), research direction (E16) and
//! government (E10), decided at a review every `REVIEW_TURNS` or early on a
//! trigger: a city lost, a new government available, a campaign ended, a
//! war begun or ended, debt, or a city rioting `RECOVER_DISORDER_TURNS`
//! turns running.

use super::Actor;
use super::constants::{
    ANARCHY_BILL_MARGIN, GOLD_HURRY_GOVERNMENTS, GOLD_HURRY_SHARE, GOV_COMMIT_TURNS, GOV_MIN_GAIN,
    HORIZON, OPENING_CITIES, RECOVER_DISORDER_TURNS, REVIEW_TURNS, SITE_MIN_SCORE, SWITCH_MARGIN,
    TREASURY_FLOOR, WAR_ANARCHY_FACTOR, WEARINESS_SHARE, WEARY_GOVERNMENTS,
};
use super::economy::Ledger;
use super::memory::{Dropped, Memory, Posture};
use super::plans::frontier_near;
use super::research::{Knowledge, Research};
use super::sites::good_site_remains;
use super::{audit, diplomacy, rivals, war};
use civcraft_sim::agent_api::{
    Command, Government, GovernmentEstimate, Pact, Pending, SeatView, Tech,
};
use std::collections::BTreeSet;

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
    // decides war and peace before the posture, so a war declared now is
    // the War posture's.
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
    let fresh = research.goal(&view);
    let goal = match (held, fresh) {
        (Some(held), Some(fresh))
            if research.unlocks_better_government(fresh)
                && !research.unlocks_better_government(held) =>
        {
            Some(fresh)
        }
        (Some(held), _) => Some(held),
        (None, fresh) => fresh,
    };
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
    diplomacy::propose(actor, memory);
}

/// Starts E10's revolution when one is due. At a review the wanted
/// government is chosen afresh and remembered; between reviews only that
/// one is started, once its anarchy's gold is in hand.
fn switch_government(actor: &mut Actor<'_, '_>, memory: &mut Memory, turn: u32, at_review: bool) {
    if at_review {
        let view = actor.view();
        let ledger = Ledger::new(&view);
        memory.diplomacy.government_wanted = wanted_government(&view, memory, &ledger);
        if let Some(note) = government_note(&view, memory) {
            actor.turn.trace("government_values", &note);
        }
    }
    let view = actor.view();
    let Some(government) = government_switch(&view, memory)
        .filter(|&government| memory.diplomacy.government_wanted == Some(government))
    else {
        return;
    };
    let from = view.government().name();
    if actor.apply(Command::Government(government)) {
        actor
            .turn
            .trace("government", &format!("{from} to {}", government.name()));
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
        || (memory.city_lost && !war_footing(view, memory))
}

/// E8.
fn decide_posture(view: &SeatView<'_>, memory: &Memory) -> Posture {
    if recover_due(view, memory) {
        Posture::Recover
    } else if war_footing(view, memory) {
        Posture::War
    } else if view.cities().is_empty()
        || good_site_remains(view, memory, EXPAND_RADIUS, SITE_MIN_SCORE)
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
/// trade buys nothing: no tax and no science), less every unit's gold, plus
/// the building upkeep it does not charge.
fn anarchy_value(view: &SeatView<'_>, ledger: &Ledger) -> f64 {
    let estimate = view.government_estimate(Government::ANARCHY);
    f64::from(
        estimate.food + estimate.shields - view.unit_gold_under(Government::ANARCHY)
            + ledger.building_upkeep(),
    )
}

/// Wave 8A, E10's test: a switch from `now` to `then` repays its anarchy
/// within `HORIZON` turns (the gain over `HORIZON` beats what the anarchy
/// loses, `anarchy` per turn for `turns` turns, by `SWITCH_MARGIN`), and the
/// gain is at least `GOV_MIN_GAIN` of `now`, so noise does not call a
/// revolution. Before wave 8A the anarchy was charged all of `now` for each
/// of its turns, though food and shields go on through it, and the gain
/// counted over 30 turns, though it lasts the rest of the game.
fn repays(now: f64, then: f64, anarchy: f64, turns: f64) -> bool {
    let gain = then - now;
    let loss = (now - anarchy).max(0.0);
    gain >= GOV_MIN_GAIN * now && gain * HORIZON > turns * loss * (1.0 + SWITCH_MARGIN)
}

/// E10's `V` for each government the view estimates ([`weighed_value`]).
fn government_values(view: &SeatView<'_>) -> Vec<(Government, f64)> {
    view.government_estimates()
        .into_iter()
        .map(|estimate| (estimate.government, weighed_value(view, &estimate)))
        .collect()
}

/// `V` of one estimate ([`estimate_value`]) less `WEARINESS_SHARE` per war
/// weariness point. Wave 8A: always, not only at war: Sonata was at war in
/// 11 of the 12 games, and a government chosen in a quiet spell must serve
/// through the next war too (seed 5 took The Republic at peace on turn 95
/// and lost 19 cities in the wars that followed).
fn weighed_value(view: &SeatView<'_>, estimate: &GovernmentEstimate) -> f64 {
    let value = estimate_value(view, estimate).max(1.0);
    value * (1.0 - weariness(estimate.government) * WEARINESS_SHARE)
}

/// Wave 8A, for E16: what each government other than ours and Anarchy,
/// known or not, would add to E10's `V` now (negative when less). The
/// view estimates any government from our own cities by the rules a person
/// can read, so research no longer leans on a stand-in table, which rated
/// Republic 60% above Despotism where its unit gold left it below.
pub(crate) fn government_gains(view: &SeatView<'_>) -> Vec<(Government, f64)> {
    let current = view.government();
    let now = weighed_value(view, &view.government_estimate(current));
    Government::all()
        .filter(|&government| government != current && government != Government::ANARCHY)
        .map(|government| {
            let then = weighed_value(view, &view.government_estimate(government));
            (government, then - now)
        })
        .collect()
}

/// Whether the cities could stand `government`: at war, never a government
/// with war weariness (its unrest cannot be bought off with luxury); and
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

/// E10: the government worth a revolution, before asking whether the gold
/// for its anarchy is in hand: one that repays its anarchy ([`repays`]:
/// `(V_g − V_now) · HORIZON > anarchy_turns · (V_now − V_anarchy) · (1 +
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
    let current = view.government();
    if current == Government::ANARCHY
        || (memory.asked_government.is_some()
            && view.turn() < memory.government_since + GOV_COMMIT_TURNS)
    {
        return None;
    }
    let estimates = view.government_estimates();
    let values = government_values(view);
    let now = values
        .iter()
        .find(|(government, _)| *government == current)
        .map(|&(_, value)| value)?;
    if now <= 0.0 {
        return None;
    }
    let (value, best) = values
        .into_iter()
        .filter(|&(government, _)| {
            government != current
                && government != Government::DESPOTISM
                && !overthrown(memory, government)
        })
        .map(|(government, value)| (value, government))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.index().cmp(&a.1.index())))?;
    // Wave 8A: on a war footing (E8) the anarchy's loss counts
    // `WAR_ANARCHY_FACTOR` times: it stops the tax and the hurrying a war
    // needs (seed 17 revolted for Monarchy at war and lost a city as the
    // anarchy ended).
    let turns = anarchy_turns(view)
        * if war_footing(view, memory) {
            WAR_ANARCHY_FACTOR
        } else {
            1.0
        };
    let repays = repays(now, value, anarchy_value(view, ledger), turns);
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
    (repays && affordable && bearable(view, best)).then_some(best)
}

/// The gold a revolution needs in hand: the anarchy's turns of unit
/// upkeep, when every unit costs gold and the cities pay no tax, with
/// `ANARCHY_BILL_MARGIN` for the forecast's error. Wave 8A: buildings cost
/// nothing in anarchy (the rules' `building_upkeep_anarchy`), so they are
/// not charged; with them the bill came to 192 to 475 gold, more than most
/// treasuries held, and no revolution started.
fn anarchy_bill(view: &SeatView<'_>) -> i32 {
    let turns = anarchy_turns(view).ceil() as i32;
    turns * view.unit_gold_under(Government::ANARCHY) + TREASURY_FLOOR + ANARCHY_BILL_MARGIN
}

/// E15's revolution fund: the anarchy bill while a revolution is wanted.
pub(crate) fn revolution_fund(view: &SeatView<'_>, memory: &Memory, ledger: &Ledger) -> i32 {
    wanted_government(view, memory, ledger).map_or(0, |_| anarchy_bill(view))
}

/// E10: the wanted government, once the treasury can pay for its anarchy.
fn government_switch(view: &SeatView<'_>, memory: &Memory) -> Option<Government> {
    let ledger = Ledger::new(view);
    wanted_government(view, memory, &ledger).filter(|_| view.treasury() >= anarchy_bill(view))
}

/// A trace of E10's numbers at a review: `V` now, the best other
/// government's `V`, the anarchy's `V` and turns, and the bill.
fn government_note(view: &SeatView<'_>, memory: &Memory) -> Option<String> {
    let current = view.government();
    if current == Government::ANARCHY {
        return None;
    }
    let ledger = Ledger::new(view);
    let values = government_values(view);
    let now = values.iter().find(|(g, _)| *g == current)?.1;
    let best = values
        .iter()
        .filter(|&&(g, _)| g != current && g != Government::DESPOTISM && !overthrown(memory, g))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    Some(format!(
        "{} {:.0} best {} {:.0} anarchy {:.0} x {:.0} bill {} gold {} wanted {}",
        current.name(),
        now,
        best.0.name(),
        best.1,
        anarchy_value(view, &ledger),
        anarchy_turns(view),
        anarchy_bill(view),
        view.treasury(),
        memory
            .diplomacy
            .government_wanted
            .map_or("none", |g| g.name()),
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
    let values = government_values(view);
    let available = view.available_governments();
    let choice = values
        .iter()
        .filter(|(government, _)| {
            available.contains(government) && !overthrown(memory, *government)
        })
        .map(|&(government, value)| (bearable(view, government), value, government))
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
    let mut knowledge = Knowledge::new(&view);
    let goal = memory
        .research_goal
        .filter(|&goal| !knowledge.knows(goal))
        .or_else(|| research_pick(&view, memory));
    let Some(goal) = goal else {
        return;
    };
    let mut path = BTreeSet::new();
    knowledge.missing(goal, &mut path);
    if path.contains(&view.researching().0) {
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
    use super::*;

    #[test]
    fn war_weariness_ratings_follow_the_rules() {
        assert_eq!(weariness(Government::DEMOCRACY), 2.0);
        assert_eq!(weariness(Government::REPUBLIC), 1.0);
        assert_eq!(weariness(Government::MONARCHY), 0.0);
    }

    #[test]
    fn a_switch_must_repay_its_anarchy() {
        // Seed 1's Monarchy, 3% above Despotism, with an anarchy that keeps
        // two thirds of `V` (food and shields) for four turns: worth it.
        assert!(repays(219.0, 226.0, 146.0, 4.0));
        // The same gain through an anarchy that loses everything is not.
        assert!(!repays(219.0, 226.0, 0.0, 4.0));
        // Noise below `GOV_MIN_GAIN` never calls a revolution, however
        // cheap the anarchy.
        assert!(!repays(219.0, 222.0, 219.0, 2.0));
        // A worse government never repays.
        assert!(!repays(219.0, 210.0, 219.0, 0.0));
    }
}
