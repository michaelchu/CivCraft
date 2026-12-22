//! E13: war and peace, decided for each rival at every strategy review.
//!
//! ```text
//! desire_r = OPP_WEIGHT · opportunity_r − att_eff_r / ATT_SCALE + temperament
//!            − WARS_WEIGHT · other_wars_r − WEARINESS_WEIGHT · weariness − pact_cost_r
//!            − LOSING_WEIGHT · (max(0, 1 − M_r) + CITY_LOSS_SHARE · cities r took in this war or, fading, the last
//!                               + PRESSURE_SHARE · pressure_r while at war)
//!            − WAR_LENGTH_WEIGHT · min(war turns / WAR_LENGTH_TURNS, 1)
//! ```
//!
//! The last two terms are this step's own (see `LOSING_WEIGHT` and
//! `WAR_LENGTH_WEIGHT`): without them a war declared on us never ends,
//! since the grudge only fades to 0 and opportunity never goes below 0.
//! The losing term also keeps a weaker Sonata from declaring out of anger
//! alone; the war's length counts only while at war with r.
//!
//! `pact_cost_r` also counts a peace treaty made with r in the last
//! `PEACE_HOLD_TURNS` (this step's own): the war-length term ends with the
//! war, so without it a grudge could restart a war just ended.
//!
//! Wave 8A: `pressure_r` ([`rivals::pressure`]) is how far r's soldiers in
//! sight near our cities outweigh ours there: the strength ratio counts
//! whole armies and missed a war lost city by city. A peace refused while
//! losing is offered again at once with gold ([`tribute`]), up to the
//! worth E11 gives peace (`−desire · PEACE_GOLD`).
//!
//! `opportunity_r` comes from the campaign layer
//! ([`super::campaigns::opportunity`]). `att_eff_r` lowers a neighbour's
//! attitude by `ATT_AGGRESSION · aggression_r` inside this equation only.
//! War requires a deployable campaign above `DECLARE_AT` (highest eligible desire,
//! one a review), and peace sought below `PEACE_AT`. Declarations Mutual
//! Protection or an alliance force on us are the game's.

use super::Actor;
use super::campaigns;
use super::constants::{
    ATT_AGGRESSION, ATT_SCALE, CITY_LOSS_SHARE, DECLARE_AT, HOLD_DISTANCE, LOSING_WEIGHT,
    MILITARISTIC_TEMPER, MIN_TRIBUTE, OPP_WEIGHT, PACT_COST, PEACE_AT, PEACE_GOLD, PRESSURE_SHARE,
    TRIBUTE_TREASURY_SHARE, WAR_LENGTH_TURNS, WAR_LENGTH_WEIGHT, WARS_WEIGHT, WEARINESS_WEIGHT,
    WEARY_GOVERNMENTS,
};
use super::diplomacy;
use super::geometry::Grid;
use super::memory::Memory;
use super::rivals::{self, AGGRESSION};
use civcraft_sim::agent_api::{CivTrait, Command, Pact, SeatView, TreatyOffer};

/// The parts of E13's desire, kept apart for traces and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Desire {
    pub(crate) opportunity: f64,
    pub(crate) attitude: f64,
    pub(crate) temperament: f64,
    pub(crate) other_wars: f64,
    pub(crate) weariness: f64,
    pub(crate) pact_cost: f64,
    pub(crate) losing: f64,
    pub(crate) war_length: f64,
}

impl Desire {
    pub(crate) fn total(&self) -> f64 {
        OPP_WEIGHT * self.opportunity - self.attitude / ATT_SCALE + self.temperament
            - WARS_WEIGHT * self.other_wars
            - WEARINESS_WEIGHT * self.weariness
            - self.pact_cost
            - LOSING_WEIGHT * self.losing
            - WAR_LENGTH_WEIGHT * self.war_length
    }
}

/// Whether one of r's known cities lies within `HOLD_DISTANCE` of ours.
pub(crate) fn neighbour(view: &SeatView<'_>, rival: usize) -> bool {
    let grid = Grid::new(view);
    let ours: Vec<(i32, i32)> = view.cities().iter().map(|city| (city.x, city.y)).collect();
    view.known_cities()
        .iter()
        .filter(|city| city.owner == rival)
        .any(|city| {
            ours.iter()
                .any(|&own| grid.distance(own, (city.x, city.y)) <= HOLD_DISTANCE)
        })
}

/// The share of our cities weary of war. The view does not split a city's
/// unhappiness by cause, so this counts, under a government with a war
/// weariness rating and while at war, the cities whose unhappy citizens
/// outnumber the happy ones.
pub(crate) fn weariness(view: &SeatView<'_>) -> f64 {
    let rated = WEARY_GOVERNMENTS
        .iter()
        .any(|&(government, _)| government == view.government());
    let at_war = view
        .relations()
        .iter()
        .any(|relation| relation.pact == Pact::War);
    if !rated || !at_war {
        return 0.0;
    }
    let cities = view.cities();
    if cities.is_empty() {
        return 0.0;
    }
    let weary = cities
        .iter()
        .filter_map(|city| view.city_details(city.id))
        .filter(|details| {
            details.mood.disorder || details.mood.unhappy + details.mood.angry > details.mood.happy
        })
        .count();
    weary as f64 / cities.len() as f64
}

/// Whether declaring on r would break a pact or deal (Civ III reputation):
/// a running alliance or any deal with r, or a peace treaty made with it in
/// the last `PEACE_HOLD_TURNS`.
pub(super) fn breaks_pact(view: &SeatView<'_>, memory: &Memory, rival: usize) -> bool {
    fresh_peace(memory, rival, view.turn())
        || view
            .relations()
            .iter()
            .any(|relation| relation.rival == rival && relation.allied)
        || view.deals().iter().any(|deal| deal.with == rival)
}

/// Whether the peace with `rival` was made in the last `PEACE_HOLD_TURNS`.
fn fresh_peace(memory: &Memory, rival: usize, turn: u32) -> bool {
    memory.clock(rival).is_some_and(|clock| {
        clock.peace_turn != 0 && turn < clock.peace_turn + memory.profile.diplomacy.peace_hold_turns
    })
}

/// Whether a separate peace with r would break an alliance we joined
/// against it.
pub(super) fn allied_against(view: &SeatView<'_>, rival: usize) -> bool {
    view.deals()
        .iter()
        .any(|deal| deal.alliance_against.contains(&rival))
}

/// A bounded preference among feasible campaigns, not permission to
/// declare. An active opponent threatening us outweighs a distant leader.
fn strategic(memory: &Memory, rival: usize, at_war: bool, opportunity: f64, losing: f64) -> f64 {
    let d = &memory.director;
    if !d.enabled {
        return 0.;
    }
    if at_war {
        if (d.crisis || d.recovering) && losing > 0. {
            return -0.55 * losing.min(1.);
        }
        if d.rival.is_some_and(|leader| leader != rival) && opportunity < 0.5 {
            return -0.25;
        }
    }
    if opportunity <= 0. || d.crisis || d.recovering || losing >= 0.5 {
        return 0.;
    }
    let national = (f64::from(d.aggression) - 3.) * 0.05;
    let commitment = (f64::from(d.priorities.offense) - 50.) / 300.;
    let balance = if d.rival == Some(rival) { 0.2 } else { 0. };
    (national + commitment + balance) * opportunity.min(1.)
}

fn restraint(memory: &Memory, treaty: bool) -> Option<&'static str> {
    let d = &memory.director;
    if !d.enabled {
        return None;
    }
    if d.crisis {
        Some("survival")
    } else if d.recovering {
        Some("recovery")
    } else if treaty {
        Some("treaty")
    } else {
        None
    }
}

/// An incoming Military Alliance would declare war immediately. A lucrative
/// side payment must not bypass the same restrictions as our own proposal.
pub(super) fn may_join(view: &SeatView<'_>, memory: &Memory, target: usize) -> bool {
    let relations = view.relations();
    let Some(relation) = relations.iter().find(|r| r.rival == target) else {
        return false;
    };
    if relation.pact == Pact::War {
        // Don't renew a losing war just as we seek a way out of it.
        return desire(view, memory, target).total() >= PEACE_AT;
    }
    relation.master != Some(view.seat())
        && memory.victory.allows_offensive()
        && !memory.city_lost
        && !relations.iter().any(|r| r.pact == Pact::War)
        && restraint(memory, breaks_pact(view, memory, target)).is_none()
        && desire(view, memory, target).total() > DECLARE_AT
        && campaigns::readiness(view, memory, target).0.is_some()
}

/// E13's desire for war with `rival`.
pub(crate) fn desire(view: &SeatView<'_>, memory: &Memory, rival: usize) -> Desire {
    let seat = view.seat();
    let relations = view.relations();
    let at_war = relations
        .iter()
        .any(|relation| relation.rival == rival && relation.pact == Pact::War);
    let mut attitude = rivals::attitude(memory, rival);
    if neighbour(view, rival) {
        attitude -= ATT_AGGRESSION * rivals::expected(view, memory, rival, AGGRESSION);
    }
    let temperament = if view
        .civilization(seat)
        .is_some_and(|civ| civ.traits.contains(&CivTrait::Militaristic))
    {
        MILITARISTIC_TEMPER
    } else {
        0.0
    };
    // Wave 8C: a rival that took cities from us in a war still remembered
    // (`lost_in_war`), or that we are warned prepares war on us, counts as a
    // war too. In seed 31 Sonata declared on Japan the turn after a peace
    // with India, which had attacked it twice in 25 turns; India came back
    // within seven turns and took its capital.
    let other_wars = relations
        .iter()
        .filter(|relation| relation.rival != rival)
        .filter(|relation| {
            relation.pact == Pact::War
                || memory
                    .diplomacy
                    .book(relation.rival)
                    .is_some_and(|book| book.lost_in_war > 0)
                || diplomacy::warned(memory, relation.rival, view.turn())
        })
        .count() as f64;
    let pact_cost = if (!at_war && breaks_pact(view, memory, rival))
        || (at_war && allied_against(view, rival))
    {
        // A separate peace breaks the alliance against r as a declaration
        // breaks a pact: it counts for the war's going on.
        if at_war { -PACT_COST } else { PACT_COST }
    } else {
        0.0
    };
    // Weaker by E8's strength, plus every city r took from us in the war
    // under way (or the last one, fading in peace, so peace is not undone at
    // once): our sight of its army can miss what is beating us.
    let lost = memory
        .diplomacy
        .book(rival)
        .map_or(0, |book| book.lost_in_war);
    let pressure = if at_war {
        rivals::pressure(view, rival)
    } else {
        0.0
    };
    let losing = (1.0 - rivals::ratio(view, memory, rival)).max(0.0)
        + CITY_LOSS_SHARE * f64::from(lost)
        + PRESSURE_SHARE * pressure;
    let war_length = if at_war {
        let war_turns = memory
            .diplomacy
            .book(rival)
            .filter(|book| book.war_since != 0)
            .map_or(0, |book| view.turn().saturating_sub(book.war_since));
        (f64::from(war_turns) / WAR_LENGTH_TURNS).min(1.0)
    } else {
        0.0
    };
    let opportunity = campaigns::opportunity(view, memory, rival);
    let temperament = temperament + strategic(memory, rival, at_war, opportunity, losing);
    Desire {
        opportunity,
        attitude,
        temperament,
        other_wars,
        weariness: weariness(view),
        pact_cost,
        losing,
        war_length,
    }
}

/// Whether we may ask `rival` for something this turn.
pub(crate) fn may_ask(memory: &Memory, rival: usize, turn: u32) -> bool {
    memory.diplomacy.book(rival).is_none_or(|book| {
        book.asked_turn == 0
            || turn >= book.asked_turn + memory.profile.diplomacy.ask_cooldown_turns
    })
}

pub(crate) fn note_asked(memory: &mut Memory, rival: usize, turn: u32, accepted: bool) {
    if let Some(book) = memory.diplomacy.book_mut(rival) {
        book.asked_turn = turn.max(1);
        book.proposals = book.proposals.saturating_add(1);
        book.accepted = book.accepted.saturating_add(u8::from(accepted));
    }
}

/// An offer waits for a person's answer: only the cooldown starts, since
/// nothing was accepted or refused yet.
pub(crate) fn note_waiting(memory: &mut Memory, rival: usize, turn: u32) {
    if let Some(book) = memory.diplomacy.book_mut(rival) {
        book.asked_turn = turn.max(1);
    }
}

/// The gold offered with peace, bounded by what we may spend.
fn peace_gold(view: &SeatView<'_>, memory: &Memory, desire: f64) -> i32 {
    let gold = tribute(
        view.treasury(),
        desire,
        memory.profile.diplomacy.deal_margin,
    );
    if !memory.director.enabled {
        return gold;
    }
    let gold = gold.min(diplomacy::spendable(view, memory));
    if gold < MIN_TRIBUTE { 0 } else { gold }
}

/// Asks a person for peace. There is one try in a long while, so a side
/// that has lost cities adds its gold at once.
fn ask_person_for_peace(actor: &mut Actor<'_, '_>, memory: &mut Memory, rival: usize, desire: f64) {
    let view = actor.view();
    if !view.may_approach(rival) {
        return;
    }
    let losing = memory
        .diplomacy
        .book(rival)
        .is_some_and(|book| book.lost_in_war > 0);
    let gold = if losing {
        peace_gold(&view, memory, desire)
    } else {
        0
    };
    let (seat, turn) = (view.seat(), view.turn());
    let mut offer = TreatyOffer {
        pact: Some(Pact::Peace),
        ..TreatyOffer::default()
    };
    offer.terms[usize::from(seat > rival)].gold = gold;
    let waiting = actor.apply(Command::ProposeTreaty(rival, offer));
    actor.turn.trace(
        "peace_proposed",
        &format!("to person {rival}, desire {desire:.2}, waiting {waiting}, tribute {gold}"),
    );
    if waiting {
        note_waiting(memory, rival, turn);
    }
}

/// At a review, nominate the highest-desire feasible target if its
/// desire is above `DECLARE_AT`, and propose peace to every rival we are
/// at war with whose desire is below `PEACE_AT`.
pub(crate) fn decide(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    let seat = view.seat();
    let turn = view.turn();
    let relations = view.relations();
    let mut declare = None;
    let mut peace: Vec<(usize, f64)> = Vec::new();
    let mut assessments = Vec::new();
    let mut moods: Vec<String> = Vec::new();
    for relation in &relations {
        let rival = relation.rival;
        // Our own vassal, or a rival in our vassal group, is not ours to
        // fight.
        if relation.master == Some(seat) {
            continue;
        }
        let parts = desire(&view, memory, rival);
        let desire = parts.total();
        moods.push(format!(
            "{rival} {:?} att {:.1} eff {:.1} opp {:.2} M {:.2} losing {:.2} desire {:.2}",
            relation.pact,
            rivals::attitude(memory, rival),
            parts.attitude,
            parts.opportunity,
            rivals::ratio(&view, memory, rival),
            parts.losing,
            desire
        ));
        match relation.pact {
            Pact::Peace => {
                if desire > DECLARE_AT && memory.victory.allows_offensive() {
                    let (ready, detail) = if relations.iter().any(|r| r.pact == Pact::War) {
                        (None, "reason=existing_front".to_owned())
                    } else if memory.city_lost {
                        (None, "reason=city_lost".to_owned())
                    } else if let Some(reason) = restraint(
                        memory,
                        memory.director.enabled && breaks_pact(&view, memory, rival),
                    ) {
                        (None, format!("reason={reason}"))
                    } else {
                        campaigns::readiness(&view, memory, rival)
                    };
                    assessments.push(format!(
                        "rival={rival} desire={desire:.2} opportunity={:.2} wars={} {detail}",
                        parts.opportunity,
                        relations.iter().filter(|r| r.pact == Pact::War).count()
                    ));
                    if let Some(city) = ready
                        && declare.is_none_or(|(_, _, best)| desire > best)
                    {
                        declare = Some((rival, city, desire));
                    }
                }
            }
            Pact::War => {
                // A visibly overwhelming advance after a city loss merits
                // a bare offer even if the grudge still outweighs E13.
                // Keep alliance obligations, cooldown and tribute unchanged.
                if memory.director.enabled && allied_against(&view, rival) {
                    continue;
                }
                if desire < PEACE_AT
                    || (memory.profile.planning.wartime
                        && memory.wartime.critical
                        && memory
                            .diplomacy
                            .book(rival)
                            .is_some_and(|book| book.lost_in_war > 0)
                        && rivals::pressure(&view, rival) > 0.0
                        && !allied_against(&view, rival))
                {
                    peace.push((rival, desire));
                }
            }
        }
    }
    for detail in &assessments {
        actor.turn.trace("war_readiness", detail);
    }
    for mood in &moods {
        actor.turn.trace("rival_mood", mood);
    }
    memory.proposed_war = declare;
    for (rival, desire) in peace {
        if !may_ask(memory, rival, turn) {
            continue;
        }
        if actor.view().answers_later(rival) {
            ask_person_for_peace(actor, memory, rival, desire);
            continue;
        }
        let offer = TreatyOffer {
            pact: Some(Pact::Peace),
            ..TreatyOffer::default()
        };
        let mut accepted = actor.apply(Command::ProposeTreaty(rival, offer.clone()));
        let mut paid = 0;
        if !accepted {
            // Wave 8A: refused, peace is offered again with gold.
            let gold = peace_gold(&actor.view(), memory, desire);
            if gold > 0 {
                let mut offer = offer;
                offer.terms[usize::from(seat > rival)].gold = gold;
                accepted = actor.apply(Command::ProposeTreaty(rival, offer));
                // Negative: offered and refused.
                paid = if accepted { gold } else { -gold };
            }
        }
        actor.turn.trace(
            "peace_proposed",
            &format!("to {rival}, desire {desire:.2}, accepted {accepted}, tribute {paid}"),
        );
        note_asked(memory, rival, turn, accepted);
    }
}

/// Wave 8A: the gold offered with a peace refused bare: E11's worth of the
/// peace (`−desire · PEACE_GOLD`) less `DEAL_MARGIN`, at most
/// `TRIBUTE_TREASURY_SHARE` of the treasury, and none below `MIN_TRIBUTE`.
/// A losing war costs cities; gold under Despotism buys nothing else.
pub(crate) fn tribute(treasury: i32, desire: f64, margin: f64) -> i32 {
    let worth = (PEACE_AT - desire).max(0.0) * PEACE_GOLD / (1.0 + margin);
    let cap = f64::from(treasury.max(0)) * TRIBUTE_TREASURY_SHARE;
    let gold = worth.min(cap) as i32;
    if gold >= MIN_TRIBUTE { gold } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::super::constants::{DEAL_MARGIN, PEACE_HOLD_TURNS};
    use super::*;

    #[test]
    fn war_pressure_is_conditional_on_readiness_and_local_survival() {
        let mut memory = Memory::default();
        let adjustment = |m: &Memory, enemy, at_war, opportunity, losing| {
            strategic(m, enemy, at_war, opportunity, losing)
        };
        assert_eq!(adjustment(&memory, 2, false, 1., 0.), 0.);
        memory.director.enabled = true;
        memory.director.aggression = 5;
        memory.director.priorities.offense = 80;
        memory.director.rival = Some(2);
        assert_eq!(adjustment(&memory, 2, false, 0., 0.), 0.);
        assert!(adjustment(&memory, 2, false, 1., 0.) > adjustment(&memory, 1, false, 1., 0.));
        assert!(adjustment(&memory, 1, true, 0.0, 0.) < 0.);
        memory.director.crisis = true;
        assert!(adjustment(&memory, 2, true, 0.5, 1.) < 0.);
        assert_eq!(restraint(&memory, false), Some("survival"));
        memory.director.crisis = false;
        memory.director.recovering = true;
        assert_eq!(restraint(&memory, false), Some("recovery"));
        memory.director.recovering = false;
        assert_eq!(restraint(&memory, true), Some("treaty"));
        assert!(restraint(&memory, false).is_none());
        memory.director.enabled = false;
        assert!(restraint(&memory, true).is_none());
    }

    #[test]
    fn a_grudge_keeps_an_even_war_going_and_a_beating_ends_it() {
        // A rival declared war on us: attitude −40, a neighbour of expected
        // aggression 0.475 (one declaration learned from 0.3).
        let grudge = Desire {
            attitude: -40.0 - ATT_AGGRESSION * 0.475,
            ..Desire::default()
        };
        assert!(grudge.total() > PEACE_AT);
        // Beaten to a third of its strength, Sonata seeks peace.
        let beaten = Desire {
            losing: 1.0 - 1.0 / 3.0,
            ..grudge
        };
        assert!(beaten.total() < PEACE_AT);
        // An even war that has dragged on for long with the grudge faded.
        let stalemate = Desire {
            attitude: -6.0,
            war_length: 1.0,
            ..Desire::default()
        };
        assert!(stalemate.total() < PEACE_AT);
    }

    #[test]
    fn tribute_follows_the_worth_of_peace_and_the_treasury() {
        // Barely below the peace line: too little to offer.
        assert_eq!(tribute(400, PEACE_AT - 0.05, DEAL_MARGIN), 0);
        // Losing badly: the worth, capped by the treasury's share.
        let worth = (1.5 * PEACE_GOLD / (1.0 + DEAL_MARGIN)) as i32;
        assert_eq!(tribute(10_000, PEACE_AT - 1.5, DEAL_MARGIN), worth);
        assert_eq!(
            tribute(100, PEACE_AT - 1.5, DEAL_MARGIN),
            (100.0 * TRIBUTE_TREASURY_SHARE) as i32
        );
        assert_eq!(tribute(0, PEACE_AT - 3.0, DEAL_MARGIN), 0);
    }

    #[test]
    fn a_fresh_peace_is_kept_for_its_turns() {
        let mut memory = Memory::default();
        assert!(!fresh_peace(&memory, 2, 191));
        memory.clock_mut(2).unwrap().peace_turn = 191;
        assert!(fresh_peace(&memory, 2, 193));
        assert!(!fresh_peace(&memory, 2, 191 + PEACE_HOLD_TURNS));
        assert!(!fresh_peace(&memory, 0, 193));
    }

    #[test]
    fn war_needs_more_than_a_grudge() {
        // Hatred alone (−100) gives desire 2 with no opportunity; a pact and
        // another war each hold it back.
        let hatred = Desire {
            attitude: -100.0,
            ..Desire::default()
        };
        assert!(hatred.total() > DECLARE_AT);
        let busy = Desire {
            other_wars: 1.0,
            pact_cost: PACT_COST,
            ..hatred
        };
        assert!(busy.total() < DECLARE_AT);
        // A cool attitude and a strong opportunity.
        let chance = Desire {
            opportunity: 1.5,
            attitude: 10.0,
            ..Desire::default()
        };
        assert!(chance.total() > DECLARE_AT);
        const { assert!(DECLARE_AT > PEACE_AT) };
    }
}
