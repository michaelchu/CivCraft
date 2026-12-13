//! Deals offered to the seat (a first cut of E11).
//!
//! The skeleton values only what the view lets it price: gold, gold per
//! turn and a named technology. It accepts a deal that gives it more than it
//! gives by `DEAL_MARGIN`, and peace that costs it nothing; it never gives a
//! clause it cannot price (cities, maps, passage, alliances and the rest),
//! never accepts vassalage or a war pact, and proposes nothing yet. Attitude
//! (E12), war and peace desire (E13) and trait expectations (E14) need the
//! view's diplomacy queries.

use super::constants::{DEAL_MARGIN, GOLD_PER_TURN_TURNS};
use civcraft_sim::agent_api::{Command, Concessions, Pact, SeatView, TreatyOffer};

pub(crate) fn answer_deal(view: &SeatView<'_>, from: usize, offer: &TreatyOffer) -> Command {
    if acceptable(view, from, offer) {
        Command::AcceptOffer(from, offer.clone())
    } else {
        Command::DeclineOffer(from)
    }
}

fn acceptable(view: &SeatView<'_>, from: usize, offer: &TreatyOffer) -> bool {
    if offer.vassalage.is_some() || offer.pact == Some(Pact::War) {
        return false;
    }
    // `terms[0]` is what the lower player id gives.
    let ours = usize::from(view.seat() > from);
    let (give, get) = (&offer.terms[ours], &offer.terms[1 - ours]);
    if !only_priced(give) {
        return false;
    }
    let given = value(view, give);
    let got = value(view, get);
    if offer.pact == Some(Pact::Peace) {
        return given == 0;
    }
    got > 0 && f64::from(got) >= f64::from(given) * (1.0 + DEAL_MARGIN)
}

/// Whether the concessions hold nothing beyond gold, gold per turn and one
/// technology.
fn only_priced(concessions: &Concessions) -> bool {
    let mut priced = Concessions::default();
    priced.gold = concessions.gold;
    priced.gold_per_turn = concessions.gold_per_turn;
    priced.technology = concessions.technology;
    priced == *concessions
}

/// The priced part of the concessions, in gold.
fn value(view: &SeatView<'_>, concessions: &Concessions) -> i32 {
    let technology = concessions
        .technology
        .map_or(0, |tech| view.tech_cost(tech).max(0));
    concessions
        .gold
        .max(0)
        .saturating_add(
            concessions
                .gold_per_turn
                .max(0)
                .saturating_mul(GOLD_PER_TURN_TURNS),
        )
        .saturating_add(technology)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_gold_and_technology_are_priced() {
        let mut concessions = Concessions::default();
        concessions.gold = 50;
        concessions.gold_per_turn = 3;
        assert!(only_priced(&concessions));
        assert!(only_priced(&Concessions::default()));
        concessions.technology = civcraft_sim::agent_api::Tech::from_name("Alphabet");
        assert!(only_priced(&concessions));
    }
}
