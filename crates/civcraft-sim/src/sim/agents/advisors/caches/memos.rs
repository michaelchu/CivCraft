//! Typed memoizations shared by advisor systems; storage never escapes this owner.

use crate::sim::CityId;
use crate::sim::{
    Resource, advisors::GuardCityAssessment, ai_strategy::StrategicPriorities, pf_actions::PfAction,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

pub(in crate::sim) type ActionKey = (usize, usize, usize, bool, bool, bool);
pub(in crate::sim) type SightRevision = (u64, usize, usize);
pub(in crate::sim) type SightLayers = (Arc<[bool]>, Arc<[bool]>);
/// City, tile and what-if inputs that select one tile-yield evaluation:
/// city id, tile, center/celebration flags, granted tech and government.
pub(in crate::sim) type TileYieldKey = (CityId, i32, i32, u8, Option<usize>, usize);

/// The city and tile facts a cached tile yield was computed from.
#[derive(Clone)]
struct TileYieldEntry {
    owner: usize,
    city_xy: (i32, i32),
    size: i32,
    production: crate::sim::Production,
    buildings: Vec<crate::sim::Building>,
    tile: crate::sim::TileYieldState,
    yields: (i32, i32, i32),
    player: crate::sim::economy::ruleset::PlayerYieldState,
}

#[derive(Clone, Default)]
pub(in crate::sim) struct AdvisorMemos(RefCell<MemoData>);

#[derive(Clone, Default)]
struct MemoData {
    guard_assessments: BTreeMap<CityId, GuardCityAssessment>,
    connected_resources: HashMap<CityId, Arc<[Resource]>>,
    /// The tiles on each capital's trade network.
    trade_networks: HashMap<CityId, Arc<[bool]>>,
    /// `Some` only inside a production preview, whose finances never change.
    strategic_priorities: Option<HashMap<usize, StrategicPriorities>>,
    pf_actions: crate::sim::fast_hash::FastHashMap<ActionKey, PfAction>,
    sight_layers: HashMap<usize, (SightRevision, SightLayers)>,
    tile_yields: crate::sim::fast_hash::FastHashMap<TileYieldKey, TileYieldEntry>,
    /// Owners whose trade links were checked in this read-only scope, each
    /// with the water labels if a walk has asked for them.
    trade_checked: BTreeMap<usize, Option<Arc<[Option<u32>]>>>,
}

impl AdvisorMemos {
    pub(super) fn clear(&self) {
        *self.0.borrow_mut() = MemoData::default();
    }
    /// A cached tile yield, only if the city and tile still match exactly
    /// what it was computed from.
    pub(in crate::sim) fn tile_yield(
        &self,
        key: TileYieldKey,
        city: &crate::sim::City,
        tile: crate::sim::TileYieldState,
        player: &crate::sim::economy::ruleset::PlayerYieldState,
    ) -> Option<(i32, i32, i32)> {
        let data = self.0.borrow();
        let entry = data.tile_yields.get(&key)?;
        (entry.owner == city.owner
            && entry.city_xy == (city.x, city.y)
            && entry.size == city.size
            && entry.production == city.production
            && entry.tile == tile
            && entry.buildings == city.buildings
            && entry.player == *player)
            .then_some(entry.yields)
    }
    pub(in crate::sim) fn remember_tile_yield(
        &self,
        key: TileYieldKey,
        city: &crate::sim::City,
        tile: crate::sim::TileYieldState,
        player: crate::sim::economy::ruleset::PlayerYieldState,
        yields: (i32, i32, i32),
    ) {
        self.0.borrow_mut().tile_yields.insert(
            key,
            TileYieldEntry {
                owner: city.owner,
                city_xy: (city.x, city.y),
                size: city.size,
                production: city.production,
                buildings: city.buildings.clone(),
                tile,
                yields,
                player,
            },
        );
    }
    pub(in crate::sim) fn sight_layers(
        &self,
        observer: usize,
        revision: SightRevision,
    ) -> Option<SightLayers> {
        self.0
            .borrow()
            .sight_layers
            .get(&observer)
            .filter(|(rev, _)| *rev == revision)
            .map(|(_, layers)| layers.clone())
    }
    pub(in crate::sim) fn remember_sight_layers(
        &self,
        observer: usize,
        revision: SightRevision,
        layers: SightLayers,
    ) {
        self.0
            .borrow_mut()
            .sight_layers
            .insert(observer, (revision, layers));
    }
    pub(in crate::sim) fn guard_assessment(&self, key: CityId) -> Option<GuardCityAssessment> {
        self.0.borrow().guard_assessments.get(&key).copied()
    }
    pub(in crate::sim) fn remember_guard_assessment(
        &self,
        key: CityId,
        value: GuardCityAssessment,
    ) {
        self.0.borrow_mut().guard_assessments.insert(key, value);
    }
    /// `None` when no preview memo is active; `Some(None)` on a miss.
    pub(in crate::sim) fn strategic_priorities(
        &self,
        owner: usize,
    ) -> Option<Option<StrategicPriorities>> {
        self.0
            .borrow()
            .strategic_priorities
            .as_ref()
            .map(|memo| memo.get(&owner).copied())
    }
    pub(in crate::sim) fn remember_strategic_priorities(
        &self,
        owner: usize,
        value: StrategicPriorities,
    ) {
        if let Some(memo) = self.0.borrow_mut().strategic_priorities.as_mut() {
            memo.insert(owner, value);
        }
    }
    pub(in crate::sim) fn connected_resources(&self, city: CityId) -> Option<Arc<[Resource]>> {
        self.0.borrow().connected_resources.get(&city).cloned()
    }
    pub(in crate::sim) fn remember_connected_resources(
        &self,
        city: CityId,
        value: Arc<[Resource]>,
    ) {
        self.0.borrow_mut().connected_resources.insert(city, value);
    }
    /// Harbors and airports join trade networks, so forget connectivity when
    /// a city gains or loses a building during an advisor pass.
    pub(in crate::sim) fn clear_connected_resources(&self) {
        let mut data = self.0.borrow_mut();
        data.connected_resources.clear();
        data.trade_networks.clear();
    }
    pub(in crate::sim) fn trade_network(&self, capital: CityId) -> Option<Arc<[bool]>> {
        self.0.borrow().trade_networks.get(&capital).cloned()
    }
    pub(in crate::sim) fn remember_trade_network(&self, capital: CityId, value: Arc<[bool]>) {
        self.0.borrow_mut().trade_networks.insert(capital, value);
    }
    /// `None` until `owner`'s trade links are checked in this scope; then
    /// the water labels, once fetched.
    pub(in crate::sim) fn trade_checked(&self, owner: usize) -> Option<Option<Arc<[Option<u32>]>>> {
        self.0.borrow().trade_checked.get(&owner).cloned()
    }
    pub(in crate::sim) fn remember_trade_checked(
        &self,
        owner: usize,
        water: Option<Arc<[Option<u32>]>>,
    ) {
        self.0.borrow_mut().trade_checked.insert(owner, water);
    }
    pub(in crate::sim) fn pf_action(&self, key: ActionKey) -> Option<PfAction> {
        self.0.borrow().pf_actions.get(&key).copied()
    }
    pub(in crate::sim) fn remember_pf_action(&self, key: ActionKey, value: PfAction) {
        self.0.borrow_mut().pf_actions.insert(key, value);
    }
}
