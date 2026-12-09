//! Persisted movement orders: the tile a unit has been told to travel to.
//!
//! Orders are keyed by persistent unit ID. [`GotoOrders::cancel`] is the only way
//! an order ends, so callers state intent instead of editing a map.
use std::collections::BTreeMap;

type Tile = (i32, i32);

#[derive(Clone, Debug, Default)]
pub(super) struct GotoOrders {
    destinations: BTreeMap<u32, Tile>,
}

impl GotoOrders {
    pub(super) fn restore(destinations: BTreeMap<u32, Tile>) -> Self {
        Self { destinations }
    }

    /// The saved representation: unit ID to destination.
    pub(super) fn as_map(&self) -> &BTreeMap<u32, Tile> {
        &self.destinations
    }

    pub(super) fn get(&self, unit: u32) -> Option<Tile> {
        self.destinations.get(&unit).copied()
    }

    pub(super) fn has(&self, unit: u32) -> bool {
        self.destinations.contains_key(&unit)
    }

    /// Orders a unit to a tile, returning the destination it replaced.
    pub(super) fn set(&mut self, unit: u32, destination: Tile) -> Option<Tile> {
        self.destinations.insert(unit, destination)
    }

    /// Ends a unit's order, returning the destination it had.
    pub(super) fn cancel(&mut self, unit: u32) -> Option<Tile> {
        self.destinations.remove(&unit)
    }

    pub(super) fn cancel_all(&mut self) {
        self.destinations.clear();
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.destinations.is_empty()
    }

    /// Every order as `(unit, destination)`, in unit ID order.
    pub(super) fn iter(&self) -> impl Iterator<Item = (u32, Tile)> + '_ {
        self.destinations.iter().map(|(&unit, &tile)| (unit, tile))
    }
}
