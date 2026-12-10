//! The next identifier handed out for each kind of campaign entity.

use crate::sim::state::entity_ids::{CityId, UnitId};

/// Counters for persistent identifiers. Ids are never reused, so these only
/// grow. The counters are private: every allocation goes through one of the
/// `next_*` methods so nothing recovers an identity from "counter minus one".
#[derive(Clone, Default)]
pub(in crate::sim) struct Ids {
    unit: u32,
    city: u32,
    notification: u64,
}

impl Ids {
    /// The counters of a new campaign. Id 0 is never issued.
    pub(in crate::sim) fn new() -> Self {
        Self::restore(UnitId::new(1), CityId::new(1), 1)
    }

    /// Rebuilds the counters from a save's `next_*` fields.
    pub(in crate::sim) fn restore(
        next_unit: UnitId,
        next_city: CityId,
        next_notification: u64,
    ) -> Self {
        Self {
            unit: next_unit.get(),
            city: next_city.get(),
            notification: next_notification,
        }
    }

    /// Allocates a fresh unit id.
    pub(in crate::sim) fn next_unit_id(&mut self) -> UnitId {
        let id = UnitId::new(self.unit);
        self.unit += 1;
        id
    }

    /// Allocates a home-city support order. Freeciv's `unit_change_homecity`
    /// orders supported units by a value drawn from the unit-id sequence, so
    /// rehoming consumes a unit id on purpose.
    pub(in crate::sim) fn next_home_order(&mut self) -> u32 {
        self.next_unit_id().get()
    }

    /// Allocates a fresh city id.
    pub(in crate::sim) fn next_city_id(&mut self) -> CityId {
        let id = CityId::new(self.city);
        self.city += 1;
        id
    }

    /// Allocates a fresh notification id. Id 0 is reserved, and the counter
    /// saturates instead of wrapping.
    pub(in crate::sim) fn next_notification_id(&mut self) -> u64 {
        if self.notification == 0 {
            self.notification = 1;
        }
        let id = self.notification;
        self.notification = self.notification.saturating_add(1);
        id
    }

    #[cfg(any(test, feature = "desktop"))]
    pub(in crate::sim) fn reset_notifications(&mut self) {
        self.notification = 1;
    }

    /// The id the next unit will receive; every issued unit id is below it.
    pub(in crate::sim) fn unit_bound(&self) -> UnitId {
        UnitId::new(self.unit)
    }

    /// The id the next city will receive; every issued city id is below it.
    pub(in crate::sim) fn city_bound(&self) -> CityId {
        CityId::new(self.city)
    }

    /// The id the next notification will receive.
    pub(in crate::sim) fn notification_bound(&self) -> u64 {
        self.notification
    }

    /// Test hook: pretend city ids below `bound` were issued.
    #[cfg(test)]
    pub(in crate::sim) fn reserve_city_ids_below(&mut self, bound: u32) {
        self.city = self.city.max(bound);
    }
}

#[cfg(test)]
mod tests {
    use super::{CityId, Ids, UnitId};

    #[test]
    fn allocators_hand_out_increasing_ids_from_one() {
        let mut ids = Ids::new();
        assert_eq!(ids.next_unit_id(), UnitId::new(1));
        assert_eq!(ids.next_unit_id(), UnitId::new(2));
        assert_eq!(ids.next_city_id(), CityId::new(1));
        assert_eq!(ids.next_city_id(), CityId::new(2));
        assert_eq!(ids.next_notification_id(), 1);
        assert_eq!(ids.unit_bound(), UnitId::new(3));
        assert_eq!(ids.city_bound(), CityId::new(3));
        assert_eq!(ids.notification_bound(), 2);
    }

    #[test]
    fn home_orders_share_the_unit_sequence() {
        let mut ids = Ids::new();
        assert_eq!(ids.next_unit_id(), UnitId::new(1));
        assert_eq!(ids.next_home_order(), 2);
        assert_eq!(ids.next_unit_id(), UnitId::new(3));
    }

    #[test]
    fn notification_ids_skip_zero_and_saturate() {
        let mut ids = Ids::restore(UnitId::new(1), CityId::new(1), 0);
        assert_eq!(ids.next_notification_id(), 1);
        assert_eq!(ids.notification_bound(), 2);
        let mut ids = Ids::restore(UnitId::new(1), CityId::new(1), u64::MAX);
        assert_eq!(ids.next_notification_id(), u64::MAX);
        assert_eq!(ids.next_notification_id(), u64::MAX);
    }
}
