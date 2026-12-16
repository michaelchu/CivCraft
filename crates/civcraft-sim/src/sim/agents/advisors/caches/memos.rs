//! Typed memoizations shared by advisor systems; storage never escapes this owner.

use crate::sim::CityId;
use crate::{
    rules::Tech,
    sim::{
        Government, Resource, Unit,
        advisors::{AiBuildChoice, GuardCityAssessment},
        ai::SharedInvasionSupport,
        ai_strategy::StrategicPriorities,
        normal_paths::NormalPaths,
        pf_actions::PfAction,
        settlement::CitySite,
    },
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

pub(in crate::sim) type CachedOffensiveAdvice = (Option<AiBuildChoice>, Vec<(Tech, f32)>, bool);
pub(in crate::sim) type UnitClassTotals = BTreeMap<Option<&'static str>, i32>;
pub(in crate::sim) type ActionKey = (usize, usize, usize, bool, bool, bool);
pub(in crate::sim) type OverlapMapKey = (usize, usize, i32, i32, i32, i32, usize);
pub(in crate::sim) type FoundFerryKey = (usize, usize, i32, i32, i32, usize);
pub(in crate::sim) type SightRevision = (u64, usize, usize);
pub(in crate::sim) type SightLayers = (Arc<[bool]>, Arc<[bool]>);
pub(in crate::sim) type AnticipatedDefenderKey = (CityId, usize, usize, usize, bool, bool);
pub(in crate::sim) type AnticipatedDefenderEntry = (Option<Unit>, i32);
/// Owner, unit kind, veteran rank, hit points and staging tile.
pub(in crate::sim) type BombardValueKey = (usize, usize, usize, i32, i32, i32);
/// Per unit kind for one city: buildable now, buildable later, research goal.
pub(in crate::sim) type CounterCandidateFacts = Arc<[(bool, bool, Option<(Tech, i32)>)]>;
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

type VirtualCityTileYields = (Government, Vec<Option<(i32, i32, i32)>>);
type RouteZones = [Vec<Option<bool>>; 2];

#[derive(Clone, Default)]
pub(in crate::sim) struct AdvisorMemos(RefCell<MemoData>);

#[derive(Clone, Default)]
struct MemoData {
    unit_class_totals: BTreeMap<usize, Arc<UnitClassTotals>>,
    average_production: BTreeMap<usize, i32>,
    offensive_outputs: BTreeMap<CityId, i32>,
    advisor_city_outputs: BTreeMap<CityId, i32>,
    anticipated_defenders: HashMap<AnticipatedDefenderKey, AnticipatedDefenderEntry>,
    offensive_advice: BTreeMap<CityId, CachedOffensiveAdvice>,
    invasion_support: BTreeMap<usize, SharedInvasionSupport>,
    guard_assessments: BTreeMap<CityId, GuardCityAssessment>,
    counter_defenders: BTreeMap<(CityId, usize), Option<(Tech, bool)>>,
    connected_resources: HashMap<CityId, Arc<[Resource]>>,
    /// The tiles on each capital's trade network.
    trade_networks: HashMap<CityId, Arc<[bool]>>,
    counter_candidates: HashMap<CityId, CounterCandidateFacts>,
    bombard_values: HashMap<BombardValueKey, f64>,
    /// `Some` only inside a production preview, whose finances never change.
    strategic_priorities: Option<HashMap<usize, StrategicPriorities>>,
    research_path_costs: HashMap<(usize, usize), i32>,
    settlement_base: Option<Vec<i32>>,
    settlement_spacing: Option<Arc<[bool]>>,
    virtual_city_sites: BTreeMap<usize, Vec<Option<Option<CitySite>>>>,
    virtual_city_tile_yields: BTreeMap<usize, VirtualCityTileYields>,
    route_zone_control: BTreeMap<usize, RouteZones>,
    pf_actions: crate::sim::fast_hash::FastHashMap<ActionKey, PfAction>,
    overlap_maps: HashMap<OverlapMapKey, NormalPaths>,
    found_ferries: HashMap<FoundFerryKey, Option<Unit>>,
    continent_adjacent_seas: BTreeMap<usize, Arc<[usize]>>,
    sight_layers: HashMap<usize, (SightRevision, SightLayers)>,
    tile_yields: crate::sim::fast_hash::FastHashMap<TileYieldKey, TileYieldEntry>,
}

impl AdvisorMemos {
    pub(super) fn clear(&self) {
        *self.0.borrow_mut() = MemoData::default();
    }
    pub(super) fn clear_invasion_support(&self) {
        self.0.borrow_mut().invasion_support.clear();
    }
    pub(super) fn clear_founder_maps(&mut self) {
        let data = self.0.get_mut();
        data.settlement_base = None;
        data.settlement_spacing = None;
        data.virtual_city_tile_yields.clear();
    }
    pub(in crate::sim) fn clear_unit_class_totals(&self, owner: usize) {
        self.0.borrow_mut().unit_class_totals.remove(&owner);
    }
    pub(in crate::sim) fn unit_class_totals(&self, key: usize) -> Option<Arc<UnitClassTotals>> {
        self.0.borrow().unit_class_totals.get(&key).cloned()
    }
    pub(in crate::sim) fn remember_unit_class_totals(
        &self,
        key: usize,
        value: Arc<UnitClassTotals>,
    ) {
        self.0.borrow_mut().unit_class_totals.insert(key, value);
    }
    pub(in crate::sim) fn average_production(&self, key: usize) -> Option<i32> {
        self.0.borrow().average_production.get(&key).copied()
    }
    pub(in crate::sim) fn remember_average_production(&self, key: usize, value: i32) {
        self.0.borrow_mut().average_production.insert(key, value);
    }
    pub(in crate::sim) fn offensive_output(&self, key: CityId) -> Option<i32> {
        self.0.borrow().offensive_outputs.get(&key).copied()
    }
    pub(in crate::sim) fn remember_offensive_output(&self, key: CityId, value: i32) {
        self.0.borrow_mut().offensive_outputs.insert(key, value);
    }
    pub(in crate::sim) fn advisor_city_output(&self, key: CityId) -> Option<i32> {
        self.0.borrow().advisor_city_outputs.get(&key).copied()
    }
    pub(in crate::sim) fn remember_advisor_city_output(&self, key: CityId, value: i32) {
        self.0.borrow_mut().advisor_city_outputs.insert(key, value);
    }
    pub(in crate::sim) fn anticipated_defender(
        &self,
        key: AnticipatedDefenderKey,
    ) -> Option<AnticipatedDefenderEntry> {
        self.0.borrow().anticipated_defenders.get(&key).cloned()
    }
    pub(in crate::sim) fn remember_anticipated_defender(
        &self,
        key: AnticipatedDefenderKey,
        value: AnticipatedDefenderEntry,
    ) {
        self.0.borrow_mut().anticipated_defenders.insert(key, value);
    }
    pub(in crate::sim) fn offensive_advice(&self, key: CityId) -> Option<CachedOffensiveAdvice> {
        self.0.borrow().offensive_advice.get(&key).cloned()
    }
    pub(in crate::sim) fn remember_offensive_advice(
        &self,
        key: CityId,
        value: CachedOffensiveAdvice,
    ) {
        self.0.borrow_mut().offensive_advice.insert(key, value);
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
    pub(in crate::sim) fn take_overlap_map(&self, key: OverlapMapKey) -> Option<NormalPaths> {
        self.0.borrow_mut().overlap_maps.remove(&key)
    }
    pub(in crate::sim) fn return_overlap_map(&self, key: OverlapMapKey, map: NormalPaths) {
        self.0.borrow_mut().overlap_maps.insert(key, map);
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
    pub(in crate::sim) fn invasion_support(&self, key: usize) -> Option<SharedInvasionSupport> {
        self.0.borrow().invasion_support.get(&key).cloned()
    }
    pub(in crate::sim) fn remember_invasion_support(
        &self,
        key: usize,
        value: SharedInvasionSupport,
    ) {
        self.0.borrow_mut().invasion_support.insert(key, value);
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
    pub(in crate::sim) fn counter_defender(
        &self,
        key: (CityId, usize),
    ) -> Option<Option<(Tech, bool)>> {
        self.0.borrow().counter_defenders.get(&key).copied()
    }
    pub(in crate::sim) fn remember_counter_defender(
        &self,
        key: (CityId, usize),
        value: Option<(Tech, bool)>,
    ) {
        self.0.borrow_mut().counter_defenders.insert(key, value);
    }
    pub(in crate::sim) fn remember_strategic_priorities_for_preview(&self) {
        self.0.borrow_mut().strategic_priorities = Some(HashMap::new());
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
    pub(in crate::sim) fn bombard_value(&self, key: BombardValueKey) -> Option<f64> {
        self.0.borrow().bombard_values.get(&key).copied()
    }
    pub(in crate::sim) fn remember_bombard_value(&self, key: BombardValueKey, value: f64) {
        self.0.borrow_mut().bombard_values.insert(key, value);
    }
    pub(in crate::sim) fn counter_candidates(&self, city: CityId) -> Option<CounterCandidateFacts> {
        self.0.borrow().counter_candidates.get(&city).cloned()
    }
    pub(in crate::sim) fn remember_counter_candidates(
        &self,
        city: CityId,
        value: CounterCandidateFacts,
    ) {
        self.0.borrow_mut().counter_candidates.insert(city, value);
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
    pub(in crate::sim) fn research_path_cost(&self, key: (usize, usize)) -> Option<i32> {
        self.0.borrow().research_path_costs.get(&key).copied()
    }
    pub(in crate::sim) fn remember_research_path_cost(&self, key: (usize, usize), value: i32) {
        self.0.borrow_mut().research_path_costs.insert(key, value);
    }
    pub(in crate::sim) fn pf_action(&self, key: ActionKey) -> Option<PfAction> {
        self.0.borrow().pf_actions.get(&key).copied()
    }
    pub(in crate::sim) fn remember_pf_action(&self, key: ActionKey, value: PfAction) {
        self.0.borrow_mut().pf_actions.insert(key, value);
    }
    pub(in crate::sim) fn settlement_base(&self) -> Option<Vec<i32>> {
        self.0.borrow().settlement_base.clone()
    }
    pub(in crate::sim) fn remember_settlement_base(&self, map: Vec<i32>) {
        self.0.borrow_mut().settlement_base = Some(map);
    }
    pub(in crate::sim) fn settlement_spacing(&self) -> Option<Arc<[bool]>> {
        self.0.borrow().settlement_spacing.clone()
    }
    pub(in crate::sim) fn remember_settlement_spacing(&self, map: Arc<[bool]>) {
        self.0.borrow_mut().settlement_spacing = Some(map);
    }
    pub(in crate::sim) fn virtual_city_site(
        &self,
        owner: usize,
        index: usize,
    ) -> Option<Option<CitySite>> {
        self.0
            .borrow()
            .virtual_city_sites
            .get(&owner)
            .and_then(|sites| sites[index].clone())
    }
    pub(in crate::sim) fn remember_virtual_city_site(
        &self,
        owner: usize,
        index: usize,
        tiles: usize,
        site: Option<CitySite>,
    ) {
        self.0
            .borrow_mut()
            .virtual_city_sites
            .entry(owner)
            .or_insert_with(|| vec![None; tiles])[index] = Some(site);
    }
    pub(in crate::sim) fn virtual_city_tile_yield(
        &self,
        owner: usize,
        government: Government,
        index: usize,
    ) -> Option<(i32, i32, i32)> {
        self.0
            .borrow()
            .virtual_city_tile_yields
            .get(&owner)
            .filter(|(cached, _)| *cached == government)
            .and_then(|(_, yields)| yields.get(index))
            .copied()
            .flatten()
    }
    pub(in crate::sim) fn remember_virtual_city_tile_yield(
        &self,
        owner: usize,
        government: Government,
        index: usize,
        tiles: usize,
        output: (i32, i32, i32),
    ) {
        let mut data = self.0.borrow_mut();
        let entry = data
            .virtual_city_tile_yields
            .entry(owner)
            .or_insert_with(|| (government, vec![None; tiles]));
        if entry.0 != government {
            *entry = (government, vec![None; tiles]);
        }
        entry.1[index] = Some(output);
    }
    pub(in crate::sim) fn zone_control(
        &self,
        owner: usize,
        visibility: usize,
        index: usize,
    ) -> Option<bool> {
        self.0
            .borrow()
            .route_zone_control
            .get(&owner)
            .and_then(|cache| cache[visibility].get(index))
            .copied()
            .flatten()
    }
    pub(in crate::sim) fn remember_zone_control(
        &self,
        owner: usize,
        visibility: usize,
        index: usize,
        tiles: usize,
        controlled: bool,
    ) {
        let mut data = self.0.borrow_mut();
        let cache = data
            .route_zone_control
            .entry(owner)
            .or_insert_with(|| std::array::from_fn(|_| vec![None; tiles]));
        cache[visibility][index] = Some(controlled);
    }
    pub(in crate::sim) fn found_ferry(&self, key: FoundFerryKey) -> Option<Option<Unit>> {
        self.0.borrow().found_ferries.get(&key).cloned()
    }
    pub(in crate::sim) fn remember_found_ferry(&self, key: FoundFerryKey, boat: Option<Unit>) {
        self.0.borrow_mut().found_ferries.insert(key, boat);
    }
    pub(in crate::sim) fn continent_adjacent_seas(&self, continent: usize) -> Option<Arc<[usize]>> {
        self.0
            .borrow()
            .continent_adjacent_seas
            .get(&continent)
            .cloned()
    }
    pub(in crate::sim) fn remember_continent_adjacent_seas(
        &self,
        continent: usize,
        seas: Arc<[usize]>,
    ) {
        self.0
            .borrow_mut()
            .continent_adjacent_seas
            .insert(continent, seas);
    }
}
