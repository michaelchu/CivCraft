//! Land campaigns (design E2, E4–E6, E18 and "Planning ahead in
//! campaigns"): choosing a rival city to take, mustering a force, marching,
//! sieging, assaulting and withdrawing.
//!
//! - **Target (E4, E5).** Every known city of a rival we are at war with that
//!   our land reaches is scored `V_city / (1 + ETA / ETA_SCALE) ·
//!   hold_factor`; a target is launched on when the expected kills `K` of the
//!   reserve's attackers reach `UNSEEN_MARGIN · defenders_est`. Too few
//!   attackers for the best target asks the cities for more (E9's campaign
//!   demand), within E9's affordability.
//! - **Phases.** Muster at our city nearest the target (units already
//!   nearer wait where they are), march to the tile beside the target, then
//!   siege: bombard first (E18), then assault while E2 allows, or wait a turn
//!   when an imagined comparison says waiting is worth more.
//! - **End (E6).** Captured; aborted for losses or for odds that fell below
//!   the defenders; ended at the expiry turn; or ended by peace or the target
//!   changing hands. The units go back to the reserve, which walks them to
//!   the nearest city.
//!
//! [`opportunity`] is what the war decision (E13) reads.

use super::Actor;
use super::constants::{
    ABORT_LOSS_SHARE, ATTACK_MIN_ODDS, BAR_TURNS, BOMBARD_REACH, CITY_SIZE_PERCENT, DECLARE_AT,
    ETA_SCALE, EXPIRY_SLACK, FAR_HOLD_FACTOR, FORTIFY_PERCENT, GARRISON_PER_SIZE, HOLD_DISTANCE,
    K_RESOURCE, K_SIZE, LOSING_WEIGHT, MAX_CAMPAIGNS, MUSTER_MAX_BUILD, MUSTER_WAIT, OPP_WEIGHT,
    SIEGE_MIN_ODDS, SIEGE_SAMPLES, SIEGES_IMAGINED, STRENGTH_DECAY, STRIKE_CITY_SHARE,
    STRIKE_DESIRE_MARGIN, STRIKE_GOLD_SHARE, STRIKE_MAX_BUILD, STRIKE_MAX_BUILD_TURNS,
    STRIKE_MIN_CITIES, STRIKE_MIN_SHIELDS, STRIKE_SPARE_KILLS, TARGET_TRIES, TRUST_EMPTY_ETA,
    UNSEEN_MARGIN, VETERAN_BONUS, WAR_MIN_SCORE, WAR_RATIO,
};
use super::economy::{spare_gold, unit_gold, unit_gold_with};
use super::geometry::{Grid, fat_cross};
use super::heal;
use super::memory::{
    CampaignNote, Goal, MAX_SEEN_CITIES, Memory, PlanKind, Posture, Role, Status, StrikeNote,
};
use super::odds::{expected_kills, p_win};
use super::rivals;
use super::war;
use civcraft_sim::agent_api::{
    Assumptions, CityId, Command, ImaginedGame, OwnCity, OwnUnit, Pact, Production, SeatView,
    SeenCity, SeenUnit, UnitId, UnitKind,
};
use std::collections::BTreeSet;

/// A campaign's phases, kept in its plan's `phase`.
pub(crate) const MUSTER: u8 = 0;
pub(crate) const MARCH: u8 = 1;
pub(crate) const SIEGE: u8 = 2;

fn phase_name(phase: u8) -> &'static str {
    match phase {
        MUSTER => "muster",
        MARCH => "march",
        _ => "siege",
    }
}

// --- Unit classes ---

/// A land unit that fights: it has attack and can hold a city.
pub(crate) fn is_attacker(kind: UnitKind) -> bool {
    land_military(kind) && kind.stats().attack > 0
}

/// A land unit that can take a city (Civ III: a land unit with attack;
/// zero-attack bombard units cannot).
fn can_take(kind: UnitKind) -> bool {
    is_attacker(kind)
}

fn land_military(kind: UnitKind) -> bool {
    kind.is_military() && !kind.is_naval() && !kind.is_fixed_wing_aircraft()
}

/// A land unit that may bombard: no attack of its own, a soldier's weak
/// defence (catapults, cannons, artillery). The game refuses a bombard by a
/// unit that cannot, so a wrong guess costs one refused command.
fn may_bombard(kind: UnitKind) -> bool {
    land_military(kind) && kind.stats().attack == 0 && kind.stats().defense <= 2
}

/// E6's strength of one unit: attack × hp / max hp.
fn unit_strength(kind: UnitKind, hp: i32) -> f64 {
    let stats = kind.stats();
    f64::from(stats.attack) * f64::from(hp) / f64::from(stats.hp.max(hp).max(1))
}

fn own_strength(unit: &OwnUnit) -> f64 {
    unit_strength(unit.kind, unit.hp)
}

/// E2's `V_self`: the unit's cost × hp / max hp, plus `VETERAN_BONUS` of its
/// cost per rank. The view gives no rank; hit points above the regular
/// figure are read as ranks.
pub(crate) fn value_self(kind: UnitKind, hp: i32) -> f64 {
    let stats = kind.stats();
    let cost = f64::from(stats.cost);
    let max = stats.hp.max(hp).max(1);
    let ranks = f64::from((hp - stats.hp).max(0));
    cost * f64::from(hp) / f64::from(max) + VETERAN_BONUS * cost * ranks
}

/// E2: attack when the expected value is positive and the chance at least
/// `theta`.
pub(crate) fn should_attack(p_win: f64, v_target: f64, v_self: f64, theta: f64) -> bool {
    let ev = p_win * v_target - (1.0 - p_win) * v_self;
    ev > 0.0 && p_win >= theta
}

// --- The map as the seat knows it ---

/// Known land, by component: two tiles share a component when known land
/// joins them. Unknown tiles count as water.
struct Land {
    grid: Grid,
    width: i32,
    component: Vec<u32>,
}

impl Land {
    fn new(view: &SeatView<'_>) -> Self {
        let size = view.map_size();
        let (width, height) = (size.width.max(1), size.height.max(1));
        let grid = Grid::new(view);
        let mut component = vec![0u32; (width * height) as usize];
        let mut land = vec![false; component.len()];
        for (x, y, tile) in view.known_tiles() {
            if let Some(index) = index(width, height, (x, y)) {
                land[index] = !tile.terrain.is_water();
            }
        }
        let mut next = 0u32;
        for start in 0..land.len() {
            if !land[start] || component[start] != 0 {
                continue;
            }
            next += 1;
            component[start] = next;
            let mut stack = vec![start];
            while let Some(at) = stack.pop() {
                let position = ((at as i32) % width, (at as i32) / width);
                for neighbour in grid.ring(position, 1) {
                    if let Some(index) = index(width, height, neighbour)
                        && land[index]
                        && component[index] == 0
                    {
                        component[index] = next;
                        stack.push(index);
                    }
                }
            }
        }
        Self {
            grid,
            width,
            component,
        }
    }

    fn component(&self, position: (i32, i32)) -> u32 {
        let height = self.component.len() as i32 / self.width;
        self.grid
            .normalize(position)
            .and_then(|position| index(self.width, height, position))
            .map_or(0, |index| self.component[index])
    }
}

fn index(width: i32, height: i32, (x, y): (i32, i32)) -> Option<usize> {
    (x >= 0 && x < width && y >= 0 && y < height).then(|| (y * width + x) as usize)
}

/// Civ III's eight directions as steps on the doubled grid (the game's
/// `EIGHT_WAY_DIRS`), the index `Command::MoveByDirection` takes.
const DIRECTIONS: [(i32, i32); 8] = [
    (0, -2),
    (1, -1),
    (2, 0),
    (1, 1),
    (0, 2),
    (-1, 1),
    (-2, 0),
    (-1, -1),
];

/// The direction from `from` to the adjacent tile `to`, across the seam of a
/// wrapping map; `None` when they are not neighbours.
pub(crate) fn direction(view: &SeatView<'_>, from: (i32, i32), to: (i32, i32)) -> Option<usize> {
    let doubled = |(x, y): (i32, i32)| 2 * x + y.rem_euclid(2);
    let mut dx = doubled(to) - doubled(from);
    let size = view.map_size();
    if size.wraps_horizontally && size.width > 0 {
        let period = 2 * size.width;
        dx = (dx + size.width).rem_euclid(period) - size.width;
    }
    let dy = to.1 - from.1;
    DIRECTIONS.iter().position(|&step| step == (dx, dy))
}

// --- What the seat knows of rivals ---

fn at_war_with(view: &SeatView<'_>, rival: usize) -> bool {
    view.relations()
        .iter()
        .any(|relation| relation.rival == rival && relation.pact == Pact::War)
}

/// The rival's units in the target city that defend it.
fn city_defenders(view: &SeatView<'_>, city: &SeenCity) -> Vec<SeenUnit> {
    view.seen_units()
        .into_iter()
        .filter(|unit| (unit.x, unit.y) == (city.x, city.y) && unit.owner != view.seat())
        .filter(|unit| land_military(unit.kind) && unit.kind.stats().defense > 0)
        .collect()
}

/// The defender assumed for a rival's unseen garrison (E5): the best
/// defender of the rival seen now or remembered, else our own best, as a
/// guess at its era.
fn assumed_defender(view: &SeatView<'_>, memory: &Memory, rival: usize) -> Option<UnitKind> {
    let remembered = memory
        .campaigns
        .rival_defenders
        .iter()
        .find(|&&(seat, _)| usize::from(seat) == rival)
        .and_then(|&(_, kind)| UnitKind::all().nth(usize::from(kind)));
    let theirs = view
        .seen_units()
        .into_iter()
        .filter(|unit| unit.owner == rival && land_military(unit.kind))
        .map(|unit| unit.kind)
        .chain(remembered)
        .max_by_key(|kind| (kind.stats().defense, std::cmp::Reverse(kind.index())));
    theirs.or_else(|| our_best_defender(view))
}

fn our_best_defender(view: &SeatView<'_>) -> Option<UnitKind> {
    let built = view.units().into_iter().map(|unit| unit.kind);
    let buildable = view
        .cities()
        .into_iter()
        .flat_map(|city| city.build_choices)
        .filter_map(|choice| match choice {
            Production::Unit(kind) => Some(kind),
            Production::Building(_) => None,
        });
    built
        .chain(buildable)
        .filter(|&kind| land_military(kind) && kind.stats().defense > 0)
        .max_by_key(|kind| (kind.stats().defense, std::cmp::Reverse(kind.index())))
}

/// E4: `K_SIZE · size + K_RESOURCE · resources in the cross` (the view shows
/// neither a rival's wonders nor its Palace, so `K_WONDER` and `K_CAPITAL`
/// are not counted).
pub(crate) fn city_value(view: &SeatView<'_>, city: &SeenCity) -> f64 {
    let resources = fat_cross((city.x, city.y))
        .into_iter()
        .filter(|&(x, y)| view.tile(x, y).is_some_and(|tile| tile.resource.is_some()))
        .count();
    K_SIZE * f64::from(city.size) + K_RESOURCE * resources as f64
}

/// One defender of a city in E5's walk.
#[derive(Clone, Debug)]
enum Defender {
    Seen(SeenUnit),
    Assumed(UnitKind),
}

impl Defender {
    fn kind(&self) -> UnitKind {
        match self {
            Self::Seen(unit) => unit.kind,
            Self::Assumed(kind) => *kind,
        }
    }

    fn hp(&self) -> i32 {
        match self {
            Self::Seen(unit) => unit.hp,
            Self::Assumed(kind) => kind.stats().hp,
        }
    }
}

/// One attacker in E5's walk: our unit, or one a city could build.
#[derive(Clone, Copy, Debug)]
enum Attacker<'u> {
    Own(&'u OwnUnit),
    Fresh(UnitKind),
}

impl Attacker<'_> {
    fn kind(&self) -> UnitKind {
        match self {
            Self::Own(unit) => unit.kind,
            Self::Fresh(kind) => *kind,
        }
    }

    fn hp(&self) -> i32 {
        match self {
            Self::Own(unit) => unit.hp,
            Self::Fresh(kind) => kind.stats().hp,
        }
    }
}

/// E1 for `attacker` against `defender` in the city at `tile`: the game's
/// forecast for two units it knows, else the unit stats with the tile's
/// terrain, river, fortification and the city's size.
fn chance(
    view: &SeatView<'_>,
    attacker: Attacker<'_>,
    defender: &Defender,
    tile: (i32, i32),
    size: i32,
) -> f64 {
    if let (Attacker::Own(own), Defender::Seen(seen)) = (attacker, defender)
        && let Some(odds) = view.combat_odds(own.id, seen.id)
    {
        return odds.attacker_wins;
    }
    let terrain = view.tile(tile.0, tile.1).map_or(0, |known| {
        known.terrain.defense_bonus() + if known.river { 25 } else { 0 }
    });
    let size_bonus = match size {
        ..=6 => CITY_SIZE_PERCENT[0],
        7..=12 => CITY_SIZE_PERCENT[1],
        _ => CITY_SIZE_PERCENT[2],
    };
    let defence = f64::from(defender.kind().stats().defense)
        * f64::from(100 + terrain + FORTIFY_PERCENT + size_bonus)
        / 100.0;
    p_win(
        f64::from(attacker.kind().stats().attack),
        defence,
        attacker.hp(),
        defender.hp(),
    )
}

/// A running campaign's launch estimate (E6): how many defenders, and of
/// what kind, the city was assumed to hold.
#[derive(Clone, Copy)]
struct Frozen {
    count: usize,
    kind: Option<UnitKind>,
}

impl Frozen {
    fn of(note: &CampaignNote) -> Self {
        let kind = usize::from(note.defender)
            .checked_sub(1)
            .and_then(|index| UnitKind::all().nth(index));
        Self {
            count: usize::from(note.defenders_est),
            kind,
        }
    }
}

/// The city's defenders for E5 and E6, best first. While it is in sight they
/// are the defenders seen; a city seen empty is empty when `trust_empty`
/// (the force is near enough to arrive before it can be garrisoned).
/// Otherwise a running campaign keeps its launch estimate (`frozen`, raised
/// only by defenders seen since), so E6's odds check fires only when the
/// force itself shrinks; a new target gets `max(last seen, 1 + size /
/// GARRISON_PER_SIZE)` of the assumed defender.
fn defenders_of(
    view: &SeatView<'_>,
    memory: &Memory,
    city: &SeenCity,
    rival: usize,
    frozen: Option<Frozen>,
    trust_empty: bool,
) -> Vec<Defender> {
    let last_seen = memory
        .campaigns
        .seen_defenders
        .iter()
        .find(|(id, _)| *id == city.id)
        .map_or(0, |&(_, count)| usize::from(count));
    if city.in_sight {
        let mut seen = city_defenders(view, city);
        if !seen.is_empty() || trust_empty {
            seen.sort_by_key(|unit| {
                std::cmp::Reverse((unit.kind.stats().defense * unit.hp, unit.id))
            });
            return seen.into_iter().map(Defender::Seen).collect();
        }
    }
    let (count, kind) = match frozen {
        Some(frozen) => (
            frozen.count.max(last_seen),
            frozen
                .kind
                .or_else(|| assumed_defender(view, memory, rival)),
        ),
        None => (
            last_seen.max(1 + (city.size / GARRISON_PER_SIZE).max(0) as usize),
            assumed_defender(view, memory, rival),
        ),
    };
    kind.map(|kind| vec![Defender::Assumed(kind); count])
        .unwrap_or_default()
}

/// The kind of the best defender (seen or assumed), for the campaign note:
/// what the city is taken to hold once it is out of sight.
fn assumed_kind(defenders: &[Defender]) -> Option<UnitKind> {
    defenders.first().map(Defender::kind)
}

/// E5's `K` for the attackers against the defenders, best first. An
/// attacker whose chance against a defender is below `SIEGE_MIN_ODDS` adds
/// nothing against it: by E2 it would not make that attack in the siege.
fn kills(
    view: &SeatView<'_>,
    attackers: &[Attacker<'_>],
    defenders: &[Defender],
    city: &SeenCity,
) -> f64 {
    let attackers: Vec<Attacker<'_>> = attackers
        .iter()
        .copied()
        .filter(|attacker| is_attacker(attacker.kind()))
        .collect();
    let table: Vec<Vec<f64>> = attackers
        .iter()
        .map(|&attacker| {
            defenders
                .iter()
                .map(|defender| chance(view, attacker, defender, (city.x, city.y), city.size))
                .map(|p| if p < SIEGE_MIN_ODDS { 0.0 } else { p })
                .collect()
        })
        .collect();
    expected_kills(attackers.len(), defenders.len(), |a, d| table[a][d])
}

// --- What the campaign layer notes of rivals ---

/// Notes the defenders seen in each rival city in sight (E5's
/// `defenders_last_seen`) and the best defender each rival has shown. The
/// rival's strength for E13's `M_r` is kept by `rivals::observe` (E8).
pub(crate) fn observe(view: &SeatView<'_>, memory: &mut Memory) {
    for city in view.known_cities() {
        if city.owner == view.seat() || !city.in_sight {
            continue;
        }
        let count = city_defenders(view, &city).len().min(255) as u8;
        let seen = &mut memory.campaigns.seen_defenders;
        seen.retain(|(id, _)| *id != city.id);
        seen.push((city.id, count));
        if seen.len() > MAX_SEEN_CITIES {
            seen.remove(0);
        }
    }
    let seen = view.seen_units();
    for rival in view.rivals_met() {
        let Ok(seat) = u8::try_from(rival) else {
            continue;
        };
        let best = seen
            .iter()
            .filter(|unit| unit.owner == rival && land_military(unit.kind))
            .map(|unit| unit.kind)
            .max_by_key(|kind| (kind.stats().defense, std::cmp::Reverse(kind.index())));
        if let Some(best) = best
            && let Ok(index) = u16::try_from(best.index())
        {
            let kinds = &mut memory.campaigns.rival_defenders;
            match kinds.iter_mut().find(|(note, _)| *note == seat) {
                Some((_, kind))
                    if UnitKind::all()
                        .nth(usize::from(*kind))
                        .is_none_or(|old| old.stats().defense < best.stats().defense) =>
                {
                    *kind = index;
                }
                Some(_) => {}
                None => kinds.push((seat, index)),
            }
        }
        // The rival's strength (E8) is remembered by `rivals::observe`.
    }
}

/// E8's `strength_r = max(seen now, remembered · STRENGTH_DECAY^(turns since
/// seen), STRENGTH_PER_CITY · max(cities known, 1))`, where a city's share is
/// the attack of one defender of the rival's era.
pub(crate) fn rival_strength(view: &SeatView<'_>, memory: &Memory, rival: usize) -> f64 {
    let seen: f64 = view
        .seen_units()
        .iter()
        .filter(|unit| unit.owner == rival && unit.kind.is_military())
        .map(|unit| unit_strength(unit.kind, unit.hp))
        .sum();
    let remembered = memory
        .rivals
        .iter()
        .find(|note| usize::from(note.seat) == rival)
        .map_or(0.0, |note| {
            let age = view.turn().saturating_sub(note.seen_turn);
            f64::from(note.strength) / 100.0 * STRENGTH_DECAY.powf(f64::from(age))
        });
    let per_city = assumed_defender(view, memory, rival)
        .map_or(1.0, |kind| f64::from(kind.stats().attack.max(1)));
    let cities = view
        .known_cities()
        .iter()
        .filter(|city| city.owner == rival)
        .count()
        .max(1);
    seen.max(remembered).max(per_city * cities as f64)
}

/// E8's `M_r`: our land and sea strength over the rival's.
fn military_ratio(view: &SeatView<'_>, memory: &Memory, rival: usize) -> f64 {
    let ours: f64 = view
        .units()
        .iter()
        .filter(|unit| unit.kind.is_military())
        .map(own_strength)
        .sum();
    ours / rival_strength(view, memory, rival).max(1e-6)
}

// --- Targets (E4, E5) ---

/// A rival city appraised as a campaign target.
#[derive(Clone, Debug)]
struct Target {
    city: SeenCity,
    value: f64,
    score: f64,
    eta: i32,
    staging: (i32, i32),
    assault: (i32, i32),
    defenders: usize,
    kills: f64,
    launchable: bool,
}

/// The tile beside `target` to attack from: known land, no city, no foreign
/// unit seen on it; the nearest to `staging`, the better defended on a tie.
fn assault_tile(
    view: &SeatView<'_>,
    grid: Grid,
    target: (i32, i32),
    staging: (i32, i32),
) -> Option<(i32, i32)> {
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
    grid.ring(target, 1)
        .into_iter()
        .filter(|tile| !foreign.contains(tile) && !cities.contains(tile))
        .filter_map(|(x, y)| {
            let known = view.tile(x, y)?;
            (!known.terrain.is_water()).then_some(((x, y), known.terrain.defense_bonus()))
        })
        .min_by_key(|&(tile, defence)| (grid.distance(tile, staging), -defence, tile))
        .map(|(tile, _)| tile)
}

/// Turns the force needs to reach `assault`: the slowest unit's and the
/// farthest unit's travel, the longer. At war the route is planned over the
/// map as the seat knows it (`None`: no route); at peace borders would bar
/// it, so straight distance stands in.
fn eta(
    view: &SeatView<'_>,
    grid: Grid,
    force: &[&OwnUnit],
    staging: (i32, i32),
    assault: (i32, i32),
    at_war: bool,
) -> Option<i32> {
    let straight = |from: (i32, i32), moves: i32| {
        let steps = grid.distance(from, assault);
        (steps + moves.max(1) - 1) / moves.max(1)
    };
    if force.is_empty() {
        return Some(straight(staging, 1));
    }
    let slowest = force
        .iter()
        .min_by_key(|unit| {
            (
                unit.kind.stats().moves,
                -grid.distance((unit.x, unit.y), assault),
                unit.id,
            )
        })
        .copied();
    let farthest = force
        .iter()
        .max_by_key(|unit| {
            (
                straight((unit.x, unit.y), unit.kind.stats().moves),
                std::cmp::Reverse(unit.id),
            )
        })
        .copied();
    let mut longest = 0;
    for unit in [slowest, farthest].into_iter().flatten() {
        let turns = if at_war {
            view.travel_turns(unit.id, assault.0, assault.1)?
        } else {
            straight((unit.x, unit.y), unit.kind.stats().moves)
        };
        longest = longest.max(turns);
    }
    Some(longest)
}

/// Appraises the rival's known cities that our land reaches, the nearest
/// `TARGET_TRIES` first, against `force`. Cities in `taken` (other
/// campaigns' targets) are left out.
fn appraise(
    view: &SeatView<'_>,
    memory: &Memory,
    land: &Land,
    rival: usize,
    force: &[&OwnUnit],
    taken: &BTreeSet<CityId>,
) -> Vec<Target> {
    let grid = land.grid;
    let ours = view.cities();
    if ours.is_empty() {
        return Vec::new();
    }
    let at_war = at_war_with(view, rival);
    let mut candidates: Vec<(i32, SeenCity, &OwnCity)> = view
        .known_cities()
        .into_iter()
        .filter(|city| city.owner == rival && !taken.contains(&city.id))
        .filter_map(|city| {
            let component = land.component((city.x, city.y));
            let staging = ours
                .iter()
                .filter(|own| component != 0 && land.component((own.x, own.y)) == component)
                .min_by_key(|own| (grid.distance((own.x, own.y), (city.x, city.y)), own.id))?;
            let steps = grid.distance((staging.x, staging.y), (city.x, city.y));
            Some((steps, city, staging))
        })
        .collect();
    candidates.sort_by_key(|(steps, city, _)| (*steps, city.id));
    candidates.truncate(TARGET_TRIES);
    let attackers: Vec<Attacker<'_>> = force.iter().map(|&unit| Attacker::Own(unit)).collect();
    let can_take_any = force.iter().any(|unit| can_take(unit.kind));
    candidates
        .into_iter()
        .filter_map(|(_, city, staging)| {
            let staging = (staging.x, staging.y);
            let target = (city.x, city.y);
            let assault = assault_tile(view, grid, target, staging)?;
            let eta = eta(view, grid, force, staging, assault, at_war)?;
            let value = city_value(view, &city);
            let held = ours
                .iter()
                .any(|own| grid.distance((own.x, own.y), target) <= HOLD_DISTANCE);
            let hold = if held { 1.0 } else { FAR_HOLD_FACTOR };
            let score = value / (1.0 + f64::from(eta) / ETA_SCALE) * hold;
            let trust_empty = eta <= TRUST_EMPTY_ETA;
            let defenders = defenders_of(view, memory, &city, rival, None, trust_empty);
            let kills = kills(view, &attackers, &defenders, &city);
            let needed = UNSEEN_MARGIN * defenders.len() as f64;
            let launchable = can_take_any && kills + 1e-9 >= needed;
            Some(Target {
                city,
                value,
                score,
                eta,
                staging,
                assault,
                defenders: defenders.len(),
                kills,
                launchable,
            })
        })
        .collect()
}

/// Our land attackers free for a campaign: in the reserve and not healing.
/// Units in a running campaign also count when `campaigns` is set (E13's
/// opportunity looks at every attacker not holding a city).
fn free_attackers<'u>(memory: &Memory, units: &'u [OwnUnit], campaigns: bool) -> Vec<&'u OwnUnit> {
    units
        .iter()
        .filter(|unit| is_attacker(unit.kind))
        .filter(|unit| {
            memory.assignment(unit.id).is_some_and(|job| {
                job.status != Status::Healing
                    && (job.role == Role::Reserve || (campaigns && job.role == Role::Campaign))
            })
        })
        .collect()
}

/// E13's `opportunity_r` against rival `rival` (its seat):
/// `(best target score against r (E5) / WAR_MIN_SCORE) · min(M_r / WAR_RATIO, 2)`,
/// 0 when no city of r is a worthwhile target (none our land reaches that
/// the attackers not holding a city could take).
// Read by the E13 war decision (diplomacy), which lands separately.
pub(crate) fn opportunity(view: &SeatView<'_>, memory: &Memory, rival: usize) -> f64 {
    let units = view.units();
    let force = free_attackers(memory, &units, true);
    if force.is_empty() {
        return 0.0;
    }
    let land = Land::new(view);
    let best = appraise(view, memory, &land, rival, &force, &BTreeSet::new())
        .into_iter()
        .filter(|target| target.launchable)
        .map(|target| target.score)
        .fold(0.0, f64::max);
    if best <= 0.0 {
        return 0.0;
    }
    let ratio = military_ratio(view, memory, rival);
    best / WAR_MIN_SCORE * (ratio / WAR_RATIO).min(2.0)
}

// --- The campaign layer's turn ---

/// How a running campaign stands this turn.
enum Outcome {
    Running(u8),
    End(&'static str, String),
}

/// Ends running campaigns that are over, moves the others between phases,
/// and launches new ones against rivals we are at war with (or asks the
/// cities for the attackers the best target lacks).
pub(crate) fn review(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    observe(&actor.view(), memory);
    let turn = actor.view().turn();
    // A campaign whose units are all gone was dropped with its plan.
    let orphans: Vec<CampaignNote> = memory
        .campaigns
        .notes
        .iter()
        .filter(|note| memory.plan(note.plan).is_none())
        .copied()
        .collect();
    for note in orphans {
        memory.campaigns.notes.retain(|kept| kept.plan != note.plan);
        bar(memory, &note, turn);
        actor.turn.trace(
            "campaign_dissolved",
            &format!("plan {} no units left, turn {turn}", note.plan),
        );
        memory.review_due = true;
    }
    for note in memory.campaigns.notes.clone() {
        let outcome = judge(&actor.view(), memory, &note);
        match outcome {
            Outcome::Running(phase) => {
                let Some(plan) = memory.plan_mut(note.plan) else {
                    continue;
                };
                if plan.phase != phase {
                    let from = plan.phase;
                    plan.phase = phase;
                    actor.turn.trace(
                        "campaign_phase",
                        &format!(
                            "plan {} {} to {}, turn {turn}",
                            note.plan,
                            phase_name(from),
                            phase_name(phase)
                        ),
                    );
                }
            }
            Outcome::End(kind, detail) => {
                if kind != "campaign_captured" {
                    bar(memory, &note, turn);
                }
                end_campaign(memory, note.plan);
                actor
                    .turn
                    .trace(kind, &format!("plan {} {detail}, turn {turn}", note.plan));
            }
        }
    }
    if memory.posture == Posture::Recover {
        memory.campaigns.demand = None;
        memory.strike = None;
        return;
    }
    launch(actor, memory);
}

/// Keeps a campaign's target from being chosen again for `BAR_TURNS` after
/// the campaign ended without taking it, so a force that just withdrew does
/// not relaunch at once against the same city.
fn bar(memory: &mut Memory, note: &CampaignNote, turn: u32) {
    let Some(Goal::City(city)) = memory.plan(note.plan).map(|plan| plan.goal) else {
        return;
    };
    let barred = &mut memory.campaigns.barred;
    barred.retain(|&(id, until)| id != city && until > turn);
    barred.push((city, turn + BAR_TURNS));
    let excess = barred.len().saturating_sub(MAX_SEEN_CITIES);
    barred.drain(..excess);
}

/// Closes a campaign; its units go back to the reserve, which walks them to
/// the nearest city (E6's fall-back).
fn end_campaign(memory: &mut Memory, plan: u16) {
    let units = memory.plan(plan).map(|plan| plan.units.clone());
    memory.close_plan(plan);
    for unit in units.unwrap_or_default() {
        memory.assign(unit, Role::Reserve, 0);
    }
    memory.campaigns.notes.retain(|note| note.plan != plan);
    // A finished campaign is a strategy review trigger (E6).
    memory.review_due = true;
}

/// E6 for one running campaign, and its phase.
fn judge(view: &SeatView<'_>, memory: &Memory, note: &CampaignNote) -> Outcome {
    let Some(plan) = memory.plan(note.plan) else {
        return Outcome::End("campaign_dissolved", "no plan".into());
    };
    let Goal::City(target) = plan.goal else {
        return Outcome::End("campaign_ended", "no target".into());
    };
    let rival = usize::from(note.rival);
    let Some(city) = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target)
    else {
        return Outcome::End("campaign_ended", "target gone".into());
    };
    if city.owner == view.seat() {
        return Outcome::End(
            "campaign_captured",
            format!("took city {} of {rival}", target.get()),
        );
    }
    if city.owner != rival {
        return Outcome::End("campaign_ended", "target changed hands".into());
    }
    if !at_war_with(view, rival) {
        return Outcome::End("campaign_ended", format!("peace with {rival}"));
    }
    if view.turn() >= plan.expiry {
        return Outcome::End("campaign_expired", format!("expiry {}", plan.expiry));
    }
    let units = view.units();
    let members: Vec<&OwnUnit> = units
        .iter()
        .filter(|unit| plan.units.contains(&unit.id))
        .collect();
    let present: Vec<&OwnUnit> = members
        .iter()
        .copied()
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_none_or(|job| job.status != Status::Healing)
        })
        .collect();
    let committed = f64::from(note.committed) / 100.0;
    let strength: f64 = members.iter().map(|unit| own_strength(unit)).sum();
    if committed > 0.0 && committed - strength > ABORT_LOSS_SHARE * committed {
        return Outcome::End(
            "campaign_aborted",
            format!("losses: strength {strength:.2} of {committed:.2}"),
        );
    }
    let defenders = defenders_of(view, memory, &city, rival, Some(Frozen::of(note)), true);
    let attackers: Vec<Attacker<'_>> = present.iter().map(|&unit| Attacker::Own(unit)).collect();
    let k = kills(view, &attackers, &defenders, &city);
    if k + 1e-9 < defenders.len() as f64 {
        return Outcome::End(
            "campaign_aborted",
            format!(
                "odds: K {k:.2} of {} units ({} present) against {} {} {} defenders, size {}",
                members.len(),
                present.len(),
                defenders.len(),
                if city.in_sight { "seen" } else { "assumed" },
                defenders
                    .first()
                    .map_or("no", |defender| defender.kind().name()),
                city.size
            ),
        );
    }
    if !present.iter().any(|unit| can_take(unit.kind)) {
        return Outcome::End("campaign_aborted", "no unit left to take the city".into());
    }
    let grid = Grid::new(view);
    let target_tile = (city.x, city.y);
    let phase = match plan.phase {
        MUSTER => {
            let gathered = present.iter().all(|unit| {
                (unit.x, unit.y) == note.staging
                    || grid.distance((unit.x, unit.y), target_tile)
                        <= grid.distance(note.staging, target_tile)
            });
            if gathered || view.turn() >= note.launched + MUSTER_WAIT {
                MARCH
            } else {
                MUSTER
            }
        }
        MARCH => {
            if present
                .iter()
                .any(|unit| grid.distance((unit.x, unit.y), target_tile) <= 1)
            {
                SIEGE
            } else {
                MARCH
            }
        }
        phase => phase,
    };
    Outcome::Running(phase)
}

/// Launches the best launchable target, or asks for the attackers the best
/// target lacks.
fn launch(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    let wars: Vec<usize> = view
        .relations()
        .iter()
        .filter(|relation| relation.pact == Pact::War)
        .map(|relation| relation.rival)
        .collect();
    if wars.is_empty() {
        memory.campaigns.demand = None;
        prepare(actor, memory);
        return;
    }
    memory.strike = None;
    if memory.campaigns.notes.len() >= MAX_CAMPAIGNS {
        return;
    }
    let units = view.units();
    let force = free_attackers(memory, &units, false);
    let turn = view.turn();
    memory.campaigns.barred.retain(|&(_, until)| until > turn);
    let barred = memory.campaigns.barred.iter().map(|&(city, _)| city);
    let taken: BTreeSet<CityId> = memory
        .plans
        .iter()
        .filter(|plan| plan.kind == PlanKind::Campaign)
        .filter_map(|plan| match plan.goal {
            Goal::City(city) => Some(city),
            _ => None,
        })
        .chain(barred)
        .collect();
    let land = Land::new(&view);
    let mut targets: Vec<(usize, Target)> = wars
        .iter()
        .flat_map(|&rival| {
            appraise(&view, memory, &land, rival, &force, &taken)
                .into_iter()
                .map(move |target| (rival, target))
        })
        .collect();
    targets.sort_by(|a, b| {
        b.1.score
            .total_cmp(&a.1.score)
            .then(a.1.city.id.cmp(&b.1.city.id))
    });
    let launchable = targets
        .iter()
        .find(|(_, target)| target.launchable)
        .cloned();
    let Some((rival, target)) = launchable else {
        memory.campaigns.demand = targets
            .first()
            .and_then(|(rival, target)| demand(&view, memory, &force, *rival, target));
        if let (Some((_, wanted)), Some((rival, target))) =
            (memory.campaigns.demand, targets.first())
        {
            actor.turn.trace(
                "campaign_demand",
                &format!(
                    "target {} of {rival}: K {:.2} of {} attackers against {} defenders, {wanted} more attackers, turn {}",
                    target.city.id.get(),
                    target.kills,
                    force.len(),
                    target.defenders,
                    view.turn()
                ),
            );
        }
        return;
    };
    // Commit the attackers best against the defenders until K clears the
    // margin with one kill to spare, and every bombard unit in the reserve.
    let trust_empty = target.eta <= TRUST_EMPTY_ETA;
    let defenders = defenders_of(&view, memory, &target.city, rival, None, trust_empty);
    let mut ranked: Vec<&OwnUnit> = force.clone();
    let first = defenders.first().cloned();
    let tile = (target.city.x, target.city.y);
    ranked.sort_by(|a, b| {
        let of = |unit: &OwnUnit| {
            first.as_ref().map_or(0.0, |defender| {
                chance(&view, Attacker::Own(unit), defender, tile, target.city.size)
            })
        };
        of(b).total_cmp(&of(a)).then(a.id.cmp(&b.id))
    });
    let wanted = UNSEEN_MARGIN * defenders.len() as f64 + 1.0;
    let mut chosen: Vec<&OwnUnit> = Vec::new();
    for unit in ranked {
        chosen.push(unit);
        let attackers: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
        if kills(&view, &attackers, &defenders, &target.city) >= wanted
            && chosen.iter().any(|unit| can_take(unit.kind))
        {
            break;
        }
    }
    let bombards: Vec<UnitId> = units
        .iter()
        .filter(|unit| may_bombard(unit.kind))
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_some_and(|job| job.role == Role::Reserve && job.status != Status::Healing)
        })
        .map(|unit| unit.id)
        .collect();
    let expiry = turn + 2 * target.eta.max(1) as u32 + EXPIRY_SLACK;
    let committed: f64 = chosen.iter().map(|unit| own_strength(unit)).sum();
    let chosen_ids: Vec<UnitId> = chosen.iter().map(|unit| unit.id).collect();
    let attackers: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
    let k = kills(&view, &attackers, &defenders, &target.city);
    let Some(plan) = memory.open_plan(PlanKind::Campaign, Goal::City(target.city.id), expiry)
    else {
        return;
    };
    for &unit in chosen_ids.iter().chain(&bombards) {
        memory.assign(unit, Role::Campaign, plan);
    }
    // A force already gathered marches at once.
    let grid = Grid::new(&view);
    let gathered = chosen
        .iter()
        .all(|unit| grid.distance((unit.x, unit.y), tile) <= grid.distance(target.staging, tile));
    if gathered && let Some(open) = memory.plan_mut(plan) {
        open.phase = MARCH;
    }
    memory.campaigns.notes.push(CampaignNote {
        plan,
        rival: rival as u8,
        target: tile,
        staging: target.staging,
        assault: target.assault,
        launched: turn,
        committed: (committed * 100.0).round() as u32,
        defenders_est: target.defenders.min(255) as u8,
        defender: assumed_kind(&defenders).map_or(0, |kind| kind.index() as u16 + 1),
    });
    memory.campaigns.demand = None;
    actor.turn.trace(
        "campaign_launched",
        &format!(
            "plan {plan} target {} of {rival} at ({}, {}) value {:.0} score {:.1} eta {} expiry {expiry} units {} bombard {} K {k:.2} defenders {} {} size {} turn {turn}",
            target.city.id.get(),
            tile.0,
            tile.1,
            target.value,
            target.score,
            target.eta,
            chosen_ids.len(),
            bombards.len(),
            target.defenders,
            defenders.first().map_or("no", |defender| defender.kind().name()),
            target.city.size,
        ),
    );
}

/// The attackers of our best buildable kind the target still needs for K
/// to clear the launch margin, at most `MUSTER_MAX_BUILD`; `None` when that
/// is not enough or nothing can be built.
fn demand(
    view: &SeatView<'_>,
    memory: &Memory,
    force: &[&OwnUnit],
    rival: usize,
    target: &Target,
) -> Option<(CityId, u8)> {
    let kind = view
        .cities()
        .iter()
        .filter_map(best_attacker)
        .max_by_key(|kind| (kind.stats().attack, -kind.stats().cost))?;
    let trust_empty = target.eta <= TRUST_EMPTY_ETA;
    let defenders = defenders_of(view, memory, &target.city, rival, None, trust_empty);
    let needed = UNSEEN_MARGIN * defenders.len() as f64;
    let mut attackers: Vec<Attacker<'_>> = force.iter().map(|&unit| Attacker::Own(unit)).collect();
    for extra in 1..=MUSTER_MAX_BUILD {
        attackers.push(Attacker::Fresh(kind));
        if kills(view, &attackers, &defenders, &target.city) + 1e-9 >= needed {
            return Some((target.city.id, extra as u8));
        }
    }
    None
}

/// The best attacker the city can build: the most attack, the cheaper on a
/// tie.
pub(crate) fn best_attacker(city: &OwnCity) -> Option<UnitKind> {
    city.build_choices
        .iter()
        .filter_map(|choice| match *choice {
            Production::Unit(kind) if is_attacker(kind) => Some(kind),
            _ => None,
        })
        .filter(|kind| kind.stats().attack > kind.stats().defense)
        .max_by_key(|kind| {
            (
                kind.stats().attack,
                -kind.stats().cost,
                std::cmp::Reverse(kind.index()),
            )
        })
}

/// What a city builds for the campaign demand, if it should: the demand is
/// not yet met by attackers under way elsewhere and `spare_gold` (E9) has
/// room for one more unit's upkeep beyond them.
pub(crate) fn wanted_attacker(
    memory: &Memory,
    cities: &[OwnCity],
    city: &OwnCity,
    spare_gold: i32,
) -> Option<UnitKind> {
    let (_, wanted) = memory.campaigns.demand?;
    let building = cities
        .iter()
        .filter(|other| other.id != city.id)
        .filter(|other| {
            matches!(other.production, Production::Unit(kind)
                if is_attacker(kind) && kind.stats().attack > kind.stats().defense)
        })
        .count();
    if building >= usize::from(wanted) || spare_gold <= building as i32 {
        return None;
    }
    best_attacker(city)
}

// --- The peacetime strike force (wave 4A) ---

/// A unit a strike force is built of: an attacker stronger in attack than
/// in defence. (Bombard units are left out: the view counts a unit with no
/// attack as not military and does not give its bombard strength, so the
/// plan layer cannot tell a Catapult from a Scout; see `may_bombard`.)
pub(crate) fn is_strike_kind(kind: UnitKind) -> bool {
    is_attacker(kind) && kind.stats().attack > kind.stats().defense
}

/// The best attacker any of our cities can build.
fn empire_attacker(cities: &[OwnCity]) -> Option<UnitKind> {
    cities
        .iter()
        .filter_map(best_attacker)
        .max_by_key(|kind| (kind.stats().attack, -kind.stats().cost))
}

/// How many more units the treasury carries: the most (up to
/// `STRIKE_MAX_BUILD`) whose added unit upkeep stays within
/// `STRIKE_GOLD_SHARE` of E9's spare gold.
fn affordable_units(view: &SeatView<'_>, memory: &Memory) -> usize {
    let spare = (f64::from(spare_gold(view, memory)) * STRIKE_GOLD_SHARE).floor() as i32;
    let government = view.government();
    let now = unit_gold(view, government);
    (0..=STRIKE_MAX_BUILD)
        .take_while(|&extra| unit_gold_with(view, government, extra as i32) - now <= spare)
        .last()
        .unwrap_or(0)
}

/// A target appraised for a strike force.
struct Strike {
    note: StrikeNote,
    /// Attackers to build beyond the reserve's for the launch test.
    needed: usize,
    desire: f64,
}

/// Plans the strike force while we are at peace with everyone (wave 4A):
/// the rival city that a force we can afford would make worth a war, by
/// E13's own desire with that force counted, and the attackers still to
/// build for it. The reserve's attackers wait in the staging city, and once
/// they stand ready `opportunity` lets E13 declare. With no such target the
/// note is cleared, or records that our best attacker is outmatched so that
/// research leans towards the next one.
fn prepare(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let plan = strike_plan(&actor.view(), memory);
    let before = memory.strike;
    memory.strike = plan;
    if plan == before {
        return;
    }
    // A force that has just become ready calls a review, so E13 decides on
    // it without waiting for the next one.
    let ready = |note: Option<StrikeNote>| {
        note.filter(|note| note.wanted == 0 && !note.outmatched)
            .map(|note| (note.rival, note.target))
    };
    if ready(plan).is_some() && ready(plan) != ready(before) {
        memory.review_due = true;
    }
    let detail = plan.map_or_else(
        || "none".to_string(),
        |note| {
            format!(
                "target {} of {} staging ({}, {}) wanted {}{} afford {} turn {}",
                note.target.get(),
                note.rival,
                note.staging.0,
                note.staging.1,
                note.wanted,
                if note.outmatched { " outmatched" } else { "" },
                note.afford,
                actor.view().turn()
            )
        },
    );
    actor.turn.trace("strike_plan", &detail);
}

fn strike_plan(view: &SeatView<'_>, memory: &Memory) -> Option<StrikeNote> {
    let cities = view.cities();
    if cities.len() < STRIKE_MIN_CITIES {
        return None;
    }
    let seat = view.seat();
    let units = view.units();
    let force = free_attackers(memory, &units, false);
    let kind = empire_attacker(&cities);
    let affordable = affordable_units(view, memory);
    let turn = view.turn();
    let barred: BTreeSet<CityId> = memory
        .campaigns
        .barred
        .iter()
        .filter(|&&(_, until)| until > turn)
        .map(|&(city, _)| city)
        .collect();
    let ours: f64 = units
        .iter()
        .filter(|unit| unit.kind.is_military())
        .map(own_strength)
        .sum();
    let land = Land::new(view);
    let mut best: Option<Strike> = None;
    let mut outmatched: Option<Strike> = None;
    for relation in view.relations() {
        if relation.pact != Pact::Peace || relation.master == Some(seat) {
            continue;
        }
        let rival = relation.rival;
        let Ok(rival_seat) = u8::try_from(rival) else {
            continue;
        };
        let parts = war::desire(view, memory, rival);
        // E13's desire without the opportunity the force would bring.
        let base = parts.total() - OPP_WEIGHT * parts.opportunity;
        let theirs = rival_strength(view, memory, rival).max(1e-6);
        let ratio_now = rivals::ratio(view, memory, rival);
        for target in appraise(view, memory, &land, rival, &force, &barred) {
            let trust_empty = target.eta <= TRUST_EMPTY_ETA;
            let defenders = defenders_of(view, memory, &target.city, rival, None, trust_empty);
            let needed = UNSEEN_MARGIN * defenders.len() as f64 + STRIKE_SPARE_KILLS;
            let mut attackers: Vec<Attacker<'_>> =
                force.iter().map(|&unit| Attacker::Own(unit)).collect();
            let mut fresh = None;
            for extra in 0..=STRIKE_MAX_BUILD {
                if extra > 0 {
                    let Some(kind) = kind else {
                        break;
                    };
                    attackers.push(Attacker::Fresh(kind));
                }
                let ready = if defenders.is_empty() {
                    true
                } else {
                    kills(view, &attackers, &defenders, &target.city) + 1e-9 >= needed
                };
                if ready && attackers.iter().any(|attacker| can_take(attacker.kind())) {
                    fresh = Some(extra);
                    break;
                }
            }
            // The force will set out from the staging city: E5's score
            // with the travel from there, whatever the reserve's place now.
            let moves = kind.map_or(1, |kind| kind.stats().moves).max(1);
            let steps = land.grid.distance(target.staging, target.assault);
            let eta = (steps + moves - 1) / moves;
            let hold = if target.value > 0.0 {
                target.score * (1.0 + f64::from(target.eta) / ETA_SCALE) / target.value
            } else {
                0.0
            };
            let score = target.value / (1.0 + f64::from(eta) / ETA_SCALE) * hold;
            let added = |extra: usize| {
                kind.map_or(0.0, |kind| extra as f64 * f64::from(kind.stats().attack))
            };
            // E13's desire with `extra` more attackers: the opportunity at
            // the stronger ratio, and less of the losing term.
            let projected = |extra: usize| {
                let m = (ours + added(extra)) / theirs;
                let opportunity = score / WAR_MIN_SCORE * (m / WAR_RATIO).min(2.0);
                let ratio = ratio_now * (ours + added(extra)) / ours.max(1e-6);
                let relief = (1.0 - ratio_now).max(0.0) - (1.0 - ratio).max(0.0);
                base + LOSING_WEIGHT * relief + OPP_WEIGHT * opportunity
            };
            let note = |wanted: usize, outmatched: bool| StrikeNote {
                rival: rival_seat,
                target: target.city.id,
                staging: target.staging,
                wanted: wanted.min(usize::from(u8::MAX)) as u8,
                afford: affordable.min(usize::from(u8::MAX)) as u8,
                outmatched,
            };
            match fresh {
                Some(extra) => {
                    let desire = projected(extra);
                    if desire <= DECLARE_AT + STRIKE_DESIRE_MARGIN {
                        continue;
                    }
                    // The fewer to build, the sooner the war; then the
                    // stronger desire. The target already planned counts
                    // one attacker fewer, so that the plan does not swap
                    // between near-equal targets from turn to turn.
                    let held = memory
                        .strike
                        .is_some_and(|old| old.target == target.city.id && !old.outmatched);
                    let rank = if held { extra.saturating_sub(1) } else { extra };
                    let better = best
                        .as_ref()
                        .is_none_or(|old| (rank, -desire) < (old.needed, -old.desire));
                    if better {
                        best = Some(Strike {
                            note: note(extra, false),
                            needed: rank,
                            desire,
                        });
                    }
                }
                None => {
                    // Our best attacker below `SIEGE_MIN_ODDS` against the
                    // first defender, at a target worth a war otherwise.
                    let weak = defenders.first().is_some_and(|defender| {
                        let tile = (target.city.x, target.city.y);
                        let best_chance = kind
                            .map(Attacker::Fresh)
                            .into_iter()
                            .chain(force.iter().map(|&unit| Attacker::Own(unit)))
                            .map(|attacker| {
                                chance(view, attacker, defender, tile, target.city.size)
                            })
                            .fold(0.0, f64::max);
                        best_chance < SIEGE_MIN_ODDS
                    });
                    let desire = projected(STRIKE_MAX_BUILD);
                    if weak
                        && desire > DECLARE_AT + STRIKE_DESIRE_MARGIN
                        && outmatched.as_ref().is_none_or(|old| desire > old.desire)
                    {
                        outmatched = Some(Strike {
                            note: note(0, true),
                            needed: 0,
                            desire,
                        });
                    }
                }
            }
        }
    }
    best.or(outmatched).map(|strike| strike.note)
}

/// What a city builds for the strike force, if it should: attackers still
/// wanted beyond those under way elsewhere, in at most
/// `STRIKE_CITY_SHARE` of our cities at once when `capped` (a city with
/// nothing better to build is not held to it), and only in a city that
/// makes `STRIKE_MIN_SHIELDS` and finishes the unit within
/// `STRIKE_MAX_BUILD_TURNS`.
pub(crate) fn strike_unit(
    memory: &Memory,
    cities: &[OwnCity],
    city: &OwnCity,
    shields: i32,
    stored: i32,
    capped: bool,
) -> Option<UnitKind> {
    let note = memory.strike?;
    if note.outmatched || note.wanted == 0 || note.afford == 0 || shields < STRIKE_MIN_SHIELDS {
        return None;
    }
    let attackers = cities
        .iter()
        .filter(|other| other.id != city.id)
        .filter(|other| matches!(other.production, Production::Unit(kind) if is_strike_kind(kind)))
        .count();
    let cap = ((cities.len() as f64 * STRIKE_CITY_SHARE).floor() as usize).max(1);
    // The cities build what the treasury carries now; the rest waits for
    // the income to grow.
    let wanted = note.wanted.min(note.afford);
    if attackers >= usize::from(wanted) || (capped && attackers >= cap) {
        return None;
    }
    let kind = best_attacker(city)?;
    let turns = ((kind.stats().cost - stored).max(0) + shields - 1) / shields;
    (turns <= STRIKE_MAX_BUILD_TURNS).then_some(kind)
}

/// Where the reserve's strike units wait: the strike note's staging tile,
/// while one of our cities stands there.
pub(crate) fn strike_staging(view: &SeatView<'_>, memory: &Memory) -> Option<(i32, i32)> {
    let staging = memory.strike?.staging;
    view.cities()
        .iter()
        .any(|city| (city.x, city.y) == staging)
        .then_some(staging)
}

// --- Tactics for campaign units ---

/// Something the campaign tactics act on: the real turn or an imagined game.
trait Board {
    fn view(&self) -> SeatView<'_>;
    fn apply(&mut self, command: Command) -> bool;
}

impl Board for Actor<'_, '_> {
    fn view(&self) -> SeatView<'_> {
        Actor::view(self)
    }

    fn apply(&mut self, command: Command) -> bool {
        Actor::apply(self, command)
    }
}

impl Board for ImaginedGame {
    fn view(&self) -> SeatView<'_> {
        ImaginedGame::view(self)
    }

    fn apply(&mut self, command: Command) -> bool {
        ImaginedGame::apply(self, command)
    }
}

fn own(view: &SeatView<'_>, id: UnitId) -> Option<OwnUnit> {
    view.units().into_iter().find(|unit| unit.id == id)
}

/// Runs every campaign's units for the turn. Called by the tactics layer
/// before its other units.
pub(crate) fn execute(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let mut sieges = 0;
    for note in memory.campaigns.notes.clone() {
        let Some(plan) = memory.plan(note.plan) else {
            continue;
        };
        let (phase, members, target) = (plan.phase, plan.units.clone(), plan.goal);
        let Goal::City(target) = target else {
            continue;
        };
        let mut active = Vec::new();
        for id in members {
            let Some(unit) = own(&actor.view(), id) else {
                continue;
            };
            // E19: a wounded unit heals before its job.
            if heal::tend(actor, memory, &unit) {
                continue;
            }
            active.push(id);
        }
        let note = refresh_assault(actor, memory, note);
        match phase {
            MUSTER => {
                for &id in &active {
                    skirmish(actor, id);
                    let Some(unit) = own(&actor.view(), id) else {
                        continue;
                    };
                    let grid = Grid::new(&actor.view());
                    let nearer = grid.distance((unit.x, unit.y), note.target)
                        <= grid.distance(note.staging, note.target);
                    if nearer {
                        stand(actor, memory, &unit);
                    } else {
                        go(actor, memory, &unit, note.staging);
                    }
                }
            }
            MARCH => {
                for &id in &active {
                    skirmish(actor, id);
                    if let Some(unit) = own(&actor.view(), id) {
                        go(actor, memory, &unit, note.assault);
                    }
                }
            }
            _ => siege(actor, memory, &note, target, &active, &mut sieges),
        }
    }
}

/// Chooses a new assault tile when the saved one is now water, a city or
/// held by a foreign unit seen there.
fn refresh_assault(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    note: CampaignNote,
) -> CampaignNote {
    let view = actor.view();
    let seat = view.seat();
    let (x, y) = note.assault;
    let blocked = view.tile(x, y).is_none_or(|tile| tile.terrain.is_water())
        || view
            .seen_units()
            .iter()
            .any(|unit| unit.owner != seat && (unit.x, unit.y) == (x, y))
        || view
            .known_cities()
            .iter()
            .any(|city| (city.x, city.y) == (x, y));
    if !blocked {
        return note;
    }
    let Some(assault) = assault_tile(&view, Grid::new(&view), note.target, note.staging) else {
        return note;
    };
    let mut changed = note;
    changed.assault = assault;
    if let Some(saved) = memory
        .campaigns
        .notes
        .iter_mut()
        .find(|saved| saved.plan == note.plan)
    {
        *saved = changed;
    }
    changed
}

/// Walks the unit to `place`, then holds it there; a refused route leaves
/// it waiting (the campaign's expiry ends a march that cannot arrive).
fn go(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit, place: (i32, i32)) {
    if (unit.x, unit.y) == place {
        stand(actor, memory, unit);
        return;
    }
    if unit.moves_left <= 0 {
        return;
    }
    if actor.apply(Command::GoTo(unit.id, place.0, place.1)) {
        memory.set_status(unit.id, Status::Moving);
    } else {
        stand(actor, memory, unit);
    }
}

/// Holds the unit where it is: fortified once (sentry for a unit that
/// cannot fortify).
fn stand(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit) {
    if memory.assignment(unit.id).map(|job| job.status) == Some(Status::Fortified) {
        return;
    }
    if unit.busy {
        actor.apply(Command::CancelOrder(unit.id));
    }
    let order = if unit.kind.can_fortify() {
        Command::Fortify(unit.id)
    } else {
        Command::Sentry(unit.id)
    };
    actor.apply(order);
    memory.set_status(unit.id, Status::Fortified);
}

/// E2 on the march: the unit attacks a neighbouring enemy outside a city
/// when the expected value is positive and the odds at least
/// `ATTACK_MIN_ODDS`.
fn skirmish(actor: &mut Actor<'_, '_>, id: UnitId) {
    let view = actor.view();
    let Some(unit) = own(&view, id) else {
        return;
    };
    if unit.moves_left <= 0 || !is_attacker(unit.kind) {
        return;
    }
    let grid = Grid::new(&view);
    let cities: BTreeSet<(i32, i32)> = view
        .known_cities()
        .iter()
        .map(|city| (city.x, city.y))
        .collect();
    let mut tiles: Vec<((i32, i32), f64, f64)> = Vec::new();
    for tile in grid.ring((unit.x, unit.y), 1) {
        if cities.contains(&tile) {
            continue;
        }
        let here: Vec<SeenUnit> = view
            .seen_units()
            .into_iter()
            .filter(|seen| (seen.x, seen.y) == tile && at_war_with(&view, seen.owner))
            .collect();
        if here.is_empty() {
            continue;
        }
        // The game sends the defender we fare worst against.
        let worst = here
            .iter()
            .map(|seen| {
                let p = view
                    .combat_odds(unit.id, seen.id)
                    .map_or(0.0, |odds| odds.attacker_wins);
                (p, f64::from(seen.kind.stats().cost))
            })
            .fold(
                (1.0, 0.0),
                |worst, next| if next.0 < worst.0 { next } else { worst },
            );
        tiles.push((tile, worst.0, worst.1));
    }
    let v_self = value_self(unit.kind, unit.hp);
    let best = tiles
        .into_iter()
        .filter(|&(_, p, v)| should_attack(p, v, v_self, ATTACK_MIN_ODDS))
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
    if let Some((tile, _, _)) = best
        && let Some(direction) = direction(&view, (unit.x, unit.y), tile)
    {
        actor.apply(Command::MoveByDirection(unit.id, direction));
    }
}

/// The siege of one target: bombard, then assault or wait, then hold.
fn siege(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    note: &CampaignNote,
    target: CityId,
    active: &[UnitId],
    sieges: &mut usize,
) {
    let grid = Grid::new(&actor.view());
    // Units not yet beside the target keep marching.
    let mut present = Vec::new();
    for &id in active {
        let Some(unit) = own(&actor.view(), id) else {
            continue;
        };
        let steps = grid.distance((unit.x, unit.y), note.target);
        let reach = if may_bombard(unit.kind) {
            BOMBARD_REACH
        } else {
            1
        };
        if steps <= reach {
            present.push(id);
        } else {
            go(actor, memory, &unit, note.assault);
        }
    }
    let value = actor
        .view()
        .known_cities()
        .into_iter()
        .find(|city| city.id == target)
        .map_or(0.0, |city| city_value(&actor.view(), &city));
    bombard(actor, &present, target);
    air_strikes(actor, target);
    let arriving = present.len() < active.len();
    let wait = choose_to_wait(
        actor,
        memory,
        note,
        (target, value),
        &present,
        arriving,
        sieges,
    );
    if !wait {
        assault(actor, &present, target, value);
    }
    for &id in &present {
        if let Some(unit) = own(&actor.view(), id) {
            if (unit.x, unit.y) == note.target {
                continue;
            }
            stand(actor, memory, &unit);
        }
    }
}

/// E18 in a siege: every bombard unit in reach fires at the city before the
/// assault, aimed at the defender the assault meets first.
fn bombard<B: Board>(board: &mut B, units: &[UnitId], target: CityId) {
    for &id in units {
        let view = board.view();
        let Some(city) = view
            .known_cities()
            .into_iter()
            .find(|city| city.id == target)
        else {
            return;
        };
        let Some(first) = city_defenders(&view, &city).into_iter().max_by_key(|unit| {
            (
                unit.kind.stats().defense * unit.hp,
                std::cmp::Reverse(unit.id),
            )
        }) else {
            return;
        };
        let Some(unit) = own(&view, id) else {
            continue;
        };
        if !may_bombard(unit.kind) || unit.moves_left <= 0 {
            continue;
        }
        let worth = view.bombard_odds(id, first.id).is_some_and(|odds| {
            odds.expected_hp_removed * f64::from(first.kind.stats().cost)
                / f64::from(first.kind.stats().hp.max(1))
                > 0.0
        });
        if worth {
            board.apply(Command::Bombard(id, city.x, city.y));
        }
    }
}

/// E18 for aircraft: each of our aircraft with a mission left bombs the
/// siege target when the shot is worth something (the game refuses one out
/// of range). Interceptors are not foreseen: the view does not show a rival
/// city's SAM Battery.
fn air_strikes(actor: &mut Actor<'_, '_>, target: CityId) {
    let view = actor.view();
    let Some(city) = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target)
    else {
        return;
    };
    let Some(first) = city_defenders(&view, &city).into_iter().next() else {
        return;
    };
    let aircraft: Vec<UnitId> = view
        .units()
        .into_iter()
        .filter(|unit| unit.kind.is_fixed_wing_aircraft() && unit.moves_left > 0)
        .filter(|unit| {
            view.bombard_odds(unit.id, first.id)
                .is_some_and(|odds| odds.expected_hp_removed > 0.0)
        })
        .map(|unit| unit.id)
        .collect();
    for id in aircraft {
        actor.apply(Command::Bombard(id, city.x, city.y));
    }
}

/// The attack E2 allows next, if any: the attacker with the best chance
/// against the defender the game would send (the one it fares worst
/// against), with `SIEGE_MIN_ODDS`.
fn next_attack(
    view: &SeatView<'_>,
    units: &[UnitId],
    target: CityId,
    value: f64,
) -> Option<UnitId> {
    let city = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target)?;
    let defenders = city_defenders(view, &city);
    if defenders.is_empty() {
        return None;
    }
    let grid = Grid::new(view);
    units
        .iter()
        .filter_map(|&id| {
            let unit = own(view, id)?;
            if unit.moves_left <= 0
                || !is_attacker(unit.kind)
                || grid.distance((unit.x, unit.y), (city.x, city.y)) != 1
            {
                return None;
            }
            let (p, cost) = defenders
                .iter()
                .map(|defender| {
                    let p = view
                        .combat_odds(id, defender.id)
                        .map_or(0.0, |odds| odds.attacker_wins);
                    (p, f64::from(defender.kind.stats().cost))
                })
                .fold(
                    (1.0, 0.0),
                    |worst, next| if next.0 < worst.0 { next } else { worst },
                );
            let last = defenders.len() == 1 && can_take(unit.kind);
            let v_target = cost + if last { value } else { 0.0 };
            should_attack(p, v_target, value_self(unit.kind, unit.hp), SIEGE_MIN_ODDS)
                .then_some((id, p))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(id, _)| id)
}

/// Attacks while E2 allows, then walks a unit into the city once it is
/// empty. Returns the attacks made.
fn assault<B: Board>(board: &mut B, units: &[UnitId], target: CityId, value: f64) -> usize {
    let mut attacks = 0;
    // Each attack spends the attacker's move or the defender, so the loop
    // ends; the bound guards against a refused command repeating.
    for _ in 0..units.len() * 2 {
        let view = board.view();
        let Some(id) = next_attack(&view, units, target, value) else {
            break;
        };
        let Some(unit) = own(&view, id) else {
            break;
        };
        let Some(city) = view
            .known_cities()
            .into_iter()
            .find(|city| city.id == target)
        else {
            break;
        };
        let Some(direction) = direction(&view, (unit.x, unit.y), (city.x, city.y)) else {
            break;
        };
        if !board.apply(Command::MoveByDirection(id, direction)) {
            break;
        }
        attacks += 1;
    }
    occupy(board, units, target);
    attacks
}

/// Walks a unit that can take the city into it once it is seen empty.
fn occupy<B: Board>(board: &mut B, units: &[UnitId], target: CityId) {
    let view = board.view();
    let Some(city) = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target)
    else {
        return;
    };
    if city.owner == view.seat() || !city.in_sight || !city_defenders(&view, &city).is_empty() {
        return;
    }
    let grid = Grid::new(&view);
    let walker = units
        .iter()
        .filter_map(|&id| own(&view, id))
        .filter(|unit| can_take(unit.kind) && unit.moves_left > 0)
        .find(|unit| grid.distance((unit.x, unit.y), (city.x, city.y)) == 1);
    if let Some(unit) = walker
        && let Some(direction) = direction(&view, (unit.x, unit.y), (city.x, city.y))
    {
        board.apply(Command::MoveByDirection(unit.id, direction));
    }
}

/// Whether the siege waits a turn rather than assaulting now. It waits
/// when no attack passes E2, or when units are still on their way
/// (`arriving`) and those present fall short of the launch margin. Otherwise, within
/// `SIEGES_IMAGINED` a turn, imagined games compare attacking now with
/// waiting one turn (see "Planning ahead in campaigns"); without them it
/// attacks.
fn choose_to_wait(
    actor: &mut Actor<'_, '_>,
    memory: &Memory,
    note: &CampaignNote,
    (target, value): (CityId, f64),
    present: &[UnitId],
    arriving: bool,
    sieges: &mut usize,
) -> bool {
    let view = actor.view();
    if next_attack(&view, present, target, value).is_none() {
        return true;
    }
    let Some(city) = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target)
    else {
        return true;
    };
    let units = view.units();
    let here: Vec<Attacker<'_>> = units
        .iter()
        .filter(|unit| present.contains(&unit.id))
        .map(Attacker::Own)
        .collect();
    let defenders = defenders_of(
        &view,
        memory,
        &city,
        usize::from(note.rival),
        Some(Frozen::of(note)),
        true,
    );
    let k = kills(&view, &here, &defenders, &city);
    if arriving && k + 1e-9 < UNSEEN_MARGIN * defenders.len() as f64 {
        return true;
    }
    if *sieges >= SIEGES_IMAGINED {
        return false;
    }
    *sieges += 1;
    let Some((now, wait)) = imagine_siege(&view, note, target, present, value) else {
        return false;
    };
    actor.turn.trace(
        "campaign_siege_imagined",
        &format!(
            "plan {} attack now {now:.1} wait {wait:.1}, turn {}",
            note.plan,
            view.turn()
        ),
    );
    wait > now
}

/// The two options of "Planning ahead in campaigns", each the average over
/// `SIEGE_SAMPLES` imagined games of `city value captured + rival cost
/// destroyed − our cost lost`. `None` when the budget runs out first.
fn imagine_siege(
    view: &SeatView<'_>,
    note: &CampaignNote,
    target: CityId,
    present: &[UnitId],
    value: f64,
) -> Option<(f64, f64)> {
    let mut totals = [0.0, 0.0];
    for sample in 0..SIEGE_SAMPLES {
        for (option, wait) in [false, true].into_iter().enumerate() {
            let seed = u64::from(view.turn()) << 24 ^ u64::from(note.plan) << 8 ^ sample;
            let assumptions = Assumptions {
                seed,
                ..Assumptions::default()
            };
            let mut game = view.imagine(&assumptions)?;
            totals[option] += play_siege(&mut game, note, target, present, value, wait);
        }
    }
    let samples = SIEGE_SAMPLES as f64;
    Some((totals[0] / samples, totals[1] / samples))
}

/// Plays one option in an imagined game and scores it.
fn play_siege(
    game: &mut ImaginedGame,
    note: &CampaignNote,
    target: CityId,
    present: &[UnitId],
    value: f64,
    wait: bool,
) -> f64 {
    let grid = Grid::new(&game.view());
    let ours = |game: &ImaginedGame| -> Vec<(UnitId, f64)> {
        game.view()
            .units()
            .into_iter()
            .filter(|unit| present.contains(&unit.id))
            .map(|unit| (unit.id, f64::from(unit.kind.stats().cost)))
            .collect()
    };
    let theirs = |game: &ImaginedGame| -> Vec<(UnitId, f64)> {
        game.view()
            .seen_units()
            .into_iter()
            .filter(|unit| usize::from(note.rival) == unit.owner)
            .filter(|unit| grid.distance((unit.x, unit.y), note.target) <= 2)
            .map(|unit| (unit.id, f64::from(unit.kind.stats().cost)))
            .collect()
    };
    let (ours_before, theirs_before) = (ours(game), theirs(game));
    bombard(game, present, target);
    if !wait {
        assault(game, present, target, value);
    }
    replies(game, note.rival);
    if wait && game.advance_turn() {
        bombard(game, present, target);
        assault(game, present, target, value);
        replies(game, note.rival);
    }
    let captured = game
        .view()
        .known_cities()
        .iter()
        .any(|city| city.id == target && city.owner == game.view().seat());
    let (ours_after, theirs_after) = (ours(game), theirs(game));
    let lost = |before: &[(UnitId, f64)], after: &[(UnitId, f64)]| -> f64 {
        before
            .iter()
            .filter(|(id, _)| !after.iter().any(|(kept, _)| kept == id))
            .map(|(_, cost)| cost)
            .sum()
    };
    (if captured { value } else { 0.0 }) + lost(&theirs_before, &theirs_after)
        - lost(&ours_before, &ours_after)
}

/// The rival's replies in an imagined game (rivals there are inert): each of
/// its land units beside our units attacks the neighbouring tile it has the
/// best odds against.
fn replies(game: &mut ImaginedGame, rival: u8) {
    let rival = usize::from(rival);
    let attackers: Vec<SeenUnit> = game
        .view()
        .seen_units()
        .into_iter()
        .filter(|unit| unit.owner == rival && is_attacker(unit.kind))
        .collect();
    for attacker in attackers {
        let view = game.view();
        let grid = Grid::new(&view);
        let ours = view.units();
        let best = grid
            .ring((attacker.x, attacker.y), 1)
            .into_iter()
            .filter_map(|tile| {
                let odds = ours
                    .iter()
                    .filter(|unit| (unit.x, unit.y) == tile)
                    .filter_map(|unit| view.combat_odds(attacker.id, unit.id))
                    .map(|odds| odds.attacker_wins)
                    .fold(None, |worst: Option<f64>, p| {
                        Some(worst.map_or(p, |worst| worst.min(p)))
                    })?;
                Some((tile, odds))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        let Some((tile, _)) = best else {
            continue;
        };
        let Some(direction) = direction(&view, (attacker.x, attacker.y), tile) else {
            continue;
        };
        game.apply_as(rival, Command::MoveByDirection(attacker.id, direction));
    }
}

/// E18 outside a siege: a bombard unit standing in one of our cities fires
/// at a seen enemy unit in reach when the expected damage is worth
/// something (in a city it is not left exposed). Aircraft do the same from
/// their bases.
pub(crate) fn bombard_outside(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let view = actor.view();
    let grid = Grid::new(&view);
    let cities: BTreeSet<(i32, i32)> = view.cities().iter().map(|city| (city.x, city.y)).collect();
    let enemies: Vec<SeenUnit> = view
        .seen_units()
        .into_iter()
        .filter(|unit| at_war_with(&view, unit.owner))
        .collect();
    if enemies.is_empty() {
        return;
    }
    let shooters: Vec<OwnUnit> = view
        .units()
        .into_iter()
        .filter(|unit| unit.moves_left > 0)
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_none_or(|job| job.role != Role::Campaign)
        })
        .filter(|unit| {
            unit.kind.is_fixed_wing_aircraft()
                || (may_bombard(unit.kind) && cities.contains(&(unit.x, unit.y)))
        })
        .collect();
    let mut shots = Vec::new();
    for shooter in shooters {
        let reach = if shooter.kind.is_fixed_wing_aircraft() {
            HOLD_DISTANCE
        } else {
            BOMBARD_REACH
        };
        let best = enemies
            .iter()
            .filter(|enemy| grid.distance((shooter.x, shooter.y), (enemy.x, enemy.y)) <= reach)
            .filter_map(|enemy| {
                let odds = view.bombard_odds(shooter.id, enemy.id)?;
                let stats = enemy.kind.stats();
                let value =
                    odds.expected_hp_removed * f64::from(stats.cost) / f64::from(stats.hp.max(1));
                (value > 0.0).then_some((value, enemy))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.id.cmp(&a.1.id)));
        if let Some((_, enemy)) = best {
            shots.push(Command::Bombard(shooter.id, enemy.x, enemy.y));
        }
    }
    for shot in shots {
        actor.apply(shot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attack_needs_positive_value_and_the_odds() {
        // Even odds against a unit worth as much: no gain, no attack.
        assert!(!should_attack(0.5, 10.0, 10.0, 0.4));
        // Good odds and value.
        assert!(should_attack(0.7, 10.0, 10.0, 0.6));
        // Good value but odds below the threshold.
        assert!(!should_attack(0.5, 40.0, 10.0, 0.6));
        // A siege accepts worse odds when the prize is worth it.
        assert!(should_attack(0.45, 40.0, 10.0, 0.4));
        assert!(!should_attack(0.45, 5.0, 10.0, 0.4));
    }

    #[test]
    fn a_units_value_follows_its_health_and_rank() {
        let kind = UnitKind::Swordsman;
        let stats = kind.stats();
        let full = value_self(kind, stats.hp);
        assert!((full - f64::from(stats.cost)).abs() < 1e-9);
        let hurt = value_self(kind, 1);
        assert!(hurt < full);
        // One hit point over the regular figure reads as a veteran rank.
        let veteran = value_self(kind, stats.hp + 1);
        assert!((veteran - f64::from(stats.cost) * (1.0 + VETERAN_BONUS)).abs() < 1e-9);
    }

    #[test]
    fn a_strike_force_is_attackers() {
        for kind in [UnitKind::Archer, UnitKind::Swordsman, UnitKind::Knight] {
            assert!(is_strike_kind(kind), "{kind:?}");
        }
        for kind in [
            UnitKind::Spearman,
            UnitKind::Pikeman,
            UnitKind::Worker,
            UnitKind::Catapult,
        ] {
            assert!(!is_strike_kind(kind), "{kind:?}");
        }
    }

    #[test]
    fn directions_follow_the_games_eight_way_order() {
        // Each direction's step on the doubled grid, from an even and an odd
        // row, as `geometry::offset` names the neighbours.
        use super::super::geometry::offset;
        for from in [(5, 6), (5, 7)] {
            let steps = [
                (offset(from, -1, -1), 0),
                (offset(from, 0, -1), 1),
                (offset(from, 1, -1), 2),
                (offset(from, 1, 0), 3),
                (offset(from, 1, 1), 4),
                (offset(from, 0, 1), 5),
                (offset(from, -1, 1), 6),
                (offset(from, -1, 0), 7),
            ];
            for (to, expected) in steps {
                let doubled = |(x, y): (i32, i32)| 2 * x + y.rem_euclid(2);
                let step = (doubled(to) - doubled(from), to.1 - from.1);
                assert_eq!(DIRECTIONS.iter().position(|&d| d == step), Some(expected));
            }
        }
    }
}
