//! Diplomatic contact creation and contact-state transitions.

use super::{BARBARIANS, Pact, Simulation};

impl crate::sim::diplomacy::DiplomacyState {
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
        owner == BARBARIANS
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
                || self.has_contact(owner, other))
    }

    pub(in crate::sim) fn refresh_diplomatic_contact_at(&mut self, owner: usize, x: i32, y: i32) {
        if owner >= self.players.len() || !self.player_alive(owner) {
            return;
        }
        // Resolve the new lookout immediately, before the next world refresh.
        // A city alone cannot introduce another leader.
        let mut contacts = std::collections::BTreeSet::new();
        if self.list_order.planning_active() {
            // During planning tile membership tracks arrivals and departures.
            // Outside planning each tile query could rescan the entire roster.
            for lookout in self
                .tile_units_ordered(x, y)
                .filter(|u| u.owner == owner && u.transport.is_none())
            {
                contacts.extend(self.border_contacts(lookout));
                for (tx, ty) in self.tiles_in_sight(self.lookout(lookout)) {
                    for unit in self.tile_units_ordered(tx, ty) {
                        if unit.owner != owner && self.shows_its_nation_to(owner, unit) {
                            contacts.insert(unit.owner);
                        }
                    }
                }
            }
        } else {
            for lookout in self
                .units
                .iter()
                .filter(|u| u.owner == owner && (u.x, u.y) == (x, y) && u.transport.is_none())
            {
                contacts.extend(self.border_contacts(lookout));
                for unit in &self.units {
                    if unit.owner != owner
                        && self.unit_sees(lookout, (unit.x, unit.y))
                        && self.shows_its_nation_to(owner, unit)
                    {
                        contacts.insert(unit.owner);
                    }
                }
            }
        }
        for other in contacts {
            self.make_diplomatic_contact(owner, other);
        }
    }

    fn border_contacts(&self, unit: &crate::sim::Unit) -> impl Iterator<Item = usize> + '_ {
        let owner = unit.owner;
        let reports = owner != BARBARIANS
            && unit.transport.is_none()
            && !unit
                .kind
                .conquests_rule()
                .has_capability(crate::rules::unit_capabilities::Capability::HiddenNationality);
        let (x, y) = (unit.x, unit.y);
        std::iter::once((x, y))
            .chain(self.map_wrap.eight_way_neighbors(x, y))
            .filter_map(move |(x, y)| {
                self.tile(x, y)
                    .owner
                    .filter(|&other| reports && other != owner)
            })
    }

    /// A visible contact must also disclose its nationality.
    pub(in crate::sim) fn shows_its_nation_to(
        &self,
        observer: usize,
        unit: &crate::sim::Unit,
    ) -> bool {
        use crate::rules::unit_capabilities::Capability;
        unit.transport.is_none()
            && !unit
                .kind
                .conquests_rule()
                .has_capability(Capability::HiddenNationality)
            && (!self.unit_vision_layer_for(unit.kind).requires_detection()
                || self.unit_visible_to(observer, unit))
    }

    /// Conquests first contact (`0x5674c0`, ENV-06): a nation meets another
    /// when it sees one of its units, or has a unit in or beside its territory.
    /// Seeing a city is not enough. `seen[observer][tile]` is what each player
    /// sees this refresh. Units aboard a transport are hidden.
    pub(in crate::sim) fn make_contact_on_sight(&mut self, seen: &[Vec<bool>]) {
        let met = |a: usize, b: usize| {
            self.diplomacy
                .relations
                .get(&Self::relation_key(a, b))
                .is_some_and(|relation| relation.first_contact.is_some())
        };
        // Contacts are applied only after the scan. All units of an owner
        // therefore have the same set of potential first encounters.
        let mut unmet = vec![None; self.players.len()];
        let mut pairs = std::collections::BTreeSet::new();
        for unit in &self.units {
            let owner = unit.owner;
            let observers = unmet[owner].get_or_insert_with(|| {
                (0..seen.len())
                    .filter(|&observer| observer != owner && !met(observer, owner))
                    .collect::<Vec<_>>()
            });
            if observers.is_empty() {
                continue;
            }
            let index = self.map_wrap.index(unit.x, unit.y);
            for &observer in observers.iter() {
                if seen[observer][index] && self.shows_its_nation_to(observer, unit) {
                    pairs.insert(Self::relation_key(observer, owner));
                }
            }
            for other in self.border_contacts(unit) {
                if !met(owner, other) {
                    pairs.insert(Self::relation_key(owner, other));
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
        if first_contact && (self.is_viewer(a) || self.is_viewer(b)) {
            let other = if self.is_viewer(a) { b } else { a };
            self.add_event(format!(
                "You have made contact with the {}, ruled by {}.",
                self.players[other].name,
                self.players[other].leader_name()
            ));
        }
        // Civ III-style permanent contact: once two civilizations meet,
        // `first_contact` is recorded in `relations` and contact never expires.
        // Barbarians still record `first_contact`
        // for state transitions, while `diplomatic_meeting_possible` blocks
        // meetings with them.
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
        // peace. Barbarians remain hostile.
        let peaceful_contact = !self.player_has_no_diplomacy(a) && !self.player_has_no_diplomacy(b);
        let relation = self.diplomacy.relations.entry(key).or_default();
        relation.first_contact = Some(self.turn);
        if peaceful_contact && relation.pact == Pact::War {
            relation.pact = Pact::Peace;
        }
        self.trace_diplomacy(a, b, "contact", "first_contact", None, None);
    }

    pub fn has_embassy(&self, owner: usize, other: usize) -> bool {
        owner != other && other != BARBARIANS && self.has_real_embassy(owner, other)
    }
}
