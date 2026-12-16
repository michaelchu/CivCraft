//! Treaty and pact state transitions.

use super::record::Deed;
use super::{BARBARIANS, DiplomaticMemory, Pact, Relation, Simulation, TreatyOffer, Trespass};

impl crate::sim::diplomacy::DiplomacyState {
    /// Civ III allies: partners in a running Military Alliance against a
    /// third civilization. An alliance is a deal, not a state between them,
    /// and grants no access, vision or shared stacks.
    pub fn allied(&self, a: usize, b: usize) -> bool {
        a == b
            || self
                .deals_between(a, b)
                .any(|deal| !deal.alliance.is_empty())
    }

    pub fn at_war(&self, a: usize, b: usize) -> bool {
        a != b && self.pact(a, b) == Pact::War
    }

    pub fn pact(&self, a: usize, b: usize) -> Pact {
        self.relations
            .get(&Self::relation_key(a, b))
            .map_or(Pact::War, |relation| relation.pact)
    }
}

impl Simulation {
    pub fn allied(&self, a: usize, b: usize) -> bool {
        self.diplomacy.allied(a, b)
    }
    pub fn at_war(&self, a: usize, b: usize) -> bool {
        self.diplomacy.at_war(a, b)
    }
    pub fn pact(&self, a: usize, b: usize) -> Pact {
        self.diplomacy.pact(a, b)
    }
    pub(in crate::sim) fn pact_masks(&self, owner: usize) -> (u64, u64, u64) {
        let mut allied = 0_u64;
        let mut war = 0_u64;
        let mut peace = 0_u64;
        for other in 0..self.players.len().min(64) {
            // No foreign civilization shares the map rules of an owner's
            // own units: Civ III alliances grant no access.
            if other == owner {
                allied |= 1_u64 << other;
            } else {
                match self.pact(owner, other) {
                    Pact::War => war |= 1_u64 << other,
                    Pact::Peace => peace |= 1_u64 << other,
                }
            }
        }
        (allied, war, peace)
    }

    pub fn next_pact(&self, a: usize, b: usize) -> Option<Pact> {
        if !self.pact_transition_allowed(a, b) || self.vassal_master(b).is_some() {
            return None;
        }
        match self.pact(a, b) {
            // Civ III: a Peace Treaty ends a war outright, with no ceasefire
            // or armistice between them (Conquests diplomacy.txt #AGREEMENTS).
            Pact::War => Some(Pact::Peace),
            // Alliances are Military Alliance clauses against a third party.
            Pact::Peace => None,
        }
    }

    pub(in crate::sim) fn pact_refusal(
        &self,
        receiver: usize,
        proposer: usize,
        proposed: Pact,
    ) -> Option<&'static str> {
        if !self.pact_transition_allowed(proposer, receiver) {
            return Some("War and peace are controlled by the master.");
        }
        if receiver >= self.players.len()
            || proposer >= self.players.len()
            || receiver == proposer
            || self.player_has_no_diplomacy(receiver)
            || self.player_has_no_diplomacy(proposer)
        {
            return Some("We cannot conduct diplomacy with you.");
        }
        // Making peace is how a war ends: a nation committed to its war may
        // still be bought out of it, as Freeciv allows a ceasefire.
        let ending_war = proposed == Pact::Peace && self.pact(receiver, proposer) == Pact::War;
        if self.is_classic(receiver)
            && !ending_war
            && self.ai_war_countdown(receiver, proposer) != -1
        {
            return Some("We are preparing for war or remain committed to the current war.");
        }
        if self.next_pact(receiver, proposer) != Some(proposed) {
            return Some("We must honor the current treaty before negotiating the next one.");
        }
        let empty = Relation::default();
        let relation = self
            .diplomacy
            .relations
            .get(&Self::relation_key(receiver, proposer))
            .unwrap_or(&empty);
        if relation.first_contact.is_none() && !self.diplomatic_meeting_possible(receiver, proposer)
        {
            return Some("We have not made contact.");
        }
        None
    }

    pub(in crate::sim) fn pact_clause_value(
        &self,
        owner: usize,
        other: usize,
        proposed: Pact,
    ) -> i64 {
        if proposed == Pact::Peace {
            let recovery = self.diplomatic_peace_value(owner, other);
            if recovery > 0 {
                return recovery;
            }
        }
        let empty = Relation::default();
        let relation = self
            .diplomacy
            .relations
            .get(&Self::relation_key(owner, other))
            .unwrap_or(&empty);
        // Peace ends a war directly: free soon after contact, otherwise dearer
        // the worse the feeling.
        if proposed != Pact::Peace || self.turn - relation.first_contact.unwrap_or(0) < 15 {
            return 0;
        }
        let score = i64::from(self.attitude_score(owner, other).max(0));
        let percent = 100 * score / i64::from(self.attitude_limit());
        let mut value = -10 * percent * percent;
        let shared_ally = self
            .diplomatic_intel(owner, other)
            .allied_with_ally
            .is_some();
        if shared_ally {
            value /= 2;
        }
        value
    }

    /// Whether `owner` holds a city or a unit. An imagined game also takes
    /// a rival its seat has met as alive, though it sees nothing of it.
    pub(in crate::sim) fn player_alive(&self, owner: usize) -> bool {
        self.cities.iter().any(|city| city.owner == owner)
            || self.units.iter().any(|unit| unit.owner == owner)
            || self.imagining.assumes_alive(owner)
    }

    /// The acting seat proposes `proposed` to `other`; feedback goes to the
    /// screen only when the actor is the viewer.
    pub(in crate::sim) fn negotiate(&mut self, other: usize, proposed: Pact) -> bool {
        if !self.can_negotiate(other) {
            return false;
        }
        let actor = self.actor();
        let tell = self.is_viewer(actor);
        if let Some(reason) = self.pact_refusal(other, actor, proposed) {
            if tell {
                self.add_event(format!("{} declined. {reason}", self.players[other].name));
            }
            return false;
        }
        let offer = TreatyOffer {
            pact: Some(proposed),
            ..TreatyOffer::default()
        };
        if !self.execute_offer_agreed(actor, other, &offer) {
            if tell {
                self.add_event(format!(
                    "{} requires compensation for that treaty.",
                    self.players[other].name
                ));
            }
            return false;
        }
        true
    }

    pub(in crate::sim) fn sign_pact(&mut self, a: usize, b: usize, proposed: Pact) {
        if !self.pact_transition_allowed(a, b) {
            return;
        }
        if self.diplomatic_group(a).len() == 1 && self.diplomatic_group(b).len() == 1 {
            self.set_pact_state(a, b, proposed);
        } else {
            let changes = self.plan_group_pact(a, b, proposed);
            self.commit_pact_changes(changes);
        }
    }

    /// Lets both nations' brains answer a war that has just begun.
    fn alert_brains_of_war(&mut self, a: usize, b: usize) {
        for owner in [a, b] {
            if owner != BARBARIANS
                && let Some(brain) = self.brain(owner)
            {
                brain.war_declared(self, owner);
            }
        }
    }

    /// Applies an already validated final state; callers own group expansion.
    pub(super) fn set_pact_state(&mut self, a: usize, b: usize, proposed: Pact) {
        let previous = self.contacted_pact(a, b);
        if proposed == Pact::War {
            self.end_deals_between(a, b, None);
        }
        let relation = self
            .diplomacy
            .relations
            .entry(Self::relation_key(a, b))
            .or_default();
        if proposed == Pact::War && relation.pact != Pact::War {
            relation.war_since = Some(self.turn);
            relation.war_aggressor = None;
        } else if proposed != Pact::War {
            relation.war_since = None;
            relation.war_aggressor = None;
        }
        let made_peace = relation.pact == Pact::War && proposed != Pact::War;
        let changed = proposed != relation.pact;
        // Peace and war open and close land, waters and Harbors to trade.
        self.ai.advisor_cache.memos().clear_connected_resources();
        relation.pact = proposed;
        relation.offer = None;
        // Native diplomacy has a permanent state independently of physical
        // contact; a treaty through an embassy can change NO_CONTACT without
        // calling first_contact. Its untouched first_contact_turn is zero.
        relation.first_contact.get_or_insert(0);
        for key in [(a, b), (b, a)] {
            if key.0 == BARBARIANS || key.1 == BARBARIANS {
                continue;
            }
            self.ai
                .memory
                .diplomatic_memory
                .entry(key)
                .or_insert_with(|| DiplomaticMemory::for_pair(key.0, key.1));
        }
        self.trace_diplomacy(a, b, "pact_changed", "treaty_signed", previous, None);
        if made_peace {
            self.diplomacy.settle_damage_by_peace(a, b);
        }
        // The default state of strangers is War, so only a real war counts.
        if made_peace && previous.is_some() {
            self.break_alliances_by_peace(a, b);
            self.diplomacy.cool_down_from_peace(a, b, self.turn);
        }
        self.ai.memory.war_plans.remove(&(a, b));
        self.ai.memory.war_plans.remove(&(b, a));
        if proposed == Pact::Peace {
            for owner in [a, b] {
                self.return_to_normalcy(owner);
            }
        }
        if self.is_viewer(a) || self.is_viewer(b) {
            let other = if self.is_viewer(a) { b } else { a };
            self.add_event(format!(
                "{} agreed to {}.",
                self.players[other].name,
                proposed.name().to_lowercase()
            ));
            if proposed == Pact::Peace {
                let us = self.viewer();
                self.in_script_words(
                    "MAKEPEACE",
                    &[
                        ("$CIVNAME0", self.civilization_name(us)),
                        ("$CIVNAME1", self.civilization_name(other)),
                    ],
                );
            }
        } else if made_peace && previous.is_some() && proposed == Pact::Peace {
            self.report_rival_peace(a, b);
        }
        if made_peace || changed && proposed == Pact::War {
            self.choose_land_targets(a);
            self.choose_land_targets(b);
        }
        if changed {
            self.forget_trespasses(a, b);
            if proposed == Pact::War {
                self.alert_brains_of_war(a, b);
            }
        }
    }

    /// The civilization at peace with `unit_id`'s owner that moving it onto
    /// the next tile (`x`, `y`) would attack: one of its units there, or its
    /// city. Owner decision (AGENTS.md, "Attacking in peace"): the move asks
    /// first, then declares war. Allies, our vassal group and a peace that
    /// cannot be ended yet stay out of reach.
    pub(in crate::sim) fn peace_broken_by_move(
        &self,
        unit_id: crate::sim::UnitId,
        x: i32,
        y: i32,
    ) -> Option<usize> {
        let unit = self.unit_by_id(unit_id)?;
        let us = unit.owner;
        if self.map_distance(unit.x, unit.y, x, y) != 1 {
            return None;
        }
        let defended = self
            .units
            .iter()
            .find(|other| (other.x, other.y) == (x, y) && other.owner != us);
        // A Privateer fights and is fought without a war.
        if defended.is_some_and(|other| self.may_fight((us, unit.kind), other)) {
            return None;
        }
        let defended = defended.map(|other| other.owner);
        let city = self
            .city_at(x, y)
            .filter(|city| city.owner != us)
            .map(|city| city.owner);
        let them = defended.or(city)?;
        if them == crate::sim::BARBARIANS
            || self.at_war(us, them)
            || self.allied(us, them)
            || self.diplomacy.same_vassal_group(us, them)
            || !self.pact_transition_allowed(us, them)
        {
            return None;
        }
        // Only a unit that could fight there, or walk into the empty city.
        let able = if defended.is_some() {
            self.unit_attack_strength(unit) > 0 && !unit.kind.is_nuclear_weapon()
        } else {
            self.class_can_occupy_city(unit.kind)
        };
        able.then_some(them)
    }

    pub(in crate::sim) fn cancel_pact(&mut self, owner: usize, other: usize) -> bool {
        self.cancel_pact_inner(owner, other, false)
    }

    /// Whether `owner`, declaring war on `victim`, has a unit in its sight on
    /// its land, let in by treaty or long past its patience (`0x50bcf7`).
    fn strikes_from_inside(&self, owner: usize, victim: usize) -> bool {
        let trusted = self.diplomacy.passage_granted(victim, owner)
            || self
                .diplomacy
                .trespasses
                .get(&(victim, owner))
                .is_some_and(Trespass::past_limit);
        trusted
            && self.units_owned_by(owner).any(|unit| {
                self.tile(unit.x, unit.y).owner == Some(victim)
                    && !unit.kind.hides_nationality()
                    && self.unit_visible_to(victim, unit)
            })
    }

    pub(super) fn cancel_pact_inner(&mut self, owner: usize, other: usize, forced: bool) -> bool {
        let pact = self.pact(owner, other);
        if self.diplomacy.same_vassal_group(owner, other)
            || (!forced && !self.pact_transition_allowed(owner, other))
        {
            return false;
        }
        if owner == other
            || owner >= self.players.len()
            || other >= self.players.len()
            || pact == Pact::War
            || !self.player_alive(owner)
            || !self.player_alive(other)
        {
            return false;
        }
        // Cancelling peace is a declaration of war.
        let next = Pact::War;
        let changes = self
            .plan_group_pact(owner, other, next)
            .into_iter()
            .filter(|c| (c.first, c.second) != Self::relation_key(owner, other))
            .collect();
        let joins_ally = self
            .ai
            .memory
            .war_plans
            .get(&(owner, other))
            .is_some_and(|plan| matches!(plan.reason, super::WarReason::Alliance));
        if !forced && !joins_ally {
            self.record_war_declaration(owner, other);
        }
        self.diplomacy.remember(other, owner, Deed::DeclaredWar);
        self.diplomacy.cool_down_from_war(owner, other, self.turn);
        if self.strikes_from_inside(owner, other) {
            self.diplomacy
                .remember(other, owner, Deed::StruckFromInside);
        }
        // The war reaches their masters and vassals too.
        let mut breach = false;
        for member in self.diplomatic_group(other) {
            breach |= self.end_deals_between(owner, member, Some(owner));
        }
        let relation = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(owner, other))
            .unwrap();
        relation.pact = next;
        relation.offer = None;
        relation.war_since = Some(self.turn);
        relation.war_aggressor = Some(owner);
        self.forget_trespasses(owner, other);
        self.trace_diplomacy(
            owner,
            other,
            "pact_changed",
            if forced {
                "forced_cancellation"
            } else {
                "cancellation"
            },
            Some(pact),
            None,
        );
        let declared = crate::sim::DiplomaticNews::WarDeclared {
            by: owner,
            on: other,
            forced,
        };
        self.tell_agent(other, declared);
        if forced {
            self.tell_agent(owner, declared);
        }
        if breach {
            self.tell_agent(other, crate::sim::DiplomaticNews::PactBroken { by: owner });
        }
        self.commit_pact_changes(changes);
        if self.at_war(owner, other) {
            self.alert_brains_of_war(owner, other);
        }
        self.add_event(format!(
            "{} ended the {} with {}.",
            self.players[owner].name,
            pact.name().to_lowercase(),
            self.players[other].name
        ));
        self.report_declared_war(owner, other);
        if !forced && self.at_war(owner, other) {
            self.invoke_mutual_protection(owner, other);
        }
        true
    }
}

#[cfg(test)]
mod religion_tests {
    use super::super::Tech;
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::{FaithPolicy, fixtures::WorldBuilder};
    #[test]
    fn religion_changes_treaty_valuation_without_changing_existing_pacts() {
        let mut g = Simulation::new(crate::test_support::seeded_map());
        let mut w = WorldBuilder::new(&mut g);
        w.clear_units_and_cities();
        let a = w.founding_city(HUMAN, (10, 24));
        let b = w.founding_city(1, (20, 24));
        w.finish();
        g.players[HUMAN].known.push(Tech::MYSTICISM);
        assert!(g.found_religion(HUMAN, a, crate::sim::ReligionId::new(1)));
        WorldBuilder::new(&mut g).city_religion(
            b,
            &[(crate::sim::ReligionId::new(1), 100)],
            Some(crate::sim::ReligionId::new(1)),
        );
        g.sign_pact(HUMAN, 1, Pact::Peace);
        let original_pact = g.pact(HUMAN, 1);
        g.set_scenario_attitude(HUMAN, 1, 20);
        g.turn += 20;
        let baseline = g.pact_clause_value(HUMAN, 1, Pact::Peace);
        assert!(g.declare_faith(
            HUMAN,
            Some(crate::sim::ReligionId::new(1)),
            FaithPolicy::Tolerant
        ));
        assert!(g.declare_faith(
            1,
            Some(crate::sim::ReligionId::new(1)),
            FaithPolicy::Tolerant
        ));
        assert!(g.pact_clause_value(HUMAN, 1, Pact::Peace) > baseline);
        assert_eq!(g.pact(HUMAN, 1), original_pact);
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{HUMAN, Pact, Simulation, UnitKind};

    /// Moving onto a unit or city of a nation at peace with us names that
    /// nation; the client asks before the move declares war.
    #[test]
    fn a_move_onto_a_neighbour_at_peace_names_them() {
        let mut game = Simulation::empty_grassland_world();
        let ours = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 10);
        let next = game.east_by((10, 10), 1);
        let far = game.east_by((10, 10), 2);
        game.spawn_unit(1, UnitKind::Warrior, next.0, next.1);
        game.sign_pact(HUMAN, 1, Pact::Peace);
        assert_eq!(game.peace_broken_by_move(ours, next.0, next.1), Some(1));
        assert_eq!(game.peace_broken_by_move(ours, far.0, far.1), None);

        // A unit that cannot fight breaks no peace.
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 10);
        assert_eq!(game.peace_broken_by_move(worker, next.0, next.1), None);

        // Their empty city can be walked into.
        game.units.retain(|unit| unit.owner == HUMAN);
        game.create_city(1, next.0, next.1);
        game.units.retain(|unit| unit.owner == HUMAN);
        assert_eq!(game.peace_broken_by_move(ours, next.0, next.1), Some(1));

        game.sign_pact(HUMAN, 1, Pact::War);
        assert_eq!(game.peace_broken_by_move(ours, next.0, next.1), None);
    }
}
