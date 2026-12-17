//! Unit movement, routes, activities, combat entry, and transport interactions.
//!
//! This module is the shared rules layer for direct moves and automated goto
//! execution. It validates map adjacency and terrain/ownership constraints,
//! spends movement points, updates unit positions, and invokes combat or
//! boarding logic when a step encounters another object (combat resolution
//! lives in `military::combat`). Child modules isolate activity progress,
//! goto/patrol order execution (`orders`), unit capture and bounce
//! (`capture`), zones of control (`zoc`), route search, sentry wake-ups, and
//! cargo handling.
//!
//! Movement costs and available movement must stay consistent with pathfinding
//! and UI previews. Turn phase ordering can restore or consume movement at
//! different points, so avoid treating `moves_left` as a simple per-frame cap.

use crate::rules::engine_rules::ActionId;
use crate::sim::CityId;
#[cfg(test)]
use crate::sim::HUMAN;
use crate::sim::UnitId;
use crate::sim::movement_rules::{MovementRules, MovementTile, campaign_move_fragments};
use crate::sim::{
    City, EIGHT_WAY_DIRS, EffectKind, MoveResult, Simulation, Terrain, Tile, Unit, UnitKind,
    UnitOrder, UnitState, VisualEvent, WorkKind, lifecycle,
};
use crate::world::topology::{EightWayDirection, MapOffset, TilePos};
use std::collections::BTreeMap;

mod activities;
mod capture;
mod interrupts;
mod orders;
mod refusals;
mod routes;
mod sentry;
mod transports;
mod zoc;
use std::{cmp::Reverse, collections::BinaryHeap, sync::OnceLock};
#[cfg(any(test, feature = "desktop"))]
pub use transports::TransportAction;

#[allow(dead_code)]
pub(in crate::sim) struct WorkerRouteZoneCache {
    city_owners: Vec<Option<usize>>,
    city_indices: Vec<Option<usize>>,
    enemy_zoc: Vec<Option<bool>>,
    allied_unit: Vec<Option<bool>>,
    enemy_zoc_hits: u64,
    allied_unit_hits: u64,
    stacks: Option<RouteStacks>,
}

/// What one owner's route search needs to know about the units on each tile,
/// gathered in a single pass over the unit list.
#[allow(dead_code)]
struct RouteStacks {
    owner: usize,
    occupied: Vec<bool>,
    /// A unit with military access to the owner stands here.
    friendly: Vec<bool>,
    /// A unit that projects a zone of control against the owner stands here.
    zoc_source: Vec<bool>,
}

#[derive(Clone, Copy)]
pub(in crate::sim) struct StepMovementProfile {
    class: crate::sim::unit_catalog::UnitClass,
    ignores_terrain: bool,
    coast_strict: bool,
    can_occupy_city: bool,
}

/// Whole movement points from the rules catalog.
struct MovePoints(i32);

impl MovePoints {
    fn fragments(self) -> MoveFragments {
        MoveFragments(self.0 * campaign_move_fragments())
    }
}

/// Movement budget or cost measured in campaign fragments.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(in crate::sim) struct MoveFragments(i32);

impl std::ops::Add for MoveFragments {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl MoveFragments {
    pub(in crate::sim) const fn new(value: i32) -> Self {
        Self(value)
    }

    pub(in crate::sim) const fn get(self) -> i32 {
        self.0
    }

    /// Exhaust this turn before replenishing on the next step.
    pub(in crate::sim) fn spend_step(self, cost: Self) -> Self {
        Self(self.0 - cost.min(self).0)
    }

    fn remaining_after(self, spent: Self, allowance: Self) -> Self {
        Self(remaining_moves_after(spent.0, self.0, allowance.0))
    }

    /// Count the departure turn and any additional full or partial turns.
    /// Callers handle an already occupied destination separately.
    pub(in crate::sim) fn travel_turns(self, first: Self, allowance: Self) -> u32 {
        1 + self.additional_turns(first, allowance)
    }

    /// Count only the turns after departure, as when ranking landing sites.
    pub(in crate::sim) fn additional_turns(self, first: Self, allowance: Self) -> u32 {
        let later = self.0.saturating_sub(first.0.max(0)).max(0) as u32;
        later.div_ceil(allowance.0.max(1) as u32)
    }
}

/// Move fragments remaining for the current turn after spending `spent`
/// fragments starting from `moves_left` with per-turn move rate `allowance`.
pub(in crate::sim) fn remaining_moves_after(spent: i32, moves_left: i32, allowance: i32) -> i32 {
    if spent < moves_left {
        moves_left - spent
    } else {
        allowance - (spent - moves_left.max(0)) % allowance
    }
}

impl StepMovementProfile {
    fn new(
        kind: UnitKind,
        class: crate::sim::unit_catalog::UnitClass,
        can_occupy_city: bool,
    ) -> Self {
        let caps = crate::sim::native_unit_rules::get(kind);
        Self {
            class,
            ignores_terrain: caps.ignores_terrain,
            coast_strict: caps.coast_strict,
            can_occupy_city,
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::sim) struct WorkerRouteMovementProfile {
    pub(in crate::sim) step: StepMovementProfile,
    #[allow(dead_code)]
    ignores_zoc: bool,
    pub(in crate::sim) unknown_tile_cost: i32,
}

impl WorkerRouteZoneCache {
    pub(in crate::sim) fn new(sim: &Simulation) -> Self {
        let mut city_owners = vec![None; sim.tiles.len()];
        let mut city_indices = vec![None; sim.tiles.len()];
        for (city_index, city) in sim.cities.iter().enumerate() {
            let tile = sim.map_wrap.index(city.x, city.y);
            city_owners[tile] = Some(city.owner);
            city_indices[tile] = Some(city_index);
        }
        Self {
            city_owners,
            city_indices,
            enemy_zoc: vec![None; sim.tiles.len()],
            allied_unit: vec![None; sim.tiles.len()],
            enemy_zoc_hits: 0,
            allied_unit_hits: 0,
            stacks: None,
        }
    }

    /// Route searches run where no per-tile unit index exists, so asking for
    /// the units on a tile scans the whole unit list. Index them once instead.
    #[allow(dead_code)]
    fn stacks(&mut self, sim: &Simulation, owner: usize) -> &RouteStacks {
        if self
            .stacks
            .as_ref()
            .is_none_or(|stacks| stacks.owner != owner)
        {
            let mut stacks = RouteStacks {
                owner,
                occupied: vec![false; sim.tiles.len()],
                friendly: vec![false; sim.tiles.len()],
                zoc_source: vec![false; sim.tiles.len()],
            };
            for unit in &sim.units {
                let tile = sim.map_wrap.index(unit.x, unit.y);
                stacks.occupied[tile] = true;
                if sim.diplomacy.military_access(owner, unit.owner) {
                    stacks.friendly[tile] = true;
                } else if unit.transport.is_none() && Simulation::unit_projects_zoc(unit.kind) {
                    stacks.zoc_source[tile] = true;
                }
            }
            self.stacks = Some(stacks);
        }
        self.stacks.as_ref().expect("route stacks were just built")
    }

    pub(in crate::sim) fn cache_hits(&self) -> (u64, u64) {
        (self.enemy_zoc_hits, self.allied_unit_hits)
    }

    pub(in crate::sim) fn city_at<'a>(
        &self,
        sim: &'a Simulation,
        x: i32,
        y: i32,
    ) -> Option<&'a City> {
        self.city_indices[sim.map_wrap.index(x, y)].and_then(|index| sim.cities.get(index))
    }

    pub(in crate::sim) fn foreign_city_at(
        &self,
        sim: &Simulation,
        owner: usize,
        index: usize,
    ) -> bool {
        self.city_owners[index]
            .is_some_and(|city_owner| !sim.diplomacy.military_access(owner, city_owner))
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct RouteTile {
    pub(in crate::sim) terrain: Terrain,
    pub(in crate::sim) road: bool,
    pub(in crate::sim) railroad: bool,
    pub(in crate::sim) river: bool,
    pub(in crate::sim) city_owner: Option<usize>,
}

#[cfg(test)]
impl RouteTile {
    pub(in crate::sim) fn is_water(self) -> bool {
        self.terrain.is_water()
    }
}

impl From<&Tile> for RouteTile {
    fn from(tile: &Tile) -> Self {
        Self {
            terrain: tile.terrain,
            road: tile.road,
            railroad: tile.railroad,
            river: tile.river,
            city_owner: None,
        }
    }
}

impl Unit {
    fn work_key(&self) -> Option<(i32, i32, WorkKind)> {
        self.work_kind.map(|kind| (self.x, self.y, kind))
    }

    pub(in crate::sim) fn clear_work(&mut self) {
        self.work_kind = None;
        self.work_left = 0;
        self.work_done = 0;
    }
}

impl Simulation {
    pub(in crate::sim) fn transfer_unit(
        &mut self,
        victim: &Unit,
        owner: usize,
        home: Option<CityId>,
    ) -> UnitId {
        self.refresh_diplomatic_contact_at(owner, victim.x, victim.y);
        self.units.retain(|unit| unit.id != victim.id);
        self.trace
            .unit_removed(self.turn, victim, lifecycle::UnitRemoval::Transferred);
        self.discard_unit_ai(victim.id);
        self.spawn_unit_with_origin(
            owner,
            victim.kind,
            victim.x,
            victim.y,
            lifecycle::UnitOrigin::Transferred {
                previous_owner: victim.owner,
                previous_unit_id: victim.id,
            },
        );
        let gained = self.units.last_mut().unwrap();
        gained.hp = victim.hp;
        gained.nationality = victim.nationality;
        gained.fuel = victim.fuel;
        gained.set_experience_rank(victim.veteran);
        gained.paradropped = victim.paradropped;
        gained.moves_left = victim.moves_left;
        gained.home_city = home;
        gained.home_order = gained.id.get();
        gained.id
    }

    pub(crate) fn unit_move_rate(&self, unit: &Unit) -> i32 {
        self.movement_allowance(unit).get()
    }

    pub(in crate::sim) fn movement_allowance(&self, unit: &Unit) -> MoveFragments {
        if unit.kind == UnitKind::Army {
            return MoveFragments::new(self.army_move_rate(unit));
        }
        if unit.kind.is_fixed_wing_aircraft() {
            // Civ III fixed-wing aircraft have a one-mission-per-turn action
            // budget; mission radius is governed by operational_range/rebase_range.
            return MovePoints(1).fragments();
        }
        if unit.kind.is_air_domain() {
            // Air-domain units that are not fixed-wing (helicopters) execute
            // within their source range. Missiles are land-domain in the BIQ
            // and keep their unit move rate here.
            return MovePoints(unit.kind.operational_range().max(1)).fragments();
        }
        // Damage slows no one (`0x5dceb0`).
        let base = MovePoints(unit.kind.stats().moves).fragments()
            + MoveFragments::new(unit.veteran_move_bonus());
        let context = crate::sim::action_rules::SimulationRequirementContext::for_unit(self, unit);
        let effect_bonus = context.move_bonus(unit.kind);
        let rate = base
            + MovePoints(
                i32::try_from(effect_bonus).expect("campaign C2C3 movement bonus fits in i32"),
            )
            .fragments();
        // Civ III: Seafaring ships move faster (Civilopedia `GCON_Strengths`;
        // the amount is an owner decision).
        let naval = unit.kind.is_naval();
        let rate = if naval
            && self
                .ai_civilization(unit.owner)
                .is_some_and(|civ| civ.seafaring)
        {
            rate + MovePoints(crate::rules::native::TRAIT_ADVANTAGES.seafaring_ship_moves)
                .fragments()
        } else {
            rate
        };
        // The Great Lighthouse and Magellan's Voyage share one bonus: the
        // program asks whether the nation has either (`0x5dcef4`).
        let faster = naval
            && [
                crate::sim::Building::LIGHTHOUSE,
                crate::sim::Building::MAGELLANS_EXPEDITION,
            ]
            .into_iter()
            .any(|wonder| self.has_active_wonder(unit.owner, wonder));
        rate + MovePoints(i32::from(faster)).fragments()
    }

    pub(in crate::sim) fn live_route_tile(&self, x: i32, y: i32) -> RouteTile {
        let mut tile = RouteTile::from(self.tile(x, y));
        tile.city_owner = self.city_at(x, y).map(|city| city.owner);
        tile
    }

    /// The route facts `observer` knows about a tile: live under its current
    /// sight, else its last observation; `None` for a tile it never saw.
    pub(in crate::sim) fn observed_route_tile(
        &self,
        observer: usize,
        x: i32,
        y: i32,
    ) -> Option<RouteTile> {
        let mut route = RouteTile::from(self.known_tile_for(observer, x, y)?);
        route.city_owner = self.observed_city_owner(observer, x, y);
        Some(route)
    }

    /// The cost of `unit` stepping to (x, y) as `observer` sees the map.
    pub(in crate::sim) fn observed_move_cost_with_profile(
        &self,
        observer: usize,
        unit: &Unit,
        x: i32,
        y: i32,
        dest: Option<RouteTile>,
        profile: &StepMovementProfile,
    ) -> Option<i32> {
        let kind = unit.kind;
        if kind.is_aircraft() {
            return Some(campaign_move_fragments());
        }
        let class = profile.class;
        let destination_known = dest.is_some();
        let destination = dest.unwrap_or(RouteTile {
            terrain: if kind.is_naval() {
                Terrain::Ocean
            } else {
                Terrain::Mountains
            },
            road: false,
            railroad: false,
            river: false,
            city_owner: None,
        });
        let source = self.observed_route_tile(observer, unit.x, unit.y);
        let to_movement_tile = |tile: RouteTile, x: i32, y: i32, known: bool| {
            MovementTile::new(
                tile.terrain,
                tile.road,
                tile.railroad,
                tile.river,
                known
                    .then(|| self.known_or_live_tile(observer, x, y).base)
                    .flatten(),
            )
        };
        let from = source.map_or_else(
            || MovementTile::new(Terrain::Mountains, false, false, false, None),
            |tile| to_movement_tile(tile, unit.x, unit.y, true),
        );
        let to = to_movement_tile(destination, x, y, destination_known);
        let destination_native = self.cached_movement_native_to_class(to, class);
        if destination_known
            && destination.city_owner.is_none()
            && profile.coast_strict
            && !self.safe_ocean_at(x, y, Some(observer))
        {
            return None;
        }
        if destination_known && kind.is_naval() {
            let native = destination_native;
            let port = destination
                .city_owner
                .is_some_and(|owner| self.diplomacy.military_access(owner, unit.owner))
                && self.map_wrap.eight_way_neighbors(x, y).any(|(nx, ny)| {
                    self.observed_route_tile(observer, nx, ny)
                        .is_none_or(|tile| {
                            self.cached_movement_native_to_class(
                                MovementTile::new(
                                    tile.terrain,
                                    tile.road,
                                    tile.railroad,
                                    tile.river,
                                    self.known_or_live_tile(observer, nx, ny).base,
                                ),
                                class,
                            )
                        })
                });
            if !native && !port {
                return None;
            }
        } else if destination_known {
            let city_access = destination.city_owner.is_some_and(|owner| {
                self.diplomacy.military_access(owner, unit.owner)
                    || (self.at_war(owner, unit.owner)
                        || self.opens_war_on(unit.owner, unit.kind, owner))
                        && profile.can_occupy_city
            });
            if !destination_native && !city_access {
                return None;
            }
        }
        if destination_known
            && self.wheels_need_road(
                unit.owner,
                kind,
                self.known_or_live_tile(observer, unit.x, unit.y),
                (x, y),
                self.known_or_live_tile(observer, x, y),
            )
        {
            return None;
        }
        if destination_known
            && self.corner_stops_ship(kind, (unit.x, unit.y), (x, y), |x, y| {
                self.observed_route_tile(observer, x, y)
                    .map(|tile| tile.terrain.is_water())
            })
        {
            return None;
        }
        let restricted = [(unit.x, unit.y), (x, y)].into_iter().any(|(tx, ty)| {
            self.observed_route_tile(observer, tx, ty).is_some()
                && self
                    .known_or_live_tile(observer, tx, ty)
                    .owner
                    .is_some_and(|owner| self.roads_closed_to(unit.owner, owner))
        });
        // Never consult live roads hidden behind fog.
        let restricted = restricted
            || (destination_known
                && self
                    .known_tile_for(observer, unit.x, unit.y)
                    .zip(self.known_tile_for(observer, x, y))
                    .is_some_and(|(bank, far_bank)| {
                        self.unbridged_crossing(unit.owner, bank, far_bank, || {
                            self.river_direction((unit.x, unit.y), (x, y))
                        })
                    }));
        let mut cost = super::pf_actions::MovementCache.step_cost(
            from,
            to,
            class,
            self.movement_is_cardinal((unit.x, unit.y), (x, y)),
            restricted,
            profile.ignores_terrain,
        );
        cost = crate::sim::movement_rules::easy_terrain_cost(kind, to.terrain, cost);
        if destination_known
            && self.step_ends_moves(
                unit.owner,
                kind,
                self.known_or_live_tile(observer, unit.x, unit.y),
                self.known_or_live_tile(observer, x, y),
            )
        {
            cost = cost.max(unit.moves_left);
        }
        Some(cost)
    }

    /// A unit attacks once a turn, unless it has Blitz.
    pub(in crate::sim) fn may_attack_again(unit: &Unit) -> bool {
        !unit.attacked
            || unit
                .kind
                .conquests_rule()
                .has_capability(crate::rules::unit_capabilities::Capability::Blitz)
    }

    pub(in crate::sim) fn river_direction(
        &self,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Option<usize> {
        (0..crate::sim::topology::EIGHT_WAY_DIRS.len())
            .find(|&dir| self.map_wrap.eight_way_neighbor(from.0, from.1, dir) == Some(to))
    }

    /// Whether a step between two land tiles crosses the river between them.
    pub(in crate::sim) fn step_crosses_river(
        source: &Tile,
        dest: &Tile,
        direction: impl FnOnce() -> Option<usize>,
    ) -> bool {
        if source.terrain.is_water() || dest.terrain.is_water() {
            return false;
        }
        if source.river_edges != 0 || dest.river_edges != 0 {
            direction().is_some_and(|dir| (source.river_edges & (1 << dir)) != 0)
        } else {
            source.river || dest.river
        }
    }

    /// An unbridged edge suppresses infrastructure rates. The usual
    /// destination terrain cost and unit movement abilities still apply.
    pub(in crate::sim) fn unbridged_crossing(
        &self,
        owner: usize,
        source: &Tile,
        dest: &Tile,
        direction: impl FnOnce() -> Option<usize>,
    ) -> bool {
        (source.road || source.railroad)
            && (dest.road || dest.railroad)
            && Self::step_crosses_river(source, dest, direction)
            && !self.has_tech(owner, crate::sim::Tech::ENGINEERING)
    }

    /// Whether `host`'s land keeps its roads and railroads from `mover`: any
    /// foreign land without Right of Passage (Civilopedia `GCON_Movement`,
    /// `0x58ce5d`). Peace alone is not enough.
    pub(in crate::sim) fn roads_closed_to(&self, mover: usize, host: usize) -> bool {
        !self.diplomacy.military_access(mover, host) && !self.diplomacy.passage_granted(host, mover)
    }

    /// `roads_closed_to` for every nation, one bit each, for path searches.
    pub(in crate::sim) fn closed_road_mask(&self, mover: usize) -> u64 {
        (0..self.players.len().min(64))
            .filter(|&host| self.roads_closed_to(mover, host))
            .fold(0, |mask, host| mask | 1 << host)
    }

    /// Whether the step takes every move the unit has left: into a Barricade
    /// or from a ship at sea onto land (`0x5c7f3d`).
    pub(in crate::sim) fn step_ends_moves(
        &self,
        owner: usize,
        kind: UnitKind,
        source: &Tile,
        dest: &Tile,
    ) -> bool {
        let lands = source.terrain.is_water()
            && !dest.terrain.is_water()
            && !kind.is_naval()
            && !kind.is_aircraft();
        lands || self.barricade_ends_move(owner, kind, dest)
    }

    /// Whether a ship's step from water to water squeezes between two land
    /// tiles that touch at a corner (`0x5dbb50`). One water tile beside the
    /// corner is enough. `water` tells whether a tile is, and an unknown one
    /// does not stop it.
    pub(in crate::sim) fn corner_stops_ship(
        &self,
        kind: UnitKind,
        from: (i32, i32),
        to: (i32, i32),
        water: impl Fn(i32, i32) -> Option<bool>,
    ) -> bool {
        let land = |(x, y): (i32, i32)| water(x, y) == Some(false);
        if !kind.is_naval() || land(from) || land(to) || self.movement_is_cardinal(from, to) {
            return false;
        }
        let mut flanks = self
            .map_wrap
            .eight_way_neighbors(from.0, from.1)
            .filter(|&at| self.movement_is_cardinal(from, at) && self.movement_is_cardinal(at, to))
            .peekable();
        flanks.peek().is_some() && flanks.all(land)
    }

    /// Whether the step is closed to a wheeled unit: rough terrain, unless
    /// both tiles have a road or its own city stands there (`0x5dbe89`).
    pub(in crate::sim) fn wheels_need_road(
        &self,
        owner: usize,
        kind: UnitKind,
        source: &Tile,
        (x, y): (i32, i32),
        dest: &Tile,
    ) -> bool {
        MovementRules::campaign_unit_class(kind) == crate::sim::unit_catalog::UnitClass::BigLand
            && !dest.terrain.is_water()
            && !((source.road || source.railroad) && (dest.road || dest.railroad))
            && !self.cached_movement_native_to_class(
                MovementTile::new(dest.terrain, false, false, false, None),
                crate::sim::unit_catalog::UnitClass::BigLand,
            )
            && !self.city_at(x, y).is_some_and(|city| city.owner == owner)
    }

    /// Entering a Barricade takes all the moves a ground unit has left, except
    /// in its own territory or that of a civilization that granted it Right
    /// of Passage (Civilopedia `TFRM_Barricade`). Shared by live moves and
    /// every path cost, as the river rule above.
    pub(in crate::sim) fn barricade_ends_move(
        &self,
        owner: usize,
        kind: UnitKind,
        dest: &Tile,
    ) -> bool {
        dest.base == Some(crate::sim::Base::Barricade)
            && !kind.is_aircraft()
            && !dest.owner.is_some_and(|host| {
                self.diplomacy.military_access(owner, host)
                    || self.diplomacy.passage_granted(host, owner)
            })
    }

    pub(in crate::sim) fn movement_cost_for(&self, unit: &Unit, nx: i32, ny: i32) -> Option<i32> {
        self.movement_cost_for_step(unit, nx, ny, None)
    }

    pub(in crate::sim) fn step_movement_profile(&self, kind: UnitKind) -> StepMovementProfile {
        let (class, data) = MovementRules::campaign_unit_movement_data(kind);
        StepMovementProfile::new(kind, *class, data.can_occupy_city)
    }

    pub(in crate::sim) fn movement_cost_with_profile(
        &self,
        unit: &Unit,
        nx: i32,
        ny: i32,
        profile: &StepMovementProfile,
    ) -> Option<i32> {
        self.movement_cost_for_step(unit, nx, ny, Some(profile))
    }

    pub(in crate::sim) fn raw_move_cost_with_profile(
        &self,
        unit: &Unit,
        nx: i32,
        ny: i32,
        profile: &StepMovementProfile,
    ) -> i32 {
        self.raw_move_cost_for_class(unit, nx, ny, profile.class, profile.ignores_terrain)
    }

    pub(in crate::sim) fn worker_route_destination_accessible(
        &self,
        unit: &Unit,
        nx: i32,
        ny: i32,
        cache: &WorkerRouteZoneCache,
        profile: &WorkerRouteMovementProfile,
    ) -> bool {
        self.movement_destination_accessible(
            unit,
            nx,
            ny,
            profile.step.class,
            Some(cache),
            Some(&profile.step),
        )
    }

    /// The cost of one worker-route step. `remaining` is the moves the unit
    /// has left when it reaches `from` on the route. A Barricade spends all of them, exactly as a live move spends `moves_left`.
    #[expect(
        clippy::too_many_arguments,
        reason = "The indexed route step carries the route state a live move reads from the unit."
    )]
    pub(in crate::sim) fn worker_route_step_cost(
        &self,
        unit: &Unit,
        from: usize,
        to: usize,
        direction: usize,
        closed_roads: u64,
        remaining: i32,
        profile: &WorkerRouteMovementProfile,
    ) -> i32 {
        let source = &self.tiles[from];
        let destination = &self.tiles[to];
        let restricted = [source.owner, destination.owner]
            .into_iter()
            .flatten()
            .any(|owner| owner < 64 && closed_roads & (1_u64 << owner) != 0);
        let restricted = restricted
            || self.unbridged_crossing(unit.owner, source, destination, || Some(direction));
        let mut cost = super::pf_actions::MovementCache.step_cost(
            MovementTile::from(source),
            MovementTile::from(destination),
            profile.step.class,
            Self::movement_direction_is_cardinal(direction),
            restricted,
            profile.step.ignores_terrain,
        );
        cost = crate::sim::movement_rules::easy_terrain_cost(unit.kind, destination.terrain, cost);
        if self.step_ends_moves(unit.owner, unit.kind, source, destination) {
            cost = cost.max(remaining);
        }
        cost
    }

    fn movement_cost_for_step(
        &self,
        unit: &Unit,
        nx: i32,
        ny: i32,
        profile: Option<&StepMovementProfile>,
    ) -> Option<i32> {
        if unit.kind.is_aircraft() {
            return Some(campaign_move_fragments());
        }
        let class = profile.map_or_else(
            || MovementRules::campaign_unit_class(unit.kind),
            |profile| profile.class,
        );
        let ignores_terrain = profile.map_or_else(
            || crate::sim::native_unit_rules::get(unit.kind).ignores_terrain,
            |profile| profile.ignores_terrain,
        );
        let wheels_stop = self.wheels_need_road(
            unit.owner,
            unit.kind,
            self.tile(unit.x, unit.y),
            (nx, ny),
            self.tile(nx, ny),
        );
        let stopped = wheels_stop
            || self.corner_stops_ship(unit.kind, (unit.x, unit.y), (nx, ny), |x, y| {
                Some(self.tile(x, y).terrain.is_water())
            });
        (!stopped && self.movement_destination_accessible(unit, nx, ny, class, None, profile))
            .then(|| self.raw_move_cost_for_class(unit, nx, ny, class, ignores_terrain))
    }

    fn movement_destination_accessible(
        &self,
        unit: &Unit,
        nx: i32,
        ny: i32,
        class: crate::sim::unit_catalog::UnitClass,
        city_cache: Option<&WorkerRouteZoneCache>,
        profile: Option<&StepMovementProfile>,
    ) -> bool {
        let coast_strict = profile.map_or_else(
            || crate::sim::native_unit_rules::get(unit.kind).coast_strict,
            |profile| profile.coast_strict,
        );
        let dest = self.tile(nx, ny);
        // AI and automated ships keep out of water where they could be lost
        // at sea (see sea_hazard); a player's own orders may still take the
        // risk, as in Civ III.
        if unit.kind.is_naval()
            && (self.is_classic(unit.owner) || unit.automated)
            && self.water_unsafe_for(unit.owner, unit.kind, dest.terrain)
        {
            return false;
        }
        let destination_native =
            self.cached_movement_native_to_class(MovementTile::from(dest), class);
        if destination_native && !coast_strict {
            return true;
        }
        let city =
            city_cache.map_or_else(|| self.city_at(nx, ny), |cache| cache.city_at(self, nx, ny));
        if city.is_none() && coast_strict && !self.safe_ocean_at(nx, ny, None) {
            return false;
        }
        if unit.kind.is_naval() {
            return destination_native
                || city.is_some_and(|city| {
                    self.diplomacy.military_access(city.owner, unit.owner)
                        && self.naval_city_access(city, unit.kind)
                });
        }
        let can_occupy_city = profile.map_or_else(
            || {
                MovementRules::campaign_unit_movement_data(unit.kind)
                    .1
                    .can_occupy_city
            },
            |profile| profile.can_occupy_city,
        );
        let city_access = city.is_some_and(|city| {
            self.diplomacy.military_access(city.owner, unit.owner)
                || (self.at_war(city.owner, unit.owner)
                    || self.opens_war_on(unit.owner, unit.kind, city.owner))
                    && can_occupy_city
        });
        destination_native || city_access
    }

    pub(in crate::sim) fn worker_route_movement_profile(
        &self,
        kind: UnitKind,
    ) -> WorkerRouteMovementProfile {
        let rules = MovementRules::campaign();
        let (class, unit_data) = MovementRules::campaign_unit_movement_data(kind);
        WorkerRouteMovementProfile {
            step: StepMovementProfile::new(kind, *class, unit_data.can_occupy_city),
            ignores_zoc: Self::unit_ignores_zoc(kind),
            unknown_tile_cost: rules
                .unknown_tile_move_cost(kind)
                .expect("selected C2C3 unknown-tile movement cost"),
        }
    }

    pub(in crate::sim) fn movement_is_cardinal(&self, from: (i32, i32), to: (i32, i32)) -> bool {
        crate::sim::topology::EIGHT_WAY_DIRS
            .iter()
            .enumerate()
            .any(|(direction, _)| {
                Self::movement_direction_is_cardinal(direction)
                    && self.map_wrap.eight_way_neighbor(from.0, from.1, direction) == Some(to)
            })
    }

    /// Freeciv `common/map.c::is_cardinal_dir`: "Cardinal directions are
    /// those in which adjacent tiles share an edge not just a vertex." On
    /// CivCraft's staggered Civ III square grid those are the four diagonal
    /// steps of [`EIGHT_WAY_DIRS`](crate::sim::topology::EIGHT_WAY_DIRS) (NE, SE,
    /// SW, NW: 1, 3, 5, 7), the same edges mapgen's river tracer uses for
    /// Freeciv's square-grid cardinals. The two-straight-step directions share
    /// only a corner. The earlier six-way rule (all but 2 and 6) came from
    /// civ2civ3's ISO|HEX server default, which does not describe this grid.
    pub(in crate::sim) fn movement_direction_is_cardinal(direction: usize) -> bool {
        matches!(direction, 1 | 3 | 5 | 7)
    }

    /// Freeciv `common/map.c::is_safe_ocean`: some adjacent known tile must
    /// not carry the selected C2C3 UnsafeCoast terrain flag. Freeciv walks
    /// `adjc_iterate`, every adjacent tile, so all eight CivCraft neighbours
    /// count. `observer=None` uses live map state; observer-scoped checks use
    /// that player's stored observation, where an unknown tile (Freeciv's
    /// `T_UNKNOWN`) never counts as safe. Movement, PF scope and combat
    /// existence/survival all read this one helper.
    pub(in crate::sim) fn safe_ocean_at(&self, x: i32, y: i32, observer: Option<usize>) -> bool {
        let rules = MovementRules::campaign();
        self.map_wrap.eight_way_neighbors(x, y).any(|(nx, ny)| {
            let tile = match observer {
                Some(owner) => self.known_tile_for(owner, nx, ny),
                None => Some(self.tile(nx, ny)),
            };
            tile.is_some_and(|tile| {
                match rules.terrain_has_flag(
                    tile.terrain,
                    crate::sim::movement_rules::TerrainFlag::UnsafeCoast,
                ) {
                    Ok(unsafe_coast) => !unsafe_coast,
                    Err(crate::sim::movement_rules::MovementRulesError::UnsupportedTerrain(_)) => {
                        false
                    }
                    Err(error) => panic!("invalid selected C2C3 coast data: {error:?}"),
                }
            })
        })
    }

    pub(in crate::sim) fn class_can_occupy_city(&self, kind: UnitKind) -> bool {
        MovementRules::campaign_unit_movement_data(kind)
            .1
            .can_occupy_city
    }

    /// Civ III eight-direction grid.
    pub fn direction_for_unit_offset(&self, unit_id: UnitId, dx: i32, dy: i32) -> Option<usize> {
        self.step_for_offset(unit_id, MapOffset::new(dx, dy))
            .map(EightWayDirection::index)
    }

    pub(in crate::sim) fn step_for_offset(
        &self,
        unit_id: UnitId,
        offset: MapOffset,
    ) -> Option<EightWayDirection> {
        let unit = self.unit_by_id(unit_id)?;
        let destination = self
            .map_wrap
            .offset_tile(TilePos::new(unit.x, unit.y), offset)?;
        EightWayDirection::all().find(|&direction| {
            self.map_wrap
                .neighbor_in_direction(unit.x, unit.y, direction)
                == Some((destination.x, destination.y))
        })
    }

    /// Moves along Civ III's eight-direction grid.
    #[cfg(test)]
    pub(in crate::sim) fn try_move_unit_by_offset(
        &mut self,
        unit_id: UnitId,
        dx: i32,
        dy: i32,
    ) -> MoveResult {
        let Some(direction) = self.direction_for_unit_offset(unit_id, dx, dy) else {
            return MoveResult::Blocked;
        };
        self.try_move_unit(unit_id, direction)
    }

    /// Moves along Civ III's eight-direction grid.
    pub(in crate::sim) fn try_move_unit(
        &mut self,
        unit_id: UnitId,
        direction: usize,
    ) -> MoveResult {
        let Some(direction) = EightWayDirection::new(direction) else {
            return MoveResult::Blocked;
        };
        self.try_step(unit_id, direction)
    }

    pub(in crate::sim) fn try_step(
        &mut self,
        unit_id: UnitId,
        direction: EightWayDirection,
    ) -> MoveResult {
        let Some(unit) = self.unit_by_id(unit_id) else {
            return MoveResult::Blocked;
        };
        let Some((nx, ny)) = self
            .map_wrap
            .neighbor_in_direction(unit.x, unit.y, direction)
        else {
            return MoveResult::Blocked;
        };
        self.try_move_unit_to(unit_id, nx, ny, Some(direction.flic_row()), None)
    }

    /// Attack the ship a person picked out of its stack; see `stealth_targets`.
    pub(in crate::sim) fn try_stealth_attack(&mut self, unit_id: UnitId, target: UnitId) -> bool {
        let (Some(unit), Some(target)) = (self.unit_by_id(unit_id), self.unit_by_id(target)) else {
            return false;
        };
        let (from, to, target) = ((unit.x, unit.y), (target.x, target.y), target.id);
        let Some(direction) = self.river_direction(from, to) else {
            return false;
        };
        self.stealth_targets(unit, to.0, to.1)
            .iter()
            .any(|ship| ship.id == target)
            && self.try_move_unit_to(
                unit_id,
                to.0,
                to.1,
                self.map_wrap.flic_direction_index(direction),
                Some(target),
            ) == MoveResult::Fought
    }

    fn try_move_unit_to(
        &mut self,
        unit_id: UnitId,
        nx: i32,
        ny: i32,
        facing: Option<u8>,
        picked: Option<UnitId>,
    ) -> MoveResult {
        let profiler = self.trace.profiler();
        let Some(index) = self.unit_index_by_id(unit_id) else {
            return MoveResult::Blocked;
        };
        let unit = self.units[index].clone();
        if unit.kind.is_nuclear_weapon() || unit.kind.is_fixed_wing_aircraft() {
            return MoveResult::Blocked;
        }
        if unit.moves_left > 0 {
            self.open_planned_war(&unit, (nx, ny));
        }
        let action_available = {
            let _profile = profiler.scope("movement.execute.action_availability");
            if unit.transport.is_some() {
                self.transport_disembark_action_for_unit_fail_closed(&unit, (nx, ny))
                    .is_some()
            } else {
                self.action_available_for_unit(&unit, ActionId::UnitMove, (nx, ny))
                    .is_ok_and(|available| available)
            }
        };
        if !action_available {
            return MoveResult::Blocked;
        }
        if unit.moves_left <= 0 || unit.work_left > 0 || unit.state == UnitState::Sentry {
            return MoveResult::Blocked;
        }
        let _profile = profiler.scope("movement.execute.blocking_checks");
        if self.corner_stops_ship(unit.kind, (unit.x, unit.y), (nx, ny), |x, y| {
            Some(self.tile(x, y).terrain.is_water())
        }) {
            return MoveResult::Blocked;
        }
        if self.treaty_blocks_move(&unit, nx, ny) {
            if self.is_viewer(unit.owner) {
                self.add_event("A treaty prevents entry to that tile.");
            }
            return MoveResult::Blocked;
        }
        if !self.can_leave_transport(&unit) {
            return MoveResult::Blocked;
        }
        drop(_profile);
        let _profile = profiler.scope("movement.execute.cost_and_defender");
        let cost = match self.movement_cost_for(&unit, nx, ny) {
            Some(cost) => cost,
            None if self.tile(nx, ny).terrain.is_water() && !unit.kind.is_naval() => {
                let Some(ship) = self.boarding_target(&unit, nx, ny) else {
                    return MoveResult::Blocked;
                };
                return if self.embark_adjacent_ship(unit_id, ship) {
                    MoveResult::Moved
                } else {
                    MoveResult::Blocked
                };
            }
            None => return MoveResult::Blocked,
        };
        let defender = picked.or_else(|| self.best_defender_id(&unit, nx, ny));
        drop(_profile);
        if let Some(defender_id) = defender {
            let Some(defender) = self.unit_by_id(defender_id).cloned() else {
                return MoveResult::Blocked;
            };
            // A missile has no attack: it bombards what it flies into.
            if unit.kind.is_missile() {
                return self.try_bombard(&unit, nx, ny);
            }
            if !Self::may_attack_again(&unit) {
                return MoveResult::Blocked;
            }
            let action = self.combat_action_for_unit(&unit);
            if !self.action_available_for_unit_against_unit_fail_closed(&unit, action, &defender)
                || !self.physical_attack_stack_allowed(&unit, nx, ny)
            {
                return MoveResult::Blocked;
            }
            if self.unit_attack_strength(&unit) <= 0
                || unit.kind.is_nuclear_weapon()
                || (unit.transport.is_some() && !unit.kind.has_marine_attack())
            {
                return MoveResult::Blocked;
            }
            // Freeciv wakes nearby sentries before resolving the attack, so
            // a defender survives combat in its normal active state.
            self.wake_neighbor_sentries(unit_id);
            self.fire_defensive_shot(unit_id, defender_id);
            self.resolve_combat(unit_id, defender_id, nx, ny, facing);
            return MoveResult::Fought;
        }

        // What is left cannot be attacked: a unit that can defend the tile
        // keeps us out, the others fall to an armed unit that walks in.
        if self.any_unit_at(nx, ny, |other| {
            self.may_fight((unit.owner, unit.kind), other)
                && !other.kind.is_fixed_wing_aircraft()
                && (self.guards_its_tile(other) || !self.can_overrun(&unit))
        }) {
            return MoveResult::Blocked;
        }
        if let Some(city) = self.city_at(nx, ny)
            && self.at_war(city.owner, unit.owner)
            && (!self.class_can_occupy_city(unit.kind)
                || (unit.transport.is_some()
                    && self.tile(unit.x, unit.y).terrain.is_water()
                    && !unit.kind.has_marine_attack()))
        {
            return MoveResult::Blocked;
        }

        if !self.ai_guard_allows_step(&unit, (nx, ny)) || !self.escort_leads_to(&unit, (nx, ny)) {
            return MoveResult::Blocked;
        }
        self.resolve_zoc_attacks(unit_id, nx, ny);
        let carrier = unit
            .kind
            .is_aircraft()
            .then(|| self.boarding_target(&unit, nx, ny))
            .flatten();
        let _profile = profiler.scope("movement.execute.enter_tile");
        if !self.enter_tile(unit_id, nx, ny, cost, facing) {
            return MoveResult::Blocked;
        }
        if let Some(ship) = carrier
            && let Some(mover) = self.units.iter_mut().find(|unit| unit.id == unit_id)
        {
            mover.transport = Some(ship);
        }
        if carrier.is_some() {
            self.record_transport_change(unit_id, carrier);
        }
        // An AI-controlled viewer seat was already refreshed by enter_tile.
        if self.is_interactive_viewer(unit.owner) {
            self.refresh_visibility();
        }
        MoveResult::Moved
    }

    /// Moves refresh only the tiles around the mover unless an interactive
    /// player needs the immediate full refresh. An AI-controlled viewer seat,
    /// as in headless runs, behaves like any other AI civilization.
    fn moves_use_scoped_visibility(&self, owner: usize) -> bool {
        !self.is_interactive_viewer(owner)
    }

    pub(in crate::sim) fn enter_tile(
        &mut self,
        unit_id: UnitId,
        nx: i32,
        ny: i32,
        cost: i32,
        facing: Option<u8>,
    ) -> bool {
        self.enter_tile_with_conquest_action(unit_id, nx, ny, cost, facing, None)
    }

    pub(in crate::sim) fn enter_tile_with_conquest_action(
        &mut self,
        unit_id: UnitId,
        nx: i32,
        ny: i32,
        cost: i32,
        facing: Option<u8>,
        conquest_action: Option<ActionId>,
    ) -> bool {
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("movement.execute.enter_tile.city_action");
        let Some(unit_index) = self.unit_index_by_id(unit_id) else {
            return false;
        };
        let moving_unit = self.units[unit_index].clone();
        let old_position = (moving_unit.x, moving_unit.y);
        let owner = moving_unit.owner;
        let entering_city = self
            .cities
            .iter()
            .find(|city| (city.x, city.y) == (nx, ny) && self.at_war(city.owner, moving_unit.owner))
            .map(|city| {
                conquest_action.or_else(|| self.city_conquest_action_for_unit(&moving_unit, city))
            });
        if entering_city.is_some_and(|action| action.is_none()) {
            return false;
        }
        drop(_profile);
        let _profile = profiler.scope("movement.execute.enter_tile.unit_update");
        if self.moves_use_scoped_visibility(moving_unit.owner) {
            self.record_visibility_render_scope(&moving_unit, old_position, (nx, ny));
        }
        let mut visual_mover = self.visual_events.enabled.then(|| moving_unit.clone());
        if let (Some(unit), Some(facing)) = (&mut visual_mover, facing) {
            unit.facing = facing;
        }
        let mover = &mut self.units[unit_index];
        mover.x = nx;
        mover.y = ny;
        if let Some(facing) = facing {
            mover.facing = facing;
        }
        mover.transport = None;
        mover.moves_left = (mover.moves_left - cost).max(0);
        mover.moved = true;
        mover.state = UnitState::Idle;
        self.list_order.unit(mover);
        self.record_transport_change(unit_id, None);
        drop(_profile);
        let _profile = profiler.scope("movement.execute.enter_tile.cargo");
        self.move_cargo(unit_id, nx, ny);
        drop(_profile);
        // Native movement updates the moving player's vision immediately,
        // including AI discovery, before contact callbacks and hut outcomes.
        if self.visibility_refresh.deferred() {
            self.visibility_refresh.request_refresh();
        } else if self.moves_use_scoped_visibility(moving_unit.owner) {
            self.visibility_refresh.request_refresh();
            self.flush_deferred_visibility();
        } else {
            let _profile = self
                .trace
                .profiler()
                .scope("movement.execute.refresh_visibility");
            self.refresh_visibility();
        }
        let _profile = profiler.scope("movement.execute.enter_tile.sentries_and_visuals");
        self.wake_neighbor_sentries(unit_id);
        if let Some(unit) = visual_mover {
            let from = (unit.x, unit.y);
            self.publish_visual_event(VisualEvent::Move {
                unit,
                from,
                to: (nx, ny),
            });
        }
        drop(_profile);
        let _profile = profiler.scope("movement.execute.enter_tile.capture");
        self.overrun_tile(unit_id);
        self.overrun_structure(moving_unit.kind, owner, nx, ny);
        if entering_city.is_some_and(|action| action.is_some()) {
            self.capture_city_if_needed(unit_id, nx, ny);
        }
        drop(_profile);
        let _profile = profiler.scope("movement.execute.enter_tile.diplomacy.relations");
        self.refresh_diplomatic_contact_at(owner, nx, ny);
        drop(_profile);
        let _profile = profiler.scope("movement.execute.enter_tile.village");
        self.enter_camp(owner, nx, ny);
        self.enter_village(unit_id, nx, ny);
        drop(_profile);
        let _profile = profiler.scope("movement.execute.enter_tile.guard_follow");
        self.ai_guard_follow_step(unit_id, old_position);
        true
    }
}

#[cfg(test)]
mod tests;
