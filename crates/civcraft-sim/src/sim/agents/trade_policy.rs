//! Proactive, trait-aware economic diplomacy. Treaty legality stays in offers.
use super::{ai_strategy, ai_traits};
use crate::sim::diplomacy::TreatyOffer;
use crate::sim::{Simulation, Tech, UnitKind, trace};

use crate::rules::native::DiplomacyCatalog;
use serde::Serialize;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

fn policy() -> &'static DiplomacyCatalog {
    crate::rules::native::diplomacy()
}

#[derive(Clone, Serialize)]
struct Choice {
    offer: TreatyOffer,
    actor_gain: i64,
    partner_gain: i64,
}

#[derive(Serialize)]
struct Decision {
    actor: usize,
    other: usize,
    reason: &'static str,
    candidates: usize,
    rejected: BTreeMap<&'static str, usize>,
    reserve: i32,
    selected: Option<Choice>,
}
impl trace::Payload for Decision {
    const KIND: &'static str = "diplomacy.trade_decision";
}

#[derive(Clone, Copy)]
struct Asset {
    tech: Tech,
    ask: i64,
    bid: i64,
}

impl Simulation {
    /// Public traits for human estimates; AI pressure is always the owner's own.
    pub(in crate::sim) fn strategic_technology_percent(
        &self,
        owner: usize,
        tech: Tech,
        strategy: Option<&ai_strategy::StrategicPriorities>,
    ) -> i32 {
        let rules = policy();
        let mut percent = 100;
        if let Some(civ) = self.ai_civilization(owner) {
            if civ.scientific {
                percent += rules.scientific_bonus_percent as i32;
            }
            for (name, technologies) in &rules.interests {
                if ai_traits::trait_enabled(civ, name)
                    && technologies.iter().any(|name| name == tech.name())
                {
                    percent += rules.trait_bonus_percent as i32;
                }
            }
        }
        if let Some(strategy) = strategy {
            let interested = |category: &str| {
                rules.interests[category]
                    .iter()
                    .any(|name| name == tech.name())
            };
            let mut weight = 100;
            if interested("commercial") || interested("agricultural") || interested("industrious") {
                weight = weight.max(strategy.economy);
            }
            if interested("scientific")
                || (strategy.space_program
                    && rules
                        .victory_technologies
                        .iter()
                        .any(|name| name == tech.name()))
            {
                weight = weight.max(strategy.science);
            }
            if self.military_technology(tech) {
                weight = weight.max(strategy.military);
            }
            percent += (weight - 100) / 2;
            if self.military_technology(tech) && strategy.wars > 0 {
                percent += rules.military_need_bonus_percent as i32;
            }
        }
        percent
    }

    pub fn diplomatic_trade_reserve(&self, owner: usize) -> i32 {
        self.strategic_priorities(owner)
            .gold_reserve
            .saturating_add(self.diplomacy.gold_promised(owner))
    }

    fn trade_spendable(&self, owner: usize) -> i64 {
        let reserve = if self.is_classic(owner) {
            self.diplomatic_trade_reserve(owner)
        } else {
            0
        };
        i64::from(self.players[owner].gold.saturating_sub(reserve).max(0))
    }

    fn military_technology(&self, tech: Tech) -> bool {
        UnitKind::all_slice().iter().any(|&kind| {
            kind.required_tech() == Some(tech)
                && (kind.stats().attack >= policy().military_minimum_power
                    || kind.stats().defense >= policy().military_minimum_power
                    || kind.conquests_rule().bombard_strength > 0)
        })
    }

    /// The same reservation values are used by proposal selection and acceptance.
    pub fn diplomatic_technology_value(
        &self,
        owner: usize,
        other: usize,
        tech: Tech,
        giving: bool,
    ) -> Result<i64, &'static str> {
        self.technology_value_with_reserve(
            owner,
            other,
            tech,
            giving,
            self.diplomatic_trade_reserve(owner),
            self.is_classic(owner)
                .then(|| self.strategic_priorities(owner))
                .as_ref(),
        )
    }

    fn technology_value_with_reserve(
        &self,
        owner: usize,
        other: usize,
        tech: Tech,
        giving: bool,
        reserve: i32,
        strategy: Option<&ai_strategy::StrategicPriorities>,
    ) -> Result<i64, &'static str> {
        if self.is_classic(owner) && self.plans_war_on(owner, other) {
            return Err("planned_hostility");
        }
        let (seller, buyer) = if giving {
            (owner, other)
        } else {
            (other, owner)
        };
        let dangerous = self
            .tech_trade_danger(seller, buyer, tech)
            .ok_or("not_tradable")?;
        // Estimate from public information. Only a buyer evaluating its own
        // offer discounts work already invested, once, below.
        let base = self.advance_value_with_progress(buyer, tech, 0);
        let base = i64::from(base.max(1));
        let rules = policy();
        let civ = self.ai_civilization(owner);
        if giving {
            if dangerous
                || (self.military_technology(tech)
                    && !self.allied(owner, other)
                    && (self.tech_trade_partner_is_dangerous(owner, other)
                        || !self.friendly_towards(owner, other)))
            {
                return Err("military_security");
            }
            if !self.allied(owner, other)
                && self.ai_space_race_leader() == Some(other)
                && rules
                    .victory_technologies
                    .iter()
                    .any(|name| name == tech.name())
            {
                return Err("victory_security");
            }
            let commercial = civ.is_some_and(|civ| civ.commercial);
            let percent = rules.seller_percent
                + if commercial {
                    rules.commercial_margin_percent
                } else {
                    0
                };
            // Liquidity pressure favors selling, but does not justify dumping
            // technology for nothing or exporting military advantages.
            let percent = if self.is_classic(owner) && self.players[owner].gold < reserve {
                percent
                    .saturating_sub(rules.liquidity_discount_percent)
                    .max(1)
            } else {
                percent
            };
            return Ok((base * percent / 100).max(1));
        }
        let mut percent = self.strategic_technology_percent(owner, tech, strategy) as i64;
        let ai = self.is_classic(owner);
        let player = &self.players[owner];
        // An AI evaluates its own priorities privately. Human willingness is
        // only estimated from the market and public traits, never their queue.
        if ai
            && (self
                .shared_research_path(owner, player.research_goal)
                .contains(&tech)
                || player.researching == tech)
        {
            percent += rules.research_goal_bonus_percent;
        }
        let mut value = base * percent / 100;
        if ai && player.researching == tech {
            let cost = self.target_cost(owner, tech).max(1);
            let remaining = cost.saturating_sub(player.research.max(0)).max(0);
            value = value * i64::from(remaining) / i64::from(cost);
        }
        Ok(value.max(0))
    }

    fn trade_assets(
        &self,
        seller: usize,
        buyer: usize,
        rejected: &mut BTreeMap<&'static str, usize>,
    ) -> Vec<Asset> {
        let mut assets = Vec::new();
        let seller_reserve = self.diplomatic_trade_reserve(seller);
        let buyer_reserve = self.diplomatic_trade_reserve(buyer);
        let seller_strategy = self
            .is_classic(seller)
            .then(|| self.strategic_priorities(seller));
        let buyer_strategy = self
            .is_classic(buyer)
            .then(|| self.strategic_priorities(buyer));
        for tech in
            Tech::all().filter(|&tech| self.has_tech(seller, tech) && !self.has_tech(buyer, tech))
        {
            let values = self
                .technology_value_with_reserve(
                    seller,
                    buyer,
                    tech,
                    true,
                    seller_reserve,
                    seller_strategy.as_ref(),
                )
                .and_then(|ask| {
                    self.technology_value_with_reserve(
                        buyer,
                        seller,
                        tech,
                        false,
                        buyer_reserve,
                        buyer_strategy.as_ref(),
                    )
                    .map(|bid| Asset { tech, ask, bid })
                });
            match values {
                Ok(asset) => assets.push(asset),
                Err(reason) => *rejected.entry(reason).or_default() += 1,
            }
        }
        assets.sort_by_key(|asset| (std::cmp::Reverse(asset.bid), asset.tech.0));
        assets.truncate(policy().technologies_per_side);
        assets
    }

    /// Whether current policy can select a technology exchange with this nation.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn has_technology_trade(&self, actor: usize, other: usize) -> bool {
        self.choose_technology_trade(actor, other)
            .selected
            .is_some()
    }

    fn choose_technology_trade(&self, actor: usize, other: usize) -> Decision {
        let mut decision = Decision {
            actor,
            other,
            reason: "no_viable_trade",
            candidates: 0,
            rejected: BTreeMap::new(),
            reserve: self.diplomatic_trade_reserve(actor),
            selected: None,
        };
        let incoming = self.trade_assets(other, actor, &mut decision.rejected);
        let outgoing = self.trade_assets(actor, other, &mut decision.rejected);
        let side = usize::from(actor > other);
        let actor_spendable = self.trade_spendable(actor);
        let partner_spendable = self.trade_spendable(other);
        let percent = self.asking_percent(actor, other);
        let mut consider = |received: Option<Asset>, given: Option<Asset>| {
            decision.candidates += 1;
            let (bid, ask) = (
                received.map_or(0, |asset| asset.bid),
                given.map_or(0, |asset| asset.ask),
            );
            // Gold we add is marked up with the rest of what we give.
            let short = bid - ask * percent / 100;
            let own_surplus = if short <= 0 {
                short
            } else {
                bid * 100 / percent - ask
            };
            let other_surplus =
                given.map_or(0, |asset| asset.bid) - received.map_or(0, |asset| asset.ask);
            let lower = (-other_surplus).max(-partner_spendable);
            let upper = own_surplus.min(actor_spendable);
            if lower > upper {
                let reason = if -other_surplus <= own_surplus {
                    "treasury_reserve"
                } else {
                    "valuation_gap"
                };
                *decision.rejected.entry(reason).or_default() += 1;
                return;
            }
            let gold = (lower + upper) / 2;
            let own_gain = own_surplus - gold;
            let other_gain = other_surplus + gold;
            if own_gain <= 0 || other_gain <= 0 {
                *decision.rejected.entry("no_mutual_gain").or_default() += 1;
                return;
            }
            let mut offer = TreatyOffer::default();
            offer.terms[side].technology = given.map(|asset| asset.tech);
            offer.terms[1 - side].technology = received.map(|asset| asset.tech);
            offer.terms[side].gold = gold.max(0).min(i64::from(i32::MAX)) as i32;
            offer.terms[1 - side].gold = (-gold).max(0).min(i64::from(i32::MAX)) as i32;
            let score = own_gain.min(other_gain) + (own_gain + other_gain) / 4;
            let better = decision.selected.as_ref().is_none_or(|old| {
                score
                    > old.actor_gain.min(old.partner_gain) + (old.actor_gain + old.partner_gain) / 4
            });
            if better
                && self.ai_accepts_treaty_exchange(
                    actor.min(other),
                    actor.max(other),
                    &offer.terms,
                    self.pact(actor, other),
                )
            {
                decision.selected = Some(Choice {
                    offer,
                    actor_gain: own_gain,
                    partner_gain: other_gain,
                });
                decision.reason = "mutual_strategic_gain";
            }
        };
        for &asset in &incoming {
            consider(Some(asset), None);
        }
        for &asset in &outgoing {
            consider(None, Some(asset));
        }
        for &received in &incoming {
            for &given in &outgoing {
                consider(Some(received), Some(given));
            }
        }
        decision
    }

    // Both loops in 0x443d00 and 0x441120 rotate before filtering.
    // CivCraft's first playable turn is one and its first regular seat zero.
    fn trade_seats(&self) -> Vec<usize> {
        let mut seats: Vec<_> = self.campaign_civilizations().collect();
        if !seats.is_empty() {
            let start = (self.turn - 1).max(0) as usize % seats.len();
            seats.rotate_left(start);
        }
        seats
    }

    pub(in crate::sim) fn run_interturn_trades(&mut self) {
        let seats = self.trade_seats();
        for &owner in &seats {
            if self.is_classic(owner) && self.player_alive(owner) {
                for &other in &seats {
                    if owner != other && self.is_classic(other) && !self.at_war(owner, other) {
                        self.review_trade_pair(owner, other);
                    }
                }
            }
        }
    }

    /// Controlled single-seat review for scenarios.
    #[cfg(any(test, feature = "scenarios"))]
    pub(in crate::sim) fn advance_proactive_trades_for(&mut self, owner: usize) {
        if !self.is_campaign_civilization(owner)
            || !self.is_classic(owner)
            || !self.player_alive(owner)
        {
            return;
        }
        for other in self.campaign_civilizations() {
            self.review_trade_pair(owner, other);
        }
    }

    pub(in crate::sim) fn review_nonclassic_trades(&mut self, owner: usize) {
        for other in self.campaign_civilizations() {
            if !self.is_classic(other) {
                self.review_trade_pair(owner, other);
            }
        }
    }

    fn review_trade_pair(&mut self, owner: usize, other: usize) {
        if owner == other
            || !self.player_alive(other)
            || self.player_has_no_diplomacy(owner)
            || self.player_has_no_diplomacy(other)
            || !self.diplomatic_meeting_possible(owner, other)
            || self.contacted_pact(owner, other).is_none()
        {
            return;
        }
        let key = Self::relation_key(owner, other);
        let relation = &self.diplomacy.relations[&key];
        if relation.offer_after > self.turn || relation.offer.is_some() {
            return;
        }
        self.schedule_trade_review(key, self.turn.saturating_add(policy().cadence_turns));
        if self.advance_need_negotiation(owner, other, false) || self.at_war(owner, other) {
            return;
        }
        let decision = self.choose_technology_trade(owner, other);
        let selected = decision.selected.clone();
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
        if let Some(choice) = selected {
            self.send_ai_negotiated_offer(owner, other, &choice.offer, "proactive_trade");
        } else if !self.advance_need_negotiation(owner, other, true) && !self.is_classic(other) {
            // Pacts are raised only when there is no business to do.
            self.advance_clause_negotiation(owner, other);
        }
    }
}
