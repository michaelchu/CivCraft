//! Last observations are campaign state, not a second simulation.
//! Native server/maphand.c copies the giver's private tile, while
//! server/citytools.c::update_dumb_city retains public city graphics until seen again.
use crate::rules::TechEra;
use crate::rules::engine_rules::RequirementKind;
use crate::rules::engine_rules::campaign_effect;
use crate::rules::engine_rules::{
    EffectContext, Requirement, RequirementContext, RequirementEvaluationError, RequirementRange,
    RequirementValue, ResolvedRequirementValue,
};
use crate::rules::unit_capabilities::Capability;
use crate::sim::CityId;
use crate::sim::{
    BARBARIANS, Base, Building, City, EffectKind, Simulation, Tech, Tile, TreatyMap, Unit, UnitKind,
};
use serde::ser::SerializeMap;
use std::{collections::BTreeMap, sync::Arc};
mod refresh;
mod seat_view;
pub(in crate::sim) use refresh::VisibilityRefresh;
pub(in crate::sim) use seat_view::SeatViews;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum UnitVisionLayer {
    Main,
    #[allow(dead_code)] // Retained engine layer; native stealth aircraft use main vision.
    Stealth,
    Subsurface,
}

impl UnitVisionLayer {
    pub(in crate::sim) fn requires_detection(self) -> bool {
        !matches!(self, Self::Main)
    }
}

#[derive(Clone)]
pub struct ObservedCity {
    pub city: City,
    /// City art style.
    pub art_style: u8,
    pub art_era: u8,
    pub disorder: bool,
    pub remembered: bool,
    /// The save slots of the AI's advice memo for the city when the snapshot
    /// was taken. Nothing reads them: the snapshot used to copy the memo with
    /// the `City` record, and the save layout still carries it.
    advice: crate::sim::io::save::city_record::SavedCityAdvice,
}

/// The saved layout of an [`ObservedCity`].
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedObservedCity<'a> {
    city: crate::sim::io::save::city_record::SavedCity<'a>,
    /// The alias reads campaigns saved under the old field name.
    #[serde(alias = "civ3_style")]
    art_style: u8,
    #[serde(alias = "civ3_era")]
    art_era: u8,
    disorder: bool,
    remembered: bool,
}

impl serde::Serialize for ObservedCity {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SavedObservedCity {
            city: crate::sim::io::save::city_record::SavedCity::new(
                &self.city,
                std::borrow::Cow::Borrowed(&self.advice),
            ),
            art_style: self.art_style,
            art_era: self.art_era,
            disorder: self.disorder,
            remembered: self.remembered,
        }
        .serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for ObservedCity {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let saved = SavedObservedCity::deserialize(deserializer)?;
        let (city, advice) = saved.city.into_parts();
        Ok(Self {
            city,
            art_style: saved.art_style,
            art_era: saved.art_era,
            disorder: saved.disorder,
            remembered: saved.remembered,
            advice,
        })
    }
}

pub(in crate::sim) type PartialCitySites = BTreeMap<(usize, usize), usize>;
type PlayerTileSlots = Vec<Option<(u64, Tile)>>;

const MAX_DENSE_OBSERVED_OWNERS: usize = 64;
const MAX_DENSE_OBSERVED_TILES: usize = 512 * 512;

/// Per-player dense tile observation storage backed by copy-on-write `Arc`
/// slices. Lookups and writes are O(1), and cloning `Simulation` only bumps
/// one refcount per player while `serde` preserves the exact `BTreeMap` wire
/// encoding for campaign saves. Out-of-range keys (e.g. corrupt saves or
/// validation tests) fall back to `overflow` so they never panic or OOM.
#[derive(Clone, Default)]
pub(in crate::sim) struct ObservedTileStore {
    players: Vec<Arc<PlayerTileSlots>>,
    overflow: BTreeMap<(usize, usize), (u64, Tile)>,
}

impl ObservedTileStore {
    #[cfg(test)]
    pub(in crate::sim) fn is_empty(&self) -> bool {
        self.overflow.is_empty()
            && self
                .players
                .iter()
                .all(|slots| slots.iter().all(Option::is_none))
    }

    pub(in crate::sim) fn get(&self, &(owner, index): &(usize, usize)) -> Option<&(u64, Tile)> {
        if owner < MAX_DENSE_OBSERVED_OWNERS && index < MAX_DENSE_OBSERVED_TILES {
            self.players.get(owner)?.get(index)?.as_ref()
        } else {
            self.overflow.get(&(owner, index))
        }
    }

    pub(in crate::sim) fn contains_key(&self, key: &(usize, usize)) -> bool {
        self.get(key).is_some()
    }

    pub(in crate::sim) fn insert(&mut self, (owner, index): (usize, usize), value: (u64, Tile)) {
        if owner < MAX_DENSE_OBSERVED_OWNERS && index < MAX_DENSE_OBSERVED_TILES {
            let slots = self.player_slots_mut(owner, index + 1);
            slots[index] = Some(value);
        } else {
            self.overflow.insert((owner, index), value);
        }
    }

    pub(in crate::sim) fn player_slots_mut(
        &mut self,
        owner: usize,
        min_len: usize,
    ) -> &mut PlayerTileSlots {
        if owner >= self.players.len() {
            self.players.resize_with(owner + 1, || Arc::new(Vec::new()));
        }
        let slots = Arc::make_mut(&mut self.players[owner]);
        if slots.len() < min_len {
            slots.resize(min_len, None);
        }
        slots
    }

    pub(in crate::sim) fn iter_player(
        &self,
        owner: usize,
    ) -> impl Iterator<Item = (usize, &(u64, Tile))> {
        let dense = self.players.get(owner).into_iter().flat_map(|slots| {
            slots
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| entry.as_ref().map(|entry| (index, entry)))
        });
        let overflow = self
            .overflow
            .range((owner, 0)..=(owner, usize::MAX))
            .map(|(&(_, index), entry)| (index, entry));
        dense.chain(overflow)
    }

    pub(in crate::sim) fn iter(&self) -> impl Iterator<Item = ((usize, usize), &(u64, Tile))> {
        let dense = self.players.iter().enumerate().flat_map(|(owner, slots)| {
            slots.iter().enumerate().filter_map(move |(index, entry)| {
                entry.as_ref().map(|entry| ((owner, index), entry))
            })
        });
        let overflow = self.overflow.iter().map(|(&key, entry)| (key, entry));
        dense.chain(overflow)
    }
}

impl serde::Serialize for ObservedTileStore {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let count: usize = self
            .players
            .iter()
            .map(|slots| slots.iter().filter(|entry| entry.is_some()).count())
            .sum::<usize>()
            + self.overflow.len();
        let mut map = serializer.serialize_map(Some(count))?;
        if self.overflow.is_empty() {
            for (key, value) in self.iter() {
                map.serialize_entry(&key, value)?;
            }
        } else {
            let ordered: BTreeMap<_, _> = self.iter().collect();
            for (key, value) in ordered {
                map.serialize_entry(&key, value)?;
            }
        }
        map.end()
    }
}

impl<'de> serde::Deserialize<'de> for ObservedTileStore {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries = BTreeMap::<(usize, usize), (u64, Tile)>::deserialize(deserializer)?;
        let mut store = Self::default();
        let mut max_index_by_owner = Vec::new();
        for &(owner, index) in entries.keys() {
            if owner < MAX_DENSE_OBSERVED_OWNERS && index < MAX_DENSE_OBSERVED_TILES {
                if owner >= max_index_by_owner.len() {
                    max_index_by_owner.resize(owner + 1, 0);
                }
                max_index_by_owner[owner] = max_index_by_owner[owner].max(index + 1);
            }
        }
        store.players = max_index_by_owner
            .into_iter()
            .map(|len| Arc::new(vec![None; len]))
            .collect();
        for ((owner, index), value) in entries {
            if owner < MAX_DENSE_OBSERVED_OWNERS && index < MAX_DENSE_OBSERVED_TILES {
                Arc::make_mut(&mut store.players[owner])[index] = Some(value);
            } else {
                store.overflow.insert((owner, index), value);
            }
        }
        Ok(store)
    }
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct ObservedMap {
    pub(in crate::sim) revision: u64,
    pub(in crate::sim) tiles: ObservedTileStore,
    pub(in crate::sim) cities: BTreeMap<(usize, CityId), (u64, ObservedCity)>,
    #[serde(skip)]
    pub(in crate::sim) city_owners: BTreeMap<(usize, usize), usize>,
    // A legacy route can identify the owner at a city site without a city
    // record. Keep that observation until this observer sees the tile again.
    #[serde(skip)]
    pub(in crate::sim) partial_sites: PartialCitySites,
}

/// No campaign effect row grants Reveal_Map or Reveal_Cities any more (the Apollo
/// Program's map reveal and the Internet's city reveal were Freeciv rules,
/// removed on 2026-12-11), but the observation code still honours both effects.
/// Tests grant them directly, per test thread.
#[cfg(test)]
pub(crate) mod test_reveals {
    use crate::rules::engine_rules::EffectKind;
    use std::cell::RefCell;

    thread_local! {
        static GRANTS: RefCell<Vec<(usize, EffectKind)>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn grant(owner: usize, kind: EffectKind) {
        GRANTS.with(|grants| grants.borrow_mut().push((owner, kind)));
    }

    pub(crate) fn clear() {
        GRANTS.with(|grants| grants.borrow_mut().clear());
    }

    pub(super) fn granted(owner: usize, kind: EffectKind) -> bool {
        GRANTS.with(|grants| grants.borrow().contains(&(owner, kind)))
    }
}

impl Simulation {
    /// Defers visibility refreshes while a computer player walks a path;
    /// `end_visibility_batch` restores the enclosing batch state.
    pub(in crate::sim) fn begin_visibility_batch(
        &mut self,
        defer: bool,
    ) -> refresh::VisibilityBatch {
        self.visibility_refresh.begin_batch(defer)
    }

    /// Ends a batch; true when the caller must flush the deferred refresh.
    pub(in crate::sim) fn end_visibility_batch(&mut self, batch: refresh::VisibilityBatch) -> bool {
        self.visibility_refresh.end_batch(batch)
    }

    pub(crate) fn reveals_cities(&self, owner: usize) -> bool {
        self.effect_value_for_player(owner, EffectKind::RevealCities) > 0
    }

    pub(crate) fn reveals_map(&self, owner: usize) -> bool {
        self.effect_value_for_player(owner, EffectKind::RevealMap) > 0
    }

    pub(crate) fn unit_vision_radius_sq_for(
        &self,
        owner: usize,
        kind: UnitKind,
        x: i32,
        y: i32,
    ) -> i32 {
        let base = native_unit_vision_radius_sq(kind);
        let context = VisionRequirementContext {
            simulation: self,
            owner,
            unit: Some(kind),
            tile: Some((x, y)),
        };
        let bonus = campaign_effect(EffectKind::UnitVisionRadiusSq, &context);
        i32::try_from(i64::from(base) + bonus)
            .unwrap_or_else(|_| panic!("unit vision radius is outside i32 range"))
    }

    pub(in crate::sim) fn unit_vision_layer_for(&self, kind: UnitKind) -> UnitVisionLayer {
        native_unit_vision_layer(kind)
    }

    #[cfg(test)]
    pub(crate) fn city_vision_radius_sq(&self, owner: usize) -> i32 {
        let context = VisionRequirementContext {
            simulation: self,
            owner,
            unit: None,
            tile: None,
        };
        i32::try_from(campaign_effect(EffectKind::CityVisionRadiusSq, &context))
            .unwrap_or_else(|_| panic!("city vision radius is outside i32 range"))
    }

    fn effect_value_for_player(&self, owner: usize, kind: EffectKind) -> i64 {
        #[cfg(test)]
        if test_reveals::granted(owner, kind) {
            return 1;
        }
        let context = VisionRequirementContext {
            simulation: self,
            owner,
            unit: None,
            tile: None,
        };
        campaign_effect(kind, &context)
    }

    fn vision_givers_mask(&self, observer: usize) -> u64 {
        let mut mask = 0_u64;
        for giver in 0..self.players.len().min(64) {
            if self.diplomacy.vision_recipients(giver).contains(&observer) {
                mask |= 1_u64 << giver;
            }
        }
        mask
    }

    fn build_observer_sight_layers(
        &self,
        observer: usize,
    ) -> (std::sync::Arc<[bool]>, std::sync::Arc<[bool]>) {
        let tile_count = self.tiles.len();
        let mut main = vec![false; tile_count];
        let mut stealth = vec![false; tile_count];
        let givers_mask = self.vision_givers_mask(observer);
        if givers_mask == 0 {
            return (main.into(), stealth.into());
        }
        let stamp = |main: &mut [bool],
                     stealth: &mut [bool],
                     x: i32,
                     y: i32,
                     radius_sq: i32,
                     stealth_sq: i32| {
            if radius_sq >= 0 {
                let max_dist = (radius_sq as u32).isqrt() as i32;
                for (nx, ny, dist) in self.map_wrap.tiles_within_steps(x, y, max_dist) {
                    if !self.within_vision_distance_sq(dist, radius_sq) {
                        continue;
                    }
                    let idx = self.map_wrap.index(nx, ny);
                    main[idx] = true;
                    if stealth_sq >= 0 && self.within_vision_distance_sq(dist, stealth_sq) {
                        stealth[idx] = true;
                    }
                }
            }
        };
        for unit in &self.units {
            if unit.owner < 64 && ((givers_mask >> unit.owner) & 1) != 0 {
                let radius_sq =
                    self.unit_vision_radius_sq_for(unit.owner, unit.kind, unit.x, unit.y);
                let stealth_sq = if detects_submarine(unit.kind) {
                    radius_sq
                } else {
                    0
                };
                stamp(
                    &mut main,
                    &mut stealth,
                    unit.x,
                    unit.y,
                    radius_sq,
                    stealth_sq,
                );
            }
        }
        for city in &self.cities {
            if city.owner < 64 && ((givers_mask >> city.owner) & 1) != 0 {
                stamp(&mut main, &mut stealth, city.x, city.y, 2, -1);
            }
        }
        for (index, tile) in self.tiles.iter().enumerate() {
            if let Some(owner) = tile.owner
                && owner < 64
                && ((givers_mask >> owner) & 1) != 0
            {
                let (tx, ty) = self.map_wrap.position(index);
                stamp(&mut main, &mut stealth, tx, ty, 2, -1);
            }
        }
        for (&owner, tiles) in &self.recon_revealed_tiles {
            if owner < 64 && ((givers_mask >> owner) & 1) != 0 {
                for &(rx, ry) in tiles {
                    main[self.map_wrap.index(rx, ry)] = true;
                }
            }
        }
        (main.into(), stealth.into())
    }

    pub(in crate::sim) fn observer_sight_layers(
        &self,
        observer: usize,
    ) -> (std::sync::Arc<[bool]>, std::sync::Arc<[bool]>) {
        if self.ai.advisor_cache.active() {
            let revision = (
                self.list_order.tile_revision(),
                self.units.len(),
                self.cities.len(),
            );
            if let Some(layers) = self
                .ai
                .advisor_cache
                .memos()
                .sight_layers(observer, revision)
            {
                return layers;
            }
            let layers = self.build_observer_sight_layers(observer);
            self.ai
                .advisor_cache
                .memos()
                .remember_sight_layers(observer, revision, layers.clone());
            return layers;
        }
        self.build_observer_sight_layers(observer)
    }

    pub fn has_main_sight_at(&self, observer: usize, x: i32, y: i32) -> bool {
        if self.ai.advisor_cache.active() {
            let index = self.map_wrap.index(x, y);
            return self.observer_sight_layers(observer).0[index];
        }
        let givers_mask = self.vision_givers_mask(observer);
        if givers_mask == 0 {
            return false;
        }
        self.units.iter().any(|unit| {
            unit.owner < 64
                && ((givers_mask >> unit.owner) & 1) != 0
                && self.within_vision_radius_sq(
                    (unit.x, unit.y),
                    (x, y),
                    self.unit_vision_radius_sq_for(unit.owner, unit.kind, unit.x, unit.y),
                )
        }) || self
            .map_wrap
            .tiles_within_steps_shared(x, y, 1)
            .iter()
            .any(|&(nx, ny, _)| {
                self.tile(nx, ny)
                    .owner
                    .is_some_and(|owner| owner < 64 && ((givers_mask >> owner) & 1) != 0)
            })
            || self.cities.iter().any(|city| {
                city.owner < 64
                    && ((givers_mask >> city.owner) & 1) != 0
                    && self.within_vision_radius_sq((city.x, city.y), (x, y), 2)
            })
            || self.recon_revealed_tiles.iter().any(|(&owner, tiles)| {
                owner < 64 && ((givers_mask >> owner) & 1) != 0 && tiles.contains(&(x, y))
            })
    }

    pub(crate) fn unit_is_visible_from_sources(&self, observer: usize, target: &Unit) -> bool {
        let requires_detection = self.unit_vision_layer_for(target.kind).requires_detection();
        if self.ai.advisor_cache.active() {
            let index = self.map_wrap.index(target.x, target.y);
            let (main, stealth) = self.observer_sight_layers(observer);
            return main[index]
                && (observer == target.owner || !requires_detection || stealth[index]);
        }
        let givers_mask = self.vision_givers_mask(observer);
        if givers_mask == 0 {
            return false;
        }
        let mut visible = false;
        let mut stealth_visible = false;
        for viewer in &self.units {
            if viewer.owner >= 64 || ((givers_mask >> viewer.owner) & 1) == 0 {
                continue;
            }
            // Most viewers are far out of sight: rule them out on the largest
            // radius the ruleset could grant before evaluating its effects.
            let distance = self.map_distance(viewer.x, viewer.y, target.x, target.y);
            let widest = native_unit_vision_radius_sq(viewer.kind) + max_unit_vision_bonus_sq();
            if !self.within_vision_distance_sq(distance, widest) {
                continue;
            }
            let radius_sq =
                self.unit_vision_radius_sq_for(viewer.owner, viewer.kind, viewer.x, viewer.y);
            visible |= self.within_vision_distance_sq(distance, radius_sq);
            let stealth_sq = if detects_submarine(viewer.kind) {
                radius_sq
            } else {
                0
            };
            stealth_visible |= self.within_vision_distance_sq(distance, stealth_sq);
            if visible && (observer == target.owner || !requires_detection || stealth_visible) {
                return true;
            }
        }
        if (observer == target.owner || !requires_detection)
            && (self
                .map_wrap
                .tiles_within_steps_shared(target.x, target.y, 1)
                .iter()
                .any(|&(nx, ny, _)| {
                    self.tile(nx, ny)
                        .owner
                        .is_some_and(|owner| owner < 64 && ((givers_mask >> owner) & 1) != 0)
                })
                || self.cities.iter().any(|city| {
                    city.owner < 64
                        && ((givers_mask >> city.owner) & 1) != 0
                        && self.within_vision_radius_sq((city.x, city.y), (target.x, target.y), 2)
                }))
        {
            return true;
        }
        !requires_detection
            && self.recon_revealed_tiles.iter().any(|(&owner, tiles)| {
                owner < 64
                    && ((givers_mask >> owner) & 1) != 0
                    && tiles.contains(&(target.x, target.y))
            })
    }

    /// Use the Civ III grid's shortest step count as Freeciv's hex real
    /// distance, then square it for the ruleset's `radius_sq` values.
    pub(crate) fn within_vision_radius_sq(
        &self,
        from: (i32, i32),
        to: (i32, i32),
        radius_sq: i32,
    ) -> bool {
        let distance = self.map_distance(from.0, from.1, to.0, to.1);
        self.within_vision_distance_sq(distance, radius_sq)
    }

    pub(crate) fn within_vision_distance_sq(&self, distance: i32, radius_sq: i32) -> bool {
        distance * distance <= radius_sq
    }

    pub(in crate::sim) fn refresh_visibility(&mut self) {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("visibility.refresh.reset");
        self.clear_live_sight();
        for owner in 0..self.players.len() {
            if self.reveals_map(owner) {
                for index in 0..self.tiles.len() {
                    self.mark_known(index, owner);
                }
            }
        }
        drop(_profile);
        let revealers: Vec<_> = self
            .units
            .iter()
            .map(|u| {
                let radius = self.unit_vision_radius_sq_for(u.owner, u.kind, u.x, u.y);
                let stealth_sq = if detects_submarine(u.kind) { radius } else { 0 };
                (u.owner, u.x, u.y, radius, stealth_sq)
            })
            .chain(self.cities.iter().map(|c| (c.owner, c.x, c.y, 2, -1)))
            .chain(self.tiles.iter().enumerate().filter_map(|(index, tile)| {
                let owner = tile.owner?;
                let (tx, ty) = self.map_wrap.position(index);
                Some((owner, tx, ty, 2, -1))
            }))
            .chain(
                self.recon_revealed_tiles
                    .iter()
                    .flat_map(|(&owner, tiles)| {
                        tiles.iter().map(move |&(rx, ry)| (owner, rx, ry, 0, -1))
                    }),
            )
            .collect();
        let recipients: Vec<_> = (0..self.players.len())
            .map(|owner| self.diplomacy.vision_recipients(owner))
            .collect();
        let mut render_seen = vec![vec![false; self.tiles.len()]; self.players.len()];
        // Live sight goes to the viewer and to agent seats. For each revealing
        // owner, the seats among those that share its vision.
        let sight_seats = self.live_sight_seats();
        for &seat in &sight_seats[1..] {
            self.seed_seat_view(seat);
        }
        let sight_recipients: Vec<Vec<usize>> = recipients
            .iter()
            .map(|targets| {
                sight_seats
                    .iter()
                    .copied()
                    .filter(|seat| targets.contains(seat))
                    .collect()
            })
            .collect();
        let _profile = profiler.scope("visibility.refresh.revealers");
        for (owner, x, y, radius_sq, stealth_sq) in revealers {
            let radius = radius_sq.max(0).isqrt();
            for &(visible_x, visible_y, distance) in
                self.map_wrap.tiles_within_steps_shared(x, y, radius).iter()
            {
                if !self.within_vision_distance_sq(distance, radius_sq) {
                    continue;
                }
                let idx = self.map_wrap.index(visible_x, visible_y);
                if owner != BARBARIANS {
                    for &target in &recipients[owner] {
                        self.mark_known(idx, target);
                        render_seen[target][idx] = true;
                    }
                }
                // Only seats that hold live sight get it. Barbarians never
                // share vision, so this branch also marks `seen` only
                // alongside the `known_by` write above.
                if !sight_recipients[owner].is_empty() {
                    let stealth = self.within_vision_distance_sq(distance, stealth_sq);
                    for &seat in &sight_recipients[owner] {
                        self.grant_seat_sight(seat, idx, stealth);
                    }
                }
            }
        }
        drop(_profile);
        let _profile = profiler.scope("visibility.refresh.contact_on_sight");
        self.make_contact_on_sight(&render_seen);
        drop(_profile);
        let city_reveal_owners: Vec<_> = (0..self.players.len())
            .filter(|&owner| self.reveals_cities(owner))
            .collect();
        let _profile = profiler.scope("visibility.refresh.city_reveal");
        for owner in city_reveal_owners {
            for city_index in 0..self.cities.len() {
                let city = &self.cities[city_index];
                let index = self.map_wrap.index(city.x, city.y);
                self.mark_known(index, owner);
            }
        }
        drop(_profile);
        let _profile = profiler.scope("visibility.refresh.reconcile_workers");
        self.reconcile_city_workers();
        drop(_profile);
        let _profile = profiler.scope("visibility.refresh.remember_borders");
        self.remember_visible_borders();
        drop(_profile);
        let _profile = profiler.scope("visibility.refresh.remember_render_map");
        let render_scope = self.visibility_refresh.take_render_scope();
        self.trace.count_operation(
            if render_scope.is_some() {
                "visibility.refresh.scoped"
            } else {
                "visibility.refresh.unscoped"
            },
            1,
        );
        self.remember_render_positions(&render_seen, render_scope.as_deref());
        drop(_profile);
        self.witness_lost_cities();
        let _profile = profiler.scope("visibility.refresh.share_render_memory");
        self.share_render_memory(render_scope.as_deref());
    }

    /// Losing a city usually takes away the sight of it too, which would leave
    /// its former owner remembering it as still theirs. As in Freeciv's
    /// `server/citytools.c` (`transfer_city`, `remove_city`), they see it
    /// change hands or fall, and remember the site as that left it.
    fn witness_lost_cities(&mut self) {
        let lost: Vec<_> = self
            .observed_map
            .cities
            .iter()
            .filter(|&(&(observer, id), (_, observed))| {
                observed.city.owner == observer && !self.city_is_held_by(id, observer)
            })
            .map(|(&(observer, _), (_, observed))| (observer, observed.city.x, observed.city.y))
            .collect();
        for (observer, x, y) in lost {
            self.witness_site(observer, x, y);
        }
    }

    /// `observer`, and whoever shares its vision, learns how one tile and any
    /// city on it stand now, without gaining sight of it.
    pub(in crate::sim) fn witness_site(&mut self, observer: usize, x: i32, y: i32) {
        self.reveal_map_circle(observer, x, y, 0);
    }

    pub(in crate::sim) fn record_visibility_render_scope(
        &mut self,
        unit: &Unit,
        from: (i32, i32),
        to: (i32, i32),
    ) {
        let tile_count = self.tiles.len();
        self.visibility_refresh.prepare_render_tiles(tile_count);
        for (x, y) in [from, to] {
            let radius_sq = self.unit_vision_radius_sq_for(unit.owner, unit.kind, x, y);
            let radius = radius_sq.max(0).isqrt();
            for &(tx, ty, distance) in self.map_wrap.tiles_within_steps_shared(x, y, radius).iter()
            {
                if self.within_vision_distance_sq(distance, radius_sq) {
                    let index = self.map_wrap.index(tx, ty);
                    self.visibility_refresh.mark_render_tile(index);
                }
            }
        }
    }

    pub(in crate::sim) fn flush_deferred_visibility(&mut self) {
        if !self.visibility_refresh.start_flush() {
            return;
        }
        self.refresh_visibility();
        self.visibility_refresh.finish_flush();
    }

    pub(in crate::sim) fn viewer_known_tile(&self, x: i32, y: i32) -> Option<&Tile> {
        self.known_tile_for(self.viewer(), x, y)
    }

    pub(in crate::sim) fn known_tile_for(&self, observer: usize, x: i32, y: i32) -> Option<&Tile> {
        let index = self.map_wrap.index(x, y);
        if self.seat_sees(observer, index) {
            return Some(&self.tiles[index]);
        }
        self.tiles[index].known_by[observer]
            .then(|| self.remembered_tile(observer, x, y))
            .flatten()
    }

    /// Render projections keep the knowledge flag separate from their tile data.
    pub(crate) fn render_tile(&self, x: i32, y: i32) -> &Tile {
        self.known_or_live_tile(self.viewer(), x, y)
    }

    /// The tile as `observer` knows it, or the live tile where it knows
    /// nothing (callers check knowledge separately).
    pub(in crate::sim) fn known_or_live_tile(&self, observer: usize, x: i32, y: i32) -> &Tile {
        self.known_tile_for(observer, x, y)
            .unwrap_or_else(|| self.tile(x, y))
    }

    /// Who `observer` believes holds a city on this tile: live in sight,
    /// otherwise as last seen.
    pub fn observed_city_owner(&self, observer: usize, x: i32, y: i32) -> Option<usize> {
        let index = self.map_wrap.index(x, y);
        if self.seat_sees(observer, index) {
            let (x, y) = self.map_wrap.position(index);
            return self.city_at(x, y).map(|city| city.owner);
        }
        self.observed_map
            .city_owners
            .get(&(observer, index))
            .copied()
    }

    pub(in crate::sim) fn rebuild_observed_city_index(&mut self) {
        self.observed_map
            .city_owners
            .clone_from(&self.observed_map.partial_sites);
        self.observed_map
            .city_owners
            .extend(
                self.observed_map
                    .cities
                    .iter()
                    .map(|(&(observer, _), (_, observed))| {
                        let city = &observed.city;
                        ((observer, self.map_wrap.index(city.x, city.y)), city.owner)
                    }),
            );
    }

    #[cfg(test)]
    pub(in crate::sim) fn remember_visible_viewer_tiles(&mut self) {
        let visible = (0..self.tiles.len())
            .map(|index| self.viewer_sees(index))
            .collect();
        self.remember_render_map(&[visible]);
    }

    pub(crate) fn remembered_tile(&self, owner: usize, x: i32, y: i32) -> Option<&Tile> {
        self.observed_map
            .tiles
            .get(&(owner, self.map_wrap.index(x, y)))
            .map(|(_, tile)| tile)
    }

    pub(crate) fn observed_city(&self, city: &City) -> ObservedCity {
        // Appearance needs luxury and mood, but not the forecast's upkeep scans/sorts.
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("observed_city.yields");
        let (_, _, trade) = self.city_yields(city);
        drop(_profile);
        let _profile = profiler.scope("observed_city.trade");
        let luxury = self.city_trade(city, trade)[crate::sim::TradeShare::Lux];
        drop(_profile);
        let _profile = profiler.scope("observed_city.era");
        let art_era = Tech::all()
            .filter(|&tech| self.has_tech(city.owner, tech))
            .map(|tech| match tech.era() {
                TechEra::Ancient => 0,
                TechEra::MiddleAges => 1,
                TechEra::Industrial => 2,
                TechEra::Modern => 3,
            })
            .max()
            .unwrap_or(0);
        drop(_profile);
        let _profile = profiler.scope("observed_city.mood");
        let disorder = self.city_in_disorder(city, luxury);
        drop(_profile);
        let mut observed_city = city.clone();
        // Culture-building ages belong to the live city and the appended
        // campaign record. Fog-of-war snapshots use the frozen City wire
        // layout, so keep this gameplay-only history out of remembered copies.
        observed_city.culture_buildings.clear();
        observed_city.former_culture.clear();
        observed_city.citizen_ages.clear();
        observed_city.conversion_immunity = 0;
        ObservedCity {
            city: observed_city,
            // Civ III supplies five cultural sheets; the default mapping is
            // data on each civilization and can be overridden by its theme.
            art_style: self.players[city.owner]
                .civilization_id
                .as_deref()
                .and_then(crate::rules::civilizations::by_id)
                .map(|civilization| civilization.city_art_style)
                .unwrap_or(2),
            art_era,
            disorder,
            remembered: false,
            advice: self.ai.memory.city_advice.saved(city.id).to_saved(),
        }
    }

    // Resolve live versus remembered cities once, without cloning city state or
    // computing appearance. Minimap markers only need these borrowed records.
    fn render_city_sources(&self) -> BTreeMap<CityId, (&City, Option<&ObservedCity>)> {
        let viewer = self.viewer();
        let reveal = self.reveals_cities(viewer);
        let mut cities: BTreeMap<_, _> = self
            .observed_map
            .cities
            .iter()
            .filter(|((owner, _), (_, c))| {
                *owner == viewer
                    && self.viewer_has_seen_at(c.city.x, c.city.y)
                    && !self.viewer_sees_at(c.city.x, c.city.y)
            })
            .map(|((_, id), (_, c))| (*id, (&c.city, Some(c))))
            .collect();
        for city in &self.cities {
            if city.owner == viewer
                || self.viewer_sees_at(city.x, city.y)
                || (reveal && self.viewer_has_seen_at(city.x, city.y))
                // Its border already shows on every tile we have seen, so a
                // city founded while we were away shows too, as it stands.
                || (self.viewer_has_seen_at(city.x, city.y)
                    && !cities.contains_key(&city.id)
                    && !self
                        .observed_map
                        .cities
                        .contains_key(&(viewer, city.id)))
            {
                cities.insert(city.id, (city, None));
            }
        }
        cities
    }

    pub(crate) fn render_city_markers(&self) -> Vec<&City> {
        self.render_city_sources()
            .into_values()
            .map(|(city, _)| city)
            .collect()
    }

    pub(crate) fn render_cities(&self) -> Vec<ObservedCity> {
        self.render_cities_where(|_| true)
    }

    pub(crate) fn render_cities_where(&self, include: impl Fn(&City) -> bool) -> Vec<ObservedCity> {
        self.render_city_sources()
            .into_values()
            .filter(|(city, _)| include(city))
            .map(|(city, remembered)| {
                remembered
                    .cloned()
                    .unwrap_or_else(|| self.observed_city(city))
            })
            .collect()
    }

    pub(in crate::sim) fn remember_render_map(&mut self, visible: &[Vec<bool>]) {
        self.remember_render_positions(visible, None);
    }

    fn remember_render_positions(&mut self, visible: &[Vec<bool>], scope: Option<&[usize]>) {
        self.observed_map.revision = self.observed_map.revision.saturating_add(1);
        let revision = self.observed_map.revision;
        let mut city_snapshots = vec![None; self.cities.len()];
        let mut index_dirty = false;
        for (owner, visible) in visible.iter().enumerate() {
            if owner == BARBARIANS {
                continue;
            }
            // Looking at a now-empty city tile removes only that observer's memory.
            let _prune_profile = self
                .trace
                .profiler()
                .scope("visibility.render_memory.city_prune");
            let indexed_before =
                self.observed_map.cities.len() + self.observed_map.partial_sites.len();
            self.observed_map.cities.retain(|(viewer, _), (_, c)| {
                let index = self.map_wrap.index(c.city.x, c.city.y);
                *viewer != owner
                    || scope.is_some_and(|indices| indices.binary_search(&index).is_err())
                    || !visible[index]
            });
            self.observed_map
                .partial_sites
                .retain(|&(viewer, index), _| {
                    viewer != owner
                        || scope.is_some_and(|indices| indices.binary_search(&index).is_err())
                        || !visible[index]
                });
            index_dirty |= indexed_before
                != self.observed_map.cities.len() + self.observed_map.partial_sites.len();
            drop(_prune_profile);
            let _tile_profile = self
                .trace
                .profiler()
                .scope("visibility.render_memory.tile_snapshots");
            if let Some(indices) = scope {
                if indices.iter().any(|&index| visible[index]) {
                    let slots = self
                        .observed_map
                        .tiles
                        .player_slots_mut(owner, self.tiles.len());
                    for &index in indices {
                        if visible[index] {
                            slots[index] = Some((revision, self.tiles[index].clone()));
                        }
                    }
                }
            } else if visible.iter().any(|&is_visible| is_visible) {
                let slots = self
                    .observed_map
                    .tiles
                    .player_slots_mut(owner, self.tiles.len());
                for (index, &is_visible) in visible.iter().enumerate() {
                    if is_visible {
                        slots[index] = Some((revision, self.tiles[index].clone()));
                    }
                }
            }
            drop(_tile_profile);
            let _city_profile = self
                .trace
                .profiler()
                .scope("visibility.render_memory.city_snapshots");
            for (city_index, city) in self.cities.iter().enumerate() {
                let index = self.map_wrap.index(city.x, city.y);
                if scope.is_none_or(|indices| indices.binary_search(&index).is_ok())
                    && (visible[index] || self.reveals_cities(owner))
                {
                    let _appearance_profile = self
                        .trace
                        .profiler()
                        .scope("visibility.render_memory.city_appearance");
                    let base =
                        city_snapshots[city_index].get_or_insert_with(|| self.observed_city(city));
                    drop(_appearance_profile);
                    let mut observed = base.clone();
                    observed.remembered = true;
                    let _store_profile = self
                        .trace
                        .profiler()
                        .scope("visibility.render_memory.city_store");
                    let replaced = self
                        .observed_map
                        .cities
                        .insert((owner, city.id), (revision, observed));
                    // The owner index only reads a city's position and owner.
                    index_dirty |= replaced.is_none_or(|(_, old)| {
                        (old.city.x, old.city.y, old.city.owner) != (city.x, city.y, city.owner)
                    });
                    drop(_store_profile);
                }
            }
        }
        if index_dirty {
            self.rebuild_observed_city_index();
        }
    }

    /// Reveal a remembered map circle without granting current sight or unit
    /// vision. Freeciv's `server/maphand.c::map_show_circle` updates tile and
    /// city memories while leaving off-screen units hidden.
    pub(in crate::sim) fn show_map_circle_to_player(
        &mut self,
        owner: usize,
        x: i32,
        y: i32,
        unit_kind: UnitKind,
    ) {
        // Freeciv's map_show_circle uses the unit type's base sight radius.
        self.reveal_map_circle(owner, x, y, native_unit_vision_radius_sq(unit_kind));
    }

    pub(in crate::sim) fn reveal_map_circle(
        &mut self,
        owner: usize,
        x: i32,
        y: i32,
        radius_sq: i32,
    ) {
        if owner >= self.players.len() || owner == BARBARIANS {
            return;
        }
        let radius = radius_sq.max(0).isqrt();
        let indices = self
            .map_wrap
            .tiles_within_steps(x, y, radius)
            .into_iter()
            .filter(|(_, _, distance)| distance * distance <= radius_sq.max(0))
            .map(|(tx, ty, _)| self.map_wrap.index(tx, ty))
            .collect::<Vec<_>>();
        self.reveal_map_indices(owner, indices);
    }

    pub(super) fn reveal_map_indices(&mut self, owner: usize, mut indices: Vec<usize>) {
        // remember_render_positions uses binary_search on scoped
        // indices when storing and pruning city memories. tiles_within_steps returns
        // breadth-first order, not index order.
        indices.sort_unstable();
        let recipients = self.diplomacy.vision_recipients(owner);
        let mut remembered = vec![vec![false; self.tiles.len()]; self.players.len()];
        for &index in &indices {
            let (tx, ty) = self.map_wrap.position(index);
            for &recipient in &recipients {
                if recipient == BARBARIANS || self.has_main_sight_at(recipient, tx, ty) {
                    continue;
                }
                self.mark_known(index, recipient);
                remembered[recipient][index] = true;
            }
        }
        self.remember_render_positions(&remembered, Some(&indices));
        for seat in self.live_sight_seats() {
            for &index in &indices {
                if remembered[seat][index] {
                    self.remember_seat_owner(seat, index);
                }
            }
        }
    }

    /// `scope` (sorted tile indices) limits sharing to tiles this refresh could
    /// have changed; `None` shares everything.
    pub(in crate::sim) fn share_render_memory(&mut self, scope: Option<&[usize]>) {
        // Map-reveal effects can grant knowledge without direct sight. Capture
        // snapshots for direct reveals before moving any private knowledge.
        let revealers: Vec<_> = (0..self.players.len())
            .filter(|&owner| owner != BARBARIANS && self.reveals_map(owner))
            .collect();
        for (index, tile) in self
            .tiles
            .iter()
            .enumerate()
            .filter(|_| !revealers.is_empty())
        {
            for &owner in &revealers {
                if self.observed_map.tiles.contains_key(&(owner, index)) {
                    continue;
                }
                self.observed_map
                    .tiles
                    .insert((owner, index), (self.observed_map.revision, tile.clone()));
            }
        }
        // Sharing transfers historical knowledge as well as current sight.
        let shares: Vec<_> = (0..self.players.len())
            .flat_map(|giver| {
                self.diplomacy
                    .vision_recipients(giver)
                    .into_iter()
                    .filter(move |receiver| *receiver != giver)
                    .map(move |receiver| (giver, receiver))
            })
            .collect();
        for (giver, receiver) in shares {
            self.transfer_map_observations_in(giver, receiver, TreatyMap::World, |_| true, scope);
        }
    }

    pub(in crate::sim) fn transfer_map_observations(
        &mut self,
        giver: usize,
        receiver: usize,
        map: TreatyMap,
        include: impl Fn(usize) -> bool,
    ) {
        self.transfer_map_observations_in(giver, receiver, map, include, None);
    }

    /// With a sorted `scope`, only those tiles are examined (in the same
    /// ascending order a full range scan would visit them).
    fn transfer_map_observations_in(
        &mut self,
        giver: usize,
        receiver: usize,
        map: TreatyMap,
        include: impl Fn(usize) -> bool,
        scope: Option<&[usize]>,
    ) {
        if giver == receiver || receiver == BARBARIANS {
            return;
        }
        let wanted = |index: usize, revision: u64| {
            let tile = &self.tiles[index];
            include(index)
                && tile.known_by[giver]
                && map.includes(tile, giver)
                && !self.seat_sees(receiver, index)
                && self
                    .observed_map
                    .tiles
                    .get(&(receiver, index))
                    .is_none_or(|old| !tile.known_by[receiver] || old.0 < revision)
        };
        let tiles: Vec<_> = match scope {
            Some(scope) => scope
                .iter()
                .filter_map(|&index| {
                    let entry = self.observed_map.tiles.get(&(giver, index))?;
                    wanted(index, entry.0).then(|| (index, entry.clone()))
                })
                .collect(),
            None => self
                .observed_map
                .tiles
                .iter_player(giver)
                .filter(|(index, (revision, _))| wanted(*index, *revision))
                .map(|(index, entry)| (index, entry.clone()))
                .collect(),
        };

        let mut transferred = std::collections::BTreeSet::new();
        for (index, entry) in tiles {
            self.mark_known(index, receiver);
            if self.holds_live_sight(receiver) {
                self.set_seat_last_seen_owner(receiver, index, entry.1.owner);
            }
            self.observed_map.tiles.insert((receiver, index), entry);
            transferred.insert(index);
        }
        if transferred.is_empty() {
            return;
        }
        for &index in &transferred {
            if let Some(&owner) = self.observed_map.partial_sites.get(&(giver, index)) {
                self.observed_map
                    .partial_sites
                    .insert((receiver, index), owner);
            } else {
                self.observed_map.partial_sites.remove(&(receiver, index));
            }
        }
        // A newer observation of an empty tile must also clear a stale city.
        self.observed_map.cities.retain(|(viewer, _), (_, city)| {
            *viewer != receiver
                || !transferred.contains(&self.map_wrap.index(city.city.x, city.city.y))
        });
        let cities: Vec<_> = self
            .observed_map
            .cities
            .iter()
            .filter(|((owner, _), (_, c))| {
                *owner == giver && transferred.contains(&self.map_wrap.index(c.city.x, c.city.y))
            })
            .map(|((_, id), entry)| (*id, entry.clone()))
            .collect();
        for (id, city) in cities {
            self.observed_map.cities.insert((receiver, id), city);
        }
        self.rebuild_observed_city_index();
    }

    pub(in crate::sim) fn valid_render_memory(&self) -> bool {
        self.observed_map
            .tiles
            .iter()
            .all(|((owner, index), (revision, tile))| {
                owner < self.players.len()
                    && index < self.tiles.len()
                    && *revision <= self.observed_map.revision
                    && tile.owner.is_none_or(|owner| owner < self.players.len())
            })
            && self
                .observed_map
                .cities
                .iter()
                .all(|(&(viewer, id), (revision, observed))| {
                    let city = &observed.city;
                    viewer < self.players.len()
                        && city.owner < self.players.len()
                        && id == city.id
                        && id > CityId::new(0)
                        && id < self.ids.city_bound()
                        && (0..self.map_wrap.width()).contains(&city.x)
                        && (0..self.map_wrap.height()).contains(&city.y)
                        && city.size > 0
                        && *revision <= self.observed_map.revision
                        && observed.remembered
                        && observed.art_style < 5
                        && observed.art_era < 4
                })
    }
}

struct VisionRequirementContext<'a> {
    simulation: &'a Simulation,
    owner: usize,
    unit: Option<UnitKind>,
    tile: Option<(i32, i32)>,
}

impl RequirementContext for VisionRequirementContext<'_> {
    fn is_present(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError> {
        let unsupported = || RequirementEvaluationError::Unsupported {
            kind: requirement.kind.name().to_owned(),
            name: requirement.name.clone(),
        };
        match requirement.kind {
            RequirementKind::Tech if requirement.range == RequirementRange::Player => {
                let tech = match &requirement.name {
                    _ if matches!(
                        requirement.resolved,
                        Some(ResolvedRequirementValue::Tech(_))
                    ) =>
                    {
                        match requirement.resolved {
                            Some(ResolvedRequirementValue::Tech(tech)) => tech,
                            _ => unreachable!(),
                        }
                    }
                    RequirementValue::String(name) => Tech::all()
                        .find(|tech| tech.name().eq_ignore_ascii_case(name))
                        .ok_or_else(unsupported)?,
                    _ => return Err(unsupported()),
                };
                Ok(self.simulation.has_tech(self.owner, tech))
            }
            RequirementKind::Building if requirement.range == RequirementRange::Player => {
                let building = match &requirement.name {
                    _ if matches!(
                        requirement.resolved,
                        Some(ResolvedRequirementValue::Building(_))
                    ) =>
                    {
                        match requirement.resolved {
                            Some(ResolvedRequirementValue::Building(building)) => building,
                            _ => unreachable!(),
                        }
                    }
                    RequirementValue::String(name) => Building::all()
                        .find(|building| building.data().name.eq_ignore_ascii_case(name))
                        .ok_or_else(unsupported)?,
                    _ => return Err(unsupported()),
                };
                Ok(self.simulation.has_active_wonder(self.owner, building))
            }
            RequirementKind::Extra if requirement.range == RequirementRange::Tile => {
                let name = match &requirement.name {
                    RequirementValue::String(name) => name.as_str(),
                    _ => return Err(unsupported()),
                };
                let (x, y) = self.tile.ok_or_else(unsupported)?;
                Ok(match name.to_ascii_lowercase().as_str() {
                    "fortress" => self
                        .simulation
                        .tile(x, y)
                        .base
                        .is_some_and(Base::has_fortress),
                    "airbase" => self.simulation.tile(x, y).base == Some(Base::Airbase),
                    _ => return Err(unsupported()),
                })
            }
            RequirementKind::Terrain if requirement.range == RequirementRange::Tile => {
                let (x, y) = self.tile.ok_or_else(unsupported)?;
                match &requirement.name {
                    _ if matches!(
                        requirement.resolved,
                        Some(ResolvedRequirementValue::Terrain(_))
                    ) =>
                    {
                        match requirement.resolved {
                            Some(ResolvedRequirementValue::Terrain(expected)) => {
                                Ok(expected == self.simulation.tile(x, y).terrain)
                            }
                            _ => unreachable!(),
                        }
                    }
                    RequirementValue::String(name) => {
                        Ok(name.eq_ignore_ascii_case(self.simulation.tile(x, y).terrain.name()))
                    }
                    _ => Err(unsupported()),
                }
            }
            RequirementKind::UnitClassFlag if requirement.range == RequirementRange::Local => {
                let name = match &requirement.name {
                    RequirementValue::String(name) => name.as_str(),
                    _ => return Err(unsupported()),
                };
                let unit = self.unit.ok_or_else(unsupported)?;
                Ok(name.eq_ignore_ascii_case("Ground") && unit.unit_class().is_ground())
            }
            _ => Err(unsupported()),
        }
    }
}

impl EffectContext for VisionRequirementContext<'_> {
    fn multiplier_percent(&self, _multiplier: &str) -> Option<i64> {
        None
    }
}

/// Upper bound on what `UnitVisionRadiusSq` effects can add to any unit.
fn max_unit_vision_bonus_sq() -> i32 {
    static BOUND: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *BOUND.get_or_init(|| {
        let effects = || {
            crate::rules::engine_rules::RulesetData::campaign_default()
                .effects
                .iter()
                .filter(|effect| effect.kind == EffectKind::UnitVisionRadiusSq)
        };
        // A scaled effect has no fixed ceiling, so it disables the shortcut.
        if effects().any(|effect| effect.multiplier.is_some()) {
            return i32::MAX / 2;
        }
        let total: i64 = effects().map(|effect| effect.value.max(0)).sum();
        i32::try_from(total).map_or(i32::MAX / 2, |total| total.min(i32::MAX / 2))
    })
}

fn native_unit_vision_radius_sq(kind: UnitKind) -> i32 {
    // Radar sees two tiles in all directions; ordinary native sight sees one.
    if kind.conquests_rule().has_capability(Capability::Radar) {
        8
    } else {
        2
    }
}

fn detects_submarine(kind: UnitKind) -> bool {
    kind.conquests_rule().detects_submarine()
}

fn native_unit_vision_layer(kind: UnitKind) -> UnitVisionLayer {
    if kind.conquests_rule().has_capability(Capability::Submarine) {
        UnitVisionLayer::Subsurface
    } else {
        // Stealth affects air interception, not surface invisibility.
        UnitVisionLayer::Main
    }
}

#[cfg(test)]
fn ruleset_unit_vision_radius_sq(
    _ruleset: &crate::rules::engine_rules::RulesetData,
    kind: UnitKind,
) -> i32 {
    native_unit_vision_radius_sq(kind)
}

#[cfg(test)]
mod tests;
