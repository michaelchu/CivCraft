//! Diplomatic offer creation, validation, and resolution.

use super::record::Deed;
use super::{BARBARIANS, Concessions, Pact, Simulation, Tech, TreatyOffer};
use crate::sim::CityId;
use crate::sim::{Building, City, DiplomaticNews};

/// Who must still agree before an offer executes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Consent {
    /// Every computer side's brain is asked.
    Ask,
    /// This seat made or accepted the offer by command; the other is asked.
    AgreedBy(usize),
    /// Demanded, or settled between two computers: the terms are taken
    /// whatever they are worth, and are neither a gift nor a trade.
    Forced,
    /// Both sides consented to the exact, verified offer.
    Quoted,
}

impl Simulation {
    /// The offer `other` has put to the acting seat (the viewer outside a
    /// command) and that awaits an answer.
    pub fn treaty_offer(&self, other: usize) -> Option<TreatyOffer> {
        self.diplomacy
            .relations
            .get(&Self::relation_key(self.actor(), other))
            .and_then(|relation| relation.offer.clone())
    }
    #[cfg(test)]
    pub(crate) fn pact_offer(&self, other: usize) -> Option<Pact> {
        self.treaty_offer(other).and_then(|offer| offer.pact)
    }

    pub fn can_negotiate(&self, other: usize) -> bool {
        self.diplomatic_meeting_possible(self.actor(), other)
            && (!self.is_classic(other) || self.willing_to_talk(other, self.actor()))
    }

    /// Whether the computer answers the acting seat's treaty dialog for
    /// `other`: a seated player other than the actor that no person controls.
    pub(in crate::sim) fn computer_answers_for(&self, other: usize) -> bool {
        !self.is_actor(other) && other < self.players.len() && !self.is_human_controlled(other)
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
                    && (self.is_actor(seller) || self.tile(city.x, city.y).known_by[receiver])
                    && !city.has_building(Building::PALACE)
                    && !city.has_building(Building::FORBIDDEN_PALACE)
            })
            .map(|city| city.id)
            .collect()
    }

    /// Whether `computer` may raise something with `person` now: they can
    /// meet, nothing waits for an answer, and the silence after its last
    /// approach is over (DIP-06).
    pub(in crate::sim) fn may_approach_person(&self, computer: usize, person: usize) -> bool {
        self.diplomatic_meeting_possible(computer, person)
            && self
                .diplomacy
                .relations
                .get(&Self::relation_key(computer, person))
                .is_some_and(|relation| relation.offer.is_none())
            && !self.diplomacy.keeps_silent(computer, person, self.turn)
    }

    /// Leaves an agent's offer for a person to answer. True means that it
    /// waits, not that it was accepted.
    fn put_to_person(&mut self, agent: usize, person: usize, offer: &TreatyOffer) -> bool {
        if !self.may_approach_person(agent, person)
            || offer.vassalage.is_some()
            || *offer == TreatyOffer::default()
            || self.accepted_gifts(agent, person, offer).is_none()
        {
            return false;
        }
        self.send_ai_negotiated_offer(agent, person, offer, "agent_proposal");
        if offer.pact == Some(Pact::Peace) && self.is_viewer(person) {
            self.add_event(format!("{} offers peace.", self.players[agent].name));
        }
        true
    }

    /// Withdraws what an agent offered people last turn and they left
    /// unanswered. A renewal of peace stays: only refusing it means war.
    fn withdraw_agent_offers(&mut self, agent: usize) {
        for person in self.campaign_civilizations() {
            if person == agent || !self.is_human_controlled(person) {
                continue;
            }
            let Some(relation) = self
                .diplomacy
                .relations
                .get_mut(&Self::relation_key(agent, person))
            else {
                continue;
            };
            let at_peace = relation.pact == Pact::Peace;
            if relation.offer.as_ref().is_some_and(|offer| {
                offer.vassalage.is_none() && !(at_peace && offer.pact == Some(Pact::Peace))
            }) {
                relation.offer = None;
            }
        }
    }

    /// The acting seat offers `offer` to `other`, who answers at once, unless
    /// an agent asks a person ([`Self::put_to_person`]). As
    /// everywhere, `offer.terms` lists the lower seat's side first. The
    /// feedback is for the person at the screen, so it is posted only when
    /// the actor is the viewer.
    pub(in crate::sim) fn propose_treaty(&mut self, other: usize, offer: TreatyOffer) -> bool {
        let actor = self.actor();
        if self.is_agent(actor) && self.is_human_controlled(other) {
            return self.put_to_person(actor, other, &offer);
        }
        if !self.computer_answers_for(other) || !self.can_negotiate(other) {
            return false;
        }
        let tell = self.is_viewer(actor);
        let mine = usize::from(actor > other);
        if offer.terms[mine].gold > self.players[actor].gold {
            if tell {
                self.add_event("Your treasury cannot cover that treaty offer.");
            }
            return false;
        }
        if let Some(pact) = offer.pact
            && let Some(reason) = self.pact_refusal(other, actor, pact)
        {
            if tell {
                self.add_event(format!("{} declined. {reason}", self.players[other].name));
            }
            self.tell_agent(actor, DiplomaticNews::ProposalRefused { by: other });
            return false;
        }
        if !self.execute_offer_agreed(actor, other, &offer) {
            self.tell_agent(actor, DiplomaticNews::ProposalRefused { by: other });
            // Only the classic AI puts a price on its refusal.
            if tell
                && !self.is_agent(other)
                && let Some(pact) = offer.pact
                && let Some((terms_balance, _)) = self.ai_treaty_clause_balance(
                    other,
                    actor,
                    &offer.terms[1 - mine],
                    &offer.terms[mine],
                    pact,
                )
                && let balance = terms_balance + self.pact_clause_value(other, actor, pact)
                && balance < 0
            {
                let additional = (-balance).min(i64::from(i32::MAX));
                self.add_event(format!(
                    "{} requires at least {additional} more gold or equivalent concessions for that treaty.",
                    self.players[other].name
                ));
                return false;
            }
            if tell {
                self.add_event(format!(
                    "{} rejected your treaty terms.",
                    self.players[other].name
                ));
            }
            return false;
        }
        if tell {
            self.add_event(format!(
                "{} accepted your treaty terms.",
                self.players[other].name
            ));
        }
        true
    }

    /// Demands what the offer asks of `other`, who gives it up or not. Both
    /// remember it.
    pub(in crate::sim) fn demand_treaty(&mut self, other: usize, offer: TreatyOffer) -> bool {
        let actor = self.actor();
        if !self.computer_answers_for(other)
            || !self.can_negotiate(other)
            || offer.pact.is_some()
            || offer.vassalage.is_some()
            || offer.terms[usize::from(actor > other)].gold > self.players[actor].gold
        {
            return false;
        }
        // The classic AI weighs the threat; an agent answers as to any offer.
        let yielded = if self.is_agent(other) {
            self.execute_offer_agreed(actor, other, &offer)
        } else {
            (!self.is_classic(other) || self.gives_in(other, actor, &offer))
                && self.execute_offer_as(actor, other, &offer, Consent::Forced)
        };
        self.diplomacy.remember(other, actor, Deed::Demanded);
        let answer = if yielded {
            Deed::GaveIn
        } else {
            Deed::RefusedDemand
        };
        self.diplomacy.remember(actor, other, answer);
        if self.is_viewer(actor) {
            let name = self.players[other].name.clone();
            self.add_event(if yielded {
                format!("{name} gave in to your demands.")
            } else {
                format!("{name} refused your demands.")
            });
        }
        yielded
    }

    // 5116C6–51170A sends the unchanged quote directly to 520A10.
    // Recreate it from the inquiry so the caller cannot invent an AI offer.
    pub(in crate::sim) fn accept_counter(
        &mut self,
        other: usize,
        inquiry: &TreatyOffer,
        quoted: &TreatyOffer,
    ) -> bool {
        let actor = self.actor();
        if !self.is_viewer(actor)
            || !self.computer_answers_for(other)
            || !self.is_classic(other)
            || inquiry == quoted
            || inquiry.vassalage.is_some()
            || self
                .accepted_gifts_as(actor, other, inquiry, true)
                .is_none()
            || self.asking_price(other, inquiry).as_ref() != Some(quoted)
        {
            return false;
        }
        self.execute_offer_as(actor, other, quoted, Consent::Quoted)
    }

    /// The acting seat accepts the offer `other` left for it.
    pub(in crate::sim) fn accept_offer(&mut self, other: usize, offer: TreatyOffer) -> bool {
        // Native acceptance looks up the existing meeting; contact expiry
        // prevents opening a new meeting, not concluding an existing one.
        if other >= self.players.len()
            || !self.player_alive(other)
            || self.treaty_offer(other).as_ref() != Some(&offer)
        {
            return false;
        }
        let actor = self.actor();
        if self.renewing_peace(other) {
            // Peace itself is represented by the existing pact. No payment
            // survives and no war has ended a second time.
            let key = Self::relation_key(actor, other);
            self.diplomacy.relations.get_mut(&key).unwrap().offer = None;
            self.tell_agents_of_deal(actor, other, &offer);
            self.trace_diplomacy(
                actor,
                other,
                "offer_accepted",
                "renew_peace",
                Some(Pact::Peace),
                Some(&offer),
            );
            return true;
        }
        let demanded = self.diplomacy.drop_demand(other, actor);
        // Nor does a computer weigh again the peace it came to offer.
        let settled = self.is_classic(other) && offer.pact == Some(Pact::Peace);
        let done = if demanded || settled {
            self.execute_offer_as(actor, other, &offer, Consent::Forced)
        } else if self.is_classic(other)
            && self.is_human_controlled(actor)
            && offer.pact.is_none()
            && offer.vassalage.is_none()
        {
            // Recheck a pending economic proposal with the same policy
            // that posted it. The human did not propose these prices.
            let (a, b) = Self::relation_key(actor, other);
            self.ai_accepts_treaty_exchange(a, b, &offer.terms, self.pact(a, b))
                && self.execute_offer_as(actor, other, &offer, Consent::Quoted)
        } else if self.is_agent(other)
            && self.is_human_controlled(actor)
            && offer.vassalage.is_none()
        {
            // The agent stands by the offer it made.
            self.execute_offer_as(actor, other, &offer, Consent::Quoted)
        } else {
            self.execute_offer_agreed(actor, other, &offer)
        };
        if demanded && done {
            self.diplomacy.remember(other, actor, Deed::GaveIn);
        }
        if !done {
            self.decline_offer(other);
            if self.is_viewer(actor) {
                self.add_event("That treaty offer is no longer valid.");
            }
            return false;
        }
        true
    }

    pub(in crate::sim) fn city_clause_value(&self, city: &City, buyer: usize) -> i32 {
        // 0x43a940–ab1b. Both parties value the same city, including
        // deposits in the full 21-tile radius regardless of ownership.
        let goods = self
            .map_city_radius(city)
            .filter(|&(_, _, x, y)| {
                self.tile(x, y)
                    .resource
                    .is_some_and(|good| good.is_strategic() || good.is_luxury())
            })
            .count() as i32;
        let side = |owner| {
            let own = if owner == city.owner {
                city.domestic_citizens()
            } else {
                city.foreign_citizens
                    .iter()
                    .find(|&&(p, _)| p == owner)
                    .map_or(0, |&(_, n)| n)
            };
            // Stock Great Wonders have no government restriction.
            let wonders=city.buildings.iter().filter(|&&b|{
                let data=b.data();
                data.genus==crate::rules::Genus::GreatWonder &&
                    !data.obsolete.iter().any(|&(requirement,present)| {
                        matches!(requirement,crate::rules::Requirement::Tech(id) if self.has_tech(owner, crate::sim::Tech(id))==present)
                    })
            }).count() as i32;
            let base = 10 * (city.size * city.size + own * own) + 100 * goods + 200 * wonders;
            if (self.cities_owned_by(owner).count() as i32) < 2 * self.optimal_cities(owner) {
                2 * base
            } else {
                base
            }
        };
        side(city.owner) + side(buyer)
    }

    /// Executes `offer` between `a` and `b` if its terms are valid and both
    /// sides agree: the classic valuation for a classic side, the brain's
    /// consent for every computer side. A person's side has agreed already.
    pub(in crate::sim) fn execute_offer(
        &mut self,
        a: usize,
        b: usize,
        offer: &TreatyOffer,
    ) -> bool {
        self.execute_offer_as(a, b, offer, Consent::Ask)
    }

    /// Signs what two computers settled between them.
    pub(super) fn settle(
        &mut self,
        owner: usize,
        other: usize,
        offer: &TreatyOffer,
        reason: &'static str,
    ) -> bool {
        let previous = self.contacted_pact(owner, other);
        self.trace_diplomacy(
            owner,
            other,
            "offer_proposed",
            reason,
            previous,
            Some(offer),
        );
        self.execute_offer_as(owner, other, offer, Consent::Forced)
    }

    /// As [`Self::execute_offer`], for an offer `agreed` made or accepted by
    /// command: its own brain is not asked again.
    pub(in crate::sim) fn execute_offer_agreed(
        &mut self,
        agreed: usize,
        other: usize,
        offer: &TreatyOffer,
    ) -> bool {
        self.execute_offer_as(agreed, other, offer, Consent::AgreedBy(agreed))
    }

    fn execute_offer_as(
        &mut self,
        a: usize,
        b: usize,
        offer: &TreatyOffer,
        consent: Consent,
    ) -> bool {
        let previous = self.contacted_pact(a, b);
        let mut rejection = "validation_or_valuation_failed";
        let accepted = self.execute_offer_inner(a, b, offer, consent, &mut rejection);
        if accepted {
            self.tell_agents_of_deal(a, b, offer);
        }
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
                rejection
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
        consent: Consent,
        rejection: &mut &'static str,
    ) -> bool {
        if a == b || a >= self.players.len() || b >= self.players.len() {
            return false;
        }
        let forced = consent == Consent::Forced;
        if let Some(terms) = offer.vassalage {
            if offer.pact.is_some()
                || offer.terms != [Concessions::default(), Concessions::default()]
            {
                return false;
            }
            let Ok(changes) = self.plan_vassalage(a, b, terms) else {
                return false;
            };
            if !self.ai_accepts_vassalage(a, b, terms) || !self.brains_consent(a, b, offer, consent)
            {
                return false;
            }
            self.establish_vassalage(a, b, terms, changes);
            return true;
        }
        let Some(gifts) = self.accepted_gifts_as(a, b, offer, forced || consent == Consent::Quoted)
        else {
            return false;
        };
        if !self.brains_consent(a, b, offer, consent) {
            *rejection = "recipient_refused";
            return false;
        }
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
        for (owner, value) in gifts.into_iter().filter(|_| !forced) {
            let giver = if owner == key.0 { key.1 } else { key.0 };
            let value = i32::try_from(value).unwrap_or(i32::MAX);
            self.diplomacy
                .remember_many(owner, giver, Deed::Gifts, value);
        }
        let nothing = Concessions::default();
        if !forced && offer.pact.is_none() && offer.terms.iter().all(|terms| *terms != nothing) {
            self.diplomacy.remember(a, b, Deed::Traded);
            self.diplomacy.remember(b, a, Deed::Traded);
        }
        true
    }

    /// Asks each computer side's brain whether it agrees to `offer`, except a
    /// side that agreed by command; a forced offer asks nobody. The classic
    /// brain always agrees, since its valuation ran in the offer checks.
    fn brains_consent(
        &mut self,
        a: usize,
        b: usize,
        offer: &TreatyOffer,
        consent: Consent,
    ) -> bool {
        if matches!(consent, Consent::Forced | Consent::Quoted) {
            return true;
        }
        [(a, b), (b, a)].into_iter().all(|(owner, from)| {
            consent == Consent::AgreedBy(owner)
                || self
                    .brain(owner)
                    .is_none_or(|brain| brain.consents(self, owner, from, offer))
        })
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

    pub(super) fn accepted_gifts_as(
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
                    .any(|tech| self.tech_sell_price(giver, receiver, tech).is_none())
            {
                return None;
            }
        }
        let mut gifts = Vec::new();
        for (side, (owner, other)) in [(key.0, key.1), (key.1, key.0)].into_iter().enumerate() {
            if !self.is_classic(owner) || forced {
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
            if balance < 0 {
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
            || self.contacted_pact(owner, other).is_none()
            || self.hostile_towards(owner, other)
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

    /// The acting seat turns down the offer `other` left for it.
    pub(in crate::sim) fn decline_offer(&mut self, other: usize) -> bool {
        let actor = self.actor();
        // Confirmed exit from message 6 breaks peace (517978–517A15).
        if self.renewing_peace(other) {
            return self.cancel_pact(actor, other);
        }
        let Some(relation) = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(actor, other))
        else {
            return false;
        };
        let offer = relation.offer.take();
        if self.diplomacy.drop_demand(other, actor) && offer.is_some() {
            self.refuse_demand(other, actor);
        }
        if let Some(offer) = &offer {
            self.tell_agent(other, DiplomaticNews::ProposalRefused { by: actor });
            self.trace_diplomacy(
                actor,
                other,
                "offer_declined",
                "explicit_decline",
                self.contacted_pact(actor, other),
                Some(offer),
            );
        }
        offer.is_some()
    }

    /// "No, not now!": the human turns away a leader who asked for an
    /// audience. Its proposal lapses.
    pub(in crate::sim) fn refuse_audience(&mut self, other: usize) -> bool {
        // Message 6 skips the audience question. A stale dismissal must
        // never count as confirmation of a declaration of war.
        !self.renewing_peace(other) && self.decline_offer(other)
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
        if self.is_viewer(self.actor()) {
            let noun = self.civilization_noun(other);
            self.add_event(format!("The {noun} refused to acknowledge our envoy!"));
            self.in_script_words("NODIPLOMACY", &[("$CIVNOUN0", noun)]);
        }
        true
    }
}

impl Simulation {
    pub(in crate::sim) fn advance_diplomatic_offers_for(&mut self, owner: usize) {
        if self.is_agent(owner) {
            self.withdraw_agent_offers(owner);
        }
        self.advance_vassal_negotiations_for(owner);
        if owner == BARBARIANS || !self.is_classic(owner) || !self.player_alive(owner) {
            return;
        }
        self.refresh_demand_budgets(owner);
        self.settle_with_computers(owner);
        self.approach_people(owner);
        self.review_nonclassic_trades(owner);
    }
}
