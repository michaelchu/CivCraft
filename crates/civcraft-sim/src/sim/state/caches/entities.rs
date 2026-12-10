//! Index positions are hints: validate their persistent IDs on every lookup.
use crate::sim::state::entity_ids::{CityId, UnitId};
use crate::sim::{City, Unit};
use std::hash::Hash;
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone, Default)]
pub(super) struct EntityIndexes {
    units: IdIndex<UnitId>,
    cities: IdIndex<CityId>,
}

#[derive(Clone)]
struct IdIndex<Id>(RefCell<HashMap<Id, usize>>);

impl<Id> Default for IdIndex<Id> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<Id: Copy + Eq + Hash> IdIndex<Id> {
    fn lookup<T>(&self, rows: &[T], id: Id, row_id: impl Fn(&T) -> Id) -> Option<usize> {
        if let Some(index) = self.0.borrow().get(&id).copied()
            && rows.get(index).is_some_and(|row| row_id(row) == id)
        {
            return Some(index);
        }
        let index = rows.iter().position(|row| row_id(row) == id);
        let mut cache = self.0.borrow_mut();
        if let Some(index) = index {
            cache.insert(id, index);
        } else {
            cache.remove(&id);
        }
        index
    }
}

impl EntityIndexes {
    pub(super) fn unit_index(&self, units: &[Unit], id: UnitId) -> Option<usize> {
        self.units.lookup(units, id, |unit| unit.id)
    }
    pub(super) fn city_index(&self, cities: &[City], id: CityId) -> Option<usize> {
        self.cities.lookup(cities, id, |city| city.id)
    }
}
