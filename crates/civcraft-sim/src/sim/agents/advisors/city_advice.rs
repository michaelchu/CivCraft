//! The AI's slow-changing per-city advice, keyed by city id.
//!
//! Freeciv persists each city's building and founder wants, and their next
//! evaluation turns, so loading a campaign neither causes a CPU spike nor
//! changes AI cadence. CivCraft keeps the same memo here, on the AI side,
//! instead of on the `City` record. The save still writes it in the city
//! record's slots, through the save-layer twin `SavedCityAdvice` in
//! `io/save/city_record.rs`, so the save layout is unchanged.

use crate::sim::CityId;
use crate::sim::{Production, Simulation, Tech};
use std::collections::BTreeMap;

/// One city's stable advisor results. The default is a city that has never
/// been advised: nothing cached and every review due at once.
///
/// The save writes it as `SavedCityAdvice` (`io/save/city_record.rs`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::sim) struct CityAdvisorMemo {
    pub(in crate::sim) building_choice: Option<(Production, f64)>,
    pub(in crate::sim) building_next: i32,
    pub(in crate::sim) settlement_choice: Option<(Production, f64)>,
    pub(in crate::sim) settlement_next: i32,
    /// Freeciv-style cached domestic building technology feedback.
    pub(in crate::sim) domestic_tech_wants: Option<Vec<(Tech, i32)>>,
    /// The owner's rates the domestic wants were computed at.
    pub(in crate::sim) domestic_tech_rates: [i32; 3],
    pub(in crate::sim) domestic_tech_next: i32,
}

/// The memo of a city the advisors have not looked at yet.
static NEVER_ADVISED: CityAdvisorMemo = CityAdvisorMemo {
    building_choice: None,
    building_next: 0,
    settlement_choice: None,
    settlement_next: 0,
    domestic_tech_wants: None,
    domestic_tech_rates: [0; 3],
    domestic_tech_next: 0,
};

/// Every city's [`CityAdvisorMemo`]. A city without an entry has the default
/// memo, which is what a newly founded city starts with.
#[derive(Clone, Default)]
pub(in crate::sim) struct CityAdvice {
    by_city: BTreeMap<CityId, CityAdvisorMemo>,
}

impl CityAdvice {
    /// The memo of city `id`, if it has ever been written.
    pub(in crate::sim) fn get(&self, id: CityId) -> Option<&CityAdvisorMemo> {
        self.by_city.get(&id)
    }

    pub(in crate::sim) fn get_mut(&mut self, id: CityId) -> Option<&mut CityAdvisorMemo> {
        self.by_city.get_mut(&id)
    }

    /// The memo of city `id`, created with the default if missing.
    pub(in crate::sim) fn entry(&mut self, id: CityId) -> &mut CityAdvisorMemo {
        self.by_city.entry(id).or_default()
    }

    /// The memo the save writes for city `id`.
    pub(in crate::sim) fn saved(&self, id: CityId) -> &CityAdvisorMemo {
        self.get(id).unwrap_or(&NEVER_ADVISED)
    }

    /// Restores a loaded memo; a default memo needs no entry.
    pub(in crate::sim) fn restore(&mut self, id: CityId, memo: CityAdvisorMemo) {
        if memo == CityAdvisorMemo::default() {
            self.by_city.remove(&id);
        } else {
            self.by_city.insert(id, memo);
        }
    }

    /// Drops the memos of cities that no longer exist. City ids are never
    /// reused, so this only bounds memory; it changes no advice.
    pub(in crate::sim) fn retain_cities(&mut self, mut exists: impl FnMut(CityId) -> bool) {
        self.by_city.retain(|&id, _| exists(id));
    }
}

impl Simulation {
    /// Forces every stable advice review of city `id` to run this turn, as
    /// Freeciv does after a city finishes production or changes owner. The
    /// cached domestic rates are kept.
    pub(in crate::sim) fn refresh_city_advice(&mut self, id: CityId) {
        let turn = self.turn;
        let memo = self.ai.memory.city_advice.entry(id);
        memo.building_choice = None;
        memo.building_next = turn;
        memo.settlement_choice = None;
        memo.settlement_next = turn;
        memo.domestic_tech_wants = None;
        memo.domestic_tech_next = turn;
    }

    /// The memo of a city that is on the map; `None` for a city that is not
    /// (a hypothetical or removed one), which never has cached advice.
    pub(in crate::sim) fn city_advice(&self, id: CityId) -> Option<&CityAdvisorMemo> {
        self.city_by_id(id)
            .map(|_| self.ai.memory.city_advice.get(id).unwrap_or(&NEVER_ADVISED))
    }

    /// Writes the memo of city `id` if it is on the map.
    pub(in crate::sim) fn update_city_advice(
        &mut self,
        id: CityId,
        update: impl FnOnce(&mut CityAdvisorMemo),
    ) {
        if self.city_index_by_id(id).is_some() {
            update(self.ai.memory.city_advice.entry(id));
        }
    }

    /// Read-only advisor cache diagnostics for deterministic scenario checks:
    /// the settlement advice's next review turn and cached choice.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn settlement_advice_cache(&self, city_id: CityId) -> (i32, Option<(Production, f64)>) {
        let memo = self.ai.memory.city_advice.saved(city_id);
        (memo.settlement_next, memo.settlement_choice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_memo_reads_as_a_never_advised_city() {
        let mut advice = CityAdvice::default();
        assert_eq!(advice.saved(CityId::new(7)), &CityAdvisorMemo::default());
        advice.entry(CityId::new(7)).building_next = 12;
        assert_eq!(
            advice.get(CityId::new(7)).map(|memo| memo.building_next),
            Some(12)
        );
        advice.restore(CityId::new(7), CityAdvisorMemo::default());
        assert!(advice.get(CityId::new(7)).is_none());
        advice.entry(CityId::new(8)).settlement_next = 3;
        advice.retain_cities(|id| id != CityId::new(8));
        assert!(advice.get(CityId::new(8)).is_none());
    }
}
