//! Civ III treaty clauses beyond gold, technology, maps and cities: contacts,
//! workers, Right of Passage, Mutual Protection and Trade Embargo.
//!
//! Passage, protection and embargo keep running, so they live on the deals in
//! `deals.rs`. Contacts and workers change hands once.

use super::{BARBARIANS, Concessions, DiplomaticMemory, Pact, Simulation, Tech, TreatyOffer, Unit};
use crate::sim::UnitId;
use crate::sim::lifecycle;

/// The AI's clause valuations, kept with the other diplomacy policy in
/// `civcraft-rules/src/rules/policies.rs`.
fn clause_policy() -> &'static crate::rules::native::ClausePolicy {
    &crate::rules::native::diplomacy().clauses
}

impl Simulation {
    /// Worker units `giver` could hand to `receiver`.
    pub(crate) fn treaty_trade_workers(&self, giver: usize, receiver: usize) -> Vec<UnitId> {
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

    /// Civ III Conquests Civilopedia, `GCON_Agreements`: diplomatic agreements
    /// and communications are negotiated once either civilization has an
    /// embassy in the other's capital.
    pub(in crate::sim) fn agreements_possible(&self, a: usize, b: usize) -> bool {
        self.has_embassy(a, b) || self.has_embassy(b, a)
    }

    /// Conquests 50b5e0–50b94b checks the advance flag on either partner.
    pub(in crate::sim) fn either_knows(&self, a: usize, b: usize, tech: Tech) -> bool {
        self.has_tech(a, tech) || self.has_tech(b, tech)
    }

    pub(in crate::sim) fn can_promise(&self, giver: usize, receiver: usize, tech: Tech) -> bool {
        self.agreements_possible(giver, receiver) && self.either_knows(giver, receiver, tech)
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
            && self.can_promise(giver, receiver, Tech::PRINTING_PRESS)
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
        let trades = terms.gold > 0
            || terms.gold_per_turn > 0
            || terms.technologies().next().is_some()
            || terms.maps().next().is_some()
            || !terms.cities().is_empty()
            || !terms.resources().is_empty()
            || !terms.contacts().is_empty()
            || !terms.workers().is_empty();
        if trades && self.diplomacy.embargoed(giver, receiver) {
            return false;
        }
        // Either map needs the advance that trades maps (`0x50b8c5`).
        if terms.maps().next().is_some() && !self.either_knows(giver, receiver, Tech::NAVIGATION) {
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
    pub(super) fn execute_relational_terms(&mut self, receiver: usize, terms: &Concessions) {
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

    /// Conquests 43a130. The price falls when other known nations can also
    /// make the introduction. Divide once, after the technology premium.
    fn contact_worth(&self, receiver: usize, target: usize) -> i64 {
        let cities = self.cities_owned_by(target).count() as i64;
        let lead = self.players[target]
            .known
            .len()
            .saturating_sub(self.players[receiver].known.len());
        let sources = (0..self.players.len())
            .filter(|&other| {
                other != BARBARIANS
                    && other != receiver
                    && other != target
                    && self.player_alive(other)
                    && self.contacted_pact(receiver, other).is_some()
                    && self.contacted_pact(other, target).is_some()
            })
            .count();
        20 * (2 + cities + lead as i64) / sources.max(1) as i64
    }

    fn worker_hardship(&self, owner: usize) -> bool {
        use crate::sim::{Tech, TradeShare, research::MIN_RESEARCH_TURNS};
        let player = &self.players[owner];
        if self.diplomacy.net_deal_income(owner) >= 0
            || player.researching == Tech::FUTURE
            || player.rates[TradeShare::Tax] <= player.rates[TradeShare::Science]
        {
            return false;
        }
        let Some(free) = self.free_unit_support(owner, player.government) else {
            return false;
        };
        let supported = self
            .units
            .iter()
            .filter(|u| u.owner == owner && u.uses_support())
            .count() as i64;
        if supported < free {
            return false;
        }
        let science = self
            .cities_owned_by(owner)
            .map(|city| self.city_forecast(city).gross_science)
            .sum::<i32>();
        self.target_cost(owner, player.researching)
            > MIN_RESEARCH_TURNS * self.with_age_of_science(owner, science)
    }

    // 0x43ab20–ac22. Each party values the Worker's nationality separately.
    fn worker_worth(&self, unit_id: UnitId, buyer: usize) -> i64 {
        self.unit_by_id(unit_id).map_or(0, |unit| {
            let cost = i64::from(unit.kind.stats().cost);
            let side = |owner| {
                if owner != unit.nationality {
                    3 * cost / 2
                } else if self.worker_hardship(owner) {
                    2 * cost / 3
                } else {
                    cost
                }
            };
            let multiplier = if self.is_human_controlled(unit.owner) {
                1
            } else {
                4
            };
            multiplier * (side(unit.owner) + side(buyer))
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
            values.push(-clause_policy().passage_cost);
        }
        if receive.passage() {
            // Between friends, an exchange of passage pays for itself.
            let friends = give.passage()
                && i64::from(self.diplomatic_love(owner, other))
                    >= clause_policy().passage_friend_love;
            values.push(if friends {
                clause_policy().passage_cost
            } else {
                clause_policy().passage_value
            });
        }
        if give.protection() && receive.protection() {
            let love = i64::from(self.diplomatic_love(owner, other));
            if hostile || love <= 0 {
                return None;
            }
            values.push(
                clause_policy().protection_love_weight
                    * (love - clause_policy().protection_break_even_love),
            );
        }
        for &target in give.alliances() {
            // The trust the AI used to ask of the former alliance pact: no
            // recent breach, enough love, and no ally among its enemies.
            if hostile
                || self.relationship_caution(owner, other)
                || self.diplomatic_love(owner, other) < clause_policy().alliance_trust_love
                || self
                    .diplomatic_intel(owner, other)
                    .allied_with_enemy
                    .is_some()
            {
                return None;
            }
            values.push(if self.at_war(owner, target) {
                clause_policy().ally_gained_value
            } else if self.diplomatic_love(owner, target) < 0
                && self.diplomatic_love(owner, other) > 0
            {
                -clause_policy().willing_war_cost
            } else {
                -clause_policy().war_cost
            });
        }
        for &target in give.embargoes() {
            // Cutting trade with someone it is fighting costs nothing.
            values.push(if self.at_war(owner, target) {
                0
            } else {
                -(clause_policy().embargo_base_cost
                    + clause_policy().embargo_route_cost * self.trade_routes_between(owner, target))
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
            values.extend(
                give.contacts()
                    .iter()
                    .map(|&target| -self.contact_worth(other, target)),
            );
        }
        values.extend(
            receive
                .contacts()
                .iter()
                .map(|&target| self.contact_worth(owner, target)),
        );
        values.extend(
            give.workers()
                .iter()
                .map(|&id| -self.worker_worth(id, other)),
        );
        values.extend(
            receive
                .workers()
                .iter()
                .map(|&id| self.worker_worth(id, owner)),
        );
        Some(values)
    }

    /// A computer player puts the first of these it would sign on the table:
    /// an embargo of an enemy, Mutual Protection, then Right of Passage.
    pub(in crate::sim) fn advance_clause_negotiation(
        &mut self,
        owner: usize,
        other: usize,
    ) -> bool {
        let memory = self
            .ai
            .memory
            .diplomatic_memory
            .entry((owner, other))
            .or_insert_with(|| DiplomaticMemory::for_pair(owner, other));
        if memory.asked_clause_after > self.turn {
            return false;
        }
        let key = Self::relation_key(owner, other);
        let (mine, theirs) = (usize::from(owner == key.1), usize::from(owner != key.1));
        let clause = |mine_terms: Concessions, their_terms: Concessions| {
            let mut offer = TreatyOffer::default();
            offer.terms[mine] = mine_terms;
            offer.terms[theirs] = their_terms;
            offer
        };
        let none = Concessions::default();
        let enemies: Vec<usize> = (0..self.players.len())
            .filter(|&target| target != owner && target != other && target != BARBARIANS)
            .filter(|&target| self.player_alive(target) && self.at_war(owner, target))
            .filter(|&target| self.contacted_pact(owner, target).is_some())
            .collect();
        // An ally first, paying what their going to war is worth to them.
        let mut candidates: Vec<TreatyOffer> = enemies
            .iter()
            .filter_map(|&target| {
                let price = if self.at_war(other, target) {
                    0
                } else {
                    clause_policy().willing_war_cost
                };
                let gold = i32::try_from(price).ok()?;
                (gold <= self.players[owner].gold).then(|| {
                    let ally = none.add_alliance(target);
                    let pay = Concessions {
                        gold,
                        ..ally.clone()
                    };
                    clause(pay, ally)
                })
            })
            .collect();
        let embargoes = self.treaty_embargo_targets(other, owner);
        candidates.extend(
            embargoes
                .into_iter()
                .filter(|&target| self.at_war(owner, target))
                .filter_map(|target| {
                    let price = if self.at_war(other, target) {
                        0
                    } else {
                        clause_policy().embargo_base_cost
                            + clause_policy().embargo_route_cost
                                * self.trade_routes_between(other, target)
                    };
                    let gold = i32::try_from(price).ok()?;
                    (gold <= self.players[owner].gold).then(|| {
                        let pay = Concessions {
                            gold,
                            ..Concessions::default()
                        };
                        clause(pay, none.add_embargo(target))
                    })
                }),
        );
        candidates.push(clause(none.set_protection(true), none.set_protection(true)));
        candidates.push(clause(none.set_passage(true), none.set_passage(true)));
        let Some(offer) = candidates
            .into_iter()
            .find(|offer| self.accepted_gifts(key.0, key.1, offer).is_some())
        else {
            return false;
        };
        if let Some(memory) = self.ai.memory.diplomatic_memory.get_mut(&(owner, other)) {
            memory.asked_clause_after = self.turn.saturating_add(clause_policy().ask_turns);
        }
        self.send_ai_negotiated_offer(owner, other, &offer, "treaty_clause");
        true
    }

    /// Signing a Military Alliance takes whoever is not yet fighting its
    /// targets into the war.
    pub(super) fn join_wars(&mut self, a: usize, b: usize, targets: &[usize]) {
        for &target in targets {
            for (joiner, partner) in [(a, b), (b, a)] {
                if self.at_war(joiner, target) {
                    continue;
                }
                self.record_provocation(joiner, target);
                while !self.at_war(joiner, target) {
                    if !self.cancel_pact_inner(joiner, target, true) {
                        break;
                    }
                }
                if self.is_viewer(joiner) || self.is_viewer(partner) || self.is_viewer(target) {
                    self.add_event(format!(
                        "{} joins {} in war against {}.",
                        self.players[joiner].name,
                        self.players[partner].name,
                        self.players[target].name
                    ));
                    if self.is_viewer(joiner) {
                        self.in_script_words(
                            "MILITARYALLIANCEOURWAR",
                            &[
                                ("$CIVNAME0", self.civilization_name(partner)),
                                ("$CIVNAME1", self.civilization_name(target)),
                            ],
                        );
                    } else if self.is_viewer(target) {
                        self.in_script_words(
                            "MILITARYALLIANCEWARONUS",
                            &[
                                ("$CIVNAME0", self.civilization_name(joiner)),
                                ("$CIVNAME1", self.civilization_name(partner)),
                            ],
                        );
                    }
                }
            }
        }
    }

    /// A nation that is attacked calls on its protectors, who declare war on
    /// the aggressor unless they are bound to it too.
    pub(super) fn invoke_mutual_protection(&mut self, aggressor: usize, victim: usize) {
        for protector in self.diplomacy.protectors_of(victim) {
            if protector == aggressor
                || !self.player_alive(protector)
                || self.allied(protector, aggressor)
                || self.diplomacy.protection_between(protector, aggressor)
                || self.diplomacy.same_vassal_group(protector, aggressor)
                || self.contacted_pact(protector, aggressor).is_none()
                || self.pact(protector, aggressor) == Pact::War
            {
                continue;
            }
            self.record_provocation(protector, aggressor);
            if self.cancel_pact_inner(protector, aggressor, true) {
                self.remember_relationship(victim, protector, "ally_supported");
                if self.is_viewer(protector) || self.is_viewer(victim) || self.is_viewer(aggressor)
                {
                    self.add_event(format!(
                        "{} honours its protection pact with {} and declares war on {}.",
                        self.players[protector].name,
                        self.players[victim].name,
                        self.players[aggressor].name
                    ));
                    if self.is_viewer(protector) {
                        self.in_script_words(
                            "MUTUALPROTECTIONOURWAR",
                            &[
                                ("$CIVNAME0", self.civilization_name(aggressor)),
                                ("$CIVNAME1", self.civilization_name(victim)),
                            ],
                        );
                    } else if self.is_viewer(aggressor) {
                        self.in_script_words(
                            "MUTUALPROTECTIONWARONUS",
                            &[
                                ("$CIVNAME0", self.civilization_name(victim)),
                                ("$CIVNAME1", self.civilization_name(protector)),
                            ],
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
