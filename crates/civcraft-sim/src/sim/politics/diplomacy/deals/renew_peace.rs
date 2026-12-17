//! Conquests 43C931–43CCE7, renegotiating peace with a person.
use super::{Deal, DealEnd, Pact, Simulation, TreatyOffer};

impl Simulation {
    pub(super) fn renew_mixed_peace(&mut self, deal: &Deal, computer: usize, person: usize) {
        // 43C9F3 and 43CAAD skip undoing peace while removing the rest.
        self.end_deal(deal.id, DealEnd::Cancelled, None);
        if !self.pact_transition_allowed(computer, person)
            || !self.pact_transition_allowed(person, computer)
        {
            return;
        }
        let peace = TreatyOffer {
            pact: Some(Pact::Peace),
            ..Default::default()
        };
        self.send_ai_negotiated_offer(computer, person, &peace, "renew_peace");
        if self.is_viewer(person) {
            self.add_event(format!(
                "{} proposes renewing peace without the old terms. Refusal means war.",
                self.players[computer].name
            ));
        }
    }

    /// A peace-only offer while already at peace is unique to message 6.
    /// Ordinary peace offers require war. The pending offer survives saves.
    pub(in crate::sim) fn renewing_peace(&self, other: usize) -> bool {
        let actor = self.actor();
        self.diplomacy
            .relations
            .get(&Self::relation_key(actor, other))
            .is_some_and(|relation| {
                relation.pact == Pact::Peace
                    && relation
                        .offer
                        .as_ref()
                        .is_some_and(|offer| offer.pact == Some(Pact::Peace) && !offer.bundled())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::diplomacy::{deals::DEAL_TURNS, war_planning_game};
    use crate::sim::{Command, HUMAN};

    fn mixed() -> Simulation {
        let mut game = war_planning_game();
        let mut offer = TreatyOffer {
            pact: Some(Pact::Peace),
            ..Default::default()
        };
        offer.terms[1].gold_per_turn = 3;
        game.start_deal(HUMAN, 1, &offer);
        game.turn += DEAL_TURNS;
        game
    }

    #[test]
    fn accepting_renews_only_peace_and_does_not_charge_expired_payments() {
        let mut game = mixed();
        game.players[1].gold = 20;
        game.advance_deals_for(1);
        assert_eq!(game.players[1].gold, 20);
        assert!(game.renewing_peace(1));
        assert!(!game.at_war(HUMAN, 1));
        let offer = game.treaty_offer(1).unwrap();
        assert_eq!(game.asking_price(1, &offer), None);
        let stale = TreatyOffer::default();
        assert_eq!(
            game.diplomacy_meeting_view(1, Some(stale)).unwrap().offer,
            offer
        );
        assert!(game.apply(Command::AcceptOffer(1, offer)));
        assert!(game.treaty_offer(1).is_none());
        assert!(!game.at_war(HUMAN, 1));
        assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    }

    #[test]
    fn only_explicit_refusal_of_pending_renewal_declares_war() {
        let mut game = mixed();
        game.advance_deals_for(1);
        assert!(!game.apply(Command::RefuseAudience(1)));
        assert!(game.renewing_peace(1));
        assert!(game.apply(Command::DeclineOffer(1)));
        assert!(game.at_war(HUMAN, 1));
        assert!(game.treaty_offer(1).is_none());
    }

    #[test]
    fn cancelling_an_expired_bundle_with_peace_declares_war() {
        let mut game = mixed();
        let id = game.deals_between(HUMAN, 1).next().unwrap().id;
        game.turn -= 1;
        assert!(!game.apply(Command::cancel_deal(id)));
        game.turn += 1;
        assert!(game.apply(Command::cancel_deal(id)));
        assert!(game.at_war(HUMAN, 1));
    }
}
