//! Diplomatic contact creation and contact-state transitions.

use super::{BARBARIANS, DiplomaticMemory, EffectKind, HUMAN, Pact, Simulation};

impl crate::sim::diplomacy::DiplomacyState {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(in crate::sim) fn clear_outgoing_embassies(&mut self, owner: usize) {
        for (&(a, b), relation) in &mut self.relations {
            if owner == a {
                relation.embassy[0] = false;
            } else if owner == b {
                relation.embassy[1] = false;
            }
        }
    }
    pub fn has_real_embassy(&self, owner: usize, other: usize) -> bool {
        self.relations
            .get(&Self::relation_key(owner, other))
            .is_some_and(|relation| relation.embassy[usize::from(owner > other)])
    }
}

impl Simulation {
    pub fn has_real_embassy(&self, owner: usize, other: usize) -> bool {
        self.diplomacy.has_real_embassy(owner, other)
    }
    pub(in crate::sim) fn player_has_no_diplomacy(&self, owner: usize) -> bool {
        self.player_effect(owner, EffectKind::NoDiplomacy) > 0
    }

    pub(in crate::sim) fn diplomatic_love(&self, owner: usize, other: usize) -> i32 {
        self.diplomacy
            .relations
            .get(&Self::relation_key(owner, other))
            .map_or(0, |relation| {
                relation.trust[usize::from(owner > other)] / 10
                    + self.religion_attitude(owner, other)
            })
    }

    pub(in crate::sim) fn diplomatic_meeting_possible(&self, owner: usize, other: usize) -> bool {
        owner != other
            && owner < self.players.len()
            && other < self.players.len()
            && self.player_alive(owner)
            && self.player_alive(other)
            && !self.player_has_no_diplomacy(owner)
            && !self.player_has_no_diplomacy(other)
            && (self.diplomacy.same_vassal_group(owner, other)
                || self.has_embassy(owner, other)
                || self.has_embassy(other, owner)
                || self
                    .diplomacy
                    .contact_until
                    .get(&Self::relation_key(owner, other))
                    .copied()
                    .is_some_and(|until| self.turn < until))
    }

    pub(in crate::sim) fn refresh_diplomatic_contact_at(&mut self, owner: usize, x: i32, y: i32) {
        if owner >= self.players.len() || !self.player_alive(owner) {
            return;
        }
        // plrhand.c:maybe_make_contact examines adjacent units/cities, not
        // every visible tile or territorial ownership.
        let contacts: std::collections::BTreeSet<_> = self
            .units
            .iter()
            .map(|unit| (unit.owner, unit.x, unit.y))
            .chain(self.cities.iter().map(|city| (city.owner, city.x, city.y)))
            .filter_map(|(other, tx, ty)| {
                (other != owner && self.map_wrap.step_distance(x, y, tx, ty) <= 1).then_some(other)
            })
            .collect();
        for other in contacts {
            self.make_diplomatic_contact(owner, other);
        }
    }

    /// Civ III-style first contact (owner decision, 2026-12-09): a nation meets
    /// another as soon as it sees one of its units or cities, not only when
    /// they stand next to each other. `seen[observer][tile]` is what each
    /// player sees this refresh. Units aboard a transport are hidden, and a
    /// unit that needs detection counts only when the observer detects it.
    /// Pairs that have already met keep Freeciv's adjacency rule for
    /// refreshing the contact timer.
    pub(in crate::sim) fn make_contact_on_sight(&mut self, seen: &[Vec<bool>]) {
        let met = |a: usize, b: usize| {
            self.diplomacy
                .relations
                .get(&Self::relation_key(a, b))
                .is_some_and(|relation| relation.first_contact.is_some())
        };
        let mut pairs = std::collections::BTreeSet::new();
        let sighted = self
            .units
            .iter()
            .filter(|unit| unit.transport.is_none())
            .map(|unit| (unit.owner, unit.x, unit.y, Some(unit)))
            .chain(
                self.cities
                    .iter()
                    .map(|city| (city.owner, city.x, city.y, None)),
            );
        for (owner, x, y, unit) in sighted {
            let index = self.map_wrap.index(x, y);
            for (observer, sight) in seen.iter().enumerate() {
                if observer == owner
                    || !sight[index]
                    || pairs.contains(&Self::relation_key(observer, owner))
                    || met(observer, owner)
                {
                    continue;
                }
                let detected = unit.is_none_or(|unit| {
                    !self.unit_vision_layer_for(unit.kind).requires_detection()
                        || self.unit_visible_to(observer, unit)
                });
                if detected {
                    pairs.insert(Self::relation_key(observer, owner));
                }
            }
        }
        for (a, b) in pairs {
            self.make_diplomatic_contact(a, b);
        }
    }

    pub(in crate::sim) fn make_diplomatic_contact(&mut self, a: usize, b: usize) {
        if a == b
            || a >= self.players.len()
            || b >= self.players.len()
            || !self.player_alive(a)
            || !self.player_alive(b)
        {
            return;
        }
        let first_contact = self
            .diplomacy
            .relations
            .get(&Self::relation_key(a, b))
            .is_none_or(|relation| relation.first_contact.is_none());
        self.initialize_diplomatic_contact(a, b);
        if first_contact && (a == HUMAN || b == HUMAN) {
            let other = if a == HUMAN { b } else { a };
            self.add_event(format!(
                "You have made contact with the {}, ruled by {}.",
                self.players[other].name,
                self.players[other].leader_name()
            ));
        }
        // Native decrements before advancing the turn and exempts the first
        // contact turn. Later physical contacts refresh the ordinary20 turns.
        // No_Diplomacy still permits the first-contact state transition, but
        // Freeciv does not grant either player a contact timer in that case.
        if self.player_has_no_diplomacy(a) || self.player_has_no_diplomacy(b) {
            return;
        }
        let first_turn =
            self.diplomacy.relations[&Self::relation_key(a, b)].first_contact == Some(self.turn);
        self.diplomacy.contact_until.insert(
            Self::relation_key(a, b),
            self.turn.saturating_add(20 + i32::from(first_turn)),
        );
    }

    pub(super) fn initialize_diplomatic_contact(&mut self, a: usize, b: usize) {
        let key = Self::relation_key(a, b);
        if self
            .diplomacy
            .relations
            .get(&key)
            .is_some_and(|relation| relation.first_contact.is_some())
        {
            return;
        }
        // Owner-approved Civ III-style exception: regular nations meet at
        // peace, with the existing low initial trust, rather than at war.
        // No_Diplomacy players (including barbarians) remain hostile.
        let peaceful_contact = !self.player_has_no_diplomacy(a) && !self.player_has_no_diplomacy(b);
        let relation = self.diplomacy.relations.entry(key).or_default();
        relation.first_contact = Some(self.turn);
        if peaceful_contact && relation.pact == Pact::War {
            relation.pact = Pact::Peace;
            for pair in [(a, b), (b, a)] {
                let memory = self
                    .ai
                    .memory
                    .diplomatic_memory
                    .entry(pair)
                    .or_insert_with(|| DiplomaticMemory::for_pair(pair.0, pair.1));
                if Self::pact_rank(memory.strongest_pact) < Self::pact_rank(Pact::Peace) {
                    memory.strongest_pact = Pact::Peace;
                }
            }
        }
        self.trace_diplomacy(a, b, "contact", "first_contact", None, None);
        // dai_diplomacy_first_contact initializes each AI's own attitude once.
        for owner in [a, b] {
            if owner != BARBARIANS && self.players[owner].ai {
                let adjustment = (2 - self.rand_below(5)) * 10;
                self.diplomacy.relations.get_mut(&key).unwrap().trust
                    [usize::from(owner == key.1)] += adjustment;
            }
        }
    }

    pub fn has_embassy(&self, owner: usize, other: usize) -> bool {
        owner != other
            && other != BARBARIANS
            && (self.has_real_embassy(owner, other)
                || (self.contacted_pact(owner, other).is_some()
                    && self.player_effect(owner, EffectKind::HaveEmbassies) > 0))
    }
}
