//! Technology exchange rules in diplomacy.

use super::diplomacy;
use crate::sim::{BARBARIANS, Pact, Simulation, Tech, research_observation};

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
        self.tech_trade_quote(seller, buyer, tech)
            .and_then(|(price, danger)| (!danger).then_some(price))
    }

    pub(in crate::sim) fn tech_trade_quote(
        &self,
        seller: usize,
        buyer: usize,
        tech: Tech,
    ) -> Option<(i32, bool)> {
        let dangerous = self.tech_trade_danger(seller, buyer, tech)?;
        Some((self.advance_value(buyer, tech), dangerous))
    }

    pub(in crate::sim) fn tech_trade_danger(
        &self,
        seller: usize,
        buyer: usize,
        tech: Tech,
    ) -> Option<bool> {
        if !self.has_tech(seller, tech) || !self.technology_trade_receivable(buyer, tech) {
            return None;
        }
        let mut dangerous = false;
        for third in 0..self.players.len() {
            if third == seller
                || third == buyer
                || third == BARBARIANS
                || !self.player_alive(third)
                || self.has_tech(third, tech)
                || !self.allied(buyer, third)
            {
                continue;
            }
            dangerous |= self.tech_trade_partner_is_dangerous(seller, third);
        }
        Some(dangerous)
    }

    fn technology_trade_receivable(&self, receiver: usize, tech: Tech) -> bool {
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
        self.policy_treaty_clause_balance(owner, other, give, receive, after)
    }

    // Keep proactive trade selection and computer-to-computer policy
    // separate from the leader's evaluation of a player's terms.
    fn policy_treaty_clause_balance(
        &self,
        owner: usize,
        other: usize,
        give: &diplomacy::Concessions,
        receive: &diplomacy::Concessions,
        after: Pact,
    ) -> Option<(i64, bool)> {
        // Native daidiplomacy.c treats city clauses as more than gifts, even
        // when a city is offered for free. Its at-war filter rejects them
        // unless a peace clause moves the resulting state out of war.
        if after == Pact::War
            && (!give.cities().is_empty()
                || !receive.cities().is_empty()
                // C2C3 uses Linear tech costs, so the default AI does not
                // classify advance clauses as harmless gifts while at war.
                || give.technologies().next().is_some()
                || receive.technologies().next().is_some())
        {
            return None;
        }
        let owner_city_count = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .count();
        if !give.cities().is_empty() && owner_city_count.saturating_sub(give.cities().len()) <= 2 {
            // daidiplomacy.c::dai_treaty_evaluate always keeps at least two
            // cities when the AI is the giver.
            return None;
        }
        if give.gold > receive.gold
            && i64::from(self.players[owner].gold) - i64::from(give.gold) + i64::from(receive.gold)
                < i64::from(self.diplomatic_trade_reserve(owner))
        {
            return None;
        }
        let mut clauses = vec![-i64::from(give.gold), i64::from(receive.gold)];
        if after == Pact::Peace
            && self.allied(owner, other)
            && give == &diplomacy::Concessions::default().set_gold(give.gold)
            && receive == &diplomacy::Concessions::default()
            && give.gold <= self.diplomatic_aid_allowance(owner, other)
        {
            // A bounded contribution to an ally's verified need has strategic
            // utility. This is not a general willingness to give away gold.
            clauses.push(i64::from(give.gold));
        }
        clauses.extend(self.per_turn_clause_values(owner, other, give, receive, after)?);
        clauses.extend(self.relational_clause_values(owner, other, give, receive)?);
        // TreatyMap::ALL puts World first. It subsumes Territory.
        if let Some(map) = give.maps().next() {
            clauses.push(self.diplomatic_map_value(owner, other, map, true, after)?);
        }
        if let Some(map) = receive.maps().next() {
            clauses.push(self.diplomatic_map_value(owner, other, map, false, after)?);
        }
        for &id in give.cities() {
            let city = self
                .cities
                .iter()
                .find(|city| city.id == id && city.owner == owner)?;
            clauses.push(-i64::from(self.city_clause_value(city, other)));
        }
        for &id in receive.cities() {
            let city = self
                .cities
                .iter()
                .find(|city| city.id == id && city.owner == other)?;
            clauses.push(i64::from(self.city_clause_value(city, owner)));
        }
        for tech in give.technologies() {
            clauses.push(
                -self
                    .diplomatic_technology_value(owner, other, tech, true)
                    .ok()?,
            );
        }
        for tech in receive.technologies() {
            let price = self
                .diplomatic_technology_value(owner, other, tech, false)
                .ok()?;
            clauses.push(price);
        }
        let gift = clauses.iter().all(|&value| value >= 0);
        let (gain, loss): (Vec<i64>, Vec<i64>) = clauses.iter().partition(|&&value| value > 0);
        let (gain, cost) = (gain.iter().sum::<i64>(), -loss.iter().sum::<i64>());
        // A treaty that ends a war is judged on its plain worth.
        let price = if after == self.pact(owner, other) {
            let over_time =
                self.worth_over_time(receive, owner) > self.worth_over_time(give, other);
            self.full_price(owner, other, cost, over_time)?
        } else {
            cost
        };
        Some((gain - price, gift))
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
                        .policy_treaty_clause_balance(
                            owner,
                            other,
                            &terms[side],
                            &terms[1 - side],
                            after,
                        )
                        .is_some_and(|(value, _)| value >= 0)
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
        assert!(sim.tech_trade_quote(1, HUMAN, Tech::INVENTION).is_none());
        assert!(!sim.transfer_treaty_technology(1, HUMAN, Tech::INVENTION));
        assert!(!sim.has_tech(HUMAN, Tech::INVENTION));
        assert!(sim.has_tech(1, Tech::INVENTION));
        assert_eq!(sim.random_snapshot(), before);
    }
}
