//! Diplomatic offer creation, validation, and resolution.

#[cfg(test)]
use super::TreatyMap;
use super::{BARBARIANS, Concessions, DiplomaticMemory, Pact, Simulation, Tech, TreatyOffer};
use crate::sim::CityId;
use crate::sim::{Building, City, UnitKind};

impl Simulation {
    /// The offer `other` has put to the viewer and that awaits an answer.
    pub fn treaty_offer(&self, other: usize) -> Option<TreatyOffer> {
        self.diplomacy
            .relations
            .get(&Self::relation_key(self.viewer(), other))
            .and_then(|relation| relation.offer.clone())
    }
    #[cfg(test)]
    pub(crate) fn pact_offer(&self, other: usize) -> Option<Pact> {
        self.treaty_offer(other).and_then(|offer| offer.pact)
    }

    pub fn can_negotiate(&self, other: usize) -> bool {
        self.diplomatic_meeting_possible(self.viewer(), other)
    }

    /// Whether the computer answers the viewer's treaty dialog for `other`:
    /// a seated player other than the viewer that no person controls.
    pub(in crate::sim) fn computer_answers_for(&self, other: usize) -> bool {
        !self.is_viewer(other) && other < self.players.len() && !self.is_human_controlled(other)
    }

    pub(crate) fn treaty_trade_technologies(&self, seller: usize, buyer: usize) -> Vec<Tech> {
        Tech::all()
            .filter(|&tech| self.tech_sell_price(seller, buyer, tech).is_some())
            .collect()
    }

    pub(crate) fn treaty_trade_cities(&self, seller: usize, receiver: usize) -> Vec<CityId> {
        if seller == receiver || seller >= self.players.len() || receiver >= self.players.len() {
            return Vec::new();
        }
        self.cities
            .iter()
            .filter(|city| {
                city.owner == seller
                    && (self.is_viewer(seller) || self.tile(city.x, city.y).known_by[receiver])
                    && !city.has_building(Building::PALACE)
                    && !city.has_building(Building::FORBIDDEN_PALACE)
            })
            .map(|city| city.id)
            .collect()
    }

    pub(in crate::sim) fn propose_treaty(&mut self, other: usize, offer: TreatyOffer) -> bool {
        if !self.computer_answers_for(other) || !self.can_negotiate(other) {
            return false;
        }
        if offer.terms[0].gold > self.players[self.viewer()].gold {
            self.add_event("Your treasury cannot cover that treaty offer.");
            return false;
        }
        if let Some(pact) = offer.pact
            && let Some(reason) = self.pact_refusal(other, self.viewer(), pact)
        {
            self.add_event(format!("{} declined. {reason}", self.players[other].name));
            return false;
        }
        if !self.execute_offer(self.viewer(), other, &offer) {
            if let Some(pact) = offer.pact
                && let Some((terms_balance, _)) = self.ai_treaty_clause_balance(
                    other,
                    self.viewer(),
                    &offer.terms[1],
                    &offer.terms[0],
                    pact,
                )
                && let balance = terms_balance + self.pact_clause_value(other, self.viewer(), pact)
                && balance < 0
            {
                let additional = (-balance).min(i64::from(i32::MAX));
                self.add_event(format!(
                    "{} requires at least {additional} more gold or equivalent concessions for that treaty.",
                    self.players[other].name
                ));
                return false;
            }
            self.add_event(format!(
                "{} rejected your treaty terms.",
                self.players[other].name
            ));
            return false;
        }
        self.add_event(format!(
            "{} accepted your treaty terms.",
            self.players[other].name
        ));
        true
    }

    /// Takes what the offer asks of `other` whatever they think of the price,
    /// as long as the terms are valid. They resent being forced.
    pub(in crate::sim) fn demand_treaty(&mut self, other: usize, offer: TreatyOffer) -> bool {
        let viewer = self.viewer();
        if !self.computer_answers_for(other)
            || !self.can_negotiate(other)
            || offer.pact.is_some()
            || offer.vassalage.is_some()
            || offer.terms[0].gold > self.players[viewer].gold
        {
            return false;
        }
        let yielded = self.execute_offer_as(viewer, other, &offer, true);
        let key = Self::relation_key(viewer, other);
        if let Some(relation) = self.diplomacy.relations.get_mut(&key) {
            let love = &mut relation.trust[usize::from(other > viewer)];
            *love = love.saturating_sub(
                crate::rules::native::diplomacy()
                    .negotiations
                    .demand_resentment,
            );
        }
        let name = self.players[other].name.clone();
        self.add_event(if yielded {
            format!("{name} gave in to your demands.")
        } else {
            format!("{name} refused your demands.")
        });
        yielded
    }

    pub(in crate::sim) fn accept_offer(&mut self, other: usize, offer: TreatyOffer) -> bool {
        // Native acceptance looks up the existing meeting; contact expiry
        // prevents opening a new meeting, not concluding an existing one.
        if other >= self.players.len()
            || !self.player_alive(other)
            || self.treaty_offer(other).as_ref() != Some(&offer)
        {
            return false;
        }
        if !self.execute_offer(self.viewer(), other, &offer) {
            self.decline_offer(other);
            self.add_event("That treaty offer is no longer valid.");
            return false;
        }
        self.add_event(format!(
            "Treaty terms agreed with {}.",
            self.players[other].name
        ));
        true
    }

    #[cfg(test)]
    pub(crate) fn map_trade_price(
        &self,
        seller: usize,
        buyer: usize,
        map: TreatyMap,
        pact: Pact,
    ) -> i32 {
        if pact == Pact::Peace && self.allied(seller, buyer) {
            return 0;
        }
        let cities = |owner| {
            self.cities
                .iter()
                .filter(|city| city.owner == owner)
                .count() as i32
        };
        let key = Self::relation_key(seller, buyer);
        let trust = self
            .diplomacy
            .relations
            .get(&key)
            .map_or(0, |relation| relation.trust[usize::from(seller != key.0)]);
        match map {
            TreatyMap::World => {
                (40 * cities(seller).max(1) * if pact == Pact::Peace { 1 } else { 2 }).max(-trust)
            }
            TreatyMap::Sea => (15 * cities(buyer)).max(-7 * trust / 10),
            TreatyMap::Territory => (10 * cities(buyer)).max(-5 * trust / 10),
        }
    }

    pub(in crate::sim) fn city_clause_value(&self, city: &City, buyer: usize) -> i32 {
        let value = 15 * self.city_gold_worth(city);
        if self.city_records.founder(city.id) == Some(buyer) {
            value / 2
        } else {
            value
        }
    }

    pub(in crate::sim) fn city_gold_worth(&self, city: &City) -> i32 {
        let seller = city.owner;
        let forecast = self.city_forecast(city);
        let settler = UnitKind::Settler.stats().cost;
        let growth: i32 = (1..city.size).map(Self::growth_box).sum();
        let units: i32 = self
            .units
            .iter()
            .filter(|unit| {
                unit.owner == seller
                    && unit.home_city == Some(city.id)
                    && (unit.x, unit.y) == (city.x, city.y)
            })
            .map(|unit| {
                let cost = unit.kind.stats().cost;
                if self.production_successor(city, unit.kind).is_some() {
                    cost - cost / 2
                } else {
                    cost
                }
            })
            .sum();
        let buildings: i32 = city
            .buildings
            .iter()
            .map(|&building| {
                let data = building.data();
                data.cost
                    * if self.building_is_obsolete(city, building, None) {
                        1
                    } else if data.genus == crate::rules::Genus::Improvement {
                        2
                    } else {
                        4
                    }
            })
            .sum();
        let output = forecast.food
            + forecast.shields
            + forecast.trade
            + forecast.gross_gold
            + forecast.gross_science
            + forecast.luxury;
        let value =
            2 * (2 * settler + settler * settler / 20) + growth + 10 * output + units + buildings;
        if forecast.disorder {
            3 * value / 4
        } else {
            value
        }
    }

    pub(in crate::sim) fn execute_offer(
        &mut self,
        a: usize,
        b: usize,
        offer: &TreatyOffer,
    ) -> bool {
        self.execute_offer_as(a, b, offer, false)
    }

    /// `forced` skips the AI's valuation of the terms, not their validity.
    fn execute_offer_as(&mut self, a: usize, b: usize, offer: &TreatyOffer, forced: bool) -> bool {
        let previous = self.contacted_pact(a, b);
        let accepted = self.execute_offer_inner(a, b, offer, forced);
        self.trace_diplomacy(
            a,
            b,
            if accepted {
                "offer_accepted"
            } else {
                "offer_rejected"
            },
            if accepted {
                "terms_executed"
            } else {
                "validation_or_valuation_failed"
            },
            previous,
            Some(offer),
        );
        accepted
    }

    fn execute_offer_inner(
        &mut self,
        a: usize,
        b: usize,
        offer: &TreatyOffer,
        forced: bool,
    ) -> bool {
        if a == b || a >= self.players.len() || b >= self.players.len() {
            return false;
        }
        if let Some(terms) = offer.vassalage {
            if offer.pact.is_some()
                || offer.terms != [Concessions::default(), Concessions::default()]
            {
                return false;
            }
            let Ok(changes) = self.plan_vassalage(a, b, terms) else {
                return false;
            };
            if !self.ai_accepts_vassalage(a, b, terms) {
                return false;
            }
            self.establish_vassalage(a, b, terms, changes);
            return true;
        }
        let Some(gifts) = self.accepted_gifts_as(a, b, offer, forced) else {
            return false;
        };
        let key = Self::relation_key(a, b);
        if let Some(pact) = offer.pact {
            self.sign_pact(a, b, pact);
        }
        let relation = self.diplomacy.relations.entry(key).or_default();
        relation.offer = None;
        for (index, (giver, receiver)) in [(key.0, key.1), (key.1, key.0)].into_iter().enumerate() {
            let terms = &offer.terms[index];
            self.players[giver].gold -= terms.gold;
            self.players[receiver].gold += terms.gold;
        }
        for (index, (donor, receiver)) in [(key.0, key.1), (key.1, key.0)].into_iter().enumerate() {
            for tech in offer.terms[index].technologies() {
                self.transfer_treaty_technology(donor, receiver, tech);
            }
        }
        for (index, (giver, receiver)) in [(key.0, key.1), (key.1, key.0)].into_iter().enumerate() {
            for map in offer.terms[index].maps() {
                self.transfer_treaty_map(giver, receiver, map);
            }
        }
        for (index, receiver) in [key.1, key.0].into_iter().enumerate() {
            self.execute_relational_terms(receiver, &offer.terms[index]);
        }
        for (index, receiver) in [key.1, key.0].into_iter().enumerate() {
            for &id in offer.terms[index].cities() {
                let city = self.city_index_by_id(id).unwrap();
                self.transfer_traded_city(city, receiver);
            }
        }
        self.start_deal(a, b, offer);
        self.join_wars(key.0, key.1, offer.terms[0].alliances());
        self.remember_completed_trade(a, b, offer);
        for (owner, balance) in gifts {
            let cities = self
                .cities
                .iter()
                .filter(|city| city.owner == owner)
                .count() as i64;
            let gain = (balance / (cities * 10 + 1)).min(30 * 150) * 100;
            let side = usize::from(owner > if owner == key.0 { key.1 } else { key.0 });
            let love = &mut self.diplomacy.relations.get_mut(&key).unwrap().trust[side];
            *love = (i64::from(*love) + gain).min(i64::from(i32::MAX)) as i32;
        }
        true
    }

    /// Checks a pact and concessions without changing anything: `None` if they
    /// are invalid or an AI side refuses, else what each AI gains from a gift.
    pub(super) fn accepted_gifts(
        &self,
        a: usize,
        b: usize,
        offer: &TreatyOffer,
    ) -> Option<Vec<(usize, i64)>> {
        self.accepted_gifts_as(a, b, offer, false)
    }

    fn accepted_gifts_as(
        &self,
        a: usize,
        b: usize,
        offer: &TreatyOffer,
        forced: bool,
    ) -> Option<Vec<(usize, i64)>> {
        if offer.pact.is_some()
            && (!self.pact_transition_allowed(a, b) || self.vassal_master(b).is_some())
        {
            return None;
        }
        if offer
            .pact
            .is_some_and(|pact| self.pact_refusal(b, a, pact).is_some())
        {
            return None;
        }
        let key = Self::relation_key(a, b);
        let after = offer.pact.unwrap_or_else(|| self.pact(a, b));
        if offer.terms[0].protection() != offer.terms[1].protection() {
            // A protection pact binds both sides or neither.
            return None;
        }
        let targets = |side: usize| {
            let mut targets = offer.terms[side].alliances().to_vec();
            targets.sort_unstable();
            targets
        };
        if targets(0) != targets(1) {
            // An alliance takes both nations to war.
            return None;
        }
        for (index, (giver, receiver)) in [(key.0, key.1), (key.1, key.0)].into_iter().enumerate() {
            let terms = &offer.terms[index];
            if !terms.valid_access()
                || !terms.cities_are_unique()
                || !terms.technologies_are_unique()
                || terms.cities().iter().any(|&id| {
                    self.cities.iter().all(|city| {
                        city.id != id
                            || city.owner != giver
                            || city.has_building(Building::PALACE)
                            || city.has_building(Building::FORBIDDEN_PALACE)
                    })
                })
                || !self.per_turn_terms_valid(giver, receiver, terms, after)
                || !self.one_off_relational_terms_valid(giver, receiver, terms)
                || terms.gold < 0
                || self.players[giver].gold < terms.gold
                || terms
                    .technologies()
                    .any(|tech| self.tech_trade_quote(giver, receiver, tech, true).is_none())
            {
                return None;
            }
        }
        let mut gifts = Vec::new();
        for (side, (owner, other)) in [(key.0, key.1), (key.1, key.0)].into_iter().enumerate() {
            if !self.is_ai_controlled(owner) {
                continue;
            }
            let (mut balance, mut gift) = self.ai_treaty_clause_balance(
                owner,
                other,
                &offer.terms[side],
                &offer.terms[1 - side],
                after,
            )?;
            if let Some(pact) = offer.pact {
                if self.pact_refusal(owner, other, pact).is_some() {
                    return None;
                }
                let value = self.pact_clause_value(owner, other, pact);
                balance += value;
                gift &= value >= 0;
            }
            if balance < 0 && !forced {
                return None;
            }
            if gift && balance > 0 {
                gifts.push((owner, balance));
            }
        }
        Some(gifts)
    }

    pub(in crate::sim) fn tech_trade_partner_is_dangerous(
        &self,
        owner: usize,
        other: usize,
    ) -> bool {
        let stance = self.pact(owner, other);
        if stance == Pact::War
            && self
                .diplomacy
                .relations
                .contains_key(&Self::relation_key(owner, other))
        {
            return true;
        }
        let has_hostile_ally = (0..self.players.len()).any(|third| {
            third != owner
                && third != other
                && third != BARBARIANS
                && self.player_alive(third)
                && self.allied(other, third)
                && self.at_war(owner, third)
                && self
                    .diplomacy
                    .relations
                    .contains_key(&Self::relation_key(owner, third))
        });
        has_hostile_ally
            || self
                .diplomacy
                .relations
                .get(&Self::relation_key(owner, other))
                .is_none_or(|relation| {
                    let side = usize::from(owner > other);
                    relation.cause_until[side] > self.turn || relation.trust[side] < 1000
                })
    }

    #[cfg(test)]
    fn technology_exchange_terms(
        &self,
        proposer: usize,
        recipient: usize,
        after: Pact,
    ) -> [Concessions; 2] {
        let (a, b) = Self::relation_key(proposer, recipient);
        let mut offer = TreatyOffer::default();
        let incoming: Vec<_> = Tech::all()
            .filter_map(|tech| {
                self.tech_sell_price(recipient, proposer, tech)
                    .map(|price| (tech, price))
            })
            .collect();
        let outgoing: Vec<_> = Tech::all()
            .filter_map(|tech| {
                self.tech_sell_price(proposer, recipient, tech)
                    .map(|price| (tech, price))
            })
            .collect();
        'exchange: for &(received, incoming_value) in &incoming {
            for &(given, outgoing_value) in &outgoing {
                let balance = incoming_value - outgoing_value;
                let giver = usize::from(proposer != a);
                let mut terms = [Concessions::default(), Concessions::default()];
                terms[giver].technology = Some(given);
                terms[1 - giver].technology = Some(received);
                terms[giver].gold = balance.max(0);
                terms[1 - giver].gold = (-balance).max(0);
                if self.players[proposer].gold >= terms[giver].gold
                    && self.players[recipient].gold >= terms[1 - giver].gold
                    && self.ai_accepts_treaty_exchange(a, b, &terms, after)
                {
                    offer.terms = terms;
                    break 'exchange;
                }
            }
        }
        offer.terms
    }

    #[cfg(test)]
    pub(super) fn build_offer(&self, a: usize, b: usize, pact: Option<Pact>) -> TreatyOffer {
        let mut offer = TreatyOffer {
            pact,
            ..TreatyOffer::default()
        };
        let after = pact.unwrap_or_else(|| self.pact(a, b));
        if after == Pact::Peace {
            let proposer = if self.is_viewer(a) { b } else { a };
            let recipient = if proposer == a { b } else { a };
            offer.terms = self.technology_exchange_terms(proposer, recipient, after);
        }
        offer
    }

    pub(in crate::sim) fn decline_offer(&mut self, other: usize) -> bool {
        let Some(relation) = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(self.viewer(), other))
        else {
            return false;
        };
        let offer = relation.offer.take();
        if let Some(offer) = &offer {
            self.trace_diplomacy(
                self.viewer(),
                other,
                "offer_declined",
                "explicit_decline",
                self.contacted_pact(self.viewer(), other),
                Some(offer),
            );
        }
        offer.is_some()
    }

    /// "No, not now!": the human turns away a leader who asked for an
    /// audience. Its proposal lapses and it holds a small grievance.
    pub(in crate::sim) fn refuse_audience(&mut self, other: usize) -> bool {
        if !self.decline_offer(other) {
            return false;
        }
        self.remember_relationship(other, self.viewer(), "audience_refused");
        true
    }

    /// The human asks `other` for talks and the computer will not hear it:
    /// no contact, no embassy, or a civilization that never negotiates. Civ
    /// III's Foreign Advisor says `NODIPLOMACY`. Returns whether it refused.
    pub(in crate::sim) fn request_talks(&mut self, other: usize) -> bool {
        if !self.computer_answers_for(other)
            || other == BARBARIANS
            || !self.player_alive(other)
            || self.can_negotiate(other)
            || self.treaty_offer(other).is_some()
        {
            return false;
        }
        let noun = self.civilization_noun(other);
        self.add_event(format!("The {noun} refused to acknowledge our envoy!"));
        self.in_script_words("NODIPLOMACY", &[("$CIVNOUN0", noun)]);
        true
    }
}

impl Simulation {
    #[cfg(test)]
    pub(in crate::sim) fn advance_diplomatic_offers(&mut self) {
        for owner in 0..self.players.len() {
            self.advance_diplomatic_offers_for(owner);
        }
    }

    pub(in crate::sim) fn advance_diplomatic_offers_for(&mut self, owner: usize) {
        self.advance_vassal_negotiations_for(owner);
        if owner == BARBARIANS || !self.is_ai_controlled(owner) || !self.player_alive(owner) {
            return;
        }
        let contacts: Vec<_> = (0..self.players.len())
            .filter(|&other| {
                other != owner
                    && other != BARBARIANS
                    && self.player_alive(other)
                    && (self
                        .diplomacy
                        .relations
                        .get(&Self::relation_key(owner, other))
                        .is_some_and(|relation| relation.first_contact.is_some())
                        || self.has_embassy(owner, other)
                        || self.has_embassy(other, owner))
            })
            .collect();
        // dai_diplomacy_actions retains this target even if its love was
        // above the war threshold. Its offer loop still skips that player.
        let mut target = contacts
            .iter()
            .copied()
            .filter(|&other| {
                let Some(relation) = self
                    .diplomacy
                    .relations
                    .get(&Self::relation_key(owner, other))
                else {
                    return false;
                };
                relation.first_contact.is_some()
                    && !self.diplomatic_at_war(owner, other)
                    && self.turn - relation.first_contact.unwrap() > 15
                    && relation.trust[usize::from(owner > other)] < 10_000
            })
            .min_by_key(|&other| {
                self.diplomacy.relations[&Self::relation_key(owner, other)].trust
                    [usize::from(owner > other)]
            });
        for other in contacts {
            if (Some(other) == target && !self.allied(owner, other))
                || self.ai_war_countdown(owner, other) >= 0
                || !self.diplomatic_meeting_possible(owner, other)
            {
                continue;
            }
            self.diplomacy
                .relations
                .entry(Self::relation_key(owner, other))
                .or_default();
            let other_ai = self.is_ai_controlled(other);
            let memory = self
                .ai
                .memory
                .diplomatic_memory
                .entry((owner, other))
                .or_insert_with(|| DiplomaticMemory::for_pair(owner, other));
            memory.asked_peace = memory.asked_peace.saturating_sub(1).max(0);
            memory.spam = memory.spam.saturating_sub(1).max(0);
            if let Some(warning) = self.ai.memory.space_warnings.get_mut(&(owner, other)) {
                *warning = warning.saturating_sub(1).max(0);
            }
            // A pending offer must not freeze unrelated diplomatic timers.
            if self.diplomacy.relations[&Self::relation_key(owner, other)]
                .offer
                .as_ref()
                .is_some_and(|o| o.vassalage.is_some())
            {
                continue;
            }
            if !other_ai
                && self.diplomacy.relations[&Self::relation_key(owner, other)]
                    .offer
                    .is_some()
            {
                continue;
            }
            if memory.spam > 0 && other_ai {
                continue;
            }
            if memory.spam == 0 {
                let spam = if self.allied(owner, other) {
                    6 + self.rand_below(8)
                } else {
                    3 + self.rand_below(4)
                };
                self.ai
                    .memory
                    .diplomatic_memory
                    .get_mut(&(owner, other))
                    .unwrap()
                    .spam = spam;
            }
            let key = Self::relation_key(owner, other);
            if self.allied(owner, other) {
                let at_war_with_ally = self
                    .diplomatic_intel(owner, other)
                    .at_war_with_ally
                    .is_some();
                if !at_war_with_ally {
                    // The original reuses `target` while checking an ally's
                    // failure to fight our enemies. Preserve that loop effect.
                    target = (0..self.players.len()).find(|&third| {
                        third != owner
                            && third != BARBARIANS
                            && self.player_alive(third)
                            && self.diplomatic_at_war(owner, third)
                            && !self.diplomatic_at_war(other, third)
                    });
                }
                continue;
            }
            if self.pact(owner, other) != Pact::War
                && self
                    .diplomatic_intel(owner, other)
                    .at_war_with_ally
                    .is_some()
            {
                continue;
            }
            let Some(pact) = self.next_pact(owner, other).filter(|&pact| {
                self.pact_refusal(owner, other, pact).is_none()
                    && self.pact_clause_value(owner, other, pact) >= 0
            }) else {
                continue;
            };
            let memory = &self.ai.memory.diplomatic_memory[&(owner, other)];
            let asked = match pact {
                Pact::Peace => memory.asked_peace,
                Pact::War => 0,
            };
            if !self.is_ai_controlled(other) && asked > 0 {
                continue;
            }
            let offer = TreatyOffer {
                pact: Some(pact),
                ..TreatyOffer::default()
            };
            if !self.is_ai_controlled(other) {
                let memory = self
                    .ai
                    .memory
                    .diplomatic_memory
                    .get_mut(&(owner, other))
                    .unwrap();
                match pact {
                    Pact::Peace => memory.asked_peace = 12,
                    Pact::War => {}
                }
            }
            let reason = if self.trace_recovery_offer(owner, other, &offer) {
                "war_recovery"
            } else {
                "ai_negotiation"
            };
            self.trace_diplomacy(
                owner,
                other,
                "offer_proposed",
                reason,
                self.contacted_pact(owner, other),
                Some(&offer),
            );
            if !self.is_ai_controlled(other) {
                self.diplomacy.relations.get_mut(&key).unwrap().offer = Some(offer.clone());
                let what = pact.name().to_lowercase();
                self.add_event(format!("{} offers {what}.", self.players[owner].name));
            } else {
                self.execute_offer(key.0, key.1, &offer);
            }
        }

        self.advance_proactive_trades_for(owner);
    }
}
