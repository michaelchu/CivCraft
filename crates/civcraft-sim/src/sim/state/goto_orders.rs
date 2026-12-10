//! Persisted movement orders: the tile a unit has been told to travel to.
//!
//! Orders are keyed by persistent unit ID. [`GotoOrders::cancel`] is the only way
//! an order ends, so callers state intent instead of editing a map.
use crate::sim::UnitId;
use std::collections::BTreeMap;

use crate::sim::Simulation;

type Tile = (i32, i32);

#[derive(Clone, Debug, Default)]
pub(in crate::sim) struct GotoOrders {
    destinations: BTreeMap<UnitId, Tile>,
}

impl GotoOrders {
    pub(in crate::sim) fn restore(destinations: BTreeMap<UnitId, Tile>) -> Self {
        Self { destinations }
    }

    /// The saved representation: unit ID to destination.
    pub(in crate::sim) fn as_map(&self) -> &BTreeMap<UnitId, Tile> {
        &self.destinations
    }

    pub(in crate::sim) fn get(&self, unit: UnitId) -> Option<Tile> {
        self.destinations.get(&unit).copied()
    }

    pub(in crate::sim) fn has(&self, unit: UnitId) -> bool {
        self.destinations.contains_key(&unit)
    }

    /// Orders a unit to a tile, returning the destination it replaced.
    pub(in crate::sim) fn set(&mut self, unit: UnitId, destination: Tile) -> Option<Tile> {
        self.destinations.insert(unit, destination)
    }

    /// Ends a unit's order, returning the destination it had.
    pub(in crate::sim) fn cancel(&mut self, unit: UnitId) -> Option<Tile> {
        self.destinations.remove(&unit)
    }

    pub(in crate::sim) fn cancel_all(&mut self) {
        self.destinations.clear();
    }

    #[cfg(test)]
    pub(in crate::sim) fn is_empty(&self) -> bool {
        self.destinations.is_empty()
    }

    /// Every order as `(unit, destination)`, in unit ID order.
    pub(in crate::sim) fn iter(&self) -> impl Iterator<Item = (UnitId, Tile)> + '_ {
        self.destinations.iter().map(|(&unit, &tile)| (unit, tile))
    }
}

/// Rule operations on a unit's goto order. Computer players go through these
/// instead of editing `goto_orders` (the step 5 boundary in
/// `docs/SIM_SPLIT_PLAN.md`).
impl Simulation {
    /// Orders a unit to travel to `destination`, replacing any earlier order.
    pub(in crate::sim) fn set_goto_order(&mut self, unit: UnitId, destination: Tile) {
        self.goto_orders.set(unit, destination);
    }

    /// Ends a unit's goto order, if it has one.
    pub(in crate::sim) fn cancel_goto_order(&mut self, unit: UnitId) {
        self.goto_orders.cancel(unit);
    }
}
