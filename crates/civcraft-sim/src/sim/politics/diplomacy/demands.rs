//! Demands backed by a threat (DIP-06): computers that make them of a person,
//! whether a computer gives in to one, and the war a refusal may bring.

use super::record::Deed;
use super::{Concessions, Pact, Simulation, TreatyMap, TreatyOffer};
use crate::sim::{Attitude, Tech};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Turns before a computer speaks to the same person again.
pub(super) const TALK_TURNS: i32 = 32;
/// A demand stops growing at this worth, and takes no more gold than this.
const DEMAND_WORTH: i64 = 20;
const DEMAND_GOLD: i32 = 100;
/// Turns of peace after a war, and for each two declarations between a pair.
const WAR_COOLDOWN: i32 = 8;

/// What the dealings of two nations leave behind besides their records.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(in crate::sim) struct Dealings {
    /// The turn until which computers neither make peace nor declare war,
    /// with the lower slot first.
    war_cooldowns: BTreeMap<(usize, usize), i32>,
    /// The turn until which a computer leaves a person in peace, as (computer, person).
    talked: BTreeMap<(usize, usize), i32>,
    /// What a computer would give up to another's threats, as (computer, other).
    pub(super) budgets: BTreeMap<(usize, usize), i32>,
    /// Offers on the table that are demands, as (who asks, who is asked).
    demands: BTreeSet<(usize, usize)>,
}

impl Dealings {
    pub(in crate::sim) fn valid(&self, players: usize) -> bool {
        self.war_cooldowns
            .keys()
            .chain(self.talked.keys())
            .chain(self.budgets.keys())
            .chain(&self.demands)
            .all(|&(a, b)| a != b && a < players && b < players)
            && self.budgets.values().all(|&budget| budget >= 0)
    }
}

impl crate::sim::diplomacy::DiplomacyState {
    /// Whether computers may neither make peace nor war between the two yet.
    pub(in crate::sim) fn war_cooldown(&self, a: usize, b: usize, turn: i32) -> bool {
        let until = &self.dealings.war_cooldowns;
        until
            .get(&Self::relation_key(a, b))
            .is_some_and(|&until| turn < until)
    }

    /// The turns left of it, 0 when it is over.
    pub(super) fn war_cooldown_left(&self, a: usize, b: usize, turn: i32) -> i32 {
        let until = self.dealings.war_cooldowns.get(&Self::relation_key(a, b));
        until.map_or(0, |&until| until.saturating_sub(turn).max(0))
    }

    /// A war has begun (`0x544320`). Read after the victim remembers it.
    pub(super) fn cool_down_from_war(&mut self, a: usize, b: usize, turn: i32) {
        let declared = |a, b| self.record(a, b)[Deed::DeclaredWar];
        let turns = WAR_COOLDOWN * ((declared(a, b) + declared(b, a) + 1) / 2);
        let key = Self::relation_key(a, b);
        self.dealings.war_cooldowns.insert(key, turn + turns);
    }

    /// A war has ended (`0x544370`).
    pub(in crate::sim) fn cool_down_from_peace(&mut self, a: usize, b: usize, turn: i32) {
        let key = Self::relation_key(a, b);
        self.dealings.war_cooldowns.insert(key, turn + WAR_COOLDOWN);
    }

    #[cfg(any(test, feature = "scenarios"))]
    pub(in crate::sim) fn hold_war(&mut self, a: usize, b: usize, held: bool) {
        let key = Self::relation_key(a, b);
        let cooldowns = &mut self.dealings.war_cooldowns;
        cooldowns.remove(&key);
        if held {
            cooldowns.insert(key, i32::MAX);
        }
    }

    pub(super) fn note_talk(&mut self, computer: usize, person: usize, turn: i32) {
        self.dealings
            .talked
            .insert((computer, person), turn + TALK_TURNS);
    }

    /// Whether `computer` raised something with `person` too recently to do
    /// so again.
    pub(super) fn keeps_silent(&self, computer: usize, person: usize, turn: i32) -> bool {
        self.dealings
            .talked
            .get(&(computer, person))
            .is_some_and(|&until| turn < until)
    }

    /// Whether `asker` threatens `asked` over the offer on the table.
    pub(in crate::sim) fn demanding(&self, asker: usize, asked: usize) -> bool {
        self.dealings.demands.contains(&(asker, asked))
            && self
                .relations
                .get(&Self::relation_key(asker, asked))
                .is_some_and(|relation| relation.offer.is_some())
    }

    /// Takes the threat off the offer; returns whether there was one.
    pub(super) fn drop_demand(&mut self, asker: usize, asked: usize) -> bool {
        self.dealings.demands.remove(&(asker, asked))
    }
}

/// What a nation's budget for giving in becomes in a turn (`0x448d78`).
fn next_budget(budget: i32, unafraid: bool, cities: i32, places: [i32; 2]) -> i32 {
    let [ours, theirs] = places;
    if unafraid {
        budget / 2
    } else if budget < 10 * cities {
        budget + ours / (theirs + 1)
    } else {
        budget
    }
}

impl Simulation {
    /// Whether `other`'s offer to the viewer is a demand.
    pub fn demands_tribute(&self, other: usize) -> bool {
        self.diplomacy.demanding(other, self.viewer())
    }

    /// Every nation no classic AI plays can threaten this one.
    pub(super) fn refresh_demand_budgets(&mut self, owner: usize) {
        for other in self.campaign_civilizations() {
            if other == owner
                || self.is_classic(other)
                || !self.player_alive(other)
                || self.contacted_pact(owner, other).is_none()
            {
                continue;
            }
            let places = [self.power_place(owner), self.power_place(other)];
            let damage = |a, b| self.diplomacy.record(a, b)[Deed::Damage];
            let unafraid = places[0] < places[1]
                || !self.share_a_continent(owner, other)
                || damage(owner, other) < damage(other, owner);
            let cities = self.cities_owned_by(other).count() as i32;
            let budget = self.diplomacy.dealings.budgets.entry((owner, other));
            let budget = budget.or_default();
            *budget = next_budget(*budget, unafraid, cities, places);
        }
    }

    /// Whether `owner` gives `offer` up to `other`'s threat (`0x442c80`). Its
    /// worth leaves the budget.
    pub(super) fn gives_in(&mut self, owner: usize, other: usize, offer: &TreatyOffer) -> bool {
        let side = usize::from(owner > other);
        let after = self.pact(owner, other);
        let Some((balance, _)) = self.ai_treaty_clause_balance(
            owner,
            other,
            &offer.terms[side],
            &offer.terms[1 - side],
            after,
        ) else {
            return false;
        };
        let cost = i32::try_from(-balance).unwrap_or(i32::MAX).max(0);
        let budgets = &self.diplomacy.dealings.budgets;
        let budget = budgets.get(&(owner, other)).copied().unwrap_or(0);
        if budget <= cost || self.attitude_towards(owner, other) == Attitude::Furious {
            return false;
        }
        self.diplomacy
            .dealings
            .budgets
            .insert((owner, other), budget - cost);
        true
    }

    /// A computer's chance to come to the people it knows (`0x4494bb`), to
    /// end their war or to threaten them.
    pub(super) fn approach_people(&mut self, owner: usize) {
        if self.rand_below(8) != 0 {
            return;
        }
        for person in self.campaign_civilizations() {
            let Some(pact) = self.contacted_pact(owner, person) else {
                continue;
            };
            let threatened = pact == Pact::Peace && self.is_human_controlled(person);
            if self.is_classic(person)
                || pact == Pact::Peace && !threatened
                || !self.player_alive(person)
                || self.diplomacy.same_vassal_group(owner, person)
                || !self.diplomatic_meeting_possible(owner, person)
                || self.diplomacy.relations[&Self::relation_key(owner, person)]
                    .offer
                    .is_some()
                || self.diplomacy.keeps_silent(owner, person, self.turn)
            {
                continue;
            }
            if pact == Pact::War {
                self.offer_peace(owner, person);
                continue;
            }
            if !self.dares_to_demand(owner, person) {
                continue;
            }
            let Some(wanted) = self.tribute(owner, person) else {
                continue;
            };
            self.demand(owner, person, wanted);
        }
    }

    fn demand(&mut self, owner: usize, person: usize, wanted: Concessions) {
        let mut offer = TreatyOffer::default();
        offer.terms[usize::from(person > owner)] = wanted;
        self.diplomacy.remember(person, owner, Deed::Demanded);
        self.send_ai_negotiated_offer(owner, person, &offer, "demand");
        self.diplomacy.dealings.demands.insert((owner, person));
    }

    #[cfg(any(test, feature = "desktop"))]
    pub(in crate::sim) fn set_tribute_demand(&mut self, owner: usize, person: usize, gold: i32) {
        self.demand(owner, person, Concessions::default().set_gold(gold));
    }

    fn dares_to_demand(&mut self, owner: usize, person: usize) -> bool {
        let (ours, theirs) = (self.power_place(owner), self.power_place(person));
        ours <= 2 * theirs
            && self.rand_below(ours) == 0
            && self.diplomacy.excess_damage(owner, person) == 0
            && {
                let goodwill = -self.attitude_score(owner, person);
                self.rand_below(goodwill.max(1)) == 0
            }
            && self.rand_below(2 - self.effective_aggression(owner)) == 0
    }

    /// What `owner` asks of `person`: contacts, strategic goods, luxuries, a
    /// map and gold, in this order, until it is worth enough (`0x43d4b0`).
    fn tribute(&self, owner: usize, person: usize) -> Option<Concessions> {
        let none = Concessions::default();
        let (mut wanted, mut worth) = (none.clone(), 0);
        let mut add = |more: &dyn Fn(&Concessions) -> Concessions| {
            let trial = more(&wanted);
            let after = self
                .ai_treaty_clause_balance(owner, person, &none, &trial, Pact::Peace)
                .map_or(0, |(worth, _)| worth);
            if worth < DEMAND_WORTH && after > worth {
                (wanted, worth) = (trial, after);
            }
        };
        for contact in self.treaty_trade_contacts(person, owner) {
            add(&|terms| terms.add_contact(contact));
        }
        if self.capitals_connected(owner, person) {
            let mut goods = self.wanted_spares(person, owner);
            goods.sort_by_key(|resource| !resource.is_strategic());
            for resource in goods {
                add(&|terms| terms.add_resource(resource));
            }
        }
        if self.either_knows(owner, person, Tech::NAVIGATION) {
            add(&|terms| terms.set_map(Some(TreatyMap::World)));
        }
        add(&|terms| terms.set_gold(self.players[person].gold.min(DEMAND_GOLD)));
        (worth > 0).then_some(wanted)
    }

    /// A person turned `asker`'s demand down, or closed the talk on it.
    pub(super) fn refuse_demand(&mut self, asker: usize, person: usize) {
        self.diplomacy.remember(asker, person, Deed::RefusedDemand);
        self.provoke(asker, person);
    }

    /// `offender` gave a computer a reason for war: it may declare one.
    pub(in crate::sim) fn provoke(&mut self, computer: usize, offender: usize) {
        if self.is_classic(computer)
            && self.player_alive(computer)
            && self.contacted_pact(computer, offender) == Some(Pact::Peace)
            && self.provoked_to_war(computer, offender)
        {
            self.declare_ai_war_now(computer, offender);
        }
    }

    /// Whether `owner` uses a nuclear weapon on `target` (`0x44e8e0`).
    pub(in crate::sim) fn would_nuke(&self, owner: usize, target: usize) -> bool {
        let held = self.diplomacy.record(owner, target);
        held[Deed::NukedUs] > 0
            || held[Deed::NukedOthers] > 0
            || self.attitude_score(owner, target) == self.attitude_limit()
    }
}

#[cfg(test)]
mod tests;
