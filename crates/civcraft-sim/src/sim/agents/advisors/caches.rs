//! Advisor-pass state and its deliberately longer-lived reinforcement routes.

use super::advisor_threats::ThreatCaches;
use crate::sim::{City, Simulation, Unit, list_order::ListOrder};
use crate::world::topology::MapWrap;
use std::cell::{Cell, RefCell};

mod memos;
mod spatial;

#[derive(Clone, Default)]
pub(in crate::sim) struct AdvisorCaches {
    active: Cell<bool>,
    memos_only: Cell<bool>,
    spatial: RefCell<spatial::SpatialSnapshot>,
    memos: memos::AdvisorMemos,
    threats: ThreatCaches,
}

impl AdvisorCaches {
    pub(in crate::sim) fn active(&self) -> bool {
        self.active.get()
    }

    pub(in crate::sim) fn memos_active(&self) -> bool {
        self.active.get() || self.memos_only.get()
    }

    pub(in crate::sim) fn begin_memos(&self) -> bool {
        if self.memos_active() {
            false
        } else {
            self.memos_only.set(true);
            true
        }
    }

    pub(in crate::sim) fn finish_memos(&self) {
        self.memos_only.set(false);
        self.memos.clear();
    }

    pub(in crate::sim) fn clear_memos(&self) {
        self.memos.clear();
    }

    pub(super) fn begin(
        &self,
        units: &[Unit],
        cities: &[City],
        topology: MapWrap,
        order: &ListOrder,
    ) {
        self.threats.begin();
        *self.spatial.borrow_mut() = spatial::SpatialSnapshot::new(units, cities, topology, order);
        self.active.set(true);
    }

    fn discard_advisor_data(&self) {
        self.active.set(false);
        *self.spatial.borrow_mut() = Default::default();
        self.memos.clear();
    }

    pub(super) fn finish(&self) {
        self.discard_advisor_data();
        self.threats.clear();
    }

    pub(super) fn share_threat_routes(&self) -> bool {
        self.threats.share_routes()
    }

    pub(super) fn stop_sharing_threat_routes(&self) {
        self.threats.stop_sharing_routes();
    }

    pub(in crate::sim) fn memos(&self) -> &memos::AdvisorMemos {
        &self.memos
    }

    pub(super) fn threats(&self) -> &ThreatCaches {
        &self.threats
    }

    pub(in crate::sim) fn any_unit_at(
        &self,
        tile: usize,
        units: &[Unit],
        predicate: impl Fn(&Unit) -> bool,
    ) -> bool {
        self.spatial.borrow().any_unit_at(tile, units, predicate)
    }

    pub(in crate::sim) fn city_index_at(&self, tile: usize) -> Option<usize> {
        self.spatial.borrow().city_index_at(tile)
    }

    pub(in crate::sim) fn ordered_tile_units<'a>(
        &self,
        tile: usize,
        revision: u64,
        units: &'a [Unit],
    ) -> Option<Vec<&'a Unit>> {
        self.spatial
            .borrow()
            .ordered_tile_units(tile, revision, units)
    }

    pub(in crate::sim) fn ordered_owner_units<'a>(
        &self,
        owner: usize,
        revision: u64,
        units: &'a [Unit],
    ) -> Option<Vec<&'a Unit>> {
        self.spatial
            .borrow()
            .ordered_owner_units(owner, revision, units)
    }
}

impl Simulation {
    pub(in crate::sim) fn begin_ai_advisor_cache(&self) {
        self.ai
            .advisor_cache
            .begin(&self.units, &self.cities, self.map_wrap, &self.list_order);
        self.ai
            .advisor_cache
            .threats()
            .sync_shared_routes(|| self.danger_route_signature());
    }

    pub(in crate::sim) fn end_ai_advisor_cache(&self) {
        self.ai.advisor_cache.finish();
    }

    /// Let previews cloned during one owner's city processing share route maps.
    pub(in crate::sim) fn share_ai_threat_routes(&self) -> bool {
        self.ai.advisor_cache.share_threat_routes()
    }

    pub(in crate::sim) fn stop_sharing_ai_threat_routes(&self) {
        self.ai.advisor_cache.stop_sharing_threat_routes();
    }
}

#[cfg(test)]
mod tests;
