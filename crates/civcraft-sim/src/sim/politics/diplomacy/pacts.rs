//! Treaty and pact state transitions.

use super::{BARBARIANS, DiplomaticMemory, Pact, Relation, Simulation, TreatyOffer};
use crate::sim::lifecycle;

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
        let love = self.diplomatic_love(owner, other);
        let at_war = self.pact(owner, other) == Pact::War;
        // Peace now ends a war directly, so it is priced as Freeciv prices the
        // ceasefire that used to end one: free soon after contact, otherwise
        // breaking even at neutral love.
        let missing = match proposed {
            Pact::Peace if at_war && self.turn - relation.first_contact.unwrap_or(0) < 15 => {
                return 0;
            }
            Pact::Peace if at_war => love,
            Pact::Peace => love - 125,
            Pact::War => return 0,
        };
        // daidiplomacy.c:greed converts missing love into negative gold value.
        let deficit = i64::from(missing.min(0));
        let mut value = -(deficit * deficit / 10);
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
        let withdraw = proposed == Pact::Peace && relation.pact != Pact::Peace;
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
            let memory = self
                .ai
                .memory
                .diplomatic_memory
                .entry(key)
                .or_insert_with(|| DiplomaticMemory::for_pair(key.0, key.1));
            if Self::pact_rank(proposed) > Self::pact_rank(memory.strongest_pact) {
                memory.strongest_pact = proposed;
            }
        }
        self.trace_diplomacy(a, b, "pact_changed", "treaty_signed", previous, None);
        if made_peace {
            self.diplomacy.weariness.forget_damage_between(a, b);
        }
        // The default state of strangers is War, so only a real war counts.
        if made_peace && previous.is_some() {
            self.break_alliances_by_peace(a, b);
        }
        self.ai.memory.war_plans.remove(&(a, b));
        self.ai.memory.war_plans.remove(&(b, a));
        if proposed == Pact::Peace {
            let mut returned_to_normalcy = Vec::new();
            for owner in [a, b] {
                if let Some(player) = self.players.get_mut(owner)
                    && player.mobilized
                {
                    player.mobilized = false;
                    returned_to_normalcy.push(player.name.clone());
                }
            }
            for name in returned_to_normalcy {
                self.add_event(format!("{name} returns to normalcy."));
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
        if withdraw {
            self.withdraw_units_after_peace(a, b);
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
            .find(|other| (other.x, other.y) == (x, y) && other.owner != us)
            .map(|other| other.owner);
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
        let breach = self.relationship_breach(owner, other, pact, forced);
        // The war reaches their masters and vassals too.
        for member in self.diplomatic_group(other) {
            self.end_deals_between(owner, member, (!forced).then_some(owner));
        }
        self.record_war_incident(owner, other, pact);
        let relation = self
            .diplomacy
            .relations
            .get_mut(&Self::relation_key(owner, other))
            .unwrap();
        relation.pact = next;
        relation.offer = None;
        relation.war_since = Some(self.turn);
        relation.war_aggressor = Some(owner);
        relation.cause_until[usize::from(owner > other)] = 0;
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
        if breach {
            self.remember_pact_breach(owner, other);
        }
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
        self.record_provocation(other, owner);
        self.commit_pact_changes(changes);
        if self.at_war(owner, other) {
            self.remember_ally_support(owner, other);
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

    /// Peace takes effect at once, so each side's military units inside the
    /// other's borders go home to their nearest city. Right of Passage lets
    /// an army stay; a unit with no city to go to is disbanded.
    pub(super) fn withdraw_units_after_peace(&mut self, a: usize, b: usize) {
        let trespassing = |unit: &crate::sim::Unit| {
            let host = if unit.owner == a { b } else { a };
            (unit.owner == a || unit.owner == b)
                && self.tile(unit.x, unit.y).owner == Some(host)
                && !self.diplomacy.military_access(unit.owner, host)
                && !self.diplomacy.passage_granted(host, unit.owner)
                && !unit.kind.is_civilian()
        };
        let trespassers: Vec<_> = self
            .units
            .iter()
            .filter(|unit| trespassing(unit))
            .map(|unit| unit.id)
            .collect();
        let mut withdrawn = [0_usize; 2];
        let mut disbanded = Vec::new();
        for &id in &trespassers {
            let Some(unit) = self.unit_by_id(id).cloned() else {
                continue;
            };
            // Cargo goes home with the ship carrying it.
            if unit
                .transport
                .is_some_and(|ship| trespassers.contains(&ship))
            {
                continue;
            }
            let home = self
                .cities
                .iter()
                .filter(|city| city.owner == unit.owner)
                .filter(|city| !unit.kind.is_naval() || self.naval_city_access(city, unit.kind))
                .min_by_key(|city| self.map_distance(unit.x, unit.y, city.x, city.y))
                .map(|city| (city.x, city.y));
            let Some((x, y)) = home else {
                disbanded.push(id);
                continue;
            };
            if let Some(index) = self.unit_index_by_id(id) {
                if self.units[index].transport.is_some() {
                    self.set_transport(index, None);
                }
                let unit = &mut self.units[index];
                (unit.x, unit.y) = (x, y);
                unit.moves_left = 0;
            }
            self.move_cargo(id, x, y);
            withdrawn[usize::from(unit.owner == b)] += 1;
        }
        if !disbanded.is_empty() {
            self.remove_units_with_cargo_because(disbanded, lifecycle::UnitRemoval::Expelled);
        }
        for (side, owner, host) in [(0, a, b), (1, b, a)] {
            if self.is_viewer(owner) && withdrawn[side] > 0 {
                self.add_event(format!(
                    "Our troops in {} territory have returned home.",
                    self.players[host].name
                ));
            }
        }
        self.prune_unit_ai_state();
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
