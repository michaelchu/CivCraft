//! Per-city history keyed by persistent city ID: who founded each city and how
//! long it has celebrated. Both die with the city, so removal goes through one
//! [`CityRecords::forget`] instead of paired removals at every call site.
use crate::sim::CityId;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub(in crate::sim) struct CityRecords {
    /// The civilization that founded the city, for recapture and incitement rules.
    founders: BTreeMap<CityId, usize>,
    /// Consecutive turns of We Love the King Day. Absent means not celebrating.
    rapture: BTreeMap<CityId, i32>,
}

/// What [`CityRecords`] contributes to a campaign save.
pub(in crate::sim) struct CityRecordsSnapshot<'a> {
    pub(in crate::sim) founders: &'a BTreeMap<CityId, usize>,
    pub(in crate::sim) rapture: &'a BTreeMap<CityId, i32>,
}

impl CityRecords {
    pub(in crate::sim) fn restore(
        founders: BTreeMap<CityId, usize>,
        rapture: BTreeMap<CityId, i32>,
    ) -> Self {
        Self { founders, rapture }
    }

    /// Borrowed view of everything the campaign save keeps. The save schema
    /// stores the two maps in separate places, so it takes them from here
    /// one by one; this is the only way the maps leave the owner.
    pub(in crate::sim) fn snapshot(&self) -> CityRecordsSnapshot<'_> {
        CityRecordsSnapshot {
            founders: &self.founders,
            rapture: &self.rapture,
        }
    }

    /// Whether a loaded founder map is usable: every city ID was issued
    /// (`1..next_city`) and every founder is a player slot below `players`.
    pub(in crate::sim) fn valid_founders(&self, next_city: CityId, players: usize) -> bool {
        self.founders
            .iter()
            .all(|(&city, &owner)| city != CityId::new(0) && city < next_city && owner < players)
    }

    /// Whether loaded celebration history is usable: counters are not negative
    /// and each belongs to a city that `exists`.
    pub(in crate::sim) fn valid_rapture(&self, mut exists: impl FnMut(CityId) -> bool) -> bool {
        self.rapture
            .iter()
            .all(|(&city, &turns)| turns >= 0 && exists(city))
    }

    pub(in crate::sim) fn founder(&self, city: CityId) -> Option<usize> {
        self.founders.get(&city).copied()
    }

    pub(in crate::sim) fn record_founder(&mut self, city: CityId, owner: usize) {
        self.founders.insert(city, owner);
    }

    /// Consecutive celebrating turns, zero when the city is not celebrating.
    pub(in crate::sim) fn rapture_turns(&self, city: CityId) -> i32 {
        self.rapture.get(&city).copied().unwrap_or(0)
    }

    pub(in crate::sim) fn is_celebrating(&self, city: CityId) -> bool {
        self.rapture.contains_key(&city)
    }

    /// Counts one more celebrating turn and returns the new total.
    pub(in crate::sim) fn extend_rapture(&mut self, city: CityId) -> i32 {
        let turns = self.rapture.entry(city).or_default();
        *turns = turns.wrapping_add(1);
        *turns
    }

    /// Ends a celebration, returning whether one was running.
    pub(in crate::sim) fn end_rapture(&mut self, city: CityId) -> bool {
        self.rapture.remove(&city).is_some()
    }

    #[cfg(test)]
    pub(in crate::sim) fn clear_rapture(&mut self) {
        self.rapture.clear();
    }

    /// Keeps celebration history only for cities that `exists` accepts.
    pub(in crate::sim) fn retain_rapture(&mut self, mut exists: impl FnMut(CityId) -> bool) {
        self.rapture.retain(|&id, _| exists(id));
    }

    #[cfg(test)]
    pub(in crate::sim) fn set_rapture(&mut self, city: CityId, turns: i32) {
        self.rapture.insert(city, turns);
    }

    /// Drops everything recorded for a city that no longer exists.
    pub(in crate::sim) fn forget(&mut self, city: CityId) {
        self.founders.remove(&city);
        self.rapture.remove(&city);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(founders: &[(CityId, usize)], rapture: &[(CityId, i32)]) -> CityRecords {
        CityRecords::restore(
            founders.iter().copied().collect(),
            rapture.iter().copied().collect(),
        )
    }

    #[test]
    fn founders_must_name_an_issued_city_and_a_player_slot() {
        assert!(
            records(&[(CityId::new(1), 0), (CityId::new(4), 2)], &[])
                .valid_founders(CityId::new(5), 3)
        );
        assert!(
            !records(&[(CityId::new(0), 0)], &[]).valid_founders(CityId::new(5), 3),
            "city 0 is never issued"
        );
        assert!(
            !records(&[(CityId::new(5), 0)], &[]).valid_founders(CityId::new(5), 3),
            "not issued yet"
        );
        assert!(
            !records(&[(CityId::new(2), 3)], &[]).valid_founders(CityId::new(5), 3),
            "no such player slot"
        );
    }

    #[test]
    fn celebration_history_needs_a_living_city_and_a_count_from_zero() {
        let live = |id| id == CityId::new(7);
        assert!(records(&[], &[(CityId::new(7), 0), (CityId::new(7), 12)]).valid_rapture(live));
        assert!(!records(&[], &[(CityId::new(7), -1)]).valid_rapture(live));
        assert!(!records(&[], &[(CityId::new(8), 3)]).valid_rapture(live));
    }

    #[test]
    fn snapshot_exposes_both_maps_unchanged() {
        let records = records(&[(CityId::new(1), 2)], &[(CityId::new(1), 3)]);
        let snapshot = records.snapshot();
        assert_eq!(snapshot.founders.get(&CityId::new(1)), Some(&2));
        assert_eq!(snapshot.rapture.get(&CityId::new(1)), Some(&3));
    }
}
