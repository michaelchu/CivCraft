//! Bounded negotiations over existing gold, information and peace clauses.
use super::deals::GPT_VALUE;
use super::{Concessions, Pact, Resource, Simulation, TreatyMap, TreatyOffer};
use crate::rules::native::NegotiationPolicy;
use crate::sim::trace;
use serde::Serialize;

fn policy() -> &'static NegotiationPolicy {
    &crate::rules::native::diplomacy().negotiations
}

#[derive(Serialize)]
struct Decision {
    actor: usize,
    other: usize,
    reason: &'static str,
    actor_reserve: i32,
    funding_shortfall: i32,
    peace_value: [i64; 2],
    compensation: i64,
    selected: Option<TreatyOffer>,
}
impl trace::Payload for Decision {
    const KIND: &'static str = "diplomacy.negotiation_decision";
}

impl Simulation {
    /// The recipient's own funding assessment is shared when requesting aid.
    /// Human queues and funding preferences are never inferred.
    pub(in crate::sim) fn diplomatic_aid_allowance(&self, donor: usize, recipient: usize) -> i32 {
        self.diplomatic_aid_allowance_with_shortfall(donor, recipient, None)
    }

    /// `recipient_shortfall` lets a caller that already evaluated the
    /// recipient's funding shortfall for this unchanged state pass it in
    /// instead of rescanning every recipient city.
    fn diplomatic_aid_allowance_with_shortfall(
        &self,
        donor: usize,
        recipient: usize,
        recipient_shortfall: Option<i32>,
    ) -> i32 {
        let friends = || {
            if self.is_classic(donor) {
                self.friendly_towards(donor, recipient)
            } else {
                // The requesting AI's attitude gates a request to a human,
                // whose willingness remains an explicit approval decision.
                self.friendly_towards(recipient, donor)
            }
        };
        if !self.is_classic(recipient)
            || !self.allied(donor, recipient)
            || donor == recipient
            || !self.player_alive(donor)
            || !self.player_alive(recipient)
            || self.ai_war_countdown(donor, recipient) >= 0
            || self.ai_war_countdown(recipient, donor) >= 0
            || !friends()
        {
            return 0;
        }
        let reserve = if self.is_classic(donor) {
            let strategy = self.strategic_priorities(donor);
            if strategy.economic_crisis || strategy.preparing {
                return 0;
            }
            // The shortfall is the target minus gold, so one target
            // evaluation answers both the shortfall gate and the reserve.
            let donor_target = self.diplomatic_funding_target(donor);
            if donor_target.saturating_sub(self.players[donor].gold).max(0) > 0 {
                return 0;
            }
            self.diplomatic_trade_reserve(donor).max(donor_target)
        } else {
            0
        };
        let surplus = i64::from(self.players[donor].gold.saturating_sub(reserve).max(0));
        let budget = surplus * i64::from(policy().aid_surplus_percent) / 100;
        recipient_shortfall
            .unwrap_or_else(|| self.diplomatic_funding_shortfall(recipient))
            .min(policy().maximum_aid)
            .min(budget as i32)
    }

    /// Use only information the giver can actually transfer. Old/repeated maps
    /// do not become an inexhaustible source of trade value.
    fn new_map_tiles(&self, giver: usize, receiver: usize, map: TreatyMap) -> usize {
        self.observed_map
            .tiles
            .iter_player(giver)
            .filter(|(index, _)| {
                let tile = &self.tiles[*index];
                tile.known_by[giver] && !tile.known_by[receiver] && map.includes(tile, giver)
            })
            .count()
    }

    // 0x44b4b0. A refresh counts only if the seller actually knows the change.
    pub(in crate::sim) fn map_price(&self, giver: usize, receiver: usize, map: TreatyMap) -> i64 {
        let overlays = |t: &crate::sim::Tile| {
            (
                t.road,
                t.railroad,
                t.irrigation,
                t.mine,
                t.base,
                t.pollution,
                t.craters,
                t.hut,
            )
        };
        let human = self.is_human_controlled(receiver);
        let living: Vec<_> = (0..self.civilization_count)
            .filter(|&p| self.player_alive(p))
            .collect();
        let mut points = 0;
        for (index, (_, seen)) in self.observed_map.tiles.iter_player(giver) {
            let tile = &self.tiles[index];
            if !tile.known_by[giver] || !map.includes(tile, giver) {
                continue;
            }
            if !tile.known_by[receiver] {
                points += if tile.terrain.is_water() {
                    1
                } else if human && living.iter().filter(|&&p| tile.known_by[p]).take(2).count() < 2
                {
                    12
                } else {
                    4
                };
            } else if overlays(seen) == overlays(tile)
                && self
                    .observed_map
                    .tiles
                    .get(&(receiver, index))
                    .is_some_and(|(_, old)| overlays(old) != overlays(tile))
            {
                points += 2;
            }
        }
        if points == 0 { 0 } else { (points / 16).max(1) }
    }

    pub(in crate::sim) fn diplomatic_map_value(
        &self,
        owner: usize,
        other: usize,
        map: TreatyMap,
        giving: bool,
        after: Pact,
    ) -> Option<i64> {
        let (giver, receiver) = if giving {
            (owner, other)
        } else {
            (other, owner)
        };
        let price = self.map_price(giver, receiver, map);
        // Strategic refusals remain separate from the price of the information.
        if giving
            && price > 0
            && after == Pact::Peace
            && self.is_classic(owner)
            && (self.ai_war_countdown(owner, other) >= 0
                || (!self.allied(owner, other) && !self.friendly_towards(owner, other))
                || !self.diplomacy.vision_safe(owner, other)
                || (!self.allied(owner, other)
                    && self.tech_trade_partner_is_dangerous(owner, other)))
        {
            return None;
        }
        Some(if giving { -price } else { price })
    }

    /// Whether `helper`'s war with `enemy` helps its ally `observer`.
    fn benefits_from_ally_support(&self, observer: usize, helper: usize, enemy: usize) -> bool {
        observer != helper
            && observer != enemy
            && self.player_alive(observer)
            && self.allied(observer, helper)
            && self.diplomatic_at_war(observer, enemy)
    }

    /// Recovery is valuable under an actual deficit or observed military
    /// disadvantage. Hidden enemy armies and research do not enter this value.
    pub(super) fn diplomatic_peace_value(&self, owner: usize, other: usize) -> i64 {
        if !self.is_classic(owner)
            || self.contacted_pact(owner, other) != Some(Pact::War)
            || (0..self.civilization_count)
                .any(|ally| self.benefits_from_ally_support(ally, owner, other))
        {
            return 0;
        }
        let strategy = self.strategic_priorities(owner);
        let own = self.diplomatic_military_force(owner, owner);
        let enemy = self.diplomatic_military_force(owner, other);
        let military =
            (enemy - own * policy().peace_visible_force_ratio).max(0) * policy().peace_force_value;
        let fiscal = if strategy.economic_crisis {
            i64::from(strategy.projected_income.saturating_neg().max(0))
                * i64::from(policy().peace_income_horizon)
        } else {
            0
        };
        let multi_front = if strategy.wars >= 2 {
            (strategy.wars - 1) as i64 * 80
        } else {
            0
        };
        ((fiscal + military + multi_front) * i64::from(strategy.economy + strategy.science)
            / i64::from(2 * strategy.military).max(1))
        .min(policy().maximum_peace_value)
    }

    fn need_decision(&self, owner: usize, other: usize) -> Decision {
        Decision {
            actor: owner,
            other,
            reason: "no_affordable_agreement",
            actor_reserve: self.diplomatic_trade_reserve(owner),
            funding_shortfall: 0,
            peace_value: [0; 2],
            compensation: 0,
            selected: None,
        }
    }

    fn recovery_negotiation(&self, owner: usize, other: usize) -> Option<Decision> {
        // At war, peace is the need; between allies, funding the war.
        match self.contacted_pact(owner, other) {
            // Computers settle their wars among themselves.
            Some(Pact::War) if !(self.is_classic(owner) && self.is_classic(other)) => {}
            Some(Pact::Peace) if owner != other && self.allied(owner, other) => {}
            _ => return None,
        }
        let mut decision = self.need_decision(owner, other);
        decision.peace_value = [
            self.diplomatic_peace_value(owner, other),
            self.diplomatic_peace_value(other, owner),
        ];
        if decision.peace_value[0] > 0 {
            let pact = self.next_pact(owner, other)?;
            if pact != Pact::Peace
                || self.pact_refusal(owner, other, pact).is_some()
                || self.pact_refusal(other, owner, pact).is_some()
            {
                return None;
            }
            let mut offer = TreatyOffer {
                pact: Some(pact),
                ..Default::default()
            };
            // A reluctant counterpart can receive compensation, bounded by
            // the proposer's recovery benefit and spendable reserves.
            let compensation = if self.is_classic(other) {
                (-self.pact_clause_value(other, owner, pact)).max(0)
            } else {
                0
            };
            decision.compensation = compensation;
            let spendable = self.players[owner]
                .gold
                .saturating_sub(decision.actor_reserve)
                .max(0);
            if compensation <= decision.peace_value[0] && compensation <= i64::from(spendable) {
                offer.terms[usize::from(owner > other)].gold = compensation as i32;
                if self.accepts_negotiated_offer(owner, other, &offer) {
                    decision.reason = "war_recovery";
                    decision.selected = Some(offer);
                }
            }
            return Some(decision);
        }
        if !self.allied(owner, other) {
            return None;
        }
        for recipient in [owner, other] {
            if !self.is_classic(recipient) {
                continue;
            }
            let donor = if recipient == owner { other } else { owner };
            let shortfall = self.diplomatic_funding_shortfall(recipient);
            let amount =
                self.diplomatic_aid_allowance_with_shortfall(donor, recipient, Some(shortfall));
            decision.funding_shortfall = decision.funding_shortfall.max(shortfall);
            if amount > 0 {
                let mut offer = TreatyOffer::default();
                offer.terms[usize::from(donor > recipient)].gold = amount;
                if self.accepts_negotiated_offer(owner, other, &offer) {
                    decision.reason = "ally_funding";
                    decision.selected = Some(offer);
                    return Some(decision);
                }
            }
        }
        (decision.funding_shortfall > 0).then_some(decision)
    }

    fn accepts_negotiated_offer(&self, a: usize, b: usize, offer: &TreatyOffer) -> bool {
        let key = Self::relation_key(a, b);
        let after = offer.pact.unwrap_or_else(|| self.pact(a, b));
        [(key.0, key.1), (key.1, key.0)]
            .into_iter()
            .enumerate()
            .all(|(side, (owner, other))| {
                !self.is_classic(owner)
                    || (offer
                        .pact
                        .is_none_or(|pact| self.pact_refusal(owner, other, pact).is_none())
                        && self
                            .ai_treaty_clause_balance(
                                owner,
                                other,
                                &offer.terms[side],
                                &offer.terms[1 - side],
                                after,
                            )
                            .is_some_and(|(balance, _)| {
                                balance
                                    + offer.pact.map_or(0, |pact| {
                                        self.pact_clause_value(owner, other, pact)
                                    })
                                    >= 0
                            }))
            })
    }

    /// Luxuries and strategic resources `giver` can spare that `receiver` wants.
    pub(super) fn wanted_spares(&self, giver: usize, receiver: usize) -> Vec<Resource> {
        let Some(capital) = self.capital_of(giver) else {
            return Vec::new();
        };
        let mut spares: Vec<_> = self
            .connected_resources(capital)
            .iter()
            .copied()
            .filter(|&resource| {
                self.spare_copies(giver, resource) > 0
                    && self.resource_value(receiver, resource) > 0
            })
            .collect();
        spares.sort_by_cached_key(|&resource| {
            std::cmp::Reverse(self.resource_value(receiver, resource))
        });
        spares
    }

    /// A swap of spare resources, or one sold for gold per turn.
    fn resource_negotiation(&self, owner: usize, other: usize) -> Option<Decision> {
        if !self.is_classic(owner)
            || self.ai_war_countdown(owner, other) >= 0
            || self.ai_war_countdown(other, owner) >= 0
            || !self.capitals_connected(owner, other)
        {
            return None;
        }
        let side = usize::from(owner > other);
        let mine = self.wanted_spares(owner, other);
        let theirs = self.wanted_spares(other, owner);
        let mut candidates = Vec::new();
        for &given in &mine {
            for &taken in &theirs {
                let mut offer = TreatyOffer::default();
                offer.terms[side] = Concessions::default().add_resource(given);
                offer.terms[1 - side] = Concessions::default().add_resource(taken);
                candidates.push(("resource_swap", offer));
            }
        }
        for (seller, buyer, spares) in [(owner, other, &mine), (other, owner, &theirs)] {
            for &resource in spares {
                // A whole GPT is worth 18. Settle the remainder in gold so
                // both sides evaluate the proposed price identically.
                let value = self.resource_value(buyer, resource);
                let value = value * self.asking_percent(seller, buyer) / 100;
                let price = (value / GPT_VALUE).min(i64::from(self.trade_income(buyer))) as i32;
                let remainder = (value - i64::from(price) * GPT_VALUE) as i32;
                if price == 0 || remainder > self.players[buyer].gold {
                    continue;
                }
                let mut offer = TreatyOffer::default();
                let seller_side = if seller == owner { side } else { 1 - side };
                offer.terms[seller_side] = Concessions::default().add_resource(resource);
                offer.terms[1 - seller_side] = Concessions::default()
                    .set_gold_per_turn(price)
                    .set_gold(remainder);
                candidates.push(("resource_sale", offer));
            }
        }
        let (reason, offer) = candidates
            .into_iter()
            .find(|(_, offer)| self.accepts_negotiated_offer(owner, other, offer))?;
        let mut decision = self.need_decision(owner, other);
        decision.reason = reason;
        decision.selected = Some(offer);
        Some(decision)
    }

    fn information_negotiation(&self, owner: usize, other: usize) -> Option<Decision> {
        if self.ai_war_countdown(owner, other) >= 0 || self.ai_war_countdown(other, owner) >= 0 {
            return None;
        }
        let mut decision = self.need_decision(owner, other);
        let side = usize::from(owner > other);
        let after = self.pact(owner, other);
        if !self.either_knows(owner, other, crate::sim::Tech::NAVIGATION) {
            return None;
        }
        let map = TreatyMap::World;
        if self.new_map_tiles(owner, other, map) >= policy().map_minimum_tiles
            && self.new_map_tiles(other, owner, map) >= policy().map_minimum_tiles
        {
            let offer = TreatyOffer {
                terms: std::array::from_fn(|_| Concessions::default().set_map(Some(map))),
                ..Default::default()
            };
            if self.accepts_negotiated_offer(owner, other, &offer) {
                decision.reason = "map_exchange";
                decision.selected = Some(offer);
                return Some(decision);
            }
        }
        for giver in [other, owner] {
            let receiver = if giver == owner { other } else { owner };
            if self.new_map_tiles(giver, receiver, map) < policy().map_minimum_tiles {
                continue;
            }
            let Some(ask) = self.diplomatic_map_value(giver, receiver, map, true, after) else {
                continue;
            };
            let ask = -ask * self.asking_percent(giver, receiver) / 100;
            let Some(bid) = self.diplomatic_map_value(receiver, giver, map, false, after) else {
                continue;
            };
            let reserve = if self.is_classic(receiver) {
                self.diplomatic_trade_reserve(receiver)
            } else {
                0
            };
            let spendable = self.players[receiver].gold.saturating_sub(reserve).max(0);
            if ask > bid || ask > i64::from(spendable) {
                continue;
            }
            let gold = ((ask + bid) / 2).min(i64::from(spendable));
            let mut offer = TreatyOffer::default();
            let giver_side = if giver == owner { side } else { 1 - side };
            offer.terms[giver_side] = Concessions::default().set_map(Some(map));
            offer.terms[1 - giver_side].gold = gold as i32;
            if self.accepts_negotiated_offer(owner, other, &offer) {
                decision.reason = "useful_map";
                decision.selected = Some(offer);
                return Some(decision);
            }
        }
        None
    }

    pub(super) fn trace_recovery_offer(
        &mut self,
        owner: usize,
        other: usize,
        offer: &TreatyOffer,
    ) -> bool {
        if !offer.pact.is_some_and(|pact| pact == Pact::Peace)
            || self.diplomatic_peace_value(owner, other) == 0
        {
            return false;
        }
        let mut decision = self.need_decision(owner, other);
        decision.reason = "war_recovery";
        decision.peace_value = [
            self.diplomatic_peace_value(owner, other),
            self.diplomatic_peace_value(other, owner),
        ];
        decision.selected = Some(offer.clone());
        self.trace.emit(
            self.turn,
            || {
                vec![
                    trace::Entity::Civilization(owner),
                    trace::Entity::Civilization(other),
                ]
            },
            || decision,
        );
        true
    }

    pub(in crate::sim) fn advance_need_negotiation(
        &mut self,
        owner: usize,
        other: usize,
        information: bool,
    ) -> bool {
        let decision = if information {
            self.resource_negotiation(owner, other)
                .or_else(|| self.information_negotiation(owner, other))
        } else {
            self.recovery_negotiation(owner, other)
        };
        let Some(decision) = decision else {
            return false;
        };
        let selected = decision.selected.clone();
        let reason = decision.reason;
        self.trace.emit(
            self.turn,
            || {
                vec![
                    trace::Entity::Civilization(owner),
                    trace::Entity::Civilization(other),
                ]
            },
            || decision,
        );
        if let Some(offer) = selected {
            self.send_ai_negotiated_offer(owner, other, &offer, reason);
            true
        } else {
            false
        }
    }

    pub(in crate::sim) fn send_ai_negotiated_offer(
        &mut self,
        owner: usize,
        other: usize,
        offer: &TreatyOffer,
        reason: &'static str,
    ) {
        self.trace_diplomacy(
            owner,
            other,
            "offer_proposed",
            reason,
            self.contacted_pact(owner, other),
            Some(offer),
        );
        let key = Self::relation_key(owner, other);
        if self.is_computer_controlled(other) {
            self.execute_offer(key.0, key.1, offer);
        } else {
            self.post_treaty_offer(key, offer.clone());
            self.diplomacy.note_talk(owner, other, self.turn);
            let after = self.turn.saturating_add(super::demands::TALK_TURNS);
            self.schedule_trade_review(key, after);
        }
    }
}

#[cfg(test)]
mod tests;
