//! Per-city history keyed by persistent city ID: who founded each city and how
//! long it has celebrated. Both die with the city, so removal goes through one
//! [`CityRecords::forget`] instead of paired removals at every call site.
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub(super) struct CityRecords {
    /// The civilization that founded the city, for recapture and incitement rules.
    founders: BTreeMap<u32, usize>,
    /// Consecutive turns of We Love the King Day. Absent means not celebrating.
    rapture: BTreeMap<u32, i32>,
}

impl CityRecords {
    pub(super) fn restore(founders: BTreeMap<u32, usize>, rapture: BTreeMap<u32, i32>) -> Self {
        Self { founders, rapture }
    }

    pub(super) fn founders(&self) -> &BTreeMap<u32, usize> {
        &self.founders
    }

    pub(super) fn rapture(&self) -> &BTreeMap<u32, i32> {
        &self.rapture
    }

    pub(super) fn founder(&self, city: u32) -> Option<usize> {
        self.founders.get(&city).copied()
    }

    pub(super) fn record_founder(&mut self, city: u32, owner: usize) {
        self.founders.insert(city, owner);
    }

    /// Consecutive celebrating turns, zero when the city is not celebrating.
    pub(super) fn rapture_turns(&self, city: u32) -> i32 {
        self.rapture.get(&city).copied().unwrap_or(0)
    }

    pub(super) fn is_celebrating(&self, city: u32) -> bool {
        self.rapture.contains_key(&city)
    }

    /// Counts one more celebrating turn and returns the new total.
    pub(super) fn extend_rapture(&mut self, city: u32) -> i32 {
        let turns = self.rapture.entry(city).or_default();
        *turns = turns.wrapping_add(1);
        *turns
    }

    /// Ends a celebration, returning whether one was running.
    pub(super) fn end_rapture(&mut self, city: u32) -> bool {
        self.rapture.remove(&city).is_some()
    }

    #[cfg(test)]
    pub(super) fn clear_rapture(&mut self) {
        self.rapture.clear();
    }

    /// Keeps celebration history only for cities that `exists` accepts.
    pub(super) fn retain_rapture(&mut self, mut exists: impl FnMut(u32) -> bool) {
        self.rapture.retain(|&id, _| exists(id));
    }

    #[cfg(test)]
    pub(super) fn set_rapture(&mut self, city: u32, turns: i32) {
        self.rapture.insert(city, turns);
    }

    /// Drops everything recorded for a city that no longer exists.
    pub(super) fn forget(&mut self, city: u32) {
        self.founders.remove(&city);
        self.rapture.remove(&city);
    }
}
