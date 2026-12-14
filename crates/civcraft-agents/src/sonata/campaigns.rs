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
//! - **Phases.** Muster at our city nearest the target (wave 7A: every
//!   unit gathers there), march to the tile beside the target as one
//!   stack, then
//!   siege: bombard first (E18), then assault while E2 allows, or wait a turn
//!   when an imagined comparison says waiting is worth more
//!   (`SIEGE_IMAGINING`).
//! - **End (E6).** Captured; aborted for losses or for odds that fell below
//!   the defenders; ended at the expiry turn; or ended by peace or the target
//!   changing hands. The units go back to the reserve, which walks them to
//!   the nearest city.
//!
//! [`opportunity`] is what the war decision (E13) reads.

use super::Actor;
use super::audit;
use super::constants::{AMPHIBIOUS_HOLD_SHARE, FLEET_ABORT_RISK, MIN_ASSUMED_DEFENDERS};
use super::constants::{
    ASSAULT_CAPTURE_ODDS, ASSAULT_FLOOR_ODDS, ATTACK_MIN_ODDS, BAR_TURNS, BOMBARD_MIN_CITY_SIZE,
    CITY_SIZE_PERCENT, CITY_UNIT_SHOT_SHARE, COMMITTED_FLOOR_ODDS, DECLARE_AT, DEMAND_STAGES,
    ETA_SCALE, EXPIRY_SLACK, FAR_HOLD_FACTOR, FORTIFY_PERCENT, GARRISON_PER_SIZE, HOLD_DISTANCE,
    K_RESOURCE, K_SIZE, LONE_MEMBER_ABORTS, LOSING_WEIGHT, MARCH_GATHER_RADIUS, MAX_CAMPAIGNS,
    MAX_SIEGE_BUILD, MUSTER_MAX_BUILD, OPP_WEIGHT, RIVER_PERCENT, SIEGE_MIN_ODDS, SIEGE_SAMPLES,
    SIEGE_WALL_ROUNDS, SIEGES_IMAGINED, STRENGTH_DECAY, STRIKE_DESIRE_MARGIN, STRIKE_GOLD_SHARE,
    STRIKE_MAX_BUILD, STRIKE_MIN_SHIELDS, STRIKE_SPARE_KILLS, TARGET_TRIES, TOWN_MAX_SIZE,
    TRUST_EMPTY_ETA, UNSEEN_MARGIN, VETERAN_BONUS, WALLS_BOMBARD_DEFENCE, WALLS_PERCENT,
    WAR_MIN_SCORE, WAR_RATIO,
};
use super::economy::{spare_gold, unit_gold, unit_gold_with};
use super::geometry::{Grid, fat_cross};
use super::heal;
use super::memory::{
    CampaignNote, Goal, MAX_SEEN_CITIES, Memory, PlanKind, Posture, Role, Status, StrikeNote,
};
use super::naval;
use super::odds::{self, Assault, Fight, expected_capped_hits, p_win_softened, softened_hp};
use super::rivals;
use super::war;
use civcraft_sim::agent_api::{
    Assumptions, CityId, Command, ImaginedGame, OwnCity, OwnUnit, Pact, Production, SeatView,
    SeenCity, SeenUnit, UnitId, UnitKind,
};
use std::collections::{BTreeMap, BTreeSet};

/// A campaign's phases, kept in its plan's `phase`.
pub(crate) const MUSTER: u8 = 0;
pub(crate) const MARCH: u8 = 1;
pub(crate) const SIEGE: u8 = 2;
/// Wave 10 (E20): an amphibious campaign's force boards and sails, between
/// its muster in the port and its march from the landing.
pub(crate) const SAIL: u8 = 3;

fn phase_name(phase: u8) -> &'static str {
    match phase {
        MUSTER => "muster",
        MARCH => "march",
        SAIL => "sail",
        _ => "siege",
    }
}

// --- Unit classes ---

/// A land unit that fights: it has attack and can hold a city.
pub(crate) fn is_attacker(kind: UnitKind) -> bool {
    land_military(kind) && kind.stats().attack > 0
}

/// A land unit that can take a city (Civ III: a land unit with attack;
/// zero-attack bombard units cannot), as the game's rules say.
pub(crate) fn can_take(kind: UnitKind) -> bool {
    is_attacker(kind) && kind.stats().can_take_city
}

pub(crate) fn land_military(kind: UnitKind) -> bool {
    kind.is_military() && !kind.is_naval() && !kind.is_fixed_wing_aircraft()
}

/// A siege unit (E18): a land unit that bombards and cannot take a city
/// (Catapult, Cannon, Artillery). Missiles and aircraft are left out (they
/// fly), and so are ships. It softens defenders before an assault and
/// needs an escort, having little or no defence of its own.
pub(crate) fn is_siege(kind: UnitKind) -> bool {
    let stats = kind.stats();
    kind.can_bombard()
        && !kind.is_naval()
        && kind.fuel_capacity() == 0
        && stats.attack == 0
        && !stats.can_take_city
}

/// A unit a campaign or strike force is made of: an attacker or a siege
/// unit.
fn is_force(kind: UnitKind) -> bool {
    is_attacker(kind) || is_siege(kind)
}

/// E6's strength of one unit: attack × hp / max hp.
fn unit_strength(kind: UnitKind, hp: i32) -> f64 {
    let stats = kind.stats();
    f64::from(stats.attack) * f64::from(hp) / f64::from(stats.hp.max(hp).max(1))
}

fn own_strength(unit: &OwnUnit) -> f64 {
    unit_strength(unit.kind, unit.hp)
}

/// E6's strength of one living campaign unit at full health (wave 7A): its
/// attack, so that only units lost lower a campaign's strength.
fn full_strength(unit: &OwnUnit) -> f64 {
    f64::from(unit.kind.stats().attack)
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
pub(crate) struct Land {
    grid: Grid,
    width: i32,
    component: Vec<u32>,
}

impl Land {
    pub(crate) fn new(view: &SeatView<'_>) -> Self {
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

    pub(crate) fn component(&self, position: (i32, i32)) -> u32 {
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

pub(crate) fn at_war_with(view: &SeatView<'_>, rival: usize) -> bool {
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

/// The hit points an unseen defender of `rival` is taken to have above its
/// kind's (wave 6A): one veteran rank when any of the rival's land soldiers
/// in sight shows more hit points than its kind (veterans add hit points;
/// cities with Barracks build them so), else none.
fn veteran_rank(view: &SeatView<'_>, rival: usize) -> i32 {
    i32::from(view.seen_units().into_iter().any(|unit| {
        unit.owner == rival && land_military(unit.kind) && unit.hp > unit.kind.stats().hp
    }))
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
pub(crate) enum Defender {
    Seen(SeenUnit),
    /// A defender of this kind with these hit points.
    Assumed(UnitKind, i32),
}

impl Defender {
    fn kind(&self) -> UnitKind {
        match self {
            Self::Seen(unit) => unit.kind,
            Self::Assumed(kind, _) => *kind,
        }
    }

    fn hp(&self) -> i32 {
        match self {
            Self::Seen(unit) => unit.hp,
            Self::Assumed(_, hp) => *hp,
        }
    }
}

/// One attacker in E5's walk: our unit, or one a city could build.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Attacker<'u> {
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

/// Whether the city's Walls stand in front of a land bombard run: Walls in a
/// town take every shot until they fall (the game's
/// `city_bombard_fortification`), so no citizen or unit is hit meanwhile.
fn walls_take_shots(city: &SeenCity) -> bool {
    city.walls && city.size <= TOWN_MAX_SIZE
}

/// Whether a bombard run may fall on the city's units without risking the
/// prize: a city of one cannot lose a citizen to bombardment (the game's
/// `choose_city_bombard_target` and `reduce_city_population_from_bombard`
/// spare it), and from `BOMBARD_MIN_CITY_SIZE` up a lost citizen still
/// leaves a city to take (wave 6A).
fn spares_citizens(city: &SeenCity) -> bool {
    city.size == 1 || city.size >= BOMBARD_MIN_CITY_SIZE
}

/// The city's size bonus to its defenders (`CITY_SIZE_PERCENT`).
fn size_percent(size: i32) -> i32 {
    match size {
        ..=6 => CITY_SIZE_PERCENT[0],
        7..=12 => CITY_SIZE_PERCENT[1],
        _ => CITY_SIZE_PERCENT[2],
    }
}

/// A defender's power in `city` against a land attacker when the game
/// cannot forecast it: the unit's defence through the game's stages in
/// turn (`defense_power_with_bonus`): terrain, then the city's size bonus
/// plus its Walls while they stand (`walls`), then the river, then
/// fortification.
fn estimated_defence(view: &SeatView<'_>, kind: UnitKind, city: &SeenCity, walls: bool) -> f64 {
    let (terrain, river) = view.tile(city.x, city.y).map_or((0, 0), |known| {
        (
            known.terrain.defense_bonus(),
            if known.river { RIVER_PERCENT } else { 0 },
        )
    });
    let defend = size_percent(city.size) + if walls { WALLS_PERCENT } else { 0 };
    let stage = |power: f64, percent: i32| power * f64::from(100 + percent) / 100.0;
    let power = stage(f64::from(kind.stats().defense), terrain);
    stage(stage(stage(power, defend), river), FORTIFY_PERCENT)
}

/// The fight of `attacker` against `defender` in `city`, with the Walls
/// standing (`walls`) or fallen: the game's forecast for two units it
/// knows (which counts the Walls it shows; their fall takes their share of
/// the defend bonus off), else the unit stats ([`estimated_defence`]).
fn fight(
    view: &SeatView<'_>,
    attacker: Attacker<'_>,
    defender: &Defender,
    city: &SeenCity,
    walls: bool,
) -> Fight {
    if let (Attacker::Own(own), Defender::Seen(seen)) = (attacker, defender)
        && let Some(odds) = view.combat_odds(own.id, seen.id)
    {
        let mut defence = f64::from(odds.defense);
        if city.walls && !walls {
            let size = size_percent(city.size);
            defence *= f64::from(100 + size) / f64::from(100 + size + WALLS_PERCENT);
        }
        return Fight {
            attack: f64::from(odds.attack),
            defence,
            attacker_hp: odds.attacker_hp,
        };
    }
    Fight {
        attack: f64::from(attacker.kind().stats().attack),
        defence: estimated_defence(view, defender.kind(), city, walls && city.walls),
        attacker_hp: attacker.hp(),
    }
}

/// E1 for `attacker` against `defender` in `city`, the defender expected
/// to have lost `removed` hit points to bombardment first (E18), with the
/// Walls standing as the city shows them.
fn chance(
    view: &SeatView<'_>,
    attacker: Attacker<'_>,
    defender: &Defender,
    city: &SeenCity,
    removed: f64,
) -> f64 {
    let terms = fight(view, attacker, defender, city, city.walls);
    p_win_softened(
        terms.attack,
        terms.defence,
        terms.attacker_hp,
        defender.hp(),
        removed,
    )
}

/// What the siege units' bombardment is expected to do before an assault
/// (E18).
struct Softening {
    /// Hit points each defender is expected to lose, over all outcomes.
    removed: Vec<f64>,
    /// The chance the city's Walls have fallen (0 without Walls in front).
    walls_down: f64,
}

/// E18 in E5's walk: one bombard run by every siege unit among `attackers`
/// before the assault. While Walls stand in a town every run is aimed at
/// them, hitting with `bombard / (bombard + WALLS_BOMBARD_DEFENCE)` a
/// shot, one hit bringing them down; a run that finds them down falls on
/// the units with `CITY_UNIT_SHOT_SHARE` of its shots, shared evenly. Each
/// shot at a unit hits with the game's odds for our unit against a
/// defender in sight (`bombard_odds`' powers), else with `bombard /
/// (bombard + defence)`. A defender keeps its last hit point unless the
/// bombard is lethal. Shots at units of a city that could lose its last
/// citizens to them are not fired ([`spares_citizens`]).
fn bombardment(
    view: &SeatView<'_>,
    attackers: &[Attacker<'_>],
    defenders: &[Defender],
    city: &SeenCity,
) -> Softening {
    let mut removed = vec![0.0; defenders.len()];
    let front = walls_take_shots(city);
    let mut standing = if front { 1.0 } else { 0.0 };
    if defenders.is_empty() {
        return Softening {
            removed,
            walls_down: 0.0,
        };
    }
    let share = CITY_UNIT_SHOT_SHARE / defenders.len() as f64;
    let shots_of = |gun: &Attacker<'_>| {
        let stats = gun.kind().stats();
        let max = stats.hp.max(gun.hp()).max(1);
        (stats.rate_of_fire * gun.hp() / max).max(1)
    };
    // Wave 7A: the siege spends `SIEGE_WALL_ROUNDS - 1` rounds on the Walls
    // first (fallen Walls stay down; a defender's hit points come back), so
    // only the last round's shots that find them fallen soften the units.
    if front {
        for gun in attackers
            .iter()
            .filter(|attacker| is_siege(attacker.kind()))
        {
            let bombard = f64::from(gun.kind().stats().bombard);
            let hit = bombard / (bombard + WALLS_BOMBARD_DEFENCE);
            standing *= (1.0 - hit).powi(shots_of(gun) * (SIEGE_WALL_ROUNDS - 1).max(0));
        }
    }
    for gun in attackers
        .iter()
        .filter(|attacker| is_siege(attacker.kind()))
    {
        let kind = gun.kind();
        let stats = kind.stats();
        let shots = shots_of(gun);
        let bombard = f64::from(stats.bombard);
        let on_units = 1.0 - standing;
        if front {
            let hit = bombard / (bombard + WALLS_BOMBARD_DEFENCE);
            standing *= (1.0 - hit).powi(shots);
        }
        if !spares_citizens(city) || on_units <= 0.0 {
            continue;
        }
        for (index, defender) in defenders.iter().enumerate() {
            let lethal = kind.has_lethal_bombard_against(defender.kind());
            let forecast = match (gun, defender) {
                (Attacker::Own(own), Defender::Seen(seen)) => view
                    .bombard_odds(own.id, seen.id)
                    .map(|odds| (f64::from(odds.attack), f64::from(odds.defense), odds.shots)),
                _ => None,
            };
            let (attack, mut defence, shots) = forecast.unwrap_or_else(|| {
                (
                    bombard,
                    estimated_defence(view, defender.kind(), city, city.walls),
                    shots,
                )
            });
            if front && forecast.is_some() {
                // The forecast counts the Walls; this run comes after their fall.
                let size = size_percent(city.size);
                defence *= f64::from(100 + size) / f64::from(100 + size + WALLS_PERCENT);
            } else if front {
                defence = estimated_defence(view, defender.kind(), city, false);
            }
            let hit = if attack + defence > 0.0 {
                attack / (attack + defence)
            } else {
                0.0
            };
            let cap = if lethal {
                defender.hp()
            } else {
                defender.hp() - 1
            };
            removed[index] += on_units * share * expected_capped_hits(shots, hit, cap);
        }
    }
    for (index, defender) in defenders.iter().enumerate() {
        let lethal = attackers.iter().any(|gun| {
            is_siege(gun.kind()) && gun.kind().has_lethal_bombard_against(defender.kind())
        });
        let cap = if lethal {
            defender.hp()
        } else {
            defender.hp() - 1
        };
        removed[index] = removed[index].min(f64::from(cap.max(0)));
    }
    Softening {
        removed,
        walls_down: if front { 1.0 - standing } else { 0.0 },
    }
}

/// A running campaign's launch estimate (E6): how many defenders, and of
/// what kind, the city was assumed to hold.
#[derive(Clone, Copy)]
pub(crate) struct Frozen {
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
pub(crate) fn defenders_of(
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
            last_seen
                .max(1 + (city.size / GARRISON_PER_SIZE).max(0) as usize)
                .max(assumed_floor(view, memory, rival, city.id, city.size)),
            assumed_defender(view, memory, rival),
        ),
    };
    kind.map(|kind| {
        vec![Defender::Assumed(kind, kind.stats().hp + veteran_rank(view, rival)); count]
    })
    .unwrap_or_default()
}

/// The fewest defenders assumed in a city not in sight (wave 7A): from
/// size 2 up, the average number of defenders seen in the rival's other
/// cities (rounded down, at most `MIN_ASSUMED_DEFENDERS`), else one. In the
/// 12-seed games most cities first seen on arrival held two defenders, and
/// forces sized for one aborted there.
fn assumed_floor(
    view: &SeatView<'_>,
    memory: &Memory,
    rival: usize,
    city: CityId,
    size: i32,
) -> usize {
    if size < 2 {
        return 1;
    }
    let theirs: BTreeSet<CityId> = view
        .known_cities()
        .iter()
        .filter(|known| known.owner == rival && known.id != city)
        .map(|known| known.id)
        .collect();
    let counts: Vec<usize> = memory
        .campaigns
        .seen_defenders
        .iter()
        .filter(|(id, _)| theirs.contains(id))
        .map(|&(_, count)| usize::from(count))
        .collect();
    if counts.is_empty() {
        return 1;
    }
    (counts.iter().sum::<usize>() / counts.len()).clamp(1, MIN_ASSUMED_DEFENDERS)
}

/// The kind of the best defender (seen or assumed), for the campaign note:
/// what the city is taken to hold once it is out of sight.
fn assumed_kind(defenders: &[Defender]) -> Option<UnitKind> {
    defenders.first().map(Defender::kind)
}

/// The assault walk ([`odds::assault`]) for `attackers` against
/// `defenders` (best first), each defender softened by `removed` first,
/// with the Walls standing or fallen (`walls`). Attackers attack best
/// chance first; one whose chance against the first defender is below
/// `floor` (`ASSAULT_FLOOR_ODDS` to launch, `COMMITTED_FLOOR_ODDS` once
/// under way) is left out (a siege does not send it), and so is
/// a unit no stronger in attack than in defence (wave 7A: a Spearman
/// escorts the force but is not counted on for kills). Returns the walk and
/// the attackers' indices in the order it took them.
fn walk(
    view: &SeatView<'_>,
    attackers: &[Attacker<'_>],
    defenders: &[Defender],
    city: &SeenCity,
    removed: &[f64],
    walls: bool,
    floor: f64,
) -> (Assault, Vec<usize>) {
    let terms: Vec<Vec<Fight>> = attackers
        .iter()
        .map(|&attacker| {
            defenders
                .iter()
                .map(|defender| fight(view, attacker, defender, city, walls))
                .collect()
        })
        .collect();
    let start: Vec<Vec<f64>> = defenders
        .iter()
        .zip(removed)
        .map(|(defender, &removed)| softened_hp(defender.hp(), removed))
        .collect();
    let first = |index: usize| {
        let Some(terms) = terms[index].first() else {
            return 0.0;
        };
        p_win_softened(
            terms.attack,
            terms.defence,
            terms.attacker_hp,
            defenders[0].hp(),
            removed.first().copied().unwrap_or(0.0),
        )
    };
    let mut order: Vec<(usize, f64)> = (0..attackers.len())
        .filter(|&index| is_strike_kind(attackers[index].kind()))
        .map(|index| (index, first(index)))
        .filter(|&(_, p)| p >= floor)
        .collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let order: Vec<usize> = order.into_iter().map(|(index, _)| index).collect();
    let result = odds::assault(&order, &start, |a, d| terms[a][d]);
    (result, order)
}

/// E5's `K` for the attackers against the defenders, best first, after
/// the siege units among them have bombarded once (E18: bombard first,
/// then assault), by the assault walk with damage carried over (wave 6A).
/// With Walls in front, the walk is weighed between the Walls fallen (the
/// bombardment's hit points then land) and standing.
pub(crate) fn kills(
    view: &SeatView<'_>,
    attackers: &[Attacker<'_>],
    defenders: &[Defender],
    city: &SeenCity,
    floor: f64,
) -> f64 {
    forecast(view, attackers, defenders, city, floor).kills
}

/// The assault walk after one bombardment, as [`kills`] weighs it.
fn forecast(
    view: &SeatView<'_>,
    attackers: &[Attacker<'_>],
    defenders: &[Defender],
    city: &SeenCity,
    floor: f64,
) -> Assault {
    let softening = bombardment(view, attackers, defenders, city);
    let down = softening.walls_down;
    if down <= 0.0 {
        return walk(
            view,
            attackers,
            defenders,
            city,
            &softening.removed,
            city.walls,
            floor,
        )
        .0;
    }
    let after: Vec<f64> = softening
        .removed
        .iter()
        .map(|&removed| removed / down)
        .collect();
    let fallen = walk(view, attackers, defenders, city, &after, false, floor).0;
    if down >= 1.0 {
        return fallen;
    }
    let none = vec![0.0; defenders.len()];
    let standing = walk(view, attackers, defenders, city, &none, true, floor).0;
    let mix = |a: f64, b: f64| down * a + (1.0 - down) * b;
    Assault {
        kills: mix(fallen.kills, standing.kills),
        capture: mix(fallen.capture, standing.capture),
        killed: fallen
            .killed
            .iter()
            .zip(&standing.killed)
            .map(|(&a, &b)| mix(a, b))
            .collect(),
        // The order may differ between the two walks: the attackers'
        // losses are not mixed.
        lost: Vec::new(),
    }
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
pub(crate) struct Target {
    pub(crate) city: SeenCity,
    pub(crate) value: f64,
    pub(crate) score: f64,
    pub(crate) eta: i32,
    pub(crate) staging: (i32, i32),
    pub(crate) assault: (i32, i32),
    pub(crate) defenders: usize,
    pub(crate) kills: f64,
    pub(crate) launchable: bool,
    /// Wave 10: how an amphibious target is reached (E20); `None` by land.
    pub(crate) sea: Option<naval::SeaPlan>,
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
pub(crate) fn eta(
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
            let kills = kills(view, &attackers, &defenders, &city, ASSAULT_FLOOR_ODDS);
            let needed = memory.profile.campaign.launch_margin * defenders.len() as f64;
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
                sea: None,
            })
        })
        .collect()
}

/// Our land attackers and siege units free for a campaign: in the reserve
/// and not healing. Units in a running campaign also count when
/// `campaigns` is set (E13's opportunity looks at every attacker not
/// holding a city).
///
/// Wave 7B: less the home guard (`defense::home_guard`): for each city short
/// of the defenders E7 keeps there, that many of these units nearest it
/// stay home.
fn free_force<'u>(memory: &Memory, units: &'u [OwnUnit], campaigns: bool) -> Vec<&'u OwnUnit> {
    let free: Vec<&OwnUnit> = units
        .iter()
        .filter(|unit| is_force(unit.kind))
        .filter(|unit| {
            memory.assignment(unit.id).is_some_and(|job| {
                job.status != Status::Healing
                    && (job.role == Role::Reserve || (campaigns && job.role == Role::Campaign))
            })
        })
        .collect();
    let held = super::defense::guarded_units(&memory.home_guard, &free);
    free.into_iter()
        .filter(|unit| !held.contains(&unit.id))
        .collect()
}

/// E13's `opportunity_r` against rival `rival` (its seat):
/// `(best target score against r (E5) / WAR_MIN_SCORE) · min(M_r / WAR_RATIO, 2)`,
/// 0 when no city of r is a worthwhile target (none our land reaches that
/// the attackers not holding a city could take).
// Read by the E13 war decision (diplomacy), which lands separately.
pub(crate) fn opportunity(view: &SeatView<'_>, memory: &Memory, rival: usize) -> f64 {
    let units = view.units();
    let force = free_force(memory, &units, true);
    if force.is_empty() {
        return 0.0;
    }
    let land = Land::new(view);
    let by_land = appraise(view, memory, &land, rival, &force, &BTreeSet::new());
    // Wave 10: amphibious targets the fleet at hand could launch on count
    // too (E20).
    let etas: BTreeMap<CityId, i32> = by_land
        .iter()
        .map(|target| (target.city.id, target.eta))
        .collect();
    let by_sea = naval::appraise(view, memory, &land, rival, &force, &BTreeSet::new(), &etas);
    let best = by_land
        .into_iter()
        .chain(by_sea)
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
            &format!("plan {} no units left, survivors 0, turn {turn}", note.plan),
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
                // Wave 11: the members alive as it closes (the harness's
                // orderly-end check).
                let survivors = audit::survivors(&actor.view(), memory, note.plan);
                end_campaign(memory, note.plan, turn);
                actor.turn.trace(
                    kind,
                    &format!(
                        "plan {} {detail}, survivors {survivors}, turn {turn}",
                        note.plan
                    ),
                );
            }
        }
    }
    if memory.posture == Posture::Recover {
        memory.campaigns.demand = None;
        memory.siege.demand = 0;
        naval::demand(memory, None);
        memory.strike = None;
        memory.siege.strike = 0;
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
/// the nearest city (E6's fall-back). Wave 10: an amphibious campaign's
/// fleet first brings home the units that need it (`naval::review`).
fn end_campaign(memory: &mut Memory, plan: u16, turn: u32) {
    let units = memory.plan(plan).map(|plan| plan.units.clone());
    memory.close_plan(plan);
    for &unit in units.iter().flatten() {
        memory.assign(unit, Role::Reserve, 0);
    }
    naval::campaign_ended(memory, plan, &units.unwrap_or_default(), turn);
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
    // Wave 7A: units lost count, hit points do not: a wounded member heals
    // (E19) and rejoins, and bombarded stacks used to abort on their way
    // with every unit alive.
    let strength: f64 = members.iter().map(|unit| full_strength(unit)).sum();
    if committed > 0.0
        && committed - strength > memory.profile.campaign.abort_loss_share * committed
    {
        return Outcome::End(
            "campaign_aborted",
            format!("losses: strength {strength:.2} of {committed:.2}"),
        );
    }
    // Wave 11: a force worn down to one member goes home unless it is at
    // its siege (`LONE_MEMBER_ABORTS`).
    if LONE_MEMBER_ABORTS
        && members.len() == 1
        && plan.units.len() == 1
        && committed - strength > 1e-9
        && plan.phase != SIEGE
    {
        return Outcome::End("campaign_aborted", "losses: one member left".into());
    }
    let defenders = defenders_of(view, memory, &city, rival, Some(Frozen::of(note)), true);
    let attackers: Vec<Attacker<'_>> = present.iter().map(|&unit| Attacker::Own(unit)).collect();
    let k = kills(view, &attackers, &defenders, &city, COMMITTED_FLOOR_ODDS);
    // Out of sight the K check waits for the city to be seen (wave 6A):
    // the stats estimate of a defender last seen through the game's
    // forecast is not the estimate that launched the campaign, and the
    // force's own shrinking is the losses check's to judge.
    // Wave 7A: a force short of the defenders it sees holds and is
    // reinforced (`reinforce`); it aborts only below `CAMPAIGN_HOLD_SHARE`
    // of them.
    if city.in_sight && k + 1e-9 < memory.profile.campaign.hold_share * defenders.len() as f64 {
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
    // Wave 10 (E20): an amphibious campaign at sea turns back when the
    // target in sight holds more than its force can take (no reinforcement
    // can join it there), or when the seen enemy warships in reach of the
    // fleet would likely sink a ship; it sails once all are in the port and
    // marches from the landing.
    if let Some(voyage) = memory.naval.voyage(note.plan) {
        if plan.phase == SAIL && voyage.stage == naval::OUTBOUND {
            if city.in_sight && k + 1e-9 < AMPHIBIOUS_HOLD_SHARE * defenders.len() as f64 {
                return Outcome::End(
                    "campaign_aborted",
                    format!(
                        "odds at sea: K {k:.2} of {} units against {} seen defenders, size {}",
                        present.len(),
                        defenders.len(),
                        city.size
                    ),
                );
            }
            if let Some(risk) = naval::fleet_risk(view, voyage)
                && risk > FLEET_ABORT_RISK
            {
                return Outcome::End("campaign_aborted", format!("fleet: risk {risk:.2}"));
            }
        }
        let phase = match plan.phase {
            MUSTER if naval::ready_to_sail(view, voyage, &present) => SAIL,
            SAIL if voyage.stage == naval::LANDED => {
                if present
                    .iter()
                    .any(|unit| grid.distance((unit.x, unit.y), target_tile) <= 1)
                {
                    SIEGE
                } else {
                    MARCH
                }
            }
            MUSTER | SAIL => plan.phase,
            MARCH
                if present
                    .iter()
                    .any(|unit| grid.distance((unit.x, unit.y), target_tile) <= 1) =>
            {
                SIEGE
            }
            phase => phase,
        };
        return Outcome::Running(phase);
    }
    let phase = match plan.phase {
        MUSTER => {
            // Wave 7A: gathered means at the staging city (or within
            // `MARCH_GATHER_RADIUS` of it), not merely nearer the target:
            // units that waited alone in the field were picked off.
            let gathered = present
                .iter()
                .all(|unit| grid.distance((unit.x, unit.y), note.staging) <= MARCH_GATHER_RADIUS);
            if gathered || view.turn() >= note.launched + memory.profile.campaign.muster_wait {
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
    reinforce(actor, memory);
    let view = actor.view();
    let wars: Vec<usize> = view
        .relations()
        .iter()
        .filter(|relation| relation.pact == Pact::War)
        .map(|relation| relation.rival)
        .collect();
    if wars.is_empty() {
        memory.campaigns.demand = None;
        memory.siege.demand = 0;
        naval::demand(memory, None);
        prepare(actor, memory);
        return;
    }
    memory.strike = None;
    memory.siege.strike = 0;
    if memory.campaigns.notes.len() >= MAX_CAMPAIGNS {
        return;
    }
    let units = view.units();
    let force = free_force(memory, &units, false);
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
    // Wave 10 (E20): rival cities our land does not reach, or reaches far
    // slower than the sea, as amphibious targets.
    let etas: BTreeMap<CityId, i32> = targets
        .iter()
        .map(|(_, target)| (target.city.id, target.eta))
        .collect();
    for &rival in &wars {
        let by_sea = naval::appraise(&view, memory, &land, rival, &force, &taken, &etas);
        targets.extend(by_sea.into_iter().map(|target| (rival, target)));
    }
    targets.sort_by(|a, b| {
        b.1.score
            .total_cmp(&a.1.score)
            .then(a.1.city.id.cmp(&b.1.city.id))
    });
    // Wave 10 (E20): an amphibious target's force is what its fleet
    // carries; one whose fleet cannot carry enough after all is passed over.
    let picked = targets
        .iter()
        .filter(|(_, target)| target.launchable)
        .find_map(|(rival, target)| {
            choose(&view, memory, &units, &force, &land, *rival, target)
                .map(|chosen| (*rival, target.clone(), chosen))
        });
    let Some((rival, target, chosen)) = picked else {
        // Wave 7A: the best target whose needs the cities can meet, not
        // only the best target (whose needs, past the build cap, left the
        // cities building nothing for any campaign).
        let wanted = targets.iter().find_map(|(rival, target)| {
            let units = demand(&view, memory, &force, *rival, target);
            match &target.sea {
                None => units.map(|wanted| (wanted, *rival, target)),
                // Wave 10: an amphibious target may want ships rather than
                // soldiers.
                Some(sea) => {
                    let (fresh, guns) = units.map_or((0, 0), |(_, fresh, guns)| (fresh, guns));
                    let ships = naval::ships_short(sea, fresh, guns);
                    (units.is_some() || ships).then_some((
                        (target.city.id, fresh, guns),
                        *rival,
                        target,
                    ))
                }
            }
        });
        memory.campaigns.demand = wanted
            .filter(|((_, attackers, guns), ..)| attackers + guns > 0)
            .map(|((city, attackers, _), ..)| (city, attackers));
        memory.siege.demand = wanted.map_or(0, |((_, _, guns), ..)| guns);
        naval::demand(
            memory,
            wanted.and_then(|((_, fresh, guns), _, target)| {
                target.sea.as_ref().map(|sea| (sea, fresh, guns))
            }),
        );
        if let Some(((_, wanted, guns), rival, target)) = wanted {
            actor.turn.trace(
                "campaign_demand",
                &format!(
                    "target {} of {rival}: K {:.2} of {} attackers against {} defenders, {wanted} more attackers, {guns} siege{}, turn {}",
                    target.city.id.get(),
                    target.kills,
                    force.len(),
                    target.defenders,
                    if target.sea.is_some() {
                        format!(
                            ", by sea: {} transports {} escorts",
                            memory.naval.transports, memory.naval.escorts
                        )
                    } else {
                        String::new()
                    },
                    view.turn()
                ),
            );
        }
        return;
    };
    let tile = (target.city.x, target.city.y);
    let Chosen {
        units: chosen,
        siege,
        defenders,
    } = chosen;
    let expiry = turn + 2 * target.eta.max(1) as u32 + EXPIRY_SLACK;
    let committed: f64 = chosen.iter().map(|unit| full_strength(unit)).sum();
    let chosen_ids: Vec<UnitId> = chosen.iter().map(|unit| unit.id).collect();
    let attackers: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
    let k = kills(
        &view,
        &attackers,
        &defenders,
        &target.city,
        ASSAULT_FLOOR_ODDS,
    );
    let Some(plan) = memory.open_plan(PlanKind::Campaign, Goal::City(target.city.id), expiry)
    else {
        return;
    };
    for &unit in &chosen_ids {
        memory.assign(unit, Role::Campaign, plan);
    }
    // A force already gathered marches at once (by land).
    let grid = Grid::new(&view);
    let gathered = chosen
        .iter()
        .all(|unit| grid.distance((unit.x, unit.y), target.staging) <= MARCH_GATHER_RADIUS);
    if gathered
        && target.sea.is_none()
        && let Some(open) = memory.plan_mut(plan)
    {
        open.phase = MARCH;
    }
    if let Some(sea) = &target.sea {
        naval::embark(memory, plan, sea, turn);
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
    memory.siege.demand = 0;
    naval::demand(memory, None);
    // Record launches whose chosen force falls short of the built-in
    // margin. The baseline might have built or assigned different units.
    if memory.profile.campaign.launch_margin < UNSEEN_MARGIN
        && k + 1e-9 < UNSEEN_MARGIN * target.defenders as f64
    {
        actor.turn.trace(
            "profile_launch",
            &format!("plan {plan} K {k:.2} defenders {}", target.defenders),
        );
    }
    // Join a launch to later unit snapshots and military.bombard events.
    let mut siege_ids = String::new();
    for gun in chosen.iter().filter(|unit| is_siege(unit.kind)) {
        siege_ids.push_str(if siege_ids.is_empty() {
            " siege_ids "
        } else {
            ","
        });
        siege_ids.push_str(&gun.id.get().to_string());
    }
    actor.turn.trace(
        "campaign_launched",
        &format!(
            "plan {plan} target {} of {rival} at ({}, {}) value {:.0} score {:.1} eta {} expiry {expiry} units {} bombard {}{siege_ids} K {k:.2} defenders {} {} {} size {} turn {turn} kinds {}{}",
            target.city.id.get(),
            tile.0,
            tile.1,
            target.value,
            target.score,
            target.eta,
            chosen_ids.len() - siege,
            siege,
            target.defenders,
            if target.city.in_sight { "seen" } else { "assumed" },
            defenders.first().map_or("no", |defender| defender.kind().name()),
            target.city.size,
            kinds_of(&chosen),
            target.sea.as_ref().map_or(String::new(), |sea| format!(
                " by sea from ({}, {}) landing ({}, {}) transports {} escorts {} voyage {} risk {:.2}",
                sea.port.0,
                sea.port.1,
                sea.landing.0,
                sea.landing.1,
                sea.transports.len(),
                sea.escorts.len(),
                sea.voyage,
                sea.risk
            )),
        ),
    );
}

/// The force chosen for a launch.
struct Chosen<'u> {
    units: Vec<&'u OwnUnit>,
    /// Siege units among them.
    siege: usize,
    /// The target's defenders, best first.
    defenders: Vec<Defender>,
}

/// The force to launch on `target`: every siege unit in the reserve when
/// the city can be bombarded (E18: they bombard first), then the attackers
/// best against the defenders until K clears the margin with one kill to
/// spare, and an escort for the siege units. An attacker below
/// `ASSAULT_FLOOR_ODDS` against the first defender adds nothing and stays
/// home (wave 6A: it holds a city as well as anything). Wave 10: for an
/// amphibious target, only units on the port's land, and at most what its
/// fleet carries (`naval::fit`); `None` when that is not enough.
fn choose<'u>(
    view: &SeatView<'_>,
    memory: &Memory,
    units: &'u [OwnUnit],
    force: &[&'u OwnUnit],
    land: &Land,
    rival: usize,
    target: &Target,
) -> Option<Chosen<'u>> {
    let force: Vec<&OwnUnit> = match &target.sea {
        Some(sea) => {
            let home = land.component(sea.port);
            force
                .iter()
                .copied()
                .filter(|unit| land.component((unit.x, unit.y)) == home)
                .collect()
        }
        None => force.to_vec(),
    };
    let trust_empty = target.eta <= TRUST_EMPTY_ETA;
    let defenders = defenders_of(view, memory, &target.city, rival, None, trust_empty);
    let bombardable = walls_take_shots(&target.city) || spares_citizens(&target.city);
    let mut chosen: Vec<&OwnUnit> = force
        .iter()
        .copied()
        .filter(|unit| bombardable && is_siege(unit.kind))
        .collect();
    let siege = chosen.len();
    let softening = {
        let guns: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
        bombardment(view, &guns, &defenders, &target.city)
    };
    let removed = &softening.removed;
    // Wave 7A: only real attackers (stronger in attack than in defence)
    // are chosen for the kills; a defender may come along as an escort.
    let mut ranked: Vec<&OwnUnit> = force
        .iter()
        .copied()
        .filter(|unit| is_strike_kind(unit.kind))
        .collect();
    let first = defenders.first().cloned();
    // With siege units to bring the Walls down, an attacker is judged
    // against the defender behind fallen Walls, softened by the shots
    // that land once they fall.
    let walls_fall = siege > 0 && walls_take_shots(&target.city);
    let of = |unit: &OwnUnit| {
        first.as_ref().map_or(1.0, |defender| {
            let removed = removed.first().copied().unwrap_or(0.0);
            if walls_fall {
                let terms = fight(view, Attacker::Own(unit), defender, &target.city, false);
                let down = softening.walls_down.max(f64::EPSILON);
                p_win_softened(
                    terms.attack,
                    terms.defence,
                    terms.attacker_hp,
                    defender.hp(),
                    (removed / down).min(f64::from(defender.hp())),
                )
            } else {
                chance(view, Attacker::Own(unit), defender, &target.city, removed)
            }
        })
    };
    ranked.sort_by(|a, b| of(b).total_cmp(&of(a)).then(a.id.cmp(&b.id)));
    ranked.retain(|unit| of(unit) >= ASSAULT_FLOOR_ODDS);
    let wanted = memory.profile.campaign.launch_margin * defenders.len() as f64 + 1.0;
    for unit in ranked {
        chosen.push(unit);
        let attackers: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
        if kills(
            view,
            &attackers,
            &defenders,
            &target.city,
            ASSAULT_FLOOR_ODDS,
        ) >= wanted
            && chosen.iter().any(|unit| can_take(unit.kind))
        {
            break;
        }
    }
    if siege > 0
        && let Some(guard) = escort_from_reserve(memory, units, &chosen)
    {
        chosen.push(guard);
    }
    let Some(sea) = &target.sea else {
        return Some(Chosen {
            units: chosen,
            siege,
            defenders,
        });
    };
    let chosen = naval::fit(view, sea, chosen);
    let attackers: Vec<Attacker<'_>> = chosen.iter().map(|&unit| Attacker::Own(unit)).collect();
    let k = kills(
        view,
        &attackers,
        &defenders,
        &target.city,
        ASSAULT_FLOOR_ODDS,
    );
    let enough = k + 1e-9 >= memory.profile.campaign.launch_margin * defenders.len() as f64
        && chosen.iter().any(|unit| can_take(unit.kind));
    enough.then(|| Chosen {
        siege: chosen.iter().filter(|unit| is_siege(unit.kind)).count(),
        units: chosen,
        defenders,
    })
}

/// The units' kinds with their counts, for a trace: `Archer:3,Spearman:1`.
fn kinds_of(units: &[&OwnUnit]) -> String {
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for unit in units {
        let name = unit.kind.name();
        match counts.iter_mut().find(|(known, _)| *known == name) {
            Some((_, count)) => *count += 1,
            None => counts.push((name, 1)),
        }
    }
    counts
        .iter()
        .map(|(name, count)| format!("{}:{count}", name.replace(' ', "_")))
        .collect::<Vec<_>>()
        .join(",")
}

/// Whether a running campaign whose target is in sight falls short of the
/// defenders it sees (wave 7A): `K` of its members not healing below
/// `margin` times their number. `None` while the target is out of sight.
fn shortfall(view: &SeatView<'_>, memory: &Memory, note: &CampaignNote) -> Option<f64> {
    let plan = memory.plan(note.plan)?;
    let Goal::City(target) = plan.goal else {
        return None;
    };
    let city = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target && city.in_sight)?;
    let units = view.units();
    let present: Vec<Attacker<'_>> = units
        .iter()
        .filter(|unit| plan.units.contains(&unit.id))
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_none_or(|job| job.status != Status::Healing)
        })
        .map(Attacker::Own)
        .collect();
    let defenders = defenders_of(
        view,
        memory,
        &city,
        usize::from(note.rival),
        Some(Frozen::of(note)),
        true,
    );
    let k = kills(view, &present, &defenders, &city, COMMITTED_FLOOR_ODDS);
    Some(k - defenders.len() as f64)
}

/// Wave 7A: a running campaign that sees more defenders than its force can
/// take is sent the reserve's free attackers and siege units, the nearest
/// first, until its `K` reaches `UNSEEN_MARGIN` times the defenders it
/// sees; meanwhile it holds (see [`execute`]) rather than abort.
fn reinforce(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let view = actor.view();
    let units = view.units();
    let grid = Grid::new(&view);
    let mut traces = Vec::new();
    for note in memory.campaigns.notes.clone() {
        // Wave 10: no reinforcement walks to a force across the sea.
        if naval::is_amphibious(memory, note.plan) {
            continue;
        }
        let Some(short) = shortfall(&view, memory, &note) else {
            continue;
        };
        if short >= 0.0 {
            continue;
        }
        let Some(plan) = memory.plan(note.plan) else {
            continue;
        };
        let Goal::City(target) = plan.goal else {
            continue;
        };
        let Some(city) = view
            .known_cities()
            .into_iter()
            .find(|city| city.id == target)
        else {
            continue;
        };
        let defenders = defenders_of(
            &view,
            memory,
            &city,
            usize::from(note.rival),
            Some(Frozen::of(&note)),
            true,
        );
        let wanted = memory.profile.campaign.launch_margin * defenders.len() as f64;
        let mut members: Vec<&OwnUnit> = units
            .iter()
            .filter(|unit| plan.units.contains(&unit.id))
            .collect();
        let mut free: Vec<&OwnUnit> = free_force(memory, &units, false)
            .into_iter()
            .filter(|unit| is_strike_kind(unit.kind) || is_siege(unit.kind))
            .collect();
        free.sort_by_key(|unit| (grid.distance((unit.x, unit.y), note.target), unit.id));
        let mut sent = Vec::new();
        for unit in free {
            let attackers: Vec<Attacker<'_>> =
                members.iter().map(|&unit| Attacker::Own(unit)).collect();
            if kills(&view, &attackers, &defenders, &city, COMMITTED_FLOOR_ODDS) >= wanted {
                break;
            }
            members.push(unit);
            sent.push(unit.id);
        }
        if sent.is_empty() {
            continue;
        }
        for &id in &sent {
            memory.assign(id, Role::Campaign, note.plan);
        }
        traces.push(format!(
            "plan {} {} units against {} seen defenders, turn {}",
            note.plan,
            sent.len(),
            defenders.len(),
            view.turn()
        ));
    }
    for detail in traces {
        actor.turn.trace("campaign_reinforced", &detail);
    }
}

/// A defender from the reserve to guard a campaign's siege units (E18):
/// the best defence among free land soldiers not yet chosen, when it
/// defends better than every attacker chosen.
fn escort_from_reserve<'u>(
    memory: &Memory,
    units: &'u [OwnUnit],
    chosen: &[&OwnUnit],
) -> Option<&'u OwnUnit> {
    let best_chosen = chosen
        .iter()
        .filter(|unit| !is_siege(unit.kind))
        .map(|unit| unit.kind.stats().defense)
        .max()
        .unwrap_or(0);
    units
        .iter()
        .filter(|unit| land_military(unit.kind) && unit.kind.can_fortify())
        .filter(|unit| !chosen.iter().any(|other| other.id == unit.id))
        .filter(|unit| unit.kind.stats().defense > best_chosen)
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_some_and(|job| job.role == Role::Reserve && job.status != Status::Healing)
        })
        .max_by_key(|unit| {
            let stats = unit.kind.stats();
            (
                stats.defense,
                std::cmp::Reverse(stats.moves),
                std::cmp::Reverse(unit.id),
            )
        })
}

/// The cheapest units to build, attackers of `attacker` and siege units of
/// `siege` (at most `MAX_SIEGE_BUILD`), for `force` with them to reach
/// `needed` expected kills against `defenders` and hold a unit that can
/// take the city, at most `most` attackers. Cheapest by shield cost (wave 6A,
/// owner decision 2026-12-13), a siege unit charged `SIEGE_COST_SHARE` of
/// its shields since it survives to serve again; the more kills on a tie,
/// then the fewer units. `(0, 0)` when the force already does; `None` when
/// `most` attackers are not enough.
#[allow(clippy::too_many_arguments)]
fn to_build(
    siege_cost_share: f64,
    view: &SeatView<'_>,
    force: &[&OwnUnit],
    attacker: Option<UnitKind>,
    siege: Option<UnitKind>,
    defenders: &[Defender],
    city: &SeenCity,
    needed: f64,
    most: usize,
) -> Option<(usize, usize)> {
    let mut base: Vec<Attacker<'_>> = force.iter().map(|&unit| Attacker::Own(unit)).collect();
    base.retain(|unit| is_force(unit.kind()));
    let cost = |kind: Option<UnitKind>| kind.map_or(0.0, |kind| f64::from(kind.stats().cost));
    let guns_most = if siege.is_some() { MAX_SIEGE_BUILD } else { 0 };
    let fresh_most = if attacker.is_some() { most } else { 0 };
    // (shields, -kills, units, fresh, guns), the least first.
    let mut best: Option<(f64, f64, usize, usize, usize)> = None;
    for guns in 0..=guns_most {
        for fresh in 0..=fresh_most {
            let shields =
                fresh as f64 * cost(attacker) + guns as f64 * cost(siege) * siege_cost_share;
            if best.is_some_and(|best| shields > best.0 + 1e-9) {
                continue;
            }
            let mut attackers = base.clone();
            attackers.extend(
                attacker
                    .into_iter()
                    .flat_map(|kind| std::iter::repeat_n(Attacker::Fresh(kind), fresh)),
            );
            attackers.extend(
                siege
                    .into_iter()
                    .flat_map(|kind| std::iter::repeat_n(Attacker::Fresh(kind), guns)),
            );
            if !attackers.iter().any(|unit| can_take(unit.kind())) {
                continue;
            }
            let k = if defenders.is_empty() {
                needed
            } else {
                kills(view, &attackers, defenders, city, ASSAULT_FLOOR_ODDS)
            };
            if k + 1e-9 < needed {
                continue;
            }
            let entry = (shields, -k, fresh + guns, fresh, guns);
            let better = best.is_none_or(|old| {
                entry
                    .0
                    .total_cmp(&old.0)
                    .then(entry.1.total_cmp(&old.1))
                    .then(entry.2.cmp(&old.2))
                    .is_lt()
            });
            if better {
                best = Some(entry);
            }
            // More attackers of this split only cost more.
            break;
        }
    }
    best.map(|(_, _, _, fresh, guns)| (fresh, guns))
}

/// The attackers and siege units of our best buildable kinds the target
/// still needs for K to clear the launch margin, at most
/// `MUSTER_MAX_BUILD` attackers and `MAX_SIEGE_BUILD` siege units at a
/// time; `None` when `DEMAND_STAGES` such batches are not enough (wave 7A;
/// one batch before) or nothing can be built.
fn demand(
    view: &SeatView<'_>,
    memory: &Memory,
    force: &[&OwnUnit],
    rival: usize,
    target: &Target,
) -> Option<(CityId, u8, u8)> {
    let cities = view.cities();
    let attacker = empire_attacker(&cities);
    let siege = empire_siege(&cities);
    let trust_empty = target.eta <= TRUST_EMPTY_ETA;
    let defenders = defenders_of(view, memory, &target.city, rival, None, trust_empty);
    let needed = memory.profile.campaign.launch_margin * defenders.len() as f64;
    // Wave 7A: a target that needs more than the cap still gets the cap
    // built towards it, while `DEMAND_STAGES` caps reach it; the units
    // wait in the reserve until the force is enough.
    let (fresh, guns) = (1..=DEMAND_STAGES).find_map(|stage| {
        to_build(
            memory.profile.campaign.siege_cost_share,
            view,
            force,
            attacker,
            siege,
            &defenders,
            &target.city,
            needed,
            MUSTER_MAX_BUILD * stage,
        )
    })?;
    let fresh = fresh.min(MUSTER_MAX_BUILD);
    (fresh + guns > 0).then_some((target.city.id, fresh as u8, guns as u8))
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

/// The best siege unit the city can build: the most bombard per run, the
/// cheaper on a tie.
pub(crate) fn best_siege(city: &OwnCity) -> Option<UnitKind> {
    city.build_choices
        .iter()
        .filter_map(|choice| match *choice {
            Production::Unit(kind) if is_siege(kind) => Some(kind),
            _ => None,
        })
        .max_by_key(|kind| {
            let stats = kind.stats();
            (
                stats.bombard * stats.rate_of_fire,
                -stats.cost,
                std::cmp::Reverse(kind.index()),
            )
        })
}

/// The best siege unit any of our cities can build.
fn empire_siege(cities: &[OwnCity]) -> Option<UnitKind> {
    cities.iter().filter_map(best_siege).max_by_key(|kind| {
        let stats = kind.stats();
        (stats.bombard * stats.rate_of_fire, -stats.cost)
    })
}

/// Units of each kind under way in cities other than `city`: attackers
/// (stronger in attack than defence) and siege units.
fn under_way(cities: &[OwnCity], city: &OwnCity) -> (usize, usize) {
    let others = || cities.iter().filter(|other| other.id != city.id);
    let attackers = others()
        .filter(|other| matches!(other.production, Production::Unit(kind) if is_strike_kind(kind)))
        .count();
    let guns = others()
        .filter(|other| matches!(other.production, Production::Unit(kind) if is_siege(kind)))
        .count();
    (attackers, guns)
}

/// What a city builds for `attackers` attackers and `guns` siege units
/// wanted, given what is under way elsewhere: a siege unit while those are
/// short (they take longest to matter, bombarding before every assault),
/// else an attacker.
fn wanted_kind(
    cities: &[OwnCity],
    city: &OwnCity,
    attackers: usize,
    guns: usize,
) -> Option<UnitKind> {
    let (building, building_guns) = under_way(cities, city);
    if building_guns < guns
        && let Some(kind) = best_siege(city)
    {
        return Some(kind);
    }
    if building < attackers {
        return best_attacker(city);
    }
    None
}

/// What a city builds for the campaign demand, if it should: the demand is
/// not yet met by attackers and siege units under way elsewhere and
/// `spare_gold` (E9) has room for one more unit's upkeep beyond them.
pub(crate) fn wanted_attacker(
    memory: &Memory,
    cities: &[OwnCity],
    city: &OwnCity,
    spare_gold: i32,
) -> Option<UnitKind> {
    let (_, wanted) = memory.campaigns.demand?;
    let (building, building_guns) = under_way(cities, city);
    if spare_gold <= (building + building_guns) as i32 {
        return None;
    }
    wanted_kind(
        cities,
        city,
        usize::from(wanted),
        usize::from(memory.siege.demand),
    )
}

// --- The peacetime strike force (wave 4A) ---

/// An attacker a strike force is built of: stronger in attack than in
/// defence. Siege units ([`is_siege`]) join it beside these.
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
    /// Siege units to build beside the note's attackers.
    guns: usize,
    /// Units to build beyond the reserve's for the launch test.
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
    let planned = strike_plan(&actor.view(), memory);
    let plan = planned.map(|(note, _)| note);
    let guns = planned.map_or(0, |(_, guns)| guns);
    let before = (memory.strike, memory.siege.strike);
    memory.strike = plan;
    memory.siege.strike = guns;
    if (plan, guns) == before {
        return;
    }
    // A force that has just become ready calls a review, so E13 decides on
    // it without waiting for the next one.
    let ready = |(note, guns): (Option<StrikeNote>, u8)| {
        note.filter(|note| note.wanted == 0 && guns == 0 && !note.outmatched)
            .map(|note| (note.rival, note.target))
    };
    if ready((plan, guns)).is_some() && ready((plan, guns)) != ready(before) {
        memory.review_due = true;
    }
    let detail = plan.map_or_else(
        || "none".to_string(),
        |note| {
            format!(
                "target {} of {} staging ({}, {}) wanted {} siege {guns}{} afford {} turn {}",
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

/// The strike note and the siege units to build beside its attackers.
fn strike_plan(view: &SeatView<'_>, memory: &Memory) -> Option<(StrikeNote, u8)> {
    let cities = view.cities();
    if cities.len() < memory.profile.campaign.strike_min_cities {
        return None;
    }
    let seat = view.seat();
    let units = view.units();
    let force = free_force(memory, &units, false);
    let kind = empire_attacker(&cities);
    let siege = empire_siege(&cities);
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
            let needed =
                memory.profile.campaign.launch_margin * defenders.len() as f64 + STRIKE_SPARE_KILLS;
            let fresh = to_build(
                memory.profile.campaign.siege_cost_share,
                view,
                &force,
                kind,
                siege,
                &defenders,
                &target.city,
                needed,
                STRIKE_MAX_BUILD,
            );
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
                Some((extra, guns)) => {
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
                    let total = extra + guns;
                    let rank = if held { total.saturating_sub(1) } else { total };
                    let better = best
                        .as_ref()
                        .is_none_or(|old| (rank, -desire) < (old.needed, -old.desire));
                    if better {
                        best = Some(Strike {
                            note: note(extra, false),
                            guns,
                            needed: rank,
                            desire,
                        });
                    }
                }
                None => {
                    // Our best attacker below `SIEGE_MIN_ODDS` against the
                    // first defender, at a target worth a war otherwise.
                    let weak = defenders.first().is_some_and(|defender| {
                        let best_chance = kind
                            .map(Attacker::Fresh)
                            .into_iter()
                            .chain(force.iter().map(|&unit| Attacker::Own(unit)))
                            .map(|attacker| chance(view, attacker, defender, &target.city, 0.0))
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
                            guns: 0,
                            needed: 0,
                            desire,
                        });
                    }
                }
            }
        }
    }
    best.or(outmatched)
        .map(|strike| (strike.note, strike.guns.min(usize::from(u8::MAX)) as u8))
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
    if note.outmatched
        || (note.wanted == 0 && memory.siege.strike == 0)
        || note.afford == 0
        || shields < STRIKE_MIN_SHIELDS
    {
        return None;
    }
    let (attackers, guns) = under_way(cities, city);
    let cap =
        ((cities.len() as f64 * memory.profile.campaign.strike_city_share).floor() as usize).max(1);
    // The cities build what the treasury carries now; the rest waits for
    // the income to grow.
    let afford = usize::from(note.afford);
    let guns_wanted = usize::from(memory.siege.strike).min(afford);
    let wanted = usize::from(note.wanted).min(afford - guns_wanted);
    if attackers + guns >= wanted + guns_wanted || (capped && attackers + guns >= cap) {
        return None;
    }
    let kind = wanted_kind(cities, city, wanted, guns_wanted)?;
    let turns = ((kind.stats().cost - stored).max(0) + shields - 1) / shields;
    (turns <= memory.profile.campaign.strike_max_build_turns).then_some(kind)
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

pub(crate) fn own(view: &SeatView<'_>, id: UnitId) -> Option<OwnUnit> {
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
        let amphibious = naval::is_amphibious(memory, note.plan);
        for id in members {
            let Some(unit) = own(&actor.view(), id) else {
                continue;
            };
            // Wave 10: a unit aboard a ship stays with its fleet.
            if actor.view().transport_of(id).is_some() {
                active.push(id);
                continue;
            }
            // E19: a wounded unit heals before its job.
            if heal::tend(actor, memory, &unit) {
                continue;
            }
            active.push(id);
        }
        let note = refresh_assault(actor, memory, note);
        // Wave 10 (E20): the fleet of an amphibious campaign.
        if amphibious {
            match phase {
                MUSTER => naval::muster(actor, memory, note.plan),
                SAIL => {
                    naval::sail(actor, memory, &note);
                    continue;
                }
                _ => naval::wait_offshore(actor, memory, note.plan),
            }
        }
        match phase {
            MUSTER => {
                for &id in &active {
                    skirmish(actor, id);
                    let Some(unit) = own(&actor.view(), id) else {
                        continue;
                    };
                    // Wave 7A: every unit gathers in the staging city.
                    go(actor, memory, &unit, note.staging);
                }
            }
            MARCH => {
                // Wave 7A: the whole force marches as one stack behind its
                // best defender, at the pace of its slowest unit. Attackers
                // that walked ahead alone waited beside the target for the
                // siege units and were picked off there.
                let (_, others) = split_guns(&actor.view(), &active);
                let leader = march_leader(&actor.view(), &others);
                for &id in &others {
                    skirmish(actor, id);
                }
                let following: Vec<UnitId> = active
                    .iter()
                    .copied()
                    .filter(|&id| leader.as_ref().is_none_or(|leader| leader.id != id))
                    .collect();
                let leader = leader.and_then(|leader| own(&actor.view(), leader.id));
                // Wave 7A: a force short of the defenders it sees holds
                // where its leader stands while reinforcements come.
                let short =
                    shortfall(&actor.view(), memory, &note).is_some_and(|short| short < 0.0);
                let place = match (&leader, short) {
                    (Some(leader), true) => (leader.x, leader.y),
                    _ => note.assault,
                };
                march_together(actor, memory, leader.as_ref(), &following, place);
            }
            _ => siege(actor, memory, &note, target, &active, &mut sieges),
        }
    }
    // Wave 9: what the sieges took of the imagining budget, for the site
    // tie-breaks still to come this turn.
    memory.imagining.siege_turns = siege_cost(sieges).0;
    memory.imagining.siege_games = siege_cost(sieges).1;
}

/// Wave 9: the imagined turns and games `sieges` siege comparisons take at
/// most: each plays `SIEGE_SAMPLES` copies of two options, and only the
/// wait option advances a turn.
fn siege_cost(sieges: usize) -> (u32, u32) {
    let sieges = u32::try_from(sieges).unwrap_or(u32::MAX);
    let samples = u32::try_from(SIEGE_SAMPLES).unwrap_or(u32::MAX);
    (
        sieges.saturating_mul(samples),
        sieges.saturating_mul(samples).saturating_mul(2),
    )
}

/// Wave 9: keeps back, before anything else imagines this turn, the budget
/// the sieges may take: one comparison for each campaign marching or at
/// its siege (a march can reach the siege this turn), up to
/// `SIEGES_IMAGINED`. Sieges go first; E3's site tie-breaks get the rest.
pub(crate) fn keep_siege_budget(memory: &mut Memory) {
    if !memory.profile.campaign.siege_imagining {
        return;
    }
    let sieging = memory
        .campaigns
        .notes
        .iter()
        .filter_map(|note| memory.plan(note.plan))
        .filter(|plan| plan.phase == MARCH || plan.phase == SIEGE)
        .count()
        .min(SIEGES_IMAGINED);
    (memory.imagining.siege_turns, memory.imagining.siege_games) = siege_cost(sieging);
}

/// Wave 10 (E6 at the landing): the reason an amphibious force at its
/// anchorage turns back without landing: the target, now in sight, holds
/// more than `AMPHIBIOUS_HOLD_SHARE` of its defenders' worth of the
/// force's expected kills. `None` lands.
pub(crate) fn landing_check(
    view: &SeatView<'_>,
    memory: &Memory,
    note: &CampaignNote,
) -> Option<String> {
    let plan = memory.plan(note.plan)?;
    let Goal::City(target) = plan.goal else {
        return None;
    };
    let city = view
        .known_cities()
        .into_iter()
        .find(|city| city.id == target && city.in_sight)?;
    let units = view.units();
    let present: Vec<Attacker<'_>> = units
        .iter()
        .filter(|unit| plan.units.contains(&unit.id))
        .map(Attacker::Own)
        .collect();
    let defenders = defenders_of(
        view,
        memory,
        &city,
        usize::from(note.rival),
        Some(Frozen::of(note)),
        true,
    );
    let k = kills(view, &present, &defenders, &city, COMMITTED_FLOOR_ODDS);
    (k + 1e-9 < AMPHIBIOUS_HOLD_SHARE * defenders.len() as f64).then(|| {
        format!(
            "odds at the landing: K {k:.2} of {} units against {} seen defenders, size {}",
            present.len(),
            defenders.len(),
            city.size
        )
    })
}

/// Wave 10: ends an amphibious campaign from its fleet's turn (the landing
/// check failed); the fleet then brings the force home.
pub(crate) fn end_from_sea(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    note: &CampaignNote,
    reason: &str,
) {
    let turn = actor.view().turn();
    bar(memory, note, turn);
    let survivors = audit::survivors(&actor.view(), memory, note.plan);
    end_campaign(memory, note.plan, turn);
    actor.turn.trace(
        "campaign_aborted",
        &format!(
            "plan {} {reason}, survivors {survivors}, turn {turn}",
            note.plan
        ),
    );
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

/// The campaign's units split into siege units and the others.
fn split_guns(view: &SeatView<'_>, units: &[UnitId]) -> (Vec<UnitId>, Vec<UnitId>) {
    units
        .iter()
        .copied()
        .partition(|&id| own(view, id).is_some_and(|unit| is_siege(unit.kind)))
}

/// The member that guards the campaign's siege units on the move (E18):
/// the best defender among the others, the slower on a tie. `None` without
/// siege units or anyone else.
fn escort_of(view: &SeatView<'_>, others: &[UnitId], guns: &[UnitId]) -> Option<OwnUnit> {
    if guns.is_empty() {
        return None;
    }
    others
        .iter()
        .filter_map(|&id| own(view, id))
        .filter(|unit| land_military(unit.kind))
        .max_by_key(|unit| {
            let stats = unit.kind.stats();
            (
                stats.defense,
                std::cmp::Reverse(stats.moves),
                std::cmp::Reverse(unit.id),
            )
        })
}

/// The member a marching force follows (wave 7A): the best defender among
/// the units that are not siege units, the slower on a tie; `None` with no
/// such unit.
fn march_leader(view: &SeatView<'_>, others: &[UnitId]) -> Option<OwnUnit> {
    others
        .iter()
        .filter_map(|&id| own(view, id))
        .filter(|unit| land_military(unit.kind))
        .max_by_key(|unit| {
            let stats = unit.kind.stats();
            (
                stats.defense,
                std::cmp::Reverse(stats.moves),
                std::cmp::Reverse(unit.id),
            )
        })
}

/// Moves a marching force towards `place` as one stack (wave 7A): the
/// members standing with the leader go with it, as far as the slowest of
/// them can follow; the leader waits while a member is on its way within
/// `MARCH_GATHER_RADIUS` tiles; members farther behind walk to the leader
/// on their own rather than hold the force up. Without a leader each walks
/// alone.
fn march_together(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    leader: Option<&OwnUnit>,
    following: &[UnitId],
    place: (i32, i32),
) {
    let Some(leader) = leader else {
        for &id in following {
            if let Some(unit) = own(&actor.view(), id) {
                go(actor, memory, &unit, place);
            }
        }
        return;
    };
    let view = actor.view();
    let grid = Grid::new(&view);
    let here = (leader.x, leader.y);
    let units: Vec<OwnUnit> = following.iter().filter_map(|&id| own(&view, id)).collect();
    let (with, apart): (Vec<OwnUnit>, Vec<OwnUnit>) =
        units.into_iter().partition(|unit| (unit.x, unit.y) == here);
    let waiting = apart
        .iter()
        .any(|unit| grid.distance((unit.x, unit.y), here) <= MARCH_GATHER_RADIUS);
    if waiting || here == place {
        stand(actor, memory, leader);
    } else {
        let steps = with
            .iter()
            .map(|unit| unit.kind.stats().moves)
            .min()
            .unwrap_or(leader.kind.stats().moves)
            .max(1);
        step_towards(actor, memory, leader, place, steps);
    }
    let Some(at) = own(&actor.view(), leader.id).map(|unit| (unit.x, unit.y)) else {
        return;
    };
    for unit in with.iter().chain(&apart) {
        if at == (unit.x, unit.y) {
            stand(actor, memory, unit);
        } else {
            go(actor, memory, unit, at);
        }
    }
}

/// Moves siege units with their escort towards `place` (E18: they cannot
/// defend themselves). When all of them stand with the escort, the escort
/// steps towards `place` as far as the slowest of them can follow, and
/// they join it; otherwise the ones apart wait and the escort fetches the
/// one farthest behind, those with it following. Without an escort they
/// walk alone.
fn escorted(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    escort: Option<&OwnUnit>,
    guns: &[UnitId],
    place: (i32, i32),
) {
    let Some(escort) = escort else {
        for &id in guns {
            if let Some(unit) = own(&actor.view(), id) {
                go(actor, memory, &unit, place);
            }
        }
        return;
    };
    let view = actor.view();
    let grid = Grid::new(&view);
    let here = (escort.x, escort.y);
    let units: Vec<OwnUnit> = guns.iter().filter_map(|&id| own(&view, id)).collect();
    let (with, apart): (Vec<OwnUnit>, Vec<OwnUnit>) =
        units.into_iter().partition(|unit| (unit.x, unit.y) == here);
    let goal = if let Some(hind) = apart.iter().max_by_key(|unit| {
        (
            grid.distance((unit.x, unit.y), place),
            std::cmp::Reverse(unit.id),
        )
    }) {
        (hind.x, hind.y)
    } else {
        place
    };
    for unit in &apart {
        stand(actor, memory, unit);
    }
    if here == goal {
        stand(actor, memory, escort);
    } else {
        let steps = with
            .iter()
            .map(|unit| unit.kind.stats().moves)
            .min()
            .unwrap_or(escort.kind.stats().moves)
            .max(1);
        step_towards(actor, memory, escort, goal, steps);
    }
    let Some(at) = own(&actor.view(), escort.id).map(|unit| (unit.x, unit.y)) else {
        return;
    };
    for unit in &with {
        if at == (unit.x, unit.y) {
            stand(actor, memory, unit);
        } else {
            go(actor, memory, unit, at);
        }
    }
}

/// Moves the unit at most `steps` tiles along its planned route to
/// `place`, one step at a time, so that slower units can keep up.
fn step_towards(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    unit: &OwnUnit,
    place: (i32, i32),
    steps: i32,
) {
    if unit.moves_left <= 0 {
        return;
    }
    if unit.busy {
        actor.apply(Command::CancelOrder(unit.id));
    }
    let Some(path) = actor.view().move_path(unit.id, place.0, place.1) else {
        stand(actor, memory, unit);
        return;
    };
    memory.set_status(unit.id, Status::Moving);
    // The route's steps are moves on the doubled grid (`DIRECTIONS`).
    for &step in path.iter().take(steps.max(0) as usize) {
        let view = actor.view();
        if own(&view, unit.id).is_none_or(|now| now.moves_left <= 0) {
            return;
        }
        let Some(direction) = DIRECTIONS.iter().position(|&known| known == step) else {
            return;
        };
        if !actor.apply(Command::MoveByDirection(unit.id, direction)) {
            return;
        }
    }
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
pub(crate) fn stand(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit) {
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
    let (guns, others) = split_guns(&actor.view(), active);
    let escort = escort_of(&actor.view(), &others, &guns);
    // Units not yet beside the target keep marching. A siege unit is in
    // place once in range and standing with one of our other units.
    let mut present = Vec::new();
    for &id in &others {
        let Some(unit) = own(&actor.view(), id) else {
            continue;
        };
        if grid.distance((unit.x, unit.y), note.target) <= 1 {
            present.push(id);
        } else if escort.as_ref().is_none_or(|escort| escort.id != id) {
            go(actor, memory, &unit, note.assault);
        }
    }
    let mut lagging = Vec::new();
    for &id in &guns {
        let Some(unit) = own(&actor.view(), id) else {
            continue;
        };
        let range = unit.kind.stats().bombard_range.max(1);
        let guarded = others.iter().any(|&other| {
            own(&actor.view(), other).is_some_and(|other| (other.x, other.y) == (unit.x, unit.y))
        });
        if grid.distance((unit.x, unit.y), note.target) <= range && guarded {
            present.push(id);
        } else {
            lagging.push(id);
        }
    }
    // The escort brings the lagging siege units in; once it stands beside
    // the target, they walk the rest alone. Wave 7A: they make for the tile
    // where most of the force already stands beside the target, so that
    // they are guarded there; a gun alone on the assault tile while the
    // attackers stood on another one never counted as in place and never
    // fired.
    let rally = gun_rally(&actor.view(), note, &present, &lagging);
    // The escort (or, without one, another unit beside the target) stands
    // on the rally tile so that the siege units are guarded there.
    if !lagging.is_empty() {
        let view = actor.view();
        let here = |id: UnitId| own(&view, id).map(|unit| (unit.x, unit.y));
        let guarded = others.iter().any(|&id| here(id) == Some(rally));
        let guard = escort
            .as_ref()
            .map(|guard| guard.id)
            .or_else(|| present.iter().copied().find(|&id| !guns.contains(&id)));
        if !guarded && let Some(guard) = guard.and_then(|id| own(&view, id)) {
            go(actor, memory, &guard, rally);
        }
    }
    match &escort {
        Some(guard) if grid.distance((guard.x, guard.y), note.target) > 1 => {
            escorted(actor, memory, Some(guard), &lagging, rally);
        }
        _ => escorted(actor, memory, None, &lagging, rally),
    }
    let value = actor
        .view()
        .known_cities()
        .into_iter()
        .find(|city| city.id == target)
        .map_or(0.0, |city| city_value(&actor.view(), &city));
    // The siege units fire only once all of them stand in place, and the
    // assault follows the same turn: a defender heals its hit points in
    // the city, and every shot that falls on the citizens instead shrinks
    // the prize (taking a city of one destroys it).
    let guns_here = guns.iter().all(|id| present.contains(id));
    if !guns_here {
        let view = actor.view();
        let detail: Vec<String> = lagging
            .iter()
            .filter_map(|&id| own(&view, id))
            .map(|unit| {
                format!(
                    "({}, {}) steps {}",
                    unit.x,
                    unit.y,
                    grid.distance((unit.x, unit.y), note.target),
                )
            })
            .collect();
        let detail = format!(
            "plan {} rally ({}, {}) lagging {}, turn {}",
            note.plan,
            rally.0,
            rally.1,
            detail.join("; "),
            view.turn()
        );
        actor.turn.trace("campaign_guns_lagging", &detail);
    }
    let shots = if guns_here {
        bombard(actor, &present, target)
    } else {
        0
    };
    if shots > 0 {
        actor.turn.trace(
            "campaign_bombarded",
            &format!(
                "plan {} shots {shots}, turn {}",
                note.plan,
                actor.view().turn()
            ),
        );
    }
    super::air::siege_strikes(actor, memory, target);
    // A defending escort stays with the siege units rather than attack.
    let guarding = escort
        .as_ref()
        .filter(|guard| !guns.is_empty() && guard.kind.stats().attack <= guard.kind.stats().defense)
        .map(|guard| guard.id);
    let assaulting: Vec<UnitId> = present
        .iter()
        .copied()
        .filter(|&id| Some(id) != guarding)
        .collect();
    let arriving = present.len() < active.len();
    let wait = if shots > 0 {
        next_attack(&actor.view(), &assaulting, target, value).is_none()
    } else {
        let roster: Vec<UnitId> = active
            .iter()
            .copied()
            .filter(|&id| Some(id) != guarding)
            .collect();
        choose_to_wait(
            actor,
            memory,
            note,
            (target, value),
            (&assaulting, &roster),
            arriving,
            sieges,
        )
    };
    if !wait {
        assault(actor, &assaulting, target, value);
    }
    // A city the strikes or guns emptied is walked into even on a waiting
    // turn (`occupy` checks it is seen empty).
    occupy(actor, &present, target);
    for &id in &present {
        if let Some(unit) = own(&actor.view(), id) {
            if (unit.x, unit.y) == note.target {
                continue;
            }
            stand(actor, memory, &unit);
        }
    }
}

/// The tile beside the target where a siege's lagging siege units gather
/// (wave 7A): one every lagging siege unit has a route to (a Catapult cannot
/// cross the ground an Archer can), the one most of the force already
/// stands on first, then the saved assault tile, then the nearest to the
/// siege units. The saved assault tile when none qualifies.
fn gun_rally(
    view: &SeatView<'_>,
    note: &CampaignNote,
    present: &[UnitId],
    lagging: &[UnitId],
) -> (i32, i32) {
    let grid = Grid::new(view);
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
    let guns: Vec<OwnUnit> = lagging.iter().filter_map(|&id| own(view, id)).collect();
    let standing = |tile: (i32, i32)| {
        present
            .iter()
            .filter_map(|&id| own(view, id))
            .filter(|unit| !is_siege(unit.kind) && (unit.x, unit.y) == tile)
            .count()
    };
    grid.ring(note.target, 1)
        .into_iter()
        .filter(|tile| !foreign.contains(tile) && !cities.contains(tile))
        .filter(|&(x, y)| {
            view.tile(x, y)
                .is_some_and(|known| !known.terrain.is_water())
        })
        .filter_map(|tile| {
            let mut farthest = 0;
            for gun in &guns {
                farthest = farthest.max(view.travel_turns(gun.id, tile.0, tile.1)?);
            }
            Some((tile, farthest))
        })
        .min_by_key(|&(tile, farthest)| {
            (
                std::cmp::Reverse(standing(tile)),
                tile != note.assault,
                farthest,
                tile,
            )
        })
        .map_or(note.assault, |(tile, _)| tile)
}

/// E18 in a siege: every siege unit in reach fires at the city before the
/// assault, aimed at the defender the assault meets first, or at the
/// visible Walls that would take its shots (which then no longer double
/// the defenders against our attackers). A city that could lose its last
/// citizens to the shots ([`spares_citizens`]) is fired at only for its
/// Walls. Returns the runs fired.
fn bombard<B: Board>(board: &mut B, units: &[UnitId], target: CityId) -> usize {
    let mut fired = 0;
    for &id in units {
        let view = board.view();
        let Some(city) = view
            .known_cities()
            .into_iter()
            .find(|city| city.id == target)
        else {
            return fired;
        };
        let Some(first) = city_defenders(&view, &city).into_iter().max_by_key(|unit| {
            (
                unit.kind.stats().defense * unit.hp,
                std::cmp::Reverse(unit.id),
            )
        }) else {
            return fired;
        };
        let Some(unit) = own(&view, id) else {
            continue;
        };
        if !is_siege(unit.kind) || unit.moves_left <= 0 {
            continue;
        }
        // Walls take every shot while they stand, so no citizen is lost
        // to them; otherwise a small city is spared for the prize.
        let worth = view.bombard_odds(id, first.id).is_some_and(|odds| {
            odds.target_chance == 0.0
                || (spares_citizens(&city)
                    && odds.expected_hp_removed * f64::from(first.kind.stats().cost)
                        / f64::from(first.kind.stats().hp.max(1))
                        > 0.0)
        });
        if worth && board.apply(Command::Bombard(id, city.x, city.y)) {
            fired += 1;
        }
    }
    fired
}

/// The attack the siege makes next, if any: the attacker with the best
/// chance against the defender the game would send (the one it fares worst
/// against) that E2 allows with `SIEGE_MIN_ODDS`; failing that (wave 6A),
/// the first attacker of the assault walk when the walk gives the attackers
/// beside the city at least `ASSAULT_CAPTURE_ODDS` of taking it this turn
/// and a positive expected value (each loser wears the defender down for
/// the next).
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
    let ready: Vec<OwnUnit> = units
        .iter()
        .filter_map(|&id| own(view, id))
        .filter(|unit| {
            unit.moves_left > 0
                && is_attacker(unit.kind)
                && grid.distance((unit.x, unit.y), (city.x, city.y)) == 1
        })
        .collect();
    let single = ready
        .iter()
        .filter_map(|unit| {
            let (p, cost) = defenders
                .iter()
                .map(|defender| {
                    let p = view
                        .combat_odds(unit.id, defender.id)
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
                .then_some((unit.id, p))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(id, _)| id);
    if single.is_some() {
        return single;
    }
    if !ready.iter().any(|unit| can_take(unit.kind)) {
        return None;
    }
    let mut defenders = defenders;
    defenders.sort_by_key(|unit| std::cmp::Reverse((unit.kind.stats().defense * unit.hp, unit.id)));
    let ordered: Vec<Defender> = defenders.into_iter().map(Defender::Seen).collect();
    let attackers: Vec<Attacker<'_>> = ready.iter().map(Attacker::Own).collect();
    let none = vec![0.0; ordered.len()];
    let (walk, order) = walk(
        view,
        &attackers,
        &ordered,
        &city,
        &none,
        city.walls,
        COMMITTED_FLOOR_ODDS,
    );
    let gained: f64 = ordered
        .iter()
        .zip(&walk.killed)
        .map(|(defender, &killed)| killed * f64::from(defender.kind().stats().cost))
        .sum();
    let spent: f64 = order
        .iter()
        .zip(&walk.lost)
        .map(|(&index, &lost)| lost * value_self(ready[index].kind, ready[index].hp))
        .sum();
    let ev = walk.capture * value + gained - spent;
    (walk.capture >= ASSAULT_CAPTURE_ODDS && ev > 0.0)
        .then(|| order.first().map(|&index| ready[index].id))
        .flatten()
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
/// attacks. Wave 9: `SIEGE_IMAGINING` can switch the comparison off.
fn choose_to_wait(
    actor: &mut Actor<'_, '_>,
    memory: &Memory,
    note: &CampaignNote,
    (target, value): (CityId, f64),
    (present, roster): (&[UnitId], &[UnitId]),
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
    // The siege units have fired this turn: the defenders' hit points
    // already show it.
    let here: Vec<Attacker<'_>> = units
        .iter()
        .filter(|unit| present.contains(&unit.id) && !is_siege(unit.kind))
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
    let k = kills(&view, &here, &defenders, &city, COMMITTED_FLOOR_ODDS);
    if arriving && k + 1e-9 < memory.profile.campaign.launch_margin * defenders.len() as f64 {
        return true;
    }
    if !memory.profile.campaign.siege_imagining || *sieges >= SIEGES_IMAGINED {
        return false;
    }
    *sieges += 1;
    let Some((now, wait)) = imagine_siege(&view, note, target, (present, roster), value) else {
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
    force: (&[UnitId], &[UnitId]),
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
            totals[option] += play_siege(&mut game, note, target, force, value, wait);
        }
    }
    let samples = SIEGE_SAMPLES as f64;
    Some((totals[0] / samples, totals[1] / samples))
}

/// Plays one option in an imagined game and scores it. `present` are the
/// units beside the target now; `roster` the whole force (the guarding
/// escort left out). Waiting, the force marches on for a turn as `siege`
/// would have it, and the assault is made by those then in place.
fn play_siege(
    game: &mut ImaginedGame,
    note: &CampaignNote,
    target: CityId,
    (present, roster): (&[UnitId], &[UnitId]),
    value: f64,
    wait: bool,
) -> f64 {
    let grid = Grid::new(&game.view());
    let ours = |game: &ImaginedGame| -> Vec<(UnitId, f64)> {
        game.view()
            .units()
            .into_iter()
            .filter(|unit| roster.contains(&unit.id) || present.contains(&unit.id))
            .map(|unit| (unit.id, f64::from(unit.kind.stats().cost)))
            .collect()
    };
    let theirs_before: Vec<(UnitId, f64, (i32, i32))> = game
        .view()
        .seen_units()
        .into_iter()
        .filter(|unit| usize::from(note.rival) == unit.owner)
        .filter(|unit| grid.distance((unit.x, unit.y), note.target) <= 2)
        .map(|unit| (unit.id, f64::from(unit.kind.stats().cost), (unit.x, unit.y)))
        .collect();
    let ours_before = ours(game);
    bombard(game, present, target);
    if !wait {
        assault(game, present, target, value);
    }
    replies(game, note.rival);
    if wait && game.advance_turn() {
        // Review finding 6: the units on their way come on, and the assault
        // is made by whoever stands beside the target after the turn.
        let marching: Vec<UnitId> = {
            let view = game.view();
            let here = in_place(&view, note.target, roster);
            roster
                .iter()
                .copied()
                .filter(|id| !here.contains(id))
                .filter(|&id| own(&view, id).is_some_and(|unit| unit.moves_left > 0))
                .collect()
        };
        for id in marching {
            game.apply(Command::GoTo(id, note.assault.0, note.assault.1));
        }
        let arrived = in_place(&game.view(), note.target, roster);
        bombard(game, &arrived, target);
        assault(game, &arrived, target, value);
        replies(game, note.rival);
    }
    let captured = game
        .view()
        .known_cities()
        .iter()
        .any(|city| city.id == target && city.owner == game.view().seat());
    let view = game.view();
    let ours_after = ours(game);
    let lost_ours: f64 = ours_before
        .iter()
        .filter(|(id, _)| !ours_after.iter().any(|(kept, _)| kept == id))
        .map(|(_, cost)| cost)
        .sum();
    let seen_after: Vec<UnitId> = view.seen_units().iter().map(|unit| unit.id).collect();
    let lost_theirs = confirmed_losses(&theirs_before, &seen_after, |(x, y)| {
        view.tile(x, y).is_some_and(|tile| tile.visible)
    });
    (if captured { value } else { 0.0 }) + lost_theirs - lost_ours
}

/// Review finding 6: the cost of the rival units confirmed destroyed. A
/// unit `before` (id, cost, tile) counts only when it is in sight nowhere
/// now and its tile is in sight: one that walked out of the radius, or whose
/// tile left our sight, may live.
fn confirmed_losses(
    before: &[(UnitId, f64, (i32, i32))],
    seen_now: &[UnitId],
    visible: impl Fn((i32, i32)) -> bool,
) -> f64 {
    before
        .iter()
        .filter(|(id, _, tile)| !seen_now.contains(id) && visible(*tile))
        .map(|(_, cost, _)| cost)
        .sum()
}

/// The members of `roster` in place for the assault on the city at
/// `target`, by `siege`'s rule: a unit that is not a siege unit beside the
/// target; a siege unit in bombard range standing with one of the others.
fn in_place(view: &SeatView<'_>, target: (i32, i32), roster: &[UnitId]) -> Vec<UnitId> {
    let grid = Grid::new(view);
    let units: Vec<OwnUnit> = roster.iter().filter_map(|&id| own(view, id)).collect();
    in_place_of(grid, &units, target)
}

fn in_place_of(grid: Grid, units: &[OwnUnit], target: (i32, i32)) -> Vec<UnitId> {
    let (guns, others): (Vec<&OwnUnit>, Vec<&OwnUnit>) =
        units.iter().partition(|unit| is_siege(unit.kind));
    let mut here: Vec<UnitId> = others
        .iter()
        .filter(|unit| grid.distance((unit.x, unit.y), target) <= 1)
        .map(|unit| unit.id)
        .collect();
    here.extend(
        guns.iter()
            .filter(|gun| {
                let range = gun.kind.stats().bombard_range.max(1);
                grid.distance((gun.x, gun.y), target) <= range
                    && others
                        .iter()
                        .any(|other| (other.x, other.y) == (gun.x, gun.y))
            })
            .map(|gun| gun.id),
    );
    here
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
/// something (in a city it is not left exposed). Aircraft fly their own
/// missions (`super::air::fly`).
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
        .filter(|unit| is_siege(unit.kind) && cities.contains(&(unit.x, unit.y)))
        .collect();
    let mut shots = Vec::new();
    for shooter in shooters {
        let reach = shooter.kind.stats().bombard_range;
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
    fn a_siege_credits_only_rival_losses_it_confirms() {
        // Review finding 6: three rival units beside the target before.
        let (a, b, c) = (UnitId::new(1), UnitId::new(2), UnitId::new(3));
        let before = [(a, 20.0, (5, 5)), (b, 30.0, (6, 5)), (c, 40.0, (7, 5))];
        let in_sight = |tile: (i32, i32)| tile != (7, 5);
        // `a` is gone from a tile in sight: destroyed. `b` walked out of the
        // radius and is still seen. `c`'s tile left our sight: unconfirmed.
        assert_eq!(confirmed_losses(&before, &[b], in_sight), 20.0);
        // A survivor leaving sight alone credits nothing.
        assert_eq!(confirmed_losses(&before[2..], &[], in_sight), 0.0);
        // A confirmed loss alone credits its cost.
        assert_eq!(confirmed_losses(&before[..1], &[], in_sight), 20.0);
    }

    #[test]
    fn a_waiting_siege_assaults_with_the_units_in_place_after_the_turn() {
        // Review finding 6: after the waiting turn, a reinforcement that
        // reached the target's side joins the assault; one still two steps
        // off does not. A gun counts in range and guarded.
        let unit = |id: u32, kind: UnitKind, at: (i32, i32)| OwnUnit {
            id: UnitId::new(id),
            kind,
            x: at.0,
            y: at.1,
            hp: kind.stats().hp,
            moves_left: kind.stats().moves,
            busy: false,
        };
        let grid = Grid::wrapping(40, 40);
        let target = (10, 10);
        let beside = (11, 10);
        let units = [
            unit(1, UnitKind::Archer, beside),
            unit(2, UnitKind::Archer, (12, 10)),
            unit(3, UnitKind::Catapult, beside),
            unit(4, UnitKind::Catapult, (10, 12)),
        ];
        assert_eq!(grid.distance(beside, target), 1);
        assert_eq!(grid.distance((12, 10), target), 2);
        let here = in_place_of(grid, &units, target);
        assert_eq!(here, vec![UnitId::new(1), UnitId::new(3)]);
        // The far Archer arrives: it joins.
        let mut arrived = units.clone();
        arrived[1].x = 11;
        assert_eq!(
            in_place_of(grid, &arrived, target),
            vec![UnitId::new(1), UnitId::new(2), UnitId::new(3)]
        );
    }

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
    fn siege_units_are_land_guns_that_cannot_take_a_city() {
        for kind in [
            UnitKind::Catapult,
            UnitKind::Trebuchet,
            UnitKind::Cannon,
            UnitKind::Artillery,
            UnitKind::RadarArtillery,
        ] {
            assert!(is_siege(kind), "{kind:?}");
            assert!(is_force(kind) && !can_take(kind) && !is_strike_kind(kind));
        }
        for kind in [
            UnitKind::Archer,
            UnitKind::Swordsman,
            UnitKind::Frigate,
            UnitKind::Bomber,
            UnitKind::CruiseMissile,
            UnitKind::Worker,
        ] {
            assert!(!is_siege(kind), "{kind:?}");
        }
        assert!(can_take(UnitKind::Swordsman) && is_force(UnitKind::Archer));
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
