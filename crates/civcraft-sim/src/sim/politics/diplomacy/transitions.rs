//! Shared expansion of a diplomatic transition across master/vassal groups.
use super::{Pact, Simulation};

#[derive(Clone, Copy)]
pub(super) struct PactChange {
    pub(super) first: usize,
    pub(super) second: usize,
    pub(super) pact: Pact,
}
pub(super) type PactChanges = Vec<PactChange>;

impl Simulation {
    pub(super) fn diplomatic_group(&self, owner: usize) -> Vec<usize> {
        let master = self.vassal_master(owner).unwrap_or(owner);
        std::iter::once(master)
            .chain(
                self.diplomacy
                    .vassalage
                    .agreements
                    .iter()
                    .filter_map(|(&vassal, a)| {
                        (a.master == master && self.player_alive(vassal)).then_some(vassal)
                    }),
            )
            .collect()
    }

    pub(in crate::sim) fn pact_transition_allowed(&self, actor: usize, other: usize) -> bool {
        actor != other
            && actor < self.players.len()
            && other < self.players.len()
            && self.vassal_master(actor).is_none()
            && !self.diplomacy.same_vassal_group(actor, other)
    }

    pub(super) fn plan_group_pact(&self, a: usize, b: usize, pact: Pact) -> PactChanges {
        let mut changes = Vec::new();
        for first in self.diplomatic_group(a) {
            for second in self.diplomatic_group(b) {
                if first != second && self.contacted_pact(first, second) != Some(pact) {
                    let (first, second) = Self::relation_key(first, second);
                    changes.push(PactChange {
                        first,
                        second,
                        pact,
                    });
                }
            }
        }
        changes.sort_by_key(|c| (c.first, c.second));
        changes.dedup_by_key(|c| (c.first, c.second));
        changes
    }

    pub(super) fn commit_pact_changes(&mut self, changes: PactChanges) {
        if changes.is_empty() {
            return;
        }
        // Every final pact is computed before mutation. A raw write
        // cannot recursively propagate.
        for change in &changes {
            self.set_pact_state(change.first, change.second, change.pact);
        }
        self.refresh_visibility();
    }
}
