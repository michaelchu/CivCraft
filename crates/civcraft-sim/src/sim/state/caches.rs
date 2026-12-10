//! Reconstructible query caches, excluded from campaign persistence.
//!
//! Storage and invalidation belong to the cache owners. Callers supply current
//! identities, knowledge or complete movement descriptors instead of mutating maps.
//! Durable fog-of-war memory and scheduled AI decisions are not query caches.

use crate::sim::state::entity_ids::{CityId, UnitId};
use crate::sim::{City, Unit, pf_actions::MovementCache, research::ResearchCache};
mod entities;

#[derive(Clone, Default)]
pub(in crate::sim) struct QueryCaches {
    entities: entities::EntityIndexes,
    research: ResearchCache,
    movement: MovementCache,
}

impl QueryCaches {
    pub(in crate::sim) fn unit_index(&self, units: &[Unit], id: UnitId) -> Option<usize> {
        self.entities.unit_index(units, id)
    }
    pub(in crate::sim) fn city_index(&self, cities: &[City], id: CityId) -> Option<usize> {
        self.entities.city_index(cities, id)
    }
    pub(in crate::sim) fn research(&self) -> &ResearchCache {
        &self.research
    }
    pub(in crate::sim) fn movement(&self) -> &MovementCache {
        &self.movement
    }

    /// Discard derived data after restoration; authoritative state is untouched.
    pub(in crate::sim) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests;
