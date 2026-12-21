//! Amphibious campaigns (design E20, wave 10): a rival city our land does
//! not reach, or reaches far slower than the sea, taken by a force carried
//! in our transports.
//!
//! - **Target.** [`appraise`] scores such a city as E5 scores a land target,
//!   its `ETA` being the muster at a port, the voyage and the landing, and
//!   its score lowered by the voyage's risk: the chance the seen enemy
//!   warships in reach of the route sink a ship of the fleet. Routes keep
//!   to the water the fleet's ships may end a turn on without the risk of
//!   being lost at sea (the seat's own `sea_safety`), so before Astronomy a
//!   Galley hugs the coast and no voyage gambles on a roll. The force is at
//!   most what the transports at hand carry; a target they cannot carry
//!   asks the cities for transports (and an escort while enemy warships
//!   have been seen), within E9's affordability.
//! - **Muster and voyage.** The force gathers in the port and the fleet
//!   sails there; once all are in, the force boards and the fleet sails as
//!   one stack (escorts with the transports) to the anchorage beside the
//!   landing tile, a land tile beside the target that prefers defensive
//!   terrain and few enemy units around it. It waits in port while the
//!   route is too dangerous, and turns back at sea when the danger where it
//!   stands passes its odds or the target, once in sight, holds more than
//!   the force can take (E6).
//! - **Landing.** The force steps ashore and the normal march and siege of
//!   `campaigns` take over; the fleet waits at the anchorage.
//! - **Home.** When the campaign ends, units in one of our cities or on land
//!   holding one (a city just taken) walk home; the fleet gathers the rest,
//!   ashore or aboard, brings them back to the port, then releases ships
//!   and units to the reserve. While a voyage holds them, its ships and units are assigned to
//!   no plan (`Role::Campaign` with `None`), so no other layer moves them.

mod colonization;
pub(crate) mod exploration;
mod formation;
mod maritime;
pub(crate) mod operations;
pub(crate) use operations::ferry::in_transit;
pub(crate) mod patrol;

use super::Actor;
use super::campaigns::{
    self, Attacker, Land, Target, can_assault, can_take, direction, is_siege, land_military, own,
    stand,
};
use super::constants::{
    ETA_SCALE, FAR_HOLD_FACTOR, GATHER_WAIT, HOLD_DISTANCE, LANDING_ENEMY_WEIGHT, MAX_FLEET_CARGO,
    MAX_FLEET_ESCORTS, MAX_VOYAGE_SHIPS, MAX_VOYAGES, NAVAL_MAX_BUILD, PORT_TRIES,
    RETURN_MAX_TURNS, SEA_SHORTCUT_ETA, SHIP_DANGER_REACH, TARGET_TRIES, TRUST_EMPTY_ETA,
    VOYAGE_MAX_RISK,
};
use super::geometry::{Grid, TileGrid};
use super::memory::{CampaignNote, Memory, PlanId, Role, Status, Voyage};
use super::odds;
use civcraft_sim::agent_api::{
    CityId, Command, OwnCity, OwnUnit, Pact, Production, SeaSafety, SeatView, SeenCity,
    TRAIT_ADVANTAGES, Terrain, UnitId, UnitKind,
};
pub(super) use maritime::Maritime;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A voyage's stages ([`Voyage::stage`]).
pub(crate) const OUTBOUND: u8 = 0;
pub(crate) const LANDED: u8 = 1;
pub(crate) const GATHER: u8 = 2;
pub(crate) const HOMEWARD: u8 = 3;

// --- Ships ---

fn ship_speed(kind: UnitKind, seafaring: bool) -> i32 {
    // Unit data is the published base rate, before the owner's bonus.
    (kind.stats().moves
        + if seafaring && kind.is_naval() {
            TRAIT_ADVANTAGES.seafaring_ship_moves
        } else {
            0
        })
    .max(1)
}

/// One inexpensive ship, only where the known safe shoreline leads to
/// unexplored tiles. Do not build a second explorer or start a naval race.
pub(super) fn explorer(cities: &[OwnCity], city: &OwnCity) -> Option<UnitKind> {
    if cities
        .iter()
        .any(|c| c.id != city.id && matches!(c.production, Production::Unit(k) if k.is_naval()))
    {
        return None;
    }
    city.build_choices
        .iter()
        .filter_map(|p| match *p {
            Production::Unit(k)
                if (is_escort(k) || is_transport(k))
                    && k.stats().cost <= UnitKind::Galley.stats().cost =>
            {
                Some(k)
            }
            _ => None,
        })
        .min_by_key(|k| (k.stats().cost, -k.stats().moves, k.index()))
}

fn scouting(view: &SeatView<'_>) -> bool {
    let strategy = super::civilization::Strategy::read(view);
    (strategy.seafaring || strategy.expansionist) && !super::strategy::at_war(view)
}

/// Bounded breadth-first search over known safe water, staying clear of
/// foreign borders. An unknown tile is a sighting opportunity, never a step.
fn scout_path(view: &SeatView<'_>, origin: (i32, i32), kind: UnitKind) -> Option<Vec<(i32, i32)>> {
    let grid = Grid::new(view);
    let safety = view.sea_safety(kind);
    let blocked: BTreeSet<_> = view
        .seen_units()
        .iter()
        .filter(|u| u.owner != view.seat())
        .map(|u| (u.x, u.y))
        .collect();
    let mut prior = BTreeMap::from([(origin, origin)]);
    let mut queue = VecDeque::from([origin]);
    while let Some(at) = queue.pop_front() {
        for next in grid.ring(at, 1) {
            let Some(tile) = view.tile(next.0, next.1) else {
                if at == origin {
                    continue;
                }
                let mut end = at;
                let mut path = Vec::new();
                while end != origin {
                    path.push(end);
                    end = prior[&end];
                }
                path.reverse();
                return Some(path);
            };
            if prior.len() < 128
                && !prior.contains_key(&next)
                && tile.terrain.is_water()
                && safety.allows(tile.terrain)
                && tile.owner.is_none_or(|i| i == view.seat())
                && !blocked.contains(&next)
            {
                prior.insert(next, at);
                queue.push_back(next);
            }
        }
    }
    None
}

pub(super) fn exploration_needed(
    view: &SeatView<'_>,
    units: &[OwnUnit],
    cities: &[OwnCity],
) -> Option<CityId> {
    if units.iter().any(|u| u.kind.is_naval()) || !scouting(view) {
        return None;
    }
    cities
        .iter()
        .filter_map(|c| Some((c, explorer(cities, c)?)))
        .take(PORT_TRIES)
        .filter_map(|(c, k)| Some((scout_path(view, (c.x, c.y), k)?.len(), c.id)))
        .min()
        .map(|(_, id)| id)
}

fn scout(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let view = actor.view();
    if !scouting(&view) || !enemy_warships(&view).is_empty() {
        return;
    }
    let Some((ship, path)) = free_ships(&view, memory)
        .into_iter()
        .filter(|u| {
            u.moves_left > 0
                && (!u.busy
                    || memory
                        .assignment(u.id)
                        .is_some_and(|a| a.status == Status::Fortified))
                && view.cargo(u.id).is_empty()
        })
        .take(PORT_TRIES)
        .find_map(|u| {
            let path = scout_path(&view, (u.x, u.y), u.kind)?;
            Some((u, path))
        })
    else {
        return;
    };
    if ship.busy && !actor.apply(Command::Wake(ship.id)) {
        return;
    }
    if let Some(to) = sail_along(actor, ship.id, &path, path.len() as i32)
        && to != (ship.x, ship.y)
    {
        actor.turn.trace(
            "sea_exploration",
            &format!("ship={} x={} y={}", ship.id.get(), to.0, to.1),
        );
    }
}

/// A ship that carries land soldiers.
pub(crate) fn is_transport(kind: UnitKind) -> bool {
    kind.is_naval()
        && kind.transport_capacity() > 0
        && UnitKind::all().any(|cargo| land_military(cargo) && kind.can_carry(cargo))
}

/// A warship that may escort a fleet: a ship with attack that carries no
/// soldiers (a Galley, which does, sails as a transport).
pub(crate) fn is_escort(kind: UnitKind) -> bool {
    kind.is_naval() && kind.stats().attack > 0 && !is_transport(kind)
}

/// A seen enemy warship: a ship with attack of a nation at war with us (or
/// one we have no relation with, as the barbarians).
fn enemy_warships(view: &SeatView<'_>) -> Vec<civcraft_sim::agent_api::SeenUnit> {
    let relations = view.relations();
    view.seen_units()
        .into_iter()
        .filter(|unit| unit.kind.is_naval() && unit.kind.stats().attack > 0)
        .filter(|unit| {
            relations
                .iter()
                .find(|relation| relation.rival == unit.owner)
                .is_none_or(|relation| relation.pact == Pact::War)
        })
        .collect()
}

/// Whether enemy navies have been seen: a rival at war with us has shown
/// warships or transports since the last review, or a warship is in sight.
fn navies_seen(view: &SeatView<'_>, memory: &Memory) -> bool {
    !enemy_warships(view).is_empty()
        || view.relations().iter().any(|relation| {
            relation.pact == Pact::War
                && memory
                    .diplomacy
                    .book(relation.rival)
                    .is_some_and(|book| book.ships_seen > 0)
        })
}

/// The ships no voyage holds and no other job keeps: transports and
/// escorts in the reserve (or with no job, for ships without attack).
fn free_ships(view: &SeatView<'_>, memory: &Memory) -> Vec<OwnUnit> {
    let held: BTreeSet<UnitId> = memory
        .naval
        .voyages
        .iter()
        .flat_map(|voyage| voyage.ships.iter().copied())
        .collect();
    view.units()
        .into_iter()
        .filter(|unit| is_transport(unit.kind) || is_escort(unit.kind))
        .filter(|unit| !held.contains(&unit.id) && !reserved(memory, unit.id))
        .filter(|unit| !memory.director.enabled || view.cargo(unit.id).is_empty())
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_none_or(|job| job.role == Role::Reserve && job.status != Status::Healing)
        })
        .filter(|unit| unit.hp * 2 > unit.kind.stats().hp)
        .collect()
}

/// The safety every ship of `kinds` has: a route keeps to the water all of
/// them may end a turn on.
fn safety_of(view: &SeatView<'_>, kinds: impl Iterator<Item = UnitKind>) -> SeaSafety {
    kinds.fold(
        SeaSafety {
            sea: true,
            ocean: true,
        },
        |all, kind| {
            let own = view.sea_safety(kind);
            SeaSafety {
                sea: all.sea && own.sea,
                ocean: all.ocean && own.ocean,
            }
        },
    )
}

/// The transport our cities can build that carries most (the faster on a
/// tie), for the demand and for appraising a voyage before we own one.
fn buildable_transport(cities: &[OwnCity]) -> Option<UnitKind> {
    cities
        .iter()
        .flat_map(|city| city.build_choices.iter())
        .filter_map(|choice| match *choice {
            Production::Unit(kind) if is_transport(kind) => Some(kind),
            _ => None,
        })
        .max_by_key(|kind| {
            (
                kind.transport_capacity(),
                kind.stats().moves,
                std::cmp::Reverse(kind.index()),
            )
        })
}

/// The best escort the city can build: the most defence, then attack.
fn best_escort(city: &OwnCity, directed: bool) -> Option<UnitKind> {
    city.build_choices
        .iter()
        .filter_map(|choice| match *choice {
            Production::Unit(kind) if is_escort(kind) => Some(kind),
            _ => None,
        })
        .max_by_key(|kind| {
            let stats = kind.stats();
            (
                stats.defense,
                if directed {
                    4 * stats.attack + stats.bombard * stats.rate_of_fire + stats.moves
                } else {
                    stats.attack
                },
                -stats.cost,
                std::cmp::Reverse(kind.index()),
            )
        })
}

// --- The sea as the seat knows it ---

/// Each tile a fleet reaches: its steps from the start and its predecessor.
type Reached = BTreeMap<(i32, i32), (i32, (i32, i32))>;
/// A landing: the shore, the anchorage beside it and the steps there.
type Landing = ((i32, i32), (i32, i32), i32);
/// The order landings are chosen in (see `landing`).
type LandingKey = (i32, i32, i32, i32, (i32, i32));
/// The order shores are stepped onto (see `land`).
type ShoreKey = (i32, i32, i32);

/// Known water a fleet may sail and end its turns on, for breadth-first
/// routes. Our cities are harbours: a route may start, pass and end in one.
pub(crate) struct Sea {
    /// The known terrain of each tile, row by row.
    terrain: TileGrid<Option<Terrain>>,
    harbours: BTreeSet<(i32, i32)>,
    blocked: BTreeSet<(i32, i32)>,
    safety: SeaSafety,
}

impl Sea {
    pub(crate) fn new(view: &SeatView<'_>, safety: SeaSafety) -> Self {
        let terrain = TileGrid::from_known_tiles(view, None, |tile| Some(tile.terrain));
        let seat = view.seat();
        Self {
            terrain,
            harbours: view.cities().iter().map(|city| (city.x, city.y)).collect(),
            blocked: view
                .seen_units()
                .iter()
                .filter(|unit| unit.owner != seat)
                .map(|unit| (unit.x, unit.y))
                .collect(),
            safety,
        }
    }

    fn grid(&self) -> Grid {
        self.terrain.grid()
    }

    fn terrain(&self, tile: (i32, i32)) -> Option<Terrain> {
        self.terrain.get(tile).copied().flatten()
    }

    /// Known water the fleet may end a turn on.
    fn water(&self, tile: (i32, i32)) -> bool {
        self.terrain(tile)
            .is_some_and(|terrain| terrain.is_water() && self.safety.allows(terrain))
    }

    fn passable(&self, tile: (i32, i32)) -> bool {
        let Some(tile) = self.terrain.grid().normalize(tile) else {
            return false;
        };
        self.harbours.contains(&tile) || (self.water(tile) && !self.blocked.contains(&tile))
    }

    /// Steps from `from` to every tile a fleet there reaches, and each
    /// tile's predecessor.
    fn flood(&self, from: (i32, i32)) -> Reached {
        self.search(from, i32::MAX, |_, _| true)
    }

    /// Director routes follow the movement rules for charted diagonal
    /// passages. A blocked edge can have a legal approach from another side.
    fn charted(
        &self,
        view: &SeatView<'_>,
        kind: UnitKind,
        from: (i32, i32),
        limit: i32,
    ) -> Reached {
        self.search(from, limit, |at, next| {
            at.1.abs_diff(next.1) == 1 || !view.sea_corner_blocked(kind, at, next)
        })
    }

    fn course(
        &self,
        view: &SeatView<'_>,
        kind: UnitKind,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Option<Vec<(i32, i32)>> {
        let to = self.terrain.grid().normalize(to)?;
        Self::route(&self.charted(view, kind, from, i32::MAX), to)
    }

    fn passage(
        &self,
        view: &SeatView<'_>,
        ship: &OwnUnit,
        goal: (i32, i32),
        directed: bool,
    ) -> Option<Vec<(i32, i32)>> {
        let at = (ship.x, ship.y);
        if directed {
            self.course(view, ship.kind, at, goal)
        } else {
            self.path(at, goal)
        }
    }

    /// Stop the search at the operational radius of a project.
    fn search(
        &self,
        from: (i32, i32),
        limit: i32,
        can_step: impl Fn((i32, i32), (i32, i32)) -> bool,
    ) -> Reached {
        let mut reached = BTreeMap::new();
        let Some(start) = self.terrain.grid().normalize(from) else {
            return reached;
        };
        reached.insert(start, (0, start));
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            let steps = reached[&at].0;
            if steps >= limit {
                continue;
            }
            for next in self.terrain.neighbors(at) {
                if reached.contains_key(&next) || !self.passable(next) || !can_step(at, next) {
                    continue;
                }
                reached.insert(next, (steps + 1, at));
                queue.push_back(next);
            }
        }
        reached
    }

    /// The tiles from `from` (left out) to `to`, the fewest steps.
    fn path(&self, from: (i32, i32), to: (i32, i32)) -> Option<Vec<(i32, i32)>> {
        let to = self.terrain.grid().normalize(to)?;
        Self::route(&self.flood(from), to)
    }

    /// Reuse a port's search when checking several embarkations or threats.
    fn route(reached: &Reached, to: (i32, i32)) -> Option<Vec<(i32, i32)>> {
        let mut at = to;
        let mut path = Vec::new();
        while let Some(&(steps, previous)) = reached.get(&at) {
            if steps == 0 {
                path.reverse();
                return Some(path);
            }
            path.push(at);
            at = previous;
        }
        None
    }
}

// --- Danger at sea ---

/// Until a missing ship is forgotten take less risk with an unescorted
/// convoy. Safe passages remain possible even before warships are available.
fn launch_risk(loss: bool, escorted: bool) -> f64 {
    if loss && !escorted {
        VOYAGE_MAX_RISK * 0.5
    } else {
        VOYAGE_MAX_RISK
    }
}

/// The chance the fleet loses a ship to the seen enemy warships that can
/// reach one of `tiles` (their moves plus `SHIP_DANGER_REACH`): one minus
/// the chance every such warship loses its attack on our best defender
/// (`defence`, a kind and its hit points). Ships fight without terrain or
/// fortification, so the unit stats are the powers.
fn danger(
    view: &SeatView<'_>,
    grid: Grid,
    tiles: &[(i32, i32)],
    defence: Option<(UnitKind, i32)>,
) -> f64 {
    danger_against(view, grid, tiles, defence, None)
}

fn threat_reach(view: &SeatView<'_>, enemy: &civcraft_sim::agent_api::SeenUnit) -> i32 {
    let seafaring = view.civilization(enemy.owner).is_some_and(|c| {
        c.traits
            .contains(&civcraft_sim::agent_api::CivTrait::Seafaring)
    });
    ship_speed(enemy.kind, seafaring) + SHIP_DANGER_REACH
}

/// A proposed declaration would make the potential opponent's currently
/// visible warships hostile before the fleet can set sail.
fn danger_against(
    view: &SeatView<'_>,
    grid: Grid,
    tiles: &[(i32, i32)],
    defence: Option<(UnitKind, i32)>,
    prospective: Option<usize>,
) -> f64 {
    let (kind, hp) = match defence {
        Some(defence) => defence,
        None => return 0.0,
    };
    let mut hostile = enemy_warships(view);
    if let Some(rival) = prospective
        && !campaigns::at_war_with(view, rival)
    {
        hostile.extend(
            view.seen_units()
                .into_iter()
                .filter(|u| u.owner == rival && u.kind.is_naval() && u.kind.stats().attack > 0),
        );
    }
    let chances: Vec<f64> = hostile
        .iter()
        .filter(|enemy| {
            let reach = threat_reach(view, enemy);
            tiles
                .iter()
                .any(|&tile| grid.distance((enemy.x, enemy.y), tile) <= reach)
        })
        .map(|enemy| {
            odds::p_win(
                f64::from(enemy.kind.stats().attack),
                f64::from(kind.stats().defense),
                enemy.hp,
                hp,
            )
        })
        .collect();
    odds::any_of(&chances)
}

/// The fleet's best defender: the most defence × hit points.
fn best_defence<'a>(ships: impl Iterator<Item = &'a OwnUnit>) -> Option<(UnitKind, i32)> {
    ships
        .map(|ship| (ship.kind, ship.hp))
        .max_by_key(|&(kind, hp)| (kind.stats().defense * hp, std::cmp::Reverse(kind.index())))
}

// --- Targets (E20) ---

/// What an amphibious target needs beyond a land one.
#[derive(Clone, Debug)]
pub(crate) struct SeaPlan {
    pub(crate) port: (i32, i32),
    pub(crate) anchorage: (i32, i32),
    pub(crate) landing: (i32, i32),
    /// The transports and escorts to sail, the nearest the port first.
    pub(crate) transports: Vec<UnitId>,
    pub(crate) escorts: Vec<UnitId>,
    /// Soldiers the transports carry at once.
    pub(crate) capacity: usize,
    /// Free soldiers on the port's land the fleet could carry (at most
    /// `MAX_FLEET_CARGO`).
    pub(crate) force: usize,
    /// The voyage's risk ([`danger`]) with the escorts.
    pub(crate) risk: f64,
    /// Turns at sea.
    pub(crate) voyage: i32,
    /// Escorts the voyage wants and the cities could build.
    pub(crate) escorts_wanted: usize,
    /// A safe approach to observe a stale coastal objective is known.
    pub(crate) recon: bool,
    /// The transport the cities would build for it.
    pub(crate) build: Option<UnitKind>,
}

/// A landing beside `target` reachable from the port (`reached`): a known
/// land tile beside the target, no city, no foreign unit seen on it, with
/// a water tile beside it the fleet reaches. The fewest
/// `LANDING_ENEMY_WEIGHT · enemies beside it + turns at sea`, then the
/// better defence, then the anchorage beside the target (in sight of it).
fn landing(
    view: &SeatView<'_>,
    sea: &Sea,
    reached: &Reached,
    target: (i32, i32),
    moves: i32,
) -> Option<Landing> {
    let grid = sea.grid();
    let seat = view.seat();
    let foreign: Vec<(i32, i32)> = view
        .seen_units()
        .iter()
        .filter(|unit| unit.owner != seat)
        .map(|unit| (unit.x, unit.y))
        .collect();
    let cities: BTreeSet<(i32, i32)> = view
        .known_cities()
        .iter()
        .map(|city| (city.x, city.y))
        .collect();
    let mut best: Option<(LandingKey, Landing)> = None;
    for shore in grid.ring(target, 1) {
        let Some(terrain) = sea.terrain(shore) else {
            continue;
        };
        if terrain.is_water() || cities.contains(&shore) || foreign.contains(&shore) {
            continue;
        }
        let enemies = foreign
            .iter()
            .filter(|&&at| at != target && grid.distance(at, shore) == 1)
            .count() as i32;
        for anchorage in grid.ring(shore, 1) {
            let Some(&(steps, _)) = reached.get(&anchorage) else {
                continue;
            };
            if !sea.water(anchorage) {
                continue;
            }
            let turns = (steps + moves.max(1) - 1) / moves.max(1);
            let beside = i32::from(grid.distance(anchorage, target) > 1);
            let key = (
                LANDING_ENEMY_WEIGHT * enemies + turns,
                -terrain.defense_bonus(),
                beside,
                steps,
                shore,
            );
            if best.as_ref().is_none_or(|old| key < old.0) {
                best = Some((key, (shore, anchorage, turns)));
            }
        }
    }
    best.map(|(_, landing)| landing)
}

/// Appraises `rival`'s known cities that our land does not reach, or
/// reaches in `SEA_SHORTCUT_ETA` turns or more (`land_eta`), as amphibious
/// targets (E20): the nearest `TARGET_TRIES`, each from the best of the
/// `PORT_TRIES` ports nearest it.
pub(crate) fn appraise(
    view: &SeatView<'_>,
    memory: &Memory,
    land: &Land,
    rival: usize,
    force: &[&OwnUnit],
    taken: &BTreeSet<CityId>,
    land_eta: &BTreeMap<CityId, i32>,
) -> Vec<Target> {
    if memory.director.enabled && !operations::room_for_voyage(memory) {
        return Vec::new();
    }
    let ours = view.cities();
    let grid = Grid::new(view);
    let ships = free_ships(view, memory);
    let transports: Vec<&OwnUnit> = ships
        .iter()
        .filter(|ship| is_transport(ship.kind))
        .collect();
    let build = buildable_transport(&ours);
    let directed = memory.director.enabled;
    let seafaring = super::civilization::Strategy::read(view).seafaring;
    let mut charts = formation::charts(view, &transports, build, directed, seafaring);
    if charts.is_empty() {
        return Vec::new();
    }
    let ports: Vec<&OwnCity> = ours
        .iter()
        .filter(|city| {
            grid.ring((city.x, city.y), 1)
                .into_iter()
                .any(|tile| charts.iter().any(|chart| chart.sea.water(tile)))
        })
        .collect();
    if ports.is_empty() {
        return Vec::new();
    }
    let mut candidates: Vec<(i32, SeenCity)> = view
        .known_cities()
        .into_iter()
        .filter(|city| city.owner == rival && !taken.contains(&city.id))
        .filter(|city| {
            land_eta
                .get(&city.id)
                .is_none_or(|&eta| eta >= SEA_SHORTCUT_ETA)
        })
        .map(|city| {
            let near = ours
                .iter()
                .map(|own| grid.distance((own.x, own.y), (city.x, city.y)))
                .min()
                .unwrap_or(i32::MAX);
            (near, city)
        })
        .collect();
    candidates.sort_by_key(|(near, city)| (*near, city.id));
    candidates.truncate(TARGET_TRIES);
    let escorts_seen = navies_seen(view, memory)
        || (memory.director.enabled
            && (memory.director.fronts.lost_at_sea()
                || view
                    .seen_units()
                    .iter()
                    .any(|u| u.owner == rival && u.kind.is_naval() && u.kind.stats().attack > 0)));
    let mut targets = Vec::new();
    for (_, city) in candidates {
        let target = (city.x, city.y);
        let mut near: Vec<&&OwnCity> = ports.iter().collect();
        near.sort_by_key(|port| (grid.distance((port.x, port.y), target), port.id));
        let mut best: Option<Target> = None;
        for port in near.into_iter().take(PORT_TRIES) {
            let at = (port.x, port.y);
            let build = if directed {
                buildable_transport(std::slice::from_ref(*port))
            } else {
                build
            };
            for chart in &mut charts {
                let sea = &chart.sea;
                let reached = chart.floods.entry(at).or_insert_with(|| {
                    if directed {
                        sea.charted(view, chart.kind, at, i32::MAX)
                    } else {
                        sea.flood(at)
                    }
                });
                let Some((shore, anchorage, voyage)) =
                    landing(view, sea, reached, target, chart.moves)
                else {
                    continue;
                };
                let Some(appraised) = appraise_from(
                    view,
                    memory,
                    land,
                    rival,
                    force,
                    &city,
                    &PortPlan {
                        sea,
                        port: at,
                        shore,
                        anchorage,
                        voyage,
                        reached,
                    },
                    &transports,
                    &ships,
                    build,
                    escorts_seen,
                ) else {
                    continue;
                };
                // A close port on an empty island does not outrank an
                // operational port that can actually muster the force.
                let ready = |target: &Target| {
                    let staffed = target.sea.as_ref().is_some_and(|s| s.force > 0);
                    (target.launchable, staffed)
                };
                if best.as_ref().is_none_or(|old| {
                    if memory.director.enabled && ready(&appraised) != ready(old) {
                        ready(&appraised) > ready(old)
                    } else {
                        appraised.score > old.score + 1e-9
                    }
                }) {
                    best = Some(appraised);
                }
            }
        }
        targets.extend(best);
    }
    targets
}

/// A port and the landing its fleet would make, for [`appraise_from`].
struct PortPlan<'r> {
    sea: &'r Sea,
    port: (i32, i32),
    shore: (i32, i32),
    anchorage: (i32, i32),
    voyage: i32,
    reached: &'r Reached,
}

#[allow(clippy::too_many_arguments)]
fn appraise_from(
    view: &SeatView<'_>,
    memory: &Memory,
    land: &Land,
    rival: usize,
    force: &[&OwnUnit],
    city: &SeenCity,
    plan: &PortPlan<'_>,
    transports: &[&OwnUnit],
    ships: &[OwnUnit],
    build: Option<UnitKind>,
    escorts_seen: bool,
) -> Option<Target> {
    let grid = Grid::new(view);
    let port = plan.port;
    let component = land.component(port);
    let directed = memory.director.enabled;
    let route = Sea::route(plan.reached, plan.anchorage)?;
    let build = build.filter(|&k| !directed || formation::fits(view, k, plan.sea, &route));
    // Transports that reach the port, the nearest first.
    let mut fleet: Vec<(i32, &OwnUnit)> = transports
        .iter()
        .filter_map(|&ship| {
            let (steps, _) = *plan.reached.get(&(ship.x, ship.y))?;
            (!directed || formation::reaches(view, ship, plan.sea, plan.reached, &route))
                .then_some((steps, ship))
        })
        .collect();
    if directed && fleet.is_empty() && build.is_none() {
        return None;
    }
    fleet.sort_by_key(|(steps, ship)| (*steps, ship.id));
    let carried = |kind: UnitKind| fleet.iter().any(|(_, ship)| ship.kind.can_carry(kind));
    let here: Vec<&OwnUnit> = force
        .iter()
        .copied()
        .filter(|unit| land.component((unit.x, unit.y)) == component)
        .filter(|unit| fleet.is_empty() || carried(unit.kind))
        .collect();
    let mut capacity = 0;
    let mut chosen = Vec::new();
    let mut muster_ships = 0;
    let seafaring = super::civilization::Strategy::read(view).seafaring;
    for (steps, ship) in &fleet {
        if capacity >= here.len().clamp(1, MAX_FLEET_CARGO) || chosen.len() >= MAX_VOYAGE_SHIPS {
            break;
        }
        capacity += ship.kind.transport_capacity();
        chosen.push(ship.id);
        let moves = ship_speed(ship.kind, seafaring);
        muster_ships = muster_ships.max((steps + moves - 1) / moves);
    }
    // The force a full fleet carries: attackers first, the strongest first.
    let mut cargo = here.clone();
    cargo.sort_by_key(|unit| {
        (
            !can_assault(unit.kind, memory.director.enabled),
            if memory.director.enabled {
                -campaigns::landing_value(unit.kind)
            } else {
                -unit.kind.stats().attack
            },
            unit.id,
        )
    });
    cargo.truncate(capacity.min(MAX_FLEET_CARGO));
    let on_foot = campaigns::eta(view, grid, &cargo, port, port, true);
    let muster_units = if directed {
        on_foot?
    } else {
        on_foot.unwrap_or(0)
    };
    let mut muster = muster_units.max(muster_ships);
    // Escorts, when enemy navies have been seen: the best defenders that
    // reach the port and may sail the route.
    let arrival = |ship: &OwnUnit| {
        formation::turns(
            plan.reached[&(ship.x, ship.y)].0,
            ship_speed(ship.kind, seafaring),
        )
    };
    let mut escorts: Vec<&OwnUnit> = Vec::new();
    if escorts_seen {
        let mut candidates: Vec<&OwnUnit> = ships
            .iter()
            .filter(|ship| is_escort(ship.kind))
            .filter(|ship| plan.reached.contains_key(&(ship.x, ship.y)))
            .filter(|ship| {
                if directed {
                    return formation::escort_in_time(muster, arrival(ship))
                        && formation::reaches(view, ship, plan.sea, plan.reached, &route);
                }
                let safety = view.sea_safety(ship.kind);
                route.iter().all(|&tile| {
                    view.tile(tile.0, tile.1)
                        .is_some_and(|known| safety.allows(known.terrain))
                })
            })
            .collect();
        candidates.sort_by_key(|ship| {
            (
                -ship.kind.stats().defense * ship.hp,
                if directed { arrival(ship) } else { 0 },
                ship.id,
            )
        });
        let limit = if directed { 1 } else { MAX_FLEET_ESCORTS };
        escorts = candidates.into_iter().take(limit).collect();
        if directed && let Some(escort) = escorts.first() {
            muster = muster.max(arrival(escort));
        }
    }
    let fleet_units: Vec<&OwnUnit> = fleet
        .iter()
        .filter(|(_, ship)| chosen.contains(&ship.id))
        .map(|(_, ship)| *ship)
        .chain(escorts.iter().copied())
        .collect();
    let voyage = if directed {
        let speed = fleet_units
            .iter()
            .map(|u| ship_speed(u.kind, seafaring))
            .chain(
                chosen
                    .is_empty()
                    .then_some(build)
                    .flatten()
                    .map(|k| ship_speed(k, seafaring)),
            )
            .min()?;
        formation::turns(route.len() as i32, speed)
    } else {
        plan.voyage
    };
    let eta = muster + voyage + 1;
    let defence = best_defence(fleet_units.iter().copied())
        .or_else(|| build.map(|kind| (kind, kind.stats().hp)));
    let mut tiles = route.clone();
    tiles.push(port);
    let risk = danger_against(
        view,
        grid,
        &tiles,
        defence,
        memory.director.enabled.then_some(rival),
    );
    let prior_loss = memory.director.enabled && memory.director.fronts.lost_at_sea();
    let risk_limit = launch_risk(prior_loss, !escorts.is_empty());
    let escorts_wanted =
        usize::from(escorts_seen && escorts.is_empty() && (risk > risk_limit || prior_loss));
    let trust_empty = eta <= TRUST_EMPTY_ETA;
    let defenders = campaigns::defenders_of(view, memory, city, rival, None, trust_empty);
    let attackers: Vec<Attacker<'_>> = cargo.iter().map(|&unit| Attacker::Own(unit)).collect();
    let outcome = campaigns::estimate(
        view,
        &attackers,
        &defenders,
        city,
        campaigns::AssaultPolicy::launch(memory),
    );
    let kills = outcome.kills;
    let needed = memory.profile.campaign.launch_margin * defenders.len() as f64;
    let recon = operations::needs_recon(memory, city, view.turn())
        && grid.ring((city.x, city.y), 1).into_iter().any(|tile| {
            plan.reached.contains_key(&tile)
                && view
                    .tile(tile.0, tile.1)
                    .is_some_and(|t| t.terrain.is_water())
        });
    let launchable = !recon
        && capacity > 0
        && cargo.iter().any(|unit| can_take(unit.kind))
        && kills + 1e-9 >= needed
        && risk <= risk_limit;
    let value = campaigns::city_value(view, city);
    let target = (city.x, city.y);
    let held = view
        .cities()
        .iter()
        .any(|own| grid.distance((own.x, own.y), target) <= HOLD_DISTANCE);
    let hold = if held { 1.0 } else { FAR_HOLD_FACTOR };
    let score = value / (1.0 + f64::from(eta) / ETA_SCALE) * hold * (1.0 - risk);
    let score = if launchable {
        score * outcome.value_factor(memory, defenders.len())
    } else {
        score
    };
    Some(Target {
        city: city.clone(),
        value,
        score,
        eta,
        staging: port,
        assault: plan.shore,
        defenders: defenders.len(),
        kills,
        launchable,
        sea: Some(SeaPlan {
            port,
            anchorage: plan.anchorage,
            landing: plan.shore,
            transports: chosen,
            escorts: escorts.iter().map(|ship| ship.id).collect(),
            capacity,
            force: here.len().min(MAX_FLEET_CARGO),
            risk,
            voyage,
            escorts_wanted,
            recon,
            build,
        }),
    })
}

/// The units of `chosen` a fleet of `sea` carries (wave 10): kinds its
/// transports carry, at most its capacity, attackers and units that can
/// take the city first, then siege units, then the rest (an escort).
pub(crate) fn fit<'u>(
    view: &SeatView<'_>,
    sea: &SeaPlan,
    chosen: Vec<&'u OwnUnit>,
    directed: bool,
) -> Vec<&'u OwnUnit> {
    let carriers: Vec<_> = sea
        .transports
        .iter()
        .filter_map(|&id| own(view, id))
        .collect();
    let mut fitted: Vec<&OwnUnit> = chosen
        .into_iter()
        .filter(|unit| carriers.iter().any(|ship| ship.kind.can_carry(unit.kind)))
        .collect();
    fitted.sort_by_key(|unit| {
        (
            if can_assault(unit.kind, directed) {
                0
            } else if is_siege(unit.kind) {
                1
            } else {
                2
            },
            unit.id,
        )
    });
    if directed {
        // Prefer a viable landing party. A compatible carrier with no
        // remaining berth cannot make an extra passenger deployable.
        fitted.sort_by_key(|u| {
            (
                !can_assault(u.kind, true),
                !is_siege(u.kind),
                std::cmp::Reverse(campaigns::landing_value(u.kind)),
            )
        });
        let mut slots: Vec<_> = carriers
            .iter()
            .map(|s| (s, s.kind.transport_capacity()))
            .collect();
        let mut bookings = Vec::new();
        fitted.retain(|u| {
            // An Army, aircraft or another voyage can take precedence
            // over our transports in a crowded port. Check the real
            // command before a staged force can justify declaring war.
            if view.transport_of(u.id).is_some() {
                return false;
            }
            // The next carrier can change as each hull fills. An unrelated
            // ship in between two of ours cannot be skipped by the command.
            let next = if (u.x, u.y) == sea.port {
                view.boarding_target_after(u.id, &bookings)
            } else {
                None
            };
            let cost = 1 + if u.kind.transport_capacity() > 0 {
                view.cargo(u.id).len()
            } else {
                0
            };
            let Some((ship, space)) = slots.iter_mut().find(|(s, n)| {
                next.is_none_or(|id| id == s.id) && *n >= cost && s.kind.can_carry(u.kind)
            }) else {
                return false;
            };
            *space -= cost;
            bookings.push((ship.id, cost));
            true
        });
    }
    fitted.truncate(sea.capacity.min(MAX_FLEET_CARGO));
    fitted
}

/// Opens the voyage of a launched amphibious campaign (`plan`): its ships
/// are held by it from now on.
pub(crate) fn embark(memory: &mut Memory, plan: PlanId, sea: &SeaPlan, turn: u32) {
    if !operations::room_for_voyage(memory) {
        return;
    }
    let ships: Vec<UnitId> = sea
        .transports
        .iter()
        .chain(&sea.escorts)
        .copied()
        .take(MAX_VOYAGE_SHIPS)
        .collect();
    for &ship in &ships {
        claim(memory, ship);
    }
    memory.naval.voyages.push(Voyage {
        plan: Some(plan),
        stage: OUTBOUND,
        port: sea.port,
        anchorage: sea.anchorage,
        landing: sea.landing,
        since: turn,
        ships,
        cargo: Vec::new(),
    });
}

/// Holds a ship or unit for a voyage: assigned to no plan, so no other
/// layer moves it. A ship without attack has no assignment to change.
fn claim(memory: &mut Memory, unit: UnitId) {
    memory.assign(unit, Role::Campaign, None);
}

/// Gives a ship or unit back to the reserve.
fn release(memory: &mut Memory, unit: UnitId) {
    memory.assign(unit, Role::Reserve, None);
}

/// The soldiers a fleet for `sea` should carry: those on the port's land
/// and the `fresh` attackers and `guns` siege units still to build, at
/// least one and at most `MAX_FLEET_CARGO`.
fn wanted_cargo(sea: &SeaPlan, fresh: u8, guns: u8) -> usize {
    if sea.recon && sea.force > 0 {
        // Verify old intelligence with a single hull first, even in war.
        1
    } else {
        (sea.force + usize::from(fresh) + usize::from(guns)).clamp(1, MAX_FLEET_CARGO)
    }
}

/// Whether the cities could build ships the voyage of `sea` lacks: more
/// transports for the force, or an escort.
pub(crate) fn ships_short(sea: &SeaPlan, fresh: u8, guns: u8) -> bool {
    sea.build.is_some() && (wanted_cargo(sea, fresh, guns) > sea.capacity || sea.escorts_wanted > 0)
}

/// The ships the cities are asked for, for the amphibious target the
/// campaign demand serves (`wanted`: its sea plan, and the attackers and
/// siege units still to build for it): the transports its force needs
/// beyond those at hand, at most `NAVAL_MAX_BUILD`, and an escort while one
/// is wanted. `None` asks for none.
pub(crate) fn demand(memory: &mut Memory, wanted: Option<(&SeaPlan, u8, u8)>) {
    memory.naval.transports = 0;
    memory.naval.escorts = 0;
    let Some((sea, fresh, guns)) = wanted else {
        return;
    };
    let Some(build) = sea.build else {
        return;
    };
    let short = wanted_cargo(sea, fresh, guns).saturating_sub(sea.capacity);
    let per = build.transport_capacity().max(1);
    memory.naval.transports = short.div_ceil(per).min(NAVAL_MAX_BUILD) as u8;
    memory.naval.escorts = sea.escorts_wanted.min(1) as u8;
}

/// What a city builds for the naval demand, if it should: a transport, or
/// an escort, while those under way elsewhere fall short and `spare_gold`
/// (E9) has room for one more unit's upkeep beyond them.
pub(crate) fn wanted_ship(
    memory: &Memory,
    cities: &[OwnCity],
    units: &[OwnUnit],
    city: &OwnCity,
    spare_gold: i32,
) -> Option<UnitKind> {
    let (transports, escorts) = (
        usize::from(memory.naval.transports),
        usize::from(memory.naval.escorts),
    );
    if transports + escorts == 0 {
        return None;
    }
    let others = || cities.iter().filter(|other| other.id != city.id);
    let building = |wanted: fn(UnitKind) -> bool| {
        others()
            .filter(|other| matches!(other.production, Production::Unit(kind) if wanted(kind)))
            .count()
    };
    let [built, protected] = operations::completed(memory, units);
    let (ships, guards) = (
        built + building(is_transport),
        protected + building(is_escort),
    );
    // In Director seats the caller prices all queues via actual support
    // slots. A free naval slot does not cost one gold by construction.
    if !memory.director.enabled && spare_gold <= (ships + guards) as i32 {
        return None;
    }
    if guards < escorts
        && let Some(kind) = best_escort(city, memory.director.enabled)
    {
        return Some(kind);
    }
    if ships < transports {
        return buildable_transport(std::slice::from_ref(city));
    }
    None
}

// --- The campaign's turn ---

/// Whether the amphibious campaign of `note` may sail: every member not
/// healing stands in the port, and the voyage's transports there carry
/// them all.
pub(crate) fn ready_to_sail(view: &SeatView<'_>, voyage: &Voyage, present: &[&OwnUnit]) -> bool {
    let port = voyage.port;
    let soldiers: Vec<&&OwnUnit> = present
        .iter()
        .filter(|unit| !unit.kind.is_naval())
        .collect();
    if soldiers.is_empty() || soldiers.iter().any(|unit| (unit.x, unit.y) != port) {
        return false;
    }
    let capacity: usize = voyage
        .ships
        .iter()
        .filter_map(|&id| own(view, id))
        .filter(|ship| (ship.x, ship.y) == port && is_transport(ship.kind))
        .map(|ship| ship.kind.transport_capacity())
        .sum();
    capacity >= soldiers.len()
}

/// The chance the fleet of a campaign under sail loses a ship where it
/// stands now (E6 at sea); `None` while it is in port or ashore.
pub(crate) fn fleet_risk(view: &SeatView<'_>, voyage: &Voyage) -> Option<f64> {
    if voyage.stage != OUTBOUND {
        return None;
    }
    let ships: Vec<OwnUnit> = voyage
        .ships
        .iter()
        .filter_map(|&id| own(view, id))
        .collect();
    let lead = ships.iter().find(|ship| is_transport(ship.kind))?;
    if (lead.x, lead.y) == voyage.port {
        return None;
    }
    let here: Vec<&OwnUnit> = ships
        .iter()
        .filter(|ship| (ship.x, ship.y) == (lead.x, lead.y))
        .collect();
    let grid = Grid::new(view);
    Some(danger(
        view,
        grid,
        &[(lead.x, lead.y)],
        best_defence(here.into_iter()),
    ))
}

/// The fleet's lead: the slowest transport, the lower id on a tie.
fn lead(view: &SeatView<'_>, voyage: &Voyage) -> Option<OwnUnit> {
    voyage
        .ships
        .iter()
        .filter_map(|&id| own(view, id))
        .filter(|ship| is_transport(ship.kind))
        .min_by_key(|ship| (ship.kind.stats().moves, ship.id))
        .or_else(|| {
            voyage
                .ships
                .iter()
                .filter_map(|&id| own(view, id))
                .min_by_key(|ship| (ship.kind.stats().moves, ship.id))
        })
}

/// The route safety of the voyage's ships.
fn voyage_sea(view: &SeatView<'_>, voyage: &Voyage) -> Sea {
    let kinds: Vec<UnitKind> = voyage
        .ships
        .iter()
        .filter_map(|&id| own(view, id))
        .map(|ship| ship.kind)
        .collect();
    Sea::new(view, safety_of(view, kinds.into_iter()))
}

/// One step of a unit in a direction; refused, the unit is woken (from
/// sentry or fortified duty) and tries once more.
fn step(actor: &mut Actor<'_, '_>, unit: UnitId, direction: usize) -> bool {
    if actor.apply(Command::MoveByDirection(unit, direction)) {
        return true;
    }
    actor.apply(Command::Wake(unit)) && actor.apply(Command::MoveByDirection(unit, direction))
}

/// Sails `ship` along `path` (tiles, the start left out), at most `steps`
/// tiles; stops where the next tile holds a foreign unit or the move is
/// refused. Returns where it stands.
fn sail_along(
    actor: &mut Actor<'_, '_>,
    ship: UnitId,
    path: &[(i32, i32)],
    steps: i32,
) -> Option<(i32, i32)> {
    let seat = actor.view().seat();
    for &tile in path.iter().take(steps.max(0) as usize) {
        let view = actor.view();
        let now = own(&view, ship)?;
        if now.moves_left <= 0 {
            break;
        }
        if view
            .seen_units()
            .iter()
            .any(|unit| unit.owner != seat && (unit.x, unit.y) == tile)
        {
            break;
        }
        let Some(towards) = direction(&view, (now.x, now.y), tile) else {
            break;
        };
        if !step(actor, ship, towards) {
            break;
        }
    }
    own(&actor.view(), ship).map(|now| (now.x, now.y))
}

/// Sails the whole fleet towards `goal` as one stack: the lead goes as far
/// as the slowest ship can follow, the others join it. A ship apart from
/// the lead sails to it on its own.
fn sail_fleet(actor: &mut Actor<'_, '_>, memory: &mut Memory, voyage: &Voyage, goal: (i32, i32)) {
    let view = actor.view();
    let Some(head) = lead(&view, voyage) else {
        return;
    };
    let sea = voyage_sea(&view, voyage);
    let ships: Vec<OwnUnit> = voyage
        .ships
        .iter()
        .filter_map(|&id| own(&view, id))
        .collect();
    let seafaring = super::civilization::Strategy::read(&view).seafaring;
    let pace = ships
        .iter()
        .map(|ship| ship_speed(ship.kind, seafaring))
        .min()
        .unwrap_or(1)
        .max(1);
    let start = (head.x, head.y);
    let at = if start == goal {
        start
    } else {
        match sea.passage(&view, &head, goal, memory.director.enabled) {
            Some(path) => sail_along(actor, head.id, &path, pace).unwrap_or(start),
            None => start,
        }
    };
    for ship in ships.iter().filter(|ship| ship.id != head.id) {
        let Some(now) = own(&actor.view(), ship.id) else {
            continue;
        };
        if (now.x, now.y) != at
            && let Some(path) = sea.passage(&actor.view(), &now, at, memory.director.enabled)
        {
            sail_along(actor, ship.id, &path, ship_speed(now.kind, seafaring));
        }
    }
    for ship in &ships {
        if let Some(now) = own(&actor.view(), ship.id) {
            memory.set_status(now.id, Status::Moving);
        }
    }
}

/// Holds the fleet where it stands: each ship on sentry once.
fn moor(actor: &mut Actor<'_, '_>, memory: &mut Memory, voyage: &Voyage) {
    for &id in &voyage.ships {
        let Some(ship) = own(&actor.view(), id) else {
            continue;
        };
        if memory.assignment(id).map(|job| job.status) == Some(Status::Fortified) {
            continue;
        }
        if !ship.busy {
            actor.apply(Command::Sentry(id));
        }
        memory.set_status(id, Status::Fortified);
    }
}

/// The muster of an amphibious campaign, for its ships: they sail to the
/// port and wait there (the soldiers walk there with the land muster).
pub(crate) fn muster(actor: &mut Actor<'_, '_>, memory: &mut Memory, plan: PlanId) {
    let Some(voyage) = memory.naval.voyage(plan).cloned() else {
        return;
    };
    let view = actor.view();
    let mut sea = voyage_sea(&view, &voyage);
    let seafaring = super::civilization::Strategy::read(&view).seafaring;
    for &id in &voyage.ships {
        let Some(ship) = own(&actor.view(), id) else {
            continue;
        };
        if (ship.x, ship.y) == voyage.port {
            continue;
        }
        // Before assembly the ships travel independently. A shallow
        // escort already in port cannot restrict a Carrack's approach.
        if memory.director.enabled {
            sea.safety = actor.view().sea_safety(ship.kind);
        }
        if let Some(path) = sea.passage(&actor.view(), &ship, voyage.port, memory.director.enabled)
        {
            sail_along(actor, id, &path, ship_speed(ship.kind, seafaring));
            memory.set_status(id, Status::Moving);
        }
    }
    let in_port = Voyage {
        ships: voyage
            .ships
            .iter()
            .copied()
            .filter(|&id| {
                own(&actor.view(), id).is_some_and(|ship| (ship.x, ship.y) == voyage.port)
            })
            .collect(),
        ..voyage
    };
    moor(actor, memory, &in_port);
}

/// The voyage of an amphibious campaign under sail: the soldiers in the
/// port board, members left behind return to the reserve, the fleet sails
/// for the anchorage (or waits in port while the route is too dangerous),
/// and at the anchorage the force lands, unless the target, now in sight,
/// holds more than it can take: then the campaign ends there.
pub(crate) fn sail(actor: &mut Actor<'_, '_>, memory: &mut Memory, note: &CampaignNote) {
    let Some(voyage) = memory.naval.voyage(note.plan).cloned() else {
        return;
    };
    let Some(plan) = memory.plan(note.plan).cloned() else {
        return;
    };
    let turn = actor.view().turn();
    // Board in the port.
    let mut boarded = 0;
    for &id in &plan.units {
        let view = actor.view();
        let Some(unit) = own(&view, id) else {
            continue;
        };
        if unit.kind.is_naval()
            || view.transport_of(id).is_some()
            || (unit.x, unit.y) != voyage.port
        {
            continue;
        }
        if memory.director.enabled {
            if !view
                .boarding_target(id)
                .is_some_and(|carrier| voyage.ships.contains(&carrier))
            {
                continue;
            }
            if view.is_sentry(id) {
                actor.apply(Command::Wake(id));
            }
        }
        if actor.apply(Command::BoardOrDeboard(id)) {
            let view = actor.view();
            match view.transport_of(id) {
                Some(ship) if voyage.ships.contains(&ship) => boarded += 1,
                // A ship outside the voyage took it: off again.
                Some(_) => {
                    actor.apply(Command::BoardOrDeboard(id));
                }
                None => {}
            }
        }
    }
    let view = actor.view();
    let aboard: Vec<UnitId> = plan
        .units
        .iter()
        .copied()
        .filter(|&id| view.transport_of(id).is_some())
        .collect();
    let Some(head) = lead(&view, &voyage) else {
        return;
    };
    let in_port = (head.x, head.y) == voyage.port;
    if in_port {
        // Members not aboard when the fleet leaves stay home.
        let route = voyage_sea(&view, &voyage).passage(
            &view,
            &head,
            voyage.anchorage,
            memory.director.enabled,
        );
        if memory.director.enabled {
            // Never sail with a token force because a different ship
            // received the troops, a transport sank or a berth was full.
            let complete = plan.units.iter().all(|&id| {
                view.transport_of(id)
                    .is_some_and(|ship| voyage.ships.contains(&ship))
            });
            if route.is_none() || !complete {
                campaigns::end_from_sea(
                    actor,
                    memory,
                    note,
                    if complete {
                        "route blocked"
                    } else {
                        "incomplete embarkation"
                    },
                );
                return;
            }
        }
        let fleet: Vec<OwnUnit> = voyage
            .ships
            .iter()
            .filter_map(|&id| own(&view, id))
            .collect();
        let grid = Grid::new(&view);
        let mut tiles = route.unwrap_or_default();
        tiles.push(voyage.port);
        let risk = danger(&view, grid, &tiles, best_defence(fleet.iter()));
        let loss = memory.director.enabled && memory.director.fronts.lost_at_sea();
        let escorted = fleet
            .iter()
            .any(|ship| is_escort(ship.kind) && (ship.x, ship.y) == voyage.port);
        if risk > launch_risk(loss, escorted) || aboard.is_empty() {
            actor.turn.trace(
                "fleet_waits",
                &format!(
                    "plan {} risk {risk:.2} aboard {} boarded {boarded}, turn {turn}",
                    note.plan,
                    aboard.len()
                ),
            );
            moor(actor, memory, &voyage);
            return;
        }
        let left: Vec<UnitId> = plan
            .units
            .iter()
            .copied()
            .filter(|id| !aboard.contains(id))
            .collect();
        for id in left {
            release(memory, id);
        }
        actor.turn.trace(
            "fleet_sailed",
            &format!(
                "plan {} ships {} aboard {} from ({}, {}) to ({}, {}) risk {risk:.2}, turn {turn}",
                note.plan,
                voyage.ships.len(),
                aboard.len(),
                voyage.port.0,
                voyage.port.1,
                voyage.anchorage.0,
                voyage.anchorage.1
            ),
        );
    }
    sail_fleet(actor, memory, &voyage, voyage.anchorage);
    let view = actor.view();
    let Some(head) = lead(&view, &voyage) else {
        return;
    };
    if (head.x, head.y) != voyage.anchorage {
        return;
    }
    if memory.director.enabled
        && voyage
            .ships
            .iter()
            .any(|&id| own(&view, id).is_some_and(|ship| (ship.x, ship.y) != voyage.anchorage))
    {
        return;
    }
    // At the anchorage: E6 with the target in sight, then the landing.
    if let Some(reason) = campaigns::landing_check(&view, memory, note) {
        campaigns::end_from_sea(actor, memory, note, &reason);
        return;
    }
    land(actor, memory, &voyage, note);
}

/// An amphibious soldier may go straight for a weak exposed port.
fn shore_attack(kind: UnitKind, odds: f64, minimum: f64) -> bool {
    kind.amphibious() && can_take(kind) && odds >= 0.65_f64.max(minimum)
}

/// Require the same wartime objective and positive value as a land attack.
/// With more than one defender ashore, keep the covering force together.
fn direct_landing(
    view: &SeatView<'_>,
    memory: &Memory,
    note: &CampaignNote,
    unit: &OwnUnit,
) -> Option<usize> {
    if !memory.director.enabled
        || !unit.can_attack
        || unit.moves_left <= 0
        || !unit.kind.amphibious()
    {
        return None;
    }
    let step = direction(view, (unit.x, unit.y), note.target)?;
    let rival = usize::from(note.rival);
    if !campaigns::at_war_with(view, rival) || !memory.plan(note.plan)?.units.contains(&unit.id) {
        return None;
    }
    let city = view
        .known_cities()
        .into_iter()
        .find(|c| c.in_sight && c.owner == rival && (c.x, c.y) == note.target)?;
    let defenders: Vec<_> = view
        .seen_units()
        .into_iter()
        .filter(|u| {
            (u.x, u.y) == note.target && land_military(u.kind) && u.kind.stats().defense > 0
        })
        .collect();
    if memory.plan(note.plan)?.goal != super::memory::Goal::City(city.id) {
        return None;
    }
    let minimum = memory.profile.defense.counter_min_odds;
    let odds = match defenders.as_slice() {
        [] => 1.,
        [guard] if guard.owner == rival => {
            let p = view.combat_odds(unit.id, guard.id)?.attacker_wins;
            let value = campaigns::city_value(view, &city) + f64::from(guard.kind.stats().cost);
            if !campaigns::should_attack(
                p,
                value,
                campaigns::value_self(unit.kind, unit.hp),
                minimum,
            ) {
                return None;
            }
            p
        }
        _ => return None,
    };
    shore_attack(unit.kind, odds, minimum).then_some(step)
}

/// Steps the cargo ashore: onto the landing tile, or another land tile
/// beside the anchorage when it is held (the one nearest the target, the
/// better defended on a tie).
fn land(actor: &mut Actor<'_, '_>, memory: &mut Memory, voyage: &Voyage, note: &CampaignNote) {
    let view = actor.view();
    let grid = Grid::new(&view);
    let seat = view.seat();
    let foreign: BTreeSet<(i32, i32)> = view
        .seen_units()
        .iter()
        .filter(|unit| unit.owner != seat)
        .map(|unit| (unit.x, unit.y))
        .collect();
    let cities: BTreeSet<(i32, i32)> = view
        .known_cities()
        .iter()
        .map(|city| (city.x, city.y))
        .collect();
    let at = voyage.anchorage;
    let shores: Vec<(i32, i32)> = {
        let mut shores: Vec<(ShoreKey, (i32, i32))> = grid
            .ring(at, 1)
            .into_iter()
            .filter(|tile| !foreign.contains(tile) && !cities.contains(tile))
            .filter(|&tile| !memory.director.enabled || grid.distance(tile, note.target) == 1)
            .filter_map(|tile| {
                let known = view.tile(tile.0, tile.1)?;
                (!known.terrain.is_water()).then(|| {
                    (
                        (
                            i32::from(tile != voyage.landing),
                            grid.distance(tile, note.target),
                            -known.terrain.defense_bonus(),
                        ),
                        tile,
                    )
                })
            })
            .collect();
        shores.sort();
        shores.into_iter().map(|(_, tile)| tile).collect()
    };
    let Some(&shore) = shores.first() else {
        if memory.director.enabled {
            campaigns::end_from_sea(actor, memory, note, "landing blocked");
            return;
        }
        moor(actor, memory, voyage);
        return;
    };
    let cargo: Vec<UnitId> = voyage
        .ships
        .iter()
        .flat_map(|&ship| view.cargo(ship))
        .collect();
    let mut landed = 0usize;
    for id in cargo {
        let view = actor.view();
        let Some(unit) = own(&view, id) else {
            continue;
        };
        if let Some(heading) = direct_landing(&view, memory, note, &unit)
            && actor.apply(Command::MoveByDirection(id, heading))
        {
            let ashore =
                own(&actor.view(), id).is_some() && actor.view().transport_of(id).is_none();
            landed += usize::from(ashore);
            actor.turn.trace(
                "amphibious_assault",
                &format!(
                    "plan={} unit={} kind={} ashore={ashore}",
                    note.plan.get(),
                    id.get(),
                    unit.kind.index()
                ),
            );
            continue;
        }
        let Some(towards) = direction(&actor.view(), (unit.x, unit.y), shore) else {
            continue;
        };
        if step(actor, id, towards) {
            landed += 1;
        }
    }
    let view = actor.view();
    let still: usize = voyage
        .ships
        .iter()
        .map(|&ship| view.cargo(ship).len())
        .sum();
    let turn = view.turn();
    actor.turn.trace(
        "fleet_landed",
        &format!(
            "plan {} {landed} units at ({}, {}), {still} aboard, turn {turn}",
            note.plan, shore.0, shore.1,
        ),
    );
    if still == 0 && landed > 0 {
        if let Some(saved) = memory.naval.voyage_mut(note.plan) {
            saved.stage = LANDED;
            saved.landing = shore;
            saved.since = turn;
        }
        if let Some(saved) = memory
            .campaigns
            .notes
            .iter_mut()
            .find(|saved| saved.plan == note.plan)
        {
            saved.assault = shore;
        }
    }
    moor(actor, memory, voyage);
}

/// The fleet of a campaign ashore waits at the anchorage.
pub(crate) fn wait_offshore(actor: &mut Actor<'_, '_>, memory: &mut Memory, plan: PlanId) {
    let Some(voyage) = memory.naval.voyage(plan).cloned() else {
        return;
    };
    let away = voyage
        .ships
        .iter()
        .any(|&id| own(&actor.view(), id).is_some_and(|ship| (ship.x, ship.y) != voyage.anchorage));
    if away {
        sail_fleet(actor, memory, &voyage, voyage.anchorage);
    }
    moor(actor, memory, &voyage);
}

/// Whether the campaign of `plan` is amphibious.
pub(crate) fn is_amphibious(memory: &Memory, plan: PlanId) -> bool {
    memory.naval.voyage(plan).is_some()
}

/// A campaign ended (E6): its voyage, if any, turns for home, holding the
/// members `units` until it has brought back those that need it.
pub(crate) fn campaign_ended(memory: &mut Memory, plan: PlanId, units: &[UnitId], turn: u32) {
    let Some(voyage) = memory.naval.voyage_mut(plan) else {
        return;
    };
    voyage.plan = None;
    voyage.stage = GATHER;
    voyage.since = turn;
    voyage.cargo = units.to_vec();
    for &unit in units {
        claim(memory, unit);
    }
}

// --- Fleets bringing campaigns home ---

/// One owner per hull or passenger. Also covers non-military settlers,
/// which do not normally have a military assignment.
pub(super) fn reserved(memory: &Memory, id: UnitId) -> bool {
    memory.director.enabled
        && (colonization::reserved(memory, id) || operations::reserved(memory, id))
}

pub(super) use colonization::order as colony_order;

/// Runs the fleets whose campaign has ended (stage `GATHER` or
/// `HOMEWARD`): those that need a ride board, the fleet sails home and
/// unloads, and ships and units return to the reserve. A voyage whose
/// campaign vanished turns for home too. Called each turn after the
/// campaign review, before the other layers move units.
pub(crate) fn review(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    survey: &super::plans::Survey,
) {
    if memory.director.enabled {
        operations::act(actor, memory);
        colonization::act(actor, memory, survey);
        operations::ferry::act(actor, memory, survey);
        patrol::act(actor, memory);
        exploration::act(actor, memory);
    } else {
        scout(actor, memory);
    }
    let turn = actor.view().turn();
    // A campaign that vanished (its units all lost) leaves its fleet.
    let orphans: Vec<PlanId> = memory
        .naval
        .voyages
        .iter()
        .filter_map(|voyage| voyage.plan)
        .filter(|&plan| memory.plan(plan).is_none())
        .collect();
    for plan in orphans {
        campaign_ended(memory, plan, &[], turn);
    }
    let living: BTreeSet<UnitId> = actor.view().units().iter().map(|unit| unit.id).collect();
    for voyage in &mut memory.naval.voyages {
        voyage.ships.retain(|id| living.contains(id));
        voyage.cargo.retain(|id| living.contains(id));
    }
    let (homeward, outbound): (Vec<Voyage>, Vec<Voyage>) =
        std::mem::take(&mut memory.naval.voyages)
            .into_iter()
            .partition(|voyage| voyage.plan.is_none());
    memory.naval.voyages = outbound;
    for voyage in homeward {
        if let Some(kept) = bring_home(actor, memory, voyage, turn) {
            memory.naval.voyages.push(kept);
        }
    }
}

/// One turn of a fleet bringing a campaign home; the voyage, unless it has
/// ended.
fn bring_home(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    mut voyage: Voyage,
    turn: u32,
) -> Option<Voyage> {
    let view = actor.view();
    let land = Land::new(&view);
    let home = land.component(voyage.port);
    // Cargo standing in one of our cities, on the port's land or on any
    // land holding one of our cities (a city just taken) walks home and
    // needs no ride.
    let cities: BTreeSet<(i32, i32)> = view.cities().iter().map(|city| (city.x, city.y)).collect();
    let ours: BTreeSet<u32> = cities
        .iter()
        .map(|&at| land.component(at))
        .chain([home])
        .filter(|&part| part != 0)
        .collect();
    let (needs, done): (Vec<UnitId>, Vec<UnitId>) = voyage.cargo.iter().copied().partition(|&id| {
        own(&view, id).is_some_and(|unit| {
            view.transport_of(id).is_some()
                || (!cities.contains(&(unit.x, unit.y))
                    && !ours.contains(&land.component((unit.x, unit.y))))
        })
    });
    for id in done {
        release(memory, id);
    }
    voyage.cargo = needs;
    let elapsed = turn.saturating_sub(voyage.since);
    if memory.director.enabled && elapsed >= RETURN_MAX_TURNS && !voyage.ships.is_empty() {
        // Return routes can close, or one transport can fall behind the
        // lead. Release empty hulls, but never orphan living passengers.
        voyage.ships.retain(|&id| {
            if view.cargo(id).is_empty() {
                release(memory, id);
                false
            } else {
                true
            }
        });
        if !voyage.ships.is_empty() {
            if (elapsed - RETURN_MAX_TURNS).is_multiple_of(4) {
                for &id in &voyage.ships {
                    if let Some(ship) = own(&actor.view(), id) {
                        colonization::rescue(actor, &ship);
                    }
                }
                if voyage
                    .ships
                    .iter()
                    .all(|&id| actor.view().cargo(id).is_empty())
                {
                    finish(actor, memory, &voyage, "fleet_recovered");
                    return None;
                }
            }
            return Some(voyage);
        }
    }
    if voyage.ships.is_empty() || elapsed >= RETURN_MAX_TURNS {
        finish(actor, memory, &voyage, "fleet_given_up");
        return None;
    }
    if !cities.contains(&voyage.port) {
        // The port was lost: the nearest of our cities the fleet reaches.
        let sea = voyage_sea(&view, &voyage);
        if let Some(head) = lead(&view, &voyage) {
            let reached = if memory.director.enabled {
                sea.charted(&view, head.kind, (head.x, head.y), i32::MAX)
            } else {
                sea.flood((head.x, head.y))
            };
            if let Some((_, port)) = view
                .cities()
                .iter()
                .filter_map(|city| {
                    reached
                        .get(&(city.x, city.y))
                        .map(|r| (r.0, (city.x, city.y)))
                })
                .min()
            {
                voyage.port = port;
            }
        }
    }
    if voyage.stage == GATHER {
        let view = actor.view();
        let ashore: Vec<OwnUnit> = voyage
            .cargo
            .iter()
            .filter_map(|&id| own(&view, id))
            .filter(|unit| view.transport_of(unit.id).is_none())
            .collect();
        if ashore.is_empty() || turn >= voyage.since + GATHER_WAIT {
            // Units still ashore stay behind.
            for unit in &ashore {
                release(memory, unit.id);
            }
            voyage
                .cargo
                .retain(|id| !ashore.iter().any(|unit| unit.id == *id));
            voyage.stage = HOMEWARD;
            voyage.since = turn;
            actor.turn.trace(
                "fleet_homeward",
                &format!(
                    "ships {} aboard {} left {}, turn {turn}",
                    voyage.ships.len(),
                    voyage.cargo.len(),
                    ashore.len()
                ),
            );
        } else {
            gather(actor, memory, &voyage, &ashore);
        }
    }
    if voyage.stage == HOMEWARD {
        sail_fleet(actor, memory, &voyage, voyage.port);
        let home = lead(&actor.view(), &voyage).is_some_and(|head| (head.x, head.y) == voyage.port);
        if home {
            for &ship in &voyage.ships {
                if !actor.view().cargo(ship).is_empty()
                    && (!memory.director.enabled
                        || own(&actor.view(), ship).is_some_and(|s| cities.contains(&(s.x, s.y))))
                {
                    actor.apply(Command::UnloadAll(ship));
                }
            }
            if memory.director.enabled
                && voyage
                    .ships
                    .iter()
                    .any(|&id| !actor.view().cargo(id).is_empty())
            {
                return Some(voyage);
            }
            finish(actor, memory, &voyage, "fleet_home");
            return None;
        }
    }
    Some(voyage)
}

/// Units ashore walk to the fleet and board: one beside a ship with room
/// steps onto it, the others walk to the landing.
fn gather(actor: &mut Actor<'_, '_>, memory: &mut Memory, voyage: &Voyage, ashore: &[OwnUnit]) {
    let view = actor.view();
    let grid = Grid::new(&view);
    let decks: Vec<(i32, i32)> = voyage
        .ships
        .iter()
        .filter_map(|&id| own(&view, id))
        .filter(|ship| is_transport(ship.kind))
        .map(|ship| (ship.x, ship.y))
        .collect();
    for unit in ashore {
        let Some(now) = own(&actor.view(), unit.id) else {
            continue;
        };
        if now.moves_left <= 0 {
            continue;
        }
        let deck = decks
            .iter()
            .copied()
            .find(|&deck| grid.distance(deck, (now.x, now.y)) == 1);
        if let Some(deck) = deck
            && let Some(towards) = direction(&actor.view(), (now.x, now.y), deck)
            && step(actor, now.id, towards)
        {
            continue;
        }
        if (now.x, now.y) != voyage.landing {
            if now.busy {
                actor.apply(Command::CancelOrder(now.id));
            }
            actor.apply(Command::GoTo(now.id, voyage.landing.0, voyage.landing.1));
        } else {
            stand(actor, memory, &now);
        }
    }
    let at = voyage.anchorage;
    let away = voyage
        .ships
        .iter()
        .any(|&id| own(&actor.view(), id).is_some_and(|ship| (ship.x, ship.y) != at));
    if away {
        sail_fleet(actor, memory, voyage, at);
    }
    moor(actor, memory, voyage);
}

/// Ends a voyage: its ships and units return to the reserve.
fn finish(actor: &mut Actor<'_, '_>, memory: &mut Memory, voyage: &Voyage, kind: &str) {
    for &id in voyage.ships.iter().chain(&voyage.cargo) {
        release(memory, id);
    }
    // Ships without attack need no job.
    let view = actor.view();
    for &id in &voyage.ships {
        if own(&view, id).is_some_and(|ship| !ship.kind.is_military()) {
            memory.unassign(id);
        }
    }
    actor.turn.trace(
        kind,
        &format!(
            "ships {} units {} at ({}, {}), turn {}",
            voyage.ships.len(),
            voyage.cargo.len(),
            voyage.port.0,
            voyage.port.1,
            view.turn()
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_attacks_from_the_ship_require_the_capability_and_favorable_odds() {
        assert!(shore_attack(UnitKind::Berserk, 0.81, 0.7));
        assert!(shore_attack(UnitKind::Marine, 0.81, 0.7));
        assert!(!shore_attack(UnitKind::Knight, 0.99, 0.7));
        assert!(!shore_attack(UnitKind::Berserk, 0.51, 0.1));
        assert!(!shore_attack(UnitKind::Marine, 0.81, 0.9));
    }

    #[test]
    fn a_recent_fleet_loss_changes_the_next_unescorted_launch() {
        let moderate_risk = VOYAGE_MAX_RISK * 0.75;
        assert!(moderate_risk <= launch_risk(false, false));
        assert!(moderate_risk > launch_risk(true, false));
        assert!(moderate_risk <= launch_risk(true, true));
    }

    #[test]
    fn transports_carry_soldiers_and_escorts_fight() {
        for kind in [UnitKind::Galley, UnitKind::Caravel, UnitKind::Galleon] {
            assert!(is_transport(kind), "{kind:?}");
            assert!(!is_escort(kind), "{kind:?} sails as a transport");
            assert!(kind.can_carry(UnitKind::Spearman));
        }
        assert!(is_escort(UnitKind::Frigate));
        assert!(!is_transport(UnitKind::Spearman) && !is_escort(UnitKind::Spearman));
        assert!(!is_transport(UnitKind::Army), "an Army is no ship");
    }

    #[test]
    fn sea_routing_respects_harbours_safety_blocks_fog_and_horizontal_wrap() {
        let grid = Grid::wrapping(6, 6);
        let mut terrain = TileGrid::with_grid(grid, 6, 6, None);
        // Row 2: coastal channel across the horizontal seam (cols 5, 0, 1), with Ocean at col 2,
        // unknown fog at col 3, and land harbour at (4, 2).
        terrain.set((5, 2), Some(Terrain::Coast));
        terrain.set((0, 2), Some(Terrain::Coast));
        terrain.set((1, 2), Some(Terrain::Coast));
        terrain.set((2, 2), Some(Terrain::Ocean));
        terrain.set((4, 2), Some(Terrain::Grassland));
        // Alternate coastal detour via row 3 around (0, 2).
        terrain.set((5, 3), Some(Terrain::Coast));
        terrain.set((0, 3), Some(Terrain::Coast));

        let coast_only = SeaSafety {
            sea: false,
            ocean: false,
        };
        let open_ocean = SeaSafety {
            sea: true,
            ocean: true,
        };
        let sea = Sea {
            terrain: terrain.clone(),
            harbours: BTreeSet::from([(4, 2)]),
            blocked: BTreeSet::new(),
            safety: coast_only,
        };
        assert_eq!(sea.search((5, 2), 0, |_, _| true).len(), 1);
        let one = sea.search((5, 2), 1, |_, _| true);
        assert!(one.contains_key(&(0, 2)) && !one.contains_key(&(1, 2)));
        // Wraps cleanly across seam from (5, 2) to (1, 2).
        assert_eq!(sea.path((5, 2), (1, 2)), Some(vec![(0, 2), (1, 2)]));
        // Coastal safety refuses Ocean at (2, 2); Ocean safety permits it.
        assert_eq!(sea.path((1, 2), (2, 2)), None);
        let ocean_sea = Sea {
            terrain: terrain.clone(),
            harbours: BTreeSet::from([(4, 2)]),
            blocked: BTreeSet::new(),
            safety: open_ocean,
        };
        assert_eq!(ocean_sea.path((1, 2), (2, 2)), Some(vec![(2, 2)]));
        // An independent approach can use the deep channel. The same
        // chart must close it again for the assembled shallow fleet.
        let mut approach = Sea {
            terrain: terrain.clone(),
            harbours: BTreeSet::new(),
            blocked: BTreeSet::new(),
            safety: open_ocean,
        };
        assert!(approach.path((0, 2), (2, 2)).is_some());
        approach.safety = coast_only;
        assert!(approach.path((0, 2), (2, 2)).is_none());
        // Harbour (4, 2) is reachable westward across the seam around the fog at (3, 2).
        assert_eq!(
            ocean_sea.path((1, 2), (4, 2)),
            Some(vec![(0, 2), (5, 2), (4, 2)])
        );
        // An isolated tile surrounded by fog is unreachable.
        assert_eq!(ocean_sea.path((1, 2), (3, 5)), None);
        // Enemy-blocked tile at (0, 2) forces coastal detour through row 3.
        let blocked_sea = Sea {
            terrain,
            harbours: BTreeSet::from([(4, 2)]),
            blocked: BTreeSet::from([(0, 2)]),
            safety: coast_only,
        };
        assert_eq!(
            blocked_sea.path((5, 2), (1, 2)),
            Some(vec![(5, 3), (0, 3), (1, 2)])
        );
    }
}

#[cfg(test)]
mod maritime_tests {
    use super::*;
    #[test]
    fn ship_speed_applies_the_published_bonus_once() {
        assert_eq!(
            ship_speed(UnitKind::Galley, true) - ship_speed(UnitKind::Galley, false),
            TRAIT_ADVANTAGES.seafaring_ship_moves
        );
        assert_eq!(
            ship_speed(UnitKind::Archer, true),
            ship_speed(UnitKind::Archer, false)
        );
    }
    #[test]
    fn a_single_scout_uses_the_cheapest_available_hull() {
        let port = OwnCity {
            id: CityId::new(8),
            x: 0,
            y: 0,
            size: 4,
            production: Production::Unit(UnitKind::Warrior),
            build_choices: vec![
                Production::Unit(UnitKind::Galley),
                Production::Unit(UnitKind::Curragh),
            ],
        };
        assert_eq!(explorer(&[], &port), Some(UnitKind::Curragh));
        let mut other = port.clone();
        other.id = CityId::new(9);
        other.production = Production::Unit(UnitKind::Galley);
        assert_eq!(explorer(&[other], &port), None);
    }
}
