//! E18 for aircraft (wave 8B): the missions of Sonata's fixed-wing
//! aircraft each turn, what they cost in risk, and the aircraft and
//! counter-air the cities build.
//!
//! Fixed-wing aircraft (AGENTS.md, "Recorded exception: aircraft") are
//! base-only and fly one mission a turn: a bombing run within their
//! operational range, a recon flight over a 3×3 patch within it, a rebase
//! to another base within three times it, or air superiority (fighters
//! only) covering the tiles within half of it. They never attack directly.
//! A run meets, in turn, enemy fighters on air superiority (any detection
//! aborts the run), the city's SAM Battery and up to four anti-air units on
//! the tile; [`risk`] reads each from what the seat sees, and a SAM Battery
//! (never shown on the map) from the losses it remembers.
//!
//! [`fly`] runs once a turn, before the campaigns are reviewed and run:
//!
//! 1. **Air superiority** over every threatened place (a city bombed
//!    lately or in reach of a seen enemy aircraft, a campaign force under a
//!    live air threat), the most valuable first, by the fighter nearest it,
//!    rebasing it first when its base is too far.
//! 2. **Recon** of a campaign target, the strike force's target, or an
//!    enemy city near us, out of sight, by an aircraft whose best strike is
//!    worth less than the look.
//! 3. **Strikes**, the best expected value first: a campaign target's
//!    defenders or Walls when the assault is near, enemy units that can
//!    reach our cities or force within `THREAT_TURNS`, an enemy city at war
//!    near us (its Walls, which a launch reads), and other
//!    enemy units in reach for a share of their worth.
//! 4. **Rebase** of the aircraft left towards the front (the active
//!    campaign's target, the strike target, or the nearest enemy city at
//!    war), to a guarded base nearer it.
//!
//! [`AirSurvey`] feeds the plan layer's production: [`counter_air`] for a
//! threatened city (a SAM Battery once bombed, an anti-air unit, fighters)
//! and [`strike_aircraft`] while a war gives bombers a use.

use super::Actor;
use super::campaigns::{self, value_self};
use super::constants::{
    AA_DEFENCE_FACTOR, AA_SHOOTERS, AIR_BUILD_TURNS, AIR_RAID_TURNS, BOMBARD_MIN_CITY_SIZE,
    CAMPAIGN_STRIKE_WEIGHT, CAP_DETECT_CHANCE, CAP_DETECT_STEALTH_CHANCE, CAP_PER_PLACE,
    CITIES_PER_AIRCRAFT, HOLD_DISTANCE, K_SIZE, MAX_CAP_FIGHTERS, MAX_SAM_SUSPECTS,
    MAX_STRIKE_AIRCRAFT, OPPORTUNITY_STRIKE_WEIGHT, RECON_FRONT_VALUE, RECON_TARGET_VALUE,
    SAM_FIRE_CHANCE, SAM_FIRE_STEALTH_CHANCE, SAM_MEMORY_TURNS, SAM_POWER, SOFTEN_STRIKE_WEIGHT,
    STRIKE_IMMINENT_STEPS, THREAT_STRIKE_WEIGHT, THREAT_TURNS, WALLS_BOMBARD_DEFENCE,
    WALLS_STRIKE_VALUE,
};
use super::geometry::Grid;
use super::memory::{Goal, Memory, Posture, SamSuspect};
use super::plans::Survey;
use civcraft_sim::agent_api::{
    Building, CityId, Command, OwnCity, OwnUnit, Pact, Production, SeatView, SeenCity, SeenUnit,
    UnitId, UnitKind,
};
use std::collections::BTreeSet;

// --- What the seat knows of the air war ---

/// Whether the seat is at war with `owner` (a nation it has no relation
/// with, such as the barbarians, counts as at war; the game's interceptions
/// and anti-air fire answer only nations at war).
fn hostile(view: &SeatView<'_>, owner: usize) -> bool {
    owner != view.seat()
        && view
            .relations()
            .iter()
            .find(|relation| relation.rival == owner)
            .is_none_or(|relation| relation.pact == Pact::War)
}

/// A fighter that can fly air superiority.
fn is_fighter(kind: UnitKind) -> bool {
    kind.air_stats().air_superiority
}

/// A fixed-wing aircraft whose bombing runs are its use (a Bomber, not a
/// fighter that can also bombard).
fn is_bomber(kind: UnitKind) -> bool {
    let air = kind.air_stats();
    air.fixed_wing && !air.air_superiority && kind.stats().bombard > 0
}

/// A ground unit that answers aircraft (Flak, Mobile SAM): anti-air
/// defence on its tile.
fn is_anti_air(kind: UnitKind) -> bool {
    let air = kind.air_stats();
    !air.fixed_wing && !kind.is_naval() && air.air_defense > 0
}

/// Whether a run may fall on a city's units without costing the prize (as
/// E18 for siege units): a city of one loses no citizen to bombardment, and
/// from `BOMBARD_MIN_CITY_SIZE` up a lost citizen still leaves a city.
fn spares_citizens(city: &SeenCity) -> bool {
    city.size == 1 || city.size >= BOMBARD_MIN_CITY_SIZE
}

/// What the plan layer reads of the air war for production (E9), from the
/// seat's view: no fog is read, only enemy aircraft in sight and the raids
/// the seat suffered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AirSurvey {
    /// Our cities that want counter-air: bombed within `AIR_RAID_TURNS`, in
    /// the operational range of an enemy aircraft in sight, or within
    /// `HOLD_DISTANCE` of a city of a nation at war that raided us lately.
    pub(crate) threatened: Vec<CityId>,
    /// Those bombed within `AIR_RAID_TURNS` (a SAM Battery answers them).
    pub(crate) bombed: Vec<CityId>,
    /// Bombers have a use: a campaign runs, the posture is War, or we are at
    /// war with a nation whose city we know.
    pub(crate) strike_use: bool,
}

impl AirSurvey {
    pub(crate) fn new(view: &SeatView<'_>, memory: &Memory, cities: &[OwnCity]) -> Self {
        let grid = Grid::new(view);
        let now = view.turn();
        let recent = |turn: u32| now.saturating_sub(turn) <= AIR_RAID_TURNS;
        let enemy_aircraft: Vec<SeenUnit> = view
            .seen_units()
            .into_iter()
            .filter(|unit| unit.kind.air_stats().fixed_wing && hostile(view, unit.owner))
            .collect();
        let raiders: Vec<usize> = view
            .air_raids()
            .into_iter()
            .filter(|&(rival, turn)| recent(turn) && hostile(view, rival))
            .map(|(rival, _)| rival)
            .collect();
        let known = view.known_cities();
        let raider_cities: Vec<(i32, i32)> = known
            .iter()
            .filter(|city| raiders.contains(&city.owner))
            .map(|city| (city.x, city.y))
            .collect();
        let mut threatened = Vec::new();
        let mut bombed = Vec::new();
        for city in cities {
            let at = (city.x, city.y);
            let hit = view.city_bombed_turn(city.id).is_some_and(recent);
            let in_reach = enemy_aircraft.iter().any(|plane| {
                grid.distance((plane.x, plane.y), at) <= plane.kind.air_stats().operational_range
            });
            let near_raider = raider_cities
                .iter()
                .any(|&other| grid.distance(other, at) <= HOLD_DISTANCE);
            if hit {
                bombed.push(city.id);
            }
            if hit || in_reach || near_raider {
                threatened.push(city.id);
            }
        }
        let war_target = known
            .iter()
            .any(|city| city.owner != view.seat() && at_war(view, city.owner));
        Self {
            threatened,
            bombed,
            strike_use: !memory.campaigns.notes.is_empty()
                || memory.posture == Posture::War
                || war_target,
        }
    }
}

/// At war by the relations the seat has (barbarians have no cities).
fn at_war(view: &SeatView<'_>, owner: usize) -> bool {
    view.relations()
        .iter()
        .any(|relation| relation.rival == owner && relation.pact == Pact::War)
}

// --- Production (E9 for aircraft) ---

/// The units of `kind` our cities other than `city` are building.
fn under_way(survey: &Survey, city: &OwnCity, wanted: impl Fn(UnitKind) -> bool) -> usize {
    survey
        .cities
        .iter()
        .filter(|other| other.id != city.id)
        .filter(|other| matches!(other.production, Production::Unit(kind) if wanted(kind)))
        .count()
}

/// Whether the city finishes `cost` shields within `AIR_BUILD_TURNS`.
fn affordable(survey: &Survey, city: &OwnCity, cost: i32) -> bool {
    survey
        .states
        .iter()
        .find(|(id, _)| *id == city.id)
        .is_some_and(|(_, state)| {
            state.shields_stored + state.shield_surplus.max(0) * AIR_BUILD_TURNS >= cost
        })
}

fn unit_choices(city: &OwnCity) -> impl Iterator<Item = UnitKind> + '_ {
    city.build_choices.iter().filter_map(|choice| match choice {
        Production::Unit(kind) => Some(*kind),
        Production::Building(_) => None,
    })
}

/// Counter-air for a city the [`AirSurvey`] marks threatened: a SAM
/// Battery once it has been bombed (its anti-air shot is its only effect),
/// then an anti-air unit standing in it, then fighters for air superiority
/// (one per threatened city, at most `MAX_CAP_FIGHTERS`). `None` for a city
/// no observed air threat touches (AGENTS.md: counter-air answers
/// observable threats only).
pub(crate) fn counter_air(survey: &Survey, city: &OwnCity) -> Option<Production> {
    if !survey.air.threatened.contains(&city.id) {
        return None;
    }
    let sam = Production::Building(Building::SAM_BATTERY);
    let has_sam = survey
        .states
        .iter()
        .find(|(id, _)| *id == city.id)
        .is_some_and(|(_, state)| state.buildings.contains(&Building::SAM_BATTERY));
    if survey.air.bombed.contains(&city.id) && !has_sam && city.build_choices.contains(&sam) {
        return Some(sam);
    }
    let guarded = survey
        .units
        .iter()
        .any(|unit| (unit.x, unit.y) == (city.x, city.y) && is_anti_air(unit.kind));
    let building_aa = matches!(city.production, Production::Unit(kind) if is_anti_air(kind));
    if !guarded
        && !building_aa
        && let Some(kind) = unit_choices(city)
            .filter(|&kind| is_anti_air(kind))
            .max_by_key(|kind| {
                (
                    kind.air_stats().air_defense,
                    std::cmp::Reverse(kind.stats().cost),
                )
            })
    {
        return Some(Production::Unit(kind));
    }
    let fighters = survey
        .units
        .iter()
        .filter(|unit| is_fighter(unit.kind))
        .count()
        + under_way(survey, city, is_fighter);
    let wanted = survey.air.threatened.len().min(MAX_CAP_FIGHTERS);
    if fighters < wanted
        && let Some(kind) = unit_choices(city)
            .filter(|&kind| is_fighter(kind))
            .max_by_key(|kind| (kind.stats().attack, std::cmp::Reverse(kind.stats().cost)))
        && affordable(survey, city, kind.stats().cost)
    {
        return Some(Production::Unit(kind));
    }
    None
}

/// The counter-air a bombed city switches to at once, whatever it was
/// building: `None` unless the city was bombed within `AIR_RAID_TURNS` and
/// is not already building counter-air (a SAM Battery, an anti-air unit or a
/// fighter). Called from the per-turn production review, where other builds
/// are left alone.
pub(crate) fn bombed_switch(survey: &Survey, city: &OwnCity) -> Option<Production> {
    if !survey.air.bombed.contains(&city.id) {
        return None;
    }
    let building_counter_air = match city.production {
        Production::Building(building) => building == Building::SAM_BATTERY,
        Production::Unit(kind) => is_anti_air(kind) || is_fighter(kind),
    };
    if building_counter_air {
        return None;
    }
    counter_air(survey, city)
}

/// Bombers while a war gives them a use ([`AirSurvey::strike_use`]): from a
/// city no seen enemy can reach, one at a time across the empire, at most
/// one per `CITIES_PER_AIRCRAFT` cities (up to `MAX_STRIKE_AIRCRAFT`), and
/// only a bomber the city finishes within `AIR_BUILD_TURNS`.
pub(crate) fn strike_aircraft(survey: &Survey, city: &OwnCity) -> Option<Production> {
    if !survey.air.strike_use || survey.threatened(city.id) {
        return None;
    }
    let cap = (survey.cities.len() / CITIES_PER_AIRCRAFT).clamp(1, MAX_STRIKE_AIRCRAFT);
    let bombers = survey
        .units
        .iter()
        .filter(|unit| is_bomber(unit.kind))
        .count();
    if bombers >= cap || under_way(survey, city, is_bomber) > 0 {
        return None;
    }
    let kind = unit_choices(city)
        .filter(|&kind| is_bomber(kind))
        .max_by_key(|kind| {
            let stats = kind.stats();
            (
                stats.bombard * stats.rate_of_fire,
                std::cmp::Reverse(stats.cost),
            )
        })?;
    affordable(survey, city, kind.stats().cost).then_some(Production::Unit(kind))
}

// --- Missions ---

/// What a turn's missions read, once.
struct Board {
    grid: Grid,
    /// Enemy units at war in sight.
    enemies: Vec<SeenUnit>,
    /// Our cities' tiles.
    cities: Vec<(i32, i32)>,
    /// Campaign targets: the city, and whether the assault is near (its
    /// siege, or a member within `STRIKE_IMMINENT_STEPS`).
    targets: Vec<(CityId, bool)>,
    /// Tiles our campaign members stand on.
    force: Vec<(i32, i32)>,
    /// Cities suspected of a SAM Battery.
    sam: BTreeSet<CityId>,
}

impl Board {
    fn new(view: &SeatView<'_>, memory: &Memory) -> Self {
        let grid = Grid::new(view);
        let units = view.units();
        let mut targets = Vec::new();
        let mut force = Vec::new();
        for note in &memory.campaigns.notes {
            let Some(plan) = memory.plan(note.plan) else {
                continue;
            };
            let Goal::City(target) = plan.goal else {
                continue;
            };
            let members: Vec<(i32, i32)> = plan
                .units
                .iter()
                .filter_map(|id| units.iter().find(|unit| unit.id == *id))
                .map(|unit| (unit.x, unit.y))
                .collect();
            let near = plan.phase == campaigns::SIEGE
                || members
                    .iter()
                    .any(|&at| grid.distance(at, note.target) <= STRIKE_IMMINENT_STEPS);
            targets.push((target, near));
            force.extend(members);
        }
        Self {
            grid,
            enemies: view
                .seen_units()
                .into_iter()
                .filter(|unit| hostile(view, unit.owner))
                .collect(),
            cities: view.cities().iter().map(|city| (city.x, city.y)).collect(),
            targets,
            force,
            sam: memory
                .sam_suspects
                .iter()
                .map(|suspect| suspect.city)
                .collect(),
        }
    }
}

/// The chance a bombing run by `plane` on `tile` goes through, and the
/// chance the plane is lost, from what the seat sees: enemy fighters whose
/// air superiority covers the tile (each detects with `CAP_DETECT_CHANCE`,
/// any detection aborts the run, the dogfight by the view's combat odds),
/// a SAM Battery the seat suspects in the city (fires with
/// `SAM_FIRE_CHANCE`, aborting the run, and kills with
/// `SAM_POWER / (SAM_POWER + defence)`), then up to `AA_SHOOTERS` anti-air
/// units on the tile (each kills with
/// `air_defence / (air_defence + AA_DEFENCE_FACTOR · defence)`).
fn risk(
    view: &SeatView<'_>,
    board: &Board,
    plane: &OwnUnit,
    tile: (i32, i32),
    city: Option<CityId>,
) -> (f64, f64) {
    let air = plane.kind.air_stats();
    let defence = f64::from(plane.kind.stats().defense.max(1));
    let mut through = 1.0;
    let mut lost = 0.0;
    let detect = if air.stealth {
        CAP_DETECT_STEALTH_CHANCE
    } else {
        CAP_DETECT_CHANCE
    };
    for fighter in board.enemies.iter().filter(|unit| is_fighter(unit.kind)) {
        let cover = fighter.kind.air_stats().operational_range / 2;
        if board.grid.distance((fighter.x, fighter.y), tile) > cover {
            continue;
        }
        let wins = view
            .combat_odds(fighter.id, plane.id)
            .map_or(0.5, |odds| odds.attacker_wins);
        lost += through * detect * wins;
        through *= 1.0 - detect;
    }
    if city.is_some_and(|city| board.sam.contains(&city)) {
        let fire = if air.stealth {
            SAM_FIRE_STEALTH_CHANCE
        } else {
            SAM_FIRE_CHANCE
        };
        lost += through * fire * SAM_POWER / (SAM_POWER + defence);
        through *= 1.0 - fire;
    }
    let mut guns: Vec<i32> = board
        .enemies
        .iter()
        .filter(|unit| (unit.x, unit.y) == tile)
        .map(|unit| unit.kind.air_stats().air_defense)
        .filter(|&power| power > 0)
        .collect();
    guns.sort_unstable_by(|a, b| b.cmp(a));
    for power in guns.into_iter().take(AA_SHOOTERS) {
        let power = f64::from(power);
        let kill = power / (power + AA_DEFENCE_FACTOR * defence);
        lost += through * kill;
        through *= 1.0 - kill;
    }
    (through, lost)
}

/// E18's `value_shot` of one run on a seen unit: expected hit points
/// removed × its cost per hit point.
fn shot_value(view: &SeatView<'_>, plane: UnitId, target: &SeenUnit) -> f64 {
    let stats = target.kind.stats();
    view.bombard_odds(plane, target.id).map_or(0.0, |odds| {
        odds.expected_hp_removed * f64::from(stats.cost) / f64::from(stats.hp.max(1))
    })
}

/// One possible bombing run.
#[derive(Clone, Copy, Debug)]
struct Strike {
    tile: (i32, i32),
    city: Option<CityId>,
    /// Weighted value of the damage.
    value: f64,
    /// The expected value after risk.
    ev: f64,
    lost: f64,
}

/// The run on a campaign target: while its Walls take the shots, the chance
/// a run knocks them down × `WALLS_STRIKE_VALUE`; otherwise the expected
/// damage to every defender seen (each run picks a unit half the time,
/// shared among them; [`spares_citizens`] keeps a small city's citizens
/// out of it). `walls_only` counts the Walls alone.
fn city_value(
    view: &SeatView<'_>,
    board: &Board,
    plane: &OwnUnit,
    city: &SeenCity,
    walls_only: bool,
) -> f64 {
    let defenders: Vec<&SeenUnit> = board
        .enemies
        .iter()
        .filter(|unit| (unit.x, unit.y) == (city.x, city.y))
        .collect();
    let Some(odds) = defenders
        .iter()
        .find_map(|unit| view.bombard_odds(plane.id, unit.id))
    else {
        return 0.0;
    };
    if odds.target_chance == 0.0 {
        // A point of the Walls' defence is worth 10 of the attack's units.
        let hit = f64::from(odds.attack) / (f64::from(odds.attack) + 10.0 * WALLS_BOMBARD_DEFENCE);
        return (1.0 - (1.0 - hit).powi(odds.shots.max(0))) * WALLS_STRIKE_VALUE;
    }
    if walls_only || !spares_citizens(city) {
        return 0.0;
    }
    defenders
        .iter()
        .map(|unit| shot_value(view, plane.id, unit))
        .sum()
}

/// Every run `plane` could make from its base this turn, valued.
fn strikes(
    view: &SeatView<'_>,
    board: &Board,
    plane: &OwnUnit,
    only: Option<CityId>,
) -> Vec<Strike> {
    let reach = plane.kind.stats().bombard_range;
    if reach <= 0 || plane.moves_left <= 0 {
        return Vec::new();
    }
    let at = (plane.x, plane.y);
    let own = value_self(plane.kind, plane.hp);
    let mut runs = Vec::new();
    let mut push = |tile: (i32, i32), city: Option<CityId>, value: f64| {
        if value <= 0.0 {
            return;
        }
        let (through, lost) = risk(view, board, plane, tile, city);
        runs.push(Strike {
            tile,
            city,
            value,
            ev: through * value - lost * own,
            lost,
        });
    };
    let known = view.known_cities();
    for &(target, near) in &board.targets {
        if !near || only.is_some_and(|only| only != target) {
            continue;
        }
        let Some(city) = known.iter().find(|city| city.id == target) else {
            continue;
        };
        if !city.in_sight || board.grid.distance(at, (city.x, city.y)) > reach {
            continue;
        }
        let value = city_value(view, board, plane, city, false) * CAMPAIGN_STRIKE_WEIGHT;
        push((city.x, city.y), Some(target), value);
    }
    if only.is_some() {
        return runs;
    }
    // Other enemy cities at war near us: a run brings their Walls down,
    // which stay down and which a campaign's launch reads. Their units are
    // left alone: they heal before any assault, and a garrison bombed away
    // leaves an empty city E5 does not trust from afar.
    for city in &known {
        if !city.in_sight
            || city.owner == view.seat()
            || !at_war(view, city.owner)
            || board.targets.iter().any(|&(target, _)| target == city.id)
            || board.grid.distance(at, (city.x, city.y)) > reach
            || !board
                .cities
                .iter()
                .any(|&own| board.grid.distance(own, (city.x, city.y)) <= HOLD_DISTANCE)
        {
            continue;
        }
        let value = city_value(view, board, plane, city, true) * SOFTEN_STRIKE_WEIGHT;
        push((city.x, city.y), Some(city.id), value);
    }
    // Enemy units in the field: a run hits every unit on its tile.
    let cities: BTreeSet<(i32, i32)> = known.iter().map(|city| (city.x, city.y)).collect();
    let tiles: BTreeSet<(i32, i32)> = board
        .enemies
        .iter()
        .map(|unit| (unit.x, unit.y))
        .filter(|tile| !cities.contains(tile))
        .filter(|&tile| board.grid.distance(at, tile) <= reach)
        .collect();
    for tile in tiles {
        let here: Vec<&SeenUnit> = board
            .enemies
            .iter()
            .filter(|unit| (unit.x, unit.y) == tile)
            .collect();
        let threat = here.iter().any(|unit| {
            let steps = unit.kind.stats().moves.max(1) * THREAT_TURNS;
            board
                .cities
                .iter()
                .chain(&board.force)
                .any(|&ours| board.grid.distance(ours, tile) <= steps)
        });
        let weight = if threat {
            THREAT_STRIKE_WEIGHT
        } else {
            OPPORTUNITY_STRIKE_WEIGHT
        };
        let value: f64 = here
            .iter()
            .map(|unit| shot_value(view, plane.id, unit))
            .sum();
        push(tile, None, value * weight);
    }
    runs
}

fn best_strike(view: &SeatView<'_>, board: &Board, plane: &OwnUnit) -> Option<Strike> {
    strikes(view, board, plane, None)
        .into_iter()
        .filter(|run| run.ev > 0.0)
        .max_by(|a, b| a.ev.total_cmp(&b.ev).then(b.tile.cmp(&a.tile)))
}

/// Our fixed-wing aircraft with a mission left.
fn ready_aircraft(view: &SeatView<'_>) -> Vec<OwnUnit> {
    view.units()
        .into_iter()
        .filter(|unit| unit.kind.air_stats().fixed_wing && unit.moves_left > 0)
        .collect()
}

fn own(view: &SeatView<'_>, id: UnitId) -> Option<OwnUnit> {
    view.units().into_iter().find(|unit| unit.id == id)
}

/// The turn's air missions, in the order of the module comment. Runs
/// before the campaigns are reviewed, so a recon flight's sight reaches the
/// launch and abort decisions, and strikes land before the siege's guns and
/// assault.
pub(crate) fn fly(actor: &mut Actor<'_, '_>, memory: &mut Memory, survey: &Survey) {
    let now = actor.view().turn();
    {
        let view = actor.view();
        let seat = view.seat();
        let known = view.known_cities();
        memory.sam_suspects.retain(|suspect| {
            now.saturating_sub(suspect.turn) <= SAM_MEMORY_TURNS
                && known
                    .iter()
                    .any(|city| city.id == suspect.city && city.owner != seat)
        });
    }
    if !actor
        .view()
        .units()
        .iter()
        .any(|unit| unit.kind.air_stats().fixed_wing)
    {
        return;
    }
    let mut busy: BTreeSet<UnitId> = BTreeSet::new();
    cover(actor, memory, survey, &mut busy);
    recon(actor, memory, &mut busy);
    strike(actor, memory, &mut busy, None);
    rebase(actor, memory, &busy);
}

/// E18 in a siege: aircraft still holding a mission bomb the campaign's
/// target when the run is worth its risk (most flew in [`fly`] already).
pub(crate) fn siege_strikes(actor: &mut Actor<'_, '_>, memory: &mut Memory, target: CityId) {
    let mut busy: BTreeSet<UnitId> = ready_aircraft(&actor.view())
        .iter()
        .filter(|plane| actor.view().on_air_superiority(plane.id))
        .map(|plane| plane.id)
        .collect();
    strike(actor, memory, &mut busy, Some(target));
}

/// Whether a live air threat exists: an enemy aircraft in sight, or a raid
/// by a nation at war within `AIR_RAID_TURNS`.
fn air_threat(view: &SeatView<'_>) -> bool {
    let now = view.turn();
    view.seen_units()
        .iter()
        .any(|unit| unit.kind.air_stats().fixed_wing && hostile(view, unit.owner))
        || view.air_raids().iter().any(|&(rival, turn)| {
            now.saturating_sub(turn) <= AIR_RAID_TURNS && hostile(view, rival)
        })
}

/// Step 1: air superiority over each threatened place.
fn cover(actor: &mut Actor<'_, '_>, memory: &Memory, survey: &Survey, busy: &mut BTreeSet<UnitId>) {
    let (places, fighters, on_cap, grid) = {
        let view = actor.view();
        let fighters: Vec<OwnUnit> = view
            .units()
            .into_iter()
            .filter(|unit| is_fighter(unit.kind))
            .collect();
        if fighters.is_empty() || !air_threat(&view) {
            return;
        }
        let board = Board::new(&view, memory);
        // The places, most valuable first: threatened cities by size, and
        // campaign forces by the worth of their units.
        let mut places: Vec<(f64, (i32, i32))> = survey
            .cities
            .iter()
            .filter(|city| survey.air.threatened.contains(&city.id))
            .map(|city| (K_SIZE * f64::from(city.size), (city.x, city.y)))
            .collect();
        let units = view.units();
        let mut stacks: Vec<(i32, i32)> = board.force.clone();
        stacks.sort_unstable();
        stacks.dedup();
        for tile in stacks {
            if board.cities.contains(&tile) {
                continue;
            }
            let worth: f64 = units
                .iter()
                .filter(|unit| (unit.x, unit.y) == tile)
                .map(|unit| value_self(unit.kind, unit.hp))
                .sum();
            places.push((worth, tile));
        }
        places.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let on_cap: BTreeSet<UnitId> = fighters
            .iter()
            .filter(|fighter| view.on_air_superiority(fighter.id))
            .map(|fighter| fighter.id)
            .collect();
        (places, fighters, on_cap, board.grid)
    };
    let reach = |unit: &OwnUnit| unit.kind.air_stats().operational_range / 2;
    for (_, place) in places {
        let covering = fighters
            .iter()
            .filter(|fighter| !busy.contains(&fighter.id) && on_cap.contains(&fighter.id))
            .filter(|fighter| grid.distance((fighter.x, fighter.y), place) <= reach(fighter))
            .map(|fighter| fighter.id)
            .take(CAP_PER_PLACE)
            .collect::<Vec<_>>();
        let mut missing = CAP_PER_PLACE - covering.len();
        busy.extend(covering);
        while missing > 0 {
            // The nearest free fighter: in reach from its base, or after a
            // rebase to the guarded base nearest the place within its cover.
            let choice = {
                let view = actor.view();
                fighters
                    .iter()
                    .filter(|fighter| !busy.contains(&fighter.id) && fighter.moves_left > 0)
                    .filter_map(|fighter| {
                        let here = (fighter.x, fighter.y);
                        if grid.distance(here, place) <= reach(fighter) {
                            return Some((grid.distance(here, place), fighter.id, None));
                        }
                        let base = view
                            .air_bases(fighter.id)
                            .into_iter()
                            .filter(|&base| grid.distance(base, place) <= reach(fighter))
                            .filter(|&base| guarded_base(&view, base))
                            .min_by_key(|&base| (grid.distance(base, place), base))?;
                        Some((grid.distance(here, place), fighter.id, Some(base)))
                    })
                    .min_by_key(|&(steps, id, _)| (steps, id))
            };
            let Some((_, id, base)) = choice else {
                break;
            };
            busy.insert(id);
            missing -= 1;
            if let Some(base) = base
                && !actor.apply(Command::Rebase(id, base.0, base.1))
            {
                continue;
            }
            if actor.apply(Command::AirSuperiority(id)) {
                let from = base.map_or(String::new(), |base| {
                    format!(" from ({}, {})", base.0, base.1)
                });
                let turn = actor.view().turn();
                actor.turn.trace(
                    "air_cap",
                    &format!(
                        "unit {} over ({}, {}){from}, turn {turn}",
                        id.get(),
                        place.0,
                        place.1
                    ),
                );
            }
        }
    }
}

/// A base worth flying to: one with a unit of ours that guards it (a land
/// defender, or the carrier itself); aircraft in a base an enemy walks into
/// are lost.
fn guarded_base(view: &SeatView<'_>, base: (i32, i32)) -> bool {
    view.units().iter().any(|unit| {
        (unit.x, unit.y) == base
            && !unit.kind.air_stats().fixed_wing
            && (unit.kind.is_naval() || (unit.kind.is_military() && unit.kind.stats().defense > 0))
    })
}

/// Step 2: recon of targets out of sight, by the aircraft whose best
/// strike is worth least.
fn recon(actor: &mut Actor<'_, '_>, memory: &Memory, busy: &mut BTreeSet<UnitId>) {
    let view = actor.view();
    let grid = Grid::new(&view);
    let known = view.known_cities();
    let ours: Vec<(i32, i32)> = view.cities().iter().map(|city| (city.x, city.y)).collect();
    let mut looks: Vec<(f64, (i32, i32))> = Vec::new();
    let mut add = |value: f64, tile: (i32, i32)| {
        if !looks.iter().any(|&(_, other)| other == tile) {
            looks.push((value, tile));
        }
    };
    for note in &memory.campaigns.notes {
        if let Some(city) = known.iter().find(|city| (city.x, city.y) == note.target)
            && !city.in_sight
        {
            add(RECON_TARGET_VALUE, note.target);
        }
    }
    if let Some(strike) = &memory.strike
        && let Some(city) = known.iter().find(|city| city.id == strike.target)
        && !city.in_sight
    {
        add(RECON_TARGET_VALUE, (city.x, city.y));
    }
    for city in &known {
        if city.in_sight || city.owner == view.seat() || !at_war(&view, city.owner) {
            continue;
        }
        if ours
            .iter()
            .any(|&own| grid.distance(own, (city.x, city.y)) <= HOLD_DISTANCE)
        {
            add(RECON_FRONT_VALUE, (city.x, city.y));
        }
    }
    if looks.is_empty() {
        return;
    }
    looks.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let board = Board::new(&view, memory);
    let planes: Vec<(OwnUnit, f64)> = ready_aircraft(&view)
        .into_iter()
        .filter(|plane| !busy.contains(&plane.id) && !view.on_air_superiority(plane.id))
        .map(|plane| {
            let best = best_strike(&view, &board, &plane).map_or(0.0, |run| run.ev);
            (plane, best)
        })
        .collect();
    for (value, tile) in looks {
        let choice = planes
            .iter()
            .filter(|(plane, best)| !busy.contains(&plane.id) && *best < value)
            .filter(|(plane, _)| {
                grid.distance((plane.x, plane.y), tile) <= plane.kind.air_stats().operational_range
            })
            .min_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then(is_bomber(a.0.kind).cmp(&is_bomber(b.0.kind)))
                    .then(a.0.id.cmp(&b.0.id))
            })
            .map(|(plane, _)| plane.id);
        let Some(id) = choice else {
            continue;
        };
        busy.insert(id);
        if actor.apply(Command::Recon(id, tile.0, tile.1)) {
            // What the flight showed: the city in sight and the units in it.
            let view = actor.view();
            let in_sight = view
                .known_cities()
                .iter()
                .any(|city| (city.x, city.y) == tile && city.in_sight);
            let units = view
                .seen_units()
                .iter()
                .filter(|unit| (unit.x, unit.y) == tile)
                .count();
            let detail = format!(
                "unit {} over ({}, {}) in_sight {in_sight} units {units}, turn {}",
                id.get(),
                tile.0,
                tile.1,
                view.turn()
            );
            actor.turn.trace("air_recon", &detail);
        }
    }
}

/// Step 3: bombing runs, the best expected value first, until no aircraft
/// has a run worth its risk. `only` keeps to one campaign target.
fn strike(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    busy: &mut BTreeSet<UnitId>,
    only: Option<CityId>,
) {
    loop {
        let view = actor.view();
        let board = Board::new(&view, memory);
        let best = ready_aircraft(&view)
            .into_iter()
            .filter(|plane| !busy.contains(&plane.id) && !view.on_air_superiority(plane.id))
            .filter_map(|plane| {
                let run = strikes(&view, &board, &plane, only)
                    .into_iter()
                    .filter(|run| run.ev > 0.0)
                    .max_by(|a, b| a.ev.total_cmp(&b.ev).then(b.tile.cmp(&a.tile)))?;
                Some((plane, run))
            })
            .max_by(|a, b| a.1.ev.total_cmp(&b.1.ev).then(b.0.id.cmp(&a.0.id)));
        let Some((plane, run)) = best else {
            return;
        };
        busy.insert(plane.id);
        // What the seat sees before the run, to tell a SAM Battery from a
        // seen gun or fighter if the plane does not come back.
        let seen_defence = board.enemies.iter().any(|unit| {
            ((unit.x, unit.y) == run.tile && unit.kind.air_stats().air_defense > 0)
                || (is_fighter(unit.kind)
                    && board.grid.distance((unit.x, unit.y), run.tile)
                        <= unit.kind.air_stats().operational_range / 2)
        });
        if !actor.apply(Command::Bombard(plane.id, run.tile.0, run.tile.1)) {
            continue;
        }
        let turn = actor.view().turn();
        actor.turn.trace(
            "air_strike",
            &format!(
                "unit {} {} at ({}, {}){} value {:.1} risk {:.2}, turn {turn}",
                plane.id.get(),
                plane.kind.name(),
                run.tile.0,
                run.tile.1,
                if run.city.is_some() { " city" } else { "" },
                run.value,
                run.lost,
            ),
        );
        if own(&actor.view(), plane.id).is_none() {
            actor.turn.trace(
                "air_shot_down",
                &format!(
                    "unit {} at ({}, {}), turn {turn}",
                    plane.id.get(),
                    run.tile.0,
                    run.tile.1
                ),
            );
            if let Some(city) = run.city.filter(|_| !seen_defence)
                && !memory
                    .sam_suspects
                    .iter()
                    .any(|suspect| suspect.city == city)
                && memory.sam_suspects.len() < MAX_SAM_SUSPECTS
            {
                memory.sam_suspects.push(SamSuspect { city, turn });
            }
        }
    }
}

/// The front aircraft gather towards: the target of the campaign nearest
/// its assault (a siege first), the strike force's target, or the enemy
/// city at war nearest our cities. `None` at peace.
fn front(view: &SeatView<'_>, memory: &Memory) -> Option<(i32, i32)> {
    let siege = memory.campaigns.notes.iter().min_by_key(|note| {
        let phase = memory.plan(note.plan).map_or(0, |plan| plan.phase);
        (std::cmp::Reverse(phase), note.plan)
    });
    if let Some(note) = siege {
        return Some(note.target);
    }
    let known = view.known_cities();
    if let Some(strike) = &memory.strike
        && let Some(city) = known.iter().find(|city| city.id == strike.target)
    {
        return Some((city.x, city.y));
    }
    let grid = Grid::new(view);
    let ours: Vec<(i32, i32)> = view.cities().iter().map(|city| (city.x, city.y)).collect();
    known
        .iter()
        .filter(|city| city.owner != view.seat() && at_war(view, city.owner))
        .filter_map(|city| {
            let steps = ours
                .iter()
                .map(|&own| grid.distance(own, (city.x, city.y)))
                .min()?;
            Some((steps, (city.x, city.y)))
        })
        .min()
        .map(|(_, tile)| tile)
}

/// Step 4: aircraft left without a mission rebase towards the front when it
/// lies beyond their operational range, to the guarded base nearest it.
fn rebase(actor: &mut Actor<'_, '_>, memory: &Memory, busy: &BTreeSet<UnitId>) {
    let view = actor.view();
    let Some(front) = front(&view, memory) else {
        return;
    };
    let grid = Grid::new(&view);
    let moves: Vec<(UnitId, (i32, i32))> = ready_aircraft(&view)
        .into_iter()
        .filter(|plane| !busy.contains(&plane.id) && !view.on_air_superiority(plane.id))
        .filter_map(|plane| {
            let here = grid.distance((plane.x, plane.y), front);
            let range = plane.kind.air_stats().operational_range;
            if here <= range {
                return None;
            }
            let base = view
                .air_bases(plane.id)
                .into_iter()
                .filter(|&base| guarded_base(&view, base))
                .min_by_key(|&base| (grid.distance(base, front), base))?;
            (grid.distance(base, front) < here).then_some((plane.id, base))
        })
        .collect();
    for (id, base) in moves {
        if actor.apply(Command::Rebase(id, base.0, base.1)) {
            actor.turn.trace(
                "air_rebase",
                &format!(
                    "unit {} to ({}, {}) towards ({}, {}), turn {}",
                    id.get(),
                    base.0,
                    base.1,
                    front.0,
                    front.1,
                    actor.view().turn()
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aircraft_classes_follow_the_unit_rules() {
        assert!(is_fighter(UnitKind::Fighter) && !is_bomber(UnitKind::Fighter));
        assert!(is_bomber(UnitKind::Bomber) && !is_fighter(UnitKind::Bomber));
        assert!(is_bomber(UnitKind::StealthBomber));
        assert!(is_anti_air(UnitKind::Flak) && is_anti_air(UnitKind::MobileSAM));
        for kind in [UnitKind::Spearman, UnitKind::Catapult, UnitKind::Fighter] {
            assert!(!is_anti_air(kind), "{kind:?}");
        }
    }

    #[test]
    fn a_small_city_is_spared_for_its_citizens() {
        let city = |size| SeenCity {
            id: CityId::new(1),
            owner: 2,
            x: 0,
            y: 0,
            size,
            in_sight: true,
            walls: false,
        };
        assert!(spares_citizens(&city(1)));
        assert!(!spares_citizens(&city(2)));
        assert!(spares_citizens(&city(BOMBARD_MIN_CITY_SIZE)));
    }
}
