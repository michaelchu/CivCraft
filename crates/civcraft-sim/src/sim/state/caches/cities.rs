//! Derived city facts shared by corruption and cultural conversion. The
//! collection stamp also covers direct edits, transfers and reordered cities.
use super::QueryCaches;
use crate::rules::Building;
use crate::sim::{CityId, MapWrap, Simulation};
use std::sync::{Arc, OnceLock};

#[derive(Default)]
pub(in crate::sim) struct OwnerCities {
    pub(in crate::sim) indices: Vec<usize>,
    pub(in crate::sim) capital: Option<usize>,
    pub(in crate::sim) centers: Vec<usize>,
    pub(in crate::sim) history: i64,
    /// Sorted only for nations whose corruption is actually queried.
    pub(in crate::sim) ranks: OnceLock<Vec<(i32, CityId)>>,
}

#[derive(Clone)]
pub(super) struct CityIndex {
    stamp: u64,
    geometry: MapWrap,
    owners: Arc<[OwnerCities]>,
}

impl QueryCaches {
    /// A single query between city writes costs less as a direct scan. Only
    /// build ranks if another query can reuse the same city collection.
    pub(in crate::sim) fn repeated_loss_query(&self, stamp: u64) -> bool {
        self.last_loss_query.replace(Some(stamp)) == Some(stamp)
    }

    pub(in crate::sim) fn city_summaries(&self, game: &Simulation) -> Arc<[OwnerCities]> {
        let stamp = game.cities.stamp();
        let mut cache = self.cities.borrow_mut();
        if let Some(index) = cache.as_ref()
            && index.stamp == stamp
            && index.geometry == game.map_wrap
            && index.owners.len() == game.players.len()
        {
            return Arc::clone(&index.owners);
        }
        let mut owners: Vec<_> = (0..game.players.len())
            .map(|_| OwnerCities::default())
            .collect();
        for (index, city) in game.cities.iter().enumerate() {
            let owner = &mut owners[city.owner];
            owner.indices.push(index);
            owner.history = owner.history.saturating_add(i64::from(city.history));
            if owner.capital.is_none() && city.has_building(Building::PALACE) {
                owner.capital = Some(index);
            }
            if city.has_building(Building::FORBIDDEN_PALACE)
                || city.has_building(Building::SECRET_POLICE_HQ)
            {
                owner.centers.push(index);
            }
        }
        let owners = Arc::from(owners);
        *cache = Some(CityIndex {
            stamp,
            geometry: game.map_wrap,
            owners: Arc::clone(&owners),
        });
        owners
    }
}
