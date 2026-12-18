//! Technology exchange rules in diplomacy.

use super::diplomacy;
use crate::sim::{Pact, Simulation, Tech, research_observation};

impl Simulation {
    pub(in crate::sim) fn transfer_treaty_technology(
        &mut self,
        donor: usize,
        receiver: usize,
        tech: Tech,
    ) -> bool {
        if !self.has_tech(donor, tech) || !self.technology_trade_receivable(receiver, tech) {
            return false;
        }
        // Accepted trades historically consumed one draw. Keep seeded games in sync.
        self.rand_below(100);
        let was_researching = self.players[receiver].researching == tech;
        self.discover_with_source(
            receiver,
            tech,
            research_observation::TechnologySource::Trade,
            Some(donor),
        );
        if was_researching {
            let next = self.next_research_target(receiver);
            self.choose_research_tech(receiver, next);
        }
        true
    }

    pub(in crate::sim) fn tech_sell_price(
        &self,
        seller: usize,
        buyer: usize,
        tech: Tech,
    ) -> Option<i32> {
        (self.has_tech(seller, tech) && self.technology_trade_receivable(buyer, tech))
            .then(|| self.advance_value(buyer, tech))
    }

    pub(in crate::sim) fn technology_trade_receivable(&self, receiver: usize, tech: Tech) -> bool {
        tech.is_researchable_advance() && self.tech_available(receiver, tech)
    }

    pub(in crate::sim) fn ai_treaty_clause_balance(
        &self,
        owner: usize,
        other: usize,
        give: &diplomacy::Concessions,
        receive: &diplomacy::Concessions,
        after: Pact,
    ) -> Option<(i64, bool)> {
        if self.is_human_controlled(other) {
            let value = self.table_value(owner, other, give, receive, after).ok()?;
            return Some((value.gain - value.price, value.gift));
        }
        self.proposal_balance(owner, other, give, receive, after)
    }

    // Use the same treaty rules for computer proposals. Strategic technology
    // bids use only public information about the other party.
    fn proposal_balance(
        &self,
        owner: usize,
        other: usize,
        give: &diplomacy::Concessions,
        receive: &diplomacy::Concessions,
        after: Pact,
    ) -> Option<(i64, bool)> {
        if give.gold > receive.gold
            && i64::from(self.players[owner].gold) - i64::from(give.gold) + i64::from(receive.gold)
                < i64::from(self.diplomatic_trade_reserve(owner))
        {
            return None;
        }
        if self.plans_war_on(owner, other)
            && (give.passage()
                || give.protection()
                || !give.alliances().is_empty()
                || !give.contacts().is_empty())
        {
            return None;
        }
        let value = self
            .price_terms(owner, other, give, receive, after, true)
            .ok()?;
        if after == Pact::Peace
            && self.allied(owner, other)
            && give.gold > 0
            && give == &diplomacy::Concessions::default().set_gold(give.gold)
            && receive == &diplomacy::Concessions::default()
            && give.gold <= self.diplomatic_aid_allowance(owner, other)
        {
            return Some((0, false));
        }
        Some((value.gain - value.price, value.gift))
    }

    pub(in crate::sim) fn ai_accepts_treaty_exchange(
        &self,
        a: usize,
        b: usize,
        terms: &[diplomacy::Concessions; 2],
        after: Pact,
    ) -> bool {
        [(a, b), (b, a)]
            .into_iter()
            .enumerate()
            .all(|(side, (owner, other))| {
                !self.is_classic(owner)
                    || self
                        .proposal_balance(owner, other, &terms[side], &terms[1 - side], after)
                        .is_some_and(|(balance, _)| balance >= 0)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    /// An agent seat given the advance it was researching picks the next
    /// one through its brain, drawing no dice beyond the transfer's own.
    #[test]
    fn an_agent_given_its_current_research_asks_its_brain_for_the_next() {
        let traded = |researching_the_gift: bool| {
            let mut sim = Simulation::new(crate::test_support::seeded_map());
            sim.players[1].control = crate::sim::ControlMode::Agent(crate::sim::AgentId(1));
            for player in &mut sim.players {
                player.known.clear();
            }
            sim.players[1].research_goal = Tech::UNSET;
            let available: Vec<Tech> = Tech::all()
                .filter(|&tech| tech.is_researchable_advance() && sim.tech_available(1, tech))
                .collect();
            let gift = available[0];
            sim.players[1].researching = if researching_the_gift {
                gift
            } else {
                available[1]
            };
            sim.players[2].known.push(gift);
            assert!(sim.transfer_treaty_technology(2, 1, gift));
            sim
        };
        let gifted = traded(true);
        let cheapest = Tech::all()
            .filter(|&tech| tech.is_researchable_advance() && gifted.tech_available(1, tech))
            .min_by_key(|&tech| gifted.target_cost(1, tech))
            .unwrap();
        assert_eq!(gifted.players[1].researching, cheapest);
        assert_eq!(gifted.random_snapshot(), traded(false).random_snapshot());
    }

    #[test]
    fn accepted_trade_preserves_the_donors_advance_and_consumes_one_draw() {
        let mut actual = Simulation::new(crate::test_support::seeded_map());
        let mut expected = actual.clone();
        actual.players[HUMAN].known.clear();
        expected.players[HUMAN].known.clear();
        actual.players[1].known = vec![Tech::ALPHABET];
        actual.players[HUMAN].researching = Tech::POTTERY;
        actual.players[HUMAN].research = 7;

        assert!(actual.transfer_treaty_technology(1, HUMAN, Tech::ALPHABET));
        expected.rand_below(100);

        assert!(actual.has_tech(HUMAN, Tech::ALPHABET));
        assert!(actual.has_tech(1, Tech::ALPHABET));
        assert_eq!(actual.players[HUMAN].research, 7);
        assert_eq!(actual.random_snapshot(), expected.random_snapshot());
    }

    #[test]
    fn trading_cannot_skip_prerequisites_or_consume_a_draw_on_rejection() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.players[HUMAN].known.clear();
        sim.players[1].known = vec![Tech::INVENTION];
        let before = sim.random_snapshot();
        assert!(sim.tech_sell_price(1, HUMAN, Tech::INVENTION).is_none());
        assert!(!sim.transfer_treaty_technology(1, HUMAN, Tech::INVENTION));
        assert!(!sim.has_tech(HUMAN, Tech::INVENTION));
        assert!(sim.has_tech(1, Tech::INVENTION));
        assert_eq!(sim.random_snapshot(), before);
    }
}
