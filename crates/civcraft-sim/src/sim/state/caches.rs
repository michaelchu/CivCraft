//! Reconstructible entity indexes, excluded from campaign persistence.
//!
//! Callers supply current identities instead of mutating maps. The other query
//! caches live with their owners: the research memos in `science/research`
//! (held by `Simulation::research_cache`) and the movement tables, which are
//! process-wide statics behind `pf_actions::MovementCache`. Durable
//! fog-of-war memory and scheduled AI decisions are not query caches.

use crate::sim::state::entity_ids::{CityId, UnitId};
use crate::sim::{City, Unit};
mod cities;
mod entities;

#[derive(Clone, Default)]
pub(in crate::sim) struct QueryCaches {
    entities: entities::EntityIndexes,
    last_loss_query: std::cell::Cell<Option<u64>>,
    cities: std::cell::RefCell<Option<cities::CityIndex>>,
}

impl QueryCaches {
    pub(in crate::sim) fn unit_index(&self, units: &[Unit], id: UnitId) -> Option<usize> {
        self.entities.unit_index(units, id)
    }
    pub(in crate::sim) fn city_index(&self, cities: &[City], id: CityId) -> Option<usize> {
        self.entities.city_index(cities, id)
    }

    /// Discard derived data after restoration; authoritative state is untouched.
    pub(in crate::sim) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests;
