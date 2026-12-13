//! E13: war and peace, decided for each rival at every strategy review.
//!
//! ```text
//! desire_r = OPP_WEIGHT · opportunity_r − att_eff_r / ATT_SCALE + temperament
//!            − WARS_WEIGHT · other_wars_r − WEARINESS_WEIGHT · weariness − pact_cost_r
//!            − LOSING_WEIGHT · (max(0, 1 − M_r) + CITY_LOSS_SHARE · cities r took in this war or, fading, the last)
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
//! `opportunity_r` comes from the campaign layer
//! ([`super::campaigns::opportunity`]). `att_eff_r` lowers a neighbour's
//! attitude by `ATT_AGGRESSION · aggression_r` inside this equation only.
//! War is declared above `DECLARE_AT` (on the rival with the most desire,
//! one a review), and peace sought below `PEACE_AT`. Declarations Mutual
//! Protection or an alliance force on us are the game's.

use super::Actor;
use super::campaigns;
use super::constants::{
    ASK_COOLDOWN_TURNS, ATT_AGGRESSION, ATT_SCALE, CITY_LOSS_SHARE, DECLARE_AT, HOLD_DISTANCE,
    LOSING_WEIGHT, MILITARISTIC_TEMPER, OPP_WEIGHT, PACT_COST, PEACE_AT, PEACE_HOLD_TURNS,
    WAR_LENGTH_TURNS, WAR_LENGTH_WEIGHT, WARS_WEIGHT, WEARINESS_WEIGHT, WEARY_GOVERNMENTS,
};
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
fn breaks_pact(view: &SeatView<'_>, memory: &Memory, rival: usize) -> bool {
    fresh_peace(memory, rival, view.turn())
        || view
            .relations()
            .iter()
            .any(|relation| relation.rival == rival && relation.allied)
        || view.deals().iter().any(|deal| deal.with == rival)
}

/// Whether the peace with `rival` was made in the last `PEACE_HOLD_TURNS`.
fn fresh_peace(memory: &Memory, rival: usize, turn: u32) -> bool {
    memory
        .clock(rival)
        .is_some_and(|clock| clock.peace_turn != 0 && turn < clock.peace_turn + PEACE_HOLD_TURNS)
}

/// Whether a separate peace with r would break an alliance we joined
/// against it.
fn allied_against(view: &SeatView<'_>, rival: usize) -> bool {
    view.deals()
        .iter()
        .any(|deal| deal.alliance_against.contains(&rival))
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
    let other_wars = relations
        .iter()
        .filter(|relation| relation.rival != rival && relation.pact == Pact::War)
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
    let losing =
        (1.0 - rivals::ratio(view, memory, rival)).max(0.0) + CITY_LOSS_SHARE * f64::from(lost);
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
    Desire {
        opportunity: campaigns::opportunity(view, memory, rival),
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
    memory
        .diplomacy
        .book(rival)
        .is_none_or(|book| book.asked_turn == 0 || turn >= book.asked_turn + ASK_COOLDOWN_TURNS)
}

pub(crate) fn note_asked(memory: &mut Memory, rival: usize, turn: u32, accepted: bool) {
    if let Some(book) = memory.diplomacy.book_mut(rival) {
        book.asked_turn = turn.max(1);
        book.proposals = book.proposals.saturating_add(1);
        book.accepted = book.accepted.saturating_add(u8::from(accepted));
    }
}

/// At a review: declares war on the rival we most desire war with, if its
/// desire is above `DECLARE_AT`, and proposes peace to every rival we are
/// at war with whose desire is below `PEACE_AT`.
pub(crate) fn decide(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    let seat = view.seat();
    let turn = view.turn();
    let relations = view.relations();
    let mut declare: Option<(f64, usize)> = None;
    let mut peace: Vec<(usize, f64)> = Vec::new();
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
            "{rival} {:?} att {:.1} eff {:.1} opp {:.2} M {:.2} desire {:.2}",
            relation.pact,
            rivals::attitude(memory, rival),
            parts.attitude,
            parts.opportunity,
            rivals::ratio(&view, memory, rival),
            desire
        ));
        match relation.pact {
            Pact::Peace => {
                if desire > DECLARE_AT && declare.is_none_or(|(best, _)| desire > best) {
                    declare = Some((desire, rival));
                }
            }
            Pact::War => {
                if desire < PEACE_AT {
                    peace.push((rival, desire));
                }
            }
        }
    }
    for mood in &moods {
        actor.turn.trace("rival_mood", mood);
    }
    if let Some((desire, rival)) = declare
        && actor.apply(Command::CancelPact(rival))
    {
        actor
            .turn
            .trace("war_declared", &format!("on {rival}, desire {desire:.2}"));
        if let Some(book) = memory.diplomacy.book_mut(rival) {
            book.war_since = turn.max(1);
        }
    }
    for (rival, desire) in peace {
        if !may_ask(memory, rival, turn) {
            continue;
        }
        let offer = TreatyOffer {
            pact: Some(Pact::Peace),
            ..TreatyOffer::default()
        };
        let accepted = actor.apply(Command::ProposeTreaty(rival, offer));
        actor.turn.trace(
            "peace_proposed",
            &format!("to {rival}, desire {desire:.2}, accepted {accepted}"),
        );
        note_asked(memory, rival, turn, accepted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
