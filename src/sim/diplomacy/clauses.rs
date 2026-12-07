//! Civ III treaty clauses beyond gold, technology, maps and cities: contacts,
//! workers, Right of Passage, Mutual Protection and Trade Embargo.
//!
//! Passage, protection and embargo keep running, so they live on the deals in
//! `deals.rs`. Contacts and workers change hands once.

use super::*;

/// What the AI will not do for an embargo it has no quarrel with.
const EMBARGO_BASE_COST: i64 = 80;
const EMBARGO_ROUTE_COST: i64 = 30;
/// What the AI asks for letting another nation's army cross its land.
const PASSAGE_COST: i64 = 60;
const PASSAGE_VALUE: i64 = 30;
/// What an introduction is worth to either side.
const CONTACT_COST: i64 = 50;
const CONTACT_VALUE: i64 = 40;
/// Mutual Protection needs real friendship: love at which it breaks even.
const PROTECTION_BREAK_EVEN_LOVE: i64 = 150;
const PROTECTION_LOVE_WEIGHT: i64 = 3;
/// A worker is worth this many gold per shield it cost.
const WORKER_GOLD_PER_SHIELD: i64 = 2;
/// An embassy shows a little of each nation to the other.
const EMBASSY_COST: i64 = 20;
const EMBASSY_VALUE: i64 = 20;

impl Simulation {
    /// Worker units `giver` could hand to `receiver`.
    pub(crate) fn treaty_trade_workers(&self, giver: usize, receiver: usize) -> Vec<u32> {
        if giver == receiver
            || giver >= self.players.len()
            || !self.cities.iter().any(|city| city.owner == receiver)
        {
            return Vec::new();
        }
        self.units
            .iter()
            .filter(|unit| self.worker_can_change_hands(unit, giver))
            .map(|unit| unit.id)
            .collect()
    }

    fn worker_can_change_hands(&self, unit: &Unit, giver: usize) -> bool {
        let stats = unit.kind.stats();
        unit.owner == giver
            && unit.kind.is_worker()
            && !stats.can_found
            && unit.transport.is_none()
            && !self
                .units
                .iter()
                .any(|other| other.transport == Some(unit.id))
    }

    /// Civilizations `giver` knows and `receiver` has not met.
    pub(crate) fn treaty_trade_contacts(&self, giver: usize, receiver: usize) -> Vec<usize> {
        (0..self.players.len())
            .filter(|&target| self.contact_can_be_introduced(giver, receiver, target))
            .collect()
    }

    fn contact_can_be_introduced(&self, giver: usize, receiver: usize, target: usize) -> bool {
        target != giver
            && target != receiver
            && target != BARBARIANS
            && receiver != BARBARIANS
            && self.player_alive(target)
            && !self.player_has_no_diplomacy(target)
            && !self.player_has_no_diplomacy(receiver)
            && self.contacted_pact(giver, target).is_some()
            && self.contacted_pact(receiver, target).is_none()
    }

    /// Civilizations `giver` could promise to stop trading with.
    pub(crate) fn treaty_embargo_targets(&self, giver: usize, receiver: usize) -> Vec<usize> {
        let terms = Concessions::default();
        (0..self.players.len())
            .filter(|&target| {
                self.relational_terms_valid(
                    giver,
                    receiver,
                    &terms.add_embargo(target),
                    self.pact(giver, receiver),
                )
            })
            .collect()
    }

    /// Whether the clauses `giver` makes that change hands once are possible,
    /// and whether the embargo forbids what is traded.
    pub(in crate::sim) fn one_off_relational_terms_valid(
        &self,
        giver: usize,
        receiver: usize,
        terms: &Concessions,
    ) -> bool {
        // Writing teaches a nation to keep an embassy abroad.
        if terms.embassy()
            && (self.has_real_embassy(receiver, giver)
                || receiver == BARBARIANS
                || giver == BARBARIANS
                || !self.has_tech(receiver, Tech::WRITING))
        {
            return false;
        }
        let trades = terms.gold > 0
            || terms.gold_per_turn > 0
            || terms.technologies().next().is_some()
            || terms.maps().next().is_some()
            || !terms.cities().is_empty()
            || !terms.resources().is_empty()
            || !terms.contacts().is_empty()
            || terms.embassy()
            || !terms.workers().is_empty();
        if trades && self.embargoed(giver, receiver) {
            return false;
        }
        terms.lists_are_unique()
            && terms
                .contacts()
                .iter()
                .all(|&target| self.contact_can_be_introduced(giver, receiver, target))
            && terms.workers().iter().all(|&id| {
                self.unit_by_id(id)
                    .is_some_and(|unit| self.worker_can_change_hands(unit, giver))
            })
            && (terms.workers().is_empty() || self.cities.iter().any(|city| city.owner == receiver))
    }

    /// Carries out the contact and worker clauses of an accepted treaty.
    pub(super) fn execute_relational_terms(
        &mut self,
        giver: usize,
        receiver: usize,
        terms: &Concessions,
    ) {
        if terms.embassy() {
            let key = Self::relation_key(giver, receiver);
            self.diplomacy.entry(key).or_default().embassy[usize::from(receiver == key.1)] = true;
            if receiver == HUMAN {
                self.add_event(format!(
                    "You established an embassy with {}.",
                    self.players[giver].name
                ));
            }
        }
        for &target in terms.contacts() {
            self.make_diplomatic_contact(receiver, target);
        }
        for &id in terms.workers() {
            let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) else {
                continue;
            };
            self.trace.unit_transferred(
                self.turn,
                unit,
                receiver,
                lifecycle::TransferReason::Trade,
            );
            unit.owner = receiver;
            unit.home_city = None;
            unit.automated = false;
            unit.clear_work();
            self.list_order.unit(unit);
        }
        if !terms.workers().is_empty() {
            self.refresh_visibility();
        }
    }

    fn trade_routes_between(&self, a: usize, b: usize) -> i64 {
        self.trade_routes
            .iter()
            .filter(|route| {
                let owners = (
                    self.city_by_id(route.from_city_id).map(|city| city.owner),
                    self.city_by_id(route.to_city_id).map(|city| city.owner),
                );
                matches!(owners, (Some(x), Some(y)) if (x, y) == (a, b) || (x, y) == (b, a))
            })
            .count() as i64
    }

    fn worker_worth(&self, unit_id: u32) -> i64 {
        self.unit_by_id(unit_id).map_or(0, |unit| {
            i64::from(unit.kind.stats().cost) * WORKER_GOLD_PER_SHIELD
        })
    }

    /// The AI's gains and losses from the clauses of this module, or `None`
    /// when it will not deal at all.
    pub(in crate::sim) fn relational_clause_values(
        &self,
        owner: usize,
        other: usize,
        give: &Concessions,
        receive: &Concessions,
    ) -> Option<Vec<i64>> {
        let hostile = self.ai_war_countdown(owner, other) >= 0;
        let mut values = Vec::new();
        if give.passage() {
            if hostile {
                return None;
            }
            values.push(-PASSAGE_COST);
        }
        if receive.passage() {
            values.push(PASSAGE_VALUE);
        }
        if give.protection() && receive.protection() {
            let love = i64::from(self.diplomatic_love(owner, other));
            if hostile || love <= 0 {
                return None;
            }
            values.push(PROTECTION_LOVE_WEIGHT * (love - PROTECTION_BREAK_EVEN_LOVE));
        }
        for &target in give.embargoes() {
            // Cutting trade with someone it is fighting costs nothing.
            values.push(if self.at_war(owner, target) {
                0
            } else {
                -(EMBARGO_BASE_COST + EMBARGO_ROUTE_COST * self.trade_routes_between(owner, target))
            });
        }
        for &target in receive.embargoes() {
            // Only an enemy's isolation is worth something to the AI.
            values.push(if self.at_war(owner, target) { 120 } else { 0 });
        }
        if !give.contacts().is_empty() {
            if hostile {
                return None;
            }
            values.extend(give.contacts().iter().map(|_| -CONTACT_COST));
        }
        values.extend(receive.contacts().iter().map(|_| CONTACT_VALUE));
        if give.embassy() {
            if hostile {
                return None;
            }
            values.push(-EMBASSY_COST);
        }
        if receive.embassy() {
            values.push(EMBASSY_VALUE);
        }
        values.extend(give.workers().iter().map(|&id| -self.worker_worth(id)));
        values.extend(receive.workers().iter().map(|&id| self.worker_worth(id)));
        Some(values)
    }

    /// A nation that is attacked calls on its protectors, who declare war on
    /// the aggressor unless they are bound to it too.
    pub(super) fn invoke_mutual_protection(&mut self, aggressor: usize, victim: usize) {
        for protector in self.protectors_of(victim) {
            if protector == aggressor
                || !self.player_alive(protector)
                || self.allied(protector, aggressor)
                || self.protection_between(protector, aggressor)
                || self.same_vassal_group(protector, aggressor)
                || self.contacted_pact(protector, aggressor).is_none()
                || self.pact(protector, aggressor) == Pact::War
            {
                continue;
            }
            self.record_provocation(protector, aggressor);
            if self.cancel_pact_inner(protector, aggressor, true) {
                self.remember_relationship(victim, protector, "ally_supported");
                if protector == HUMAN || victim == HUMAN {
                    self.add_event(format!(
                        "{} honours its protection pact with {} and declares war on {}.",
                        self.players[protector].name,
                        self.players[victim].name,
                        self.players[aggressor].name
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
