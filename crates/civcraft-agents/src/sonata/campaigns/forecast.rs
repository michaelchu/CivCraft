//! Combat and siege forecasting for Sonata's campaign planner.

use super::{AssaultPolicy, can_assault};
use super::{is_siege, land_military, own_strength, unit_strength};
use crate::sonata::constants::{
    CITY_SIZE_PERCENT, FORTIFY_PERCENT, GARRISON_PER_SIZE, K_RESOURCE, K_SIZE,
    MIN_ASSUMED_DEFENDERS, SIEGE_WALL_ROUNDS, STRENGTH_DECAY, TOWN_MAX_SIZE, WALLS_BOMBARD_DEFENCE,
    WALLS_PERCENT,
};
use crate::sonata::geometry::fat_cross;
use crate::sonata::memory::{CampaignNote, MAX_SEEN_CITIES, Memory};
use crate::sonata::odds::{
    self, Assault, Fight, expected_capped_hits, p_win_softened, softened_hp,
};
use civcraft_sim::agent_api::{
    CityId, OwnUnit, Production, SeatView, SeenCity, SeenUnit, UnitKind,
};
use std::collections::BTreeSet;

/// The rival's units in the target city that defend it.
pub(super) fn city_defenders(view: &SeatView<'_>, city: &SeenCity) -> Vec<SeenUnit> {
    view.seen_units()
        .into_iter()
        .filter(|unit| (unit.x, unit.y) == (city.x, city.y) && unit.owner != view.seat())
        .filter(|unit| land_military(unit.kind) && unit.kind.stats().defense > 0)
        .collect()
}

/// The defender assumed for a rival's unseen garrison (E5): the best
/// defender of the rival seen now or remembered, else our own best, as a
/// guess at its era.
pub(super) fn assumed_defender(
    view: &SeatView<'_>,
    memory: &Memory,
    rival: usize,
) -> Option<UnitKind> {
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
pub(super) fn veteran_rank(view: &SeatView<'_>, rival: usize) -> i32 {
    i32::from(view.seen_units().into_iter().any(|unit| {
        unit.owner == rival && land_military(unit.kind) && unit.hp > unit.kind.stats().hp
    }))
}

pub(super) fn our_best_defender(view: &SeatView<'_>) -> Option<UnitKind> {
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
/// are not counted). A target-owned missing military input counts twice.
pub(crate) fn city_value(view: &SeatView<'_>, city: &SeenCity) -> f64 {
    let resources = fat_cross((city.x, city.y))
        .into_iter()
        .filter_map(|(x, y)| view.tile(x, y))
        .filter_map(|tile| Some((tile.owner, tile.resource?)))
        .map(|(owner, resource)| {
            // Only assign a procurement premium to a source presently
            // controlled by the target, never a third party's deposit.
            1 + usize::from(
                owner == Some(city.owner) && crate::sonata::resources::needed(view, resource),
            )
        })
        .sum::<usize>();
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
    pub(super) fn kind(&self) -> UnitKind {
        match self {
            Self::Seen(unit) => unit.kind,
            Self::Assumed(kind, _) => *kind,
        }
    }

    pub(super) fn hp(&self) -> i32 {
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
    pub(super) fn kind(&self) -> UnitKind {
        match self {
            Self::Own(unit) => unit.kind,
            Self::Fresh(kind) => *kind,
        }
    }

    pub(super) fn hp(&self) -> i32 {
        match self {
            Self::Own(unit) => unit.hp,
            Self::Fresh(kind) => kind.stats().hp,
        }
    }
}

/// Whether the city's Walls stand in front of a land bombard run: Walls in a
/// town take every shot until they fall (the game's
/// `bombard_fortification`), so no citizen or unit is hit meanwhile.
pub(super) fn walls_take_shots(city: &SeenCity) -> bool {
    city.walls && city.size <= TOWN_MAX_SIZE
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
/// cannot forecast it: the unit's defence with one sum of bonuses, as the
/// game's `defense_bonus` adds them: terrain, the city's size, its Walls
/// while they stand (`walls`) in a town, and fortification. A river counts
/// only for an attack across it, which is not known here.
fn estimated_defence(view: &SeatView<'_>, kind: UnitKind, city: &SeenCity, walls: bool) -> f64 {
    let terrain = view
        .tile(city.x, city.y)
        .map_or(0, |known| known.terrain.defense_bonus());
    let walls = if walls && city.size <= TOWN_MAX_SIZE {
        WALLS_PERCENT
    } else {
        0
    };
    let sum = 100 + terrain + size_percent(city.size) + walls + FORTIFY_PERCENT;
    f64::from(kind.stats().defense * sum) / 100.0
}

/// What the Walls of a town add to a forecast defence of `kind` there: their
/// share of the one sum of bonuses its defence is multiplied by.
fn walls_share(kind: UnitKind, city: &SeenCity) -> f64 {
    if city.size <= TOWN_MAX_SIZE {
        f64::from(kind.stats().defense * WALLS_PERCENT)
    } else {
        0.0
    }
}

/// The fight of `attacker` against `defender` in `city`, with the Walls
/// standing (`walls`) or fallen: the game's forecast for two units it
/// knows (which counts the Walls it shows; their fall takes their share of
/// the defend bonus off), else the unit stats ([`estimated_defence`]).
pub(super) fn fight(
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
            defence -= walls_share(defender.kind(), city);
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
pub(super) fn chance(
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
pub(super) struct Softening {
    /// Hit points each defender is expected to lose, over all outcomes.
    pub(super) removed: Vec<f64>,
    /// The chance the city's Walls have fallen (0 without Walls in front).
    pub(super) walls_down: f64,
}

/// The chance one run by `gun` brings the Walls of a town down: the game's
/// for our unit and a city in sight, else from the unit's stats and the
/// Walls' defence, raised by the terrain and the Walls themselves.
fn wall_breach(view: &SeatView<'_>, gun: &Attacker<'_>, city: &SeenCity) -> f64 {
    if let Attacker::Own(own) = gun
        && let Some(odds) = view.bombard_city_odds(own.id, city.id)
    {
        return odds.walls;
    }
    let stats = gun.kind().stats();
    let terrain = view
        .tile(city.x, city.y)
        .map_or(0, |known| known.terrain.defense_bonus());
    let sum = 100 + terrain + size_percent(city.size) + WALLS_PERCENT;
    let hit = shot_chance(
        f64::from(stats.bombard),
        f64::from(WALLS_BOMBARD_DEFENCE * sum / 100),
    );
    1.0 - (1.0 - hit).powi(stats.rate_of_fire.max(1))
}

/// The chance one shot hits.
fn shot_chance(attack: f64, defence: f64) -> f64 {
    if attack + defence > 0.0 {
        attack / (attack + defence)
    } else {
        0.0
    }
}

/// E18 in E5's walk: one bombard run by every siege unit among `attackers`
/// before the assault. While Walls stand in a town every run is aimed at
/// them ([`wall_breach`]), one hit bringing them down; a run that finds them
/// down fires every shot at one unit, the defender left strongest of those
/// it can still damage, as the game does. Each shot hits with the game's
/// odds for our unit against a defender in sight (`bombard_odds`' powers),
/// else with `bombard / (bombard + defence)`. A defender keeps its last hit
/// point unless the bombard is lethal.
pub(super) fn bombardment(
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
    let guns: Vec<&Attacker<'_>> = attackers
        .iter()
        .filter(|attacker| is_siege(attacker.kind()))
        .collect();
    // Wave 7A: the siege spends `SIEGE_WALL_ROUNDS - 1` rounds on the Walls
    // first (fallen Walls stay down; a defender's hit points come back), so
    // only the last round's shots that find them fallen soften the units.
    if front {
        for gun in &guns {
            standing *= (1.0 - wall_breach(view, gun, city)).powi((SIEGE_WALL_ROUNDS - 1).max(0));
        }
    }
    for gun in guns {
        let kind = gun.kind();
        let on_units = 1.0 - standing;
        if front {
            standing *= 1.0 - wall_breach(view, gun, city);
        }
        if on_units <= 0.0 {
            continue;
        }
        let left = |index: usize, removed: &[f64]| {
            let defender = &defenders[index];
            let lethal = kind.has_lethal_bombard_against(defender.kind());
            f64::from(defender.hp() - i32::from(!lethal)) - removed[index]
        };
        let strength = |index: usize, removed: &[f64]| {
            f64::from(defenders[index].kind().stats().defense)
                * (f64::from(defenders[index].hp()) - removed[index])
        };
        // Less than half a hit point to take: expected to be down already.
        let Some(index) = (0..defenders.len())
            .filter(|&index| left(index, &removed) >= 0.5)
            .max_by(|&a, &b| {
                strength(a, &removed)
                    .total_cmp(&strength(b, &removed))
                    .then(b.cmp(&a))
            })
        else {
            continue;
        };
        let defender = &defenders[index];
        let forecast = match (gun, defender) {
            (Attacker::Own(own), Defender::Seen(seen)) => view
                .bombard_odds(own.id, seen.id)
                .map(|odds| (f64::from(odds.attack), f64::from(odds.defense))),
            _ => None,
        };
        let (attack, defence) = match forecast {
            // The forecast counts the Walls; this run comes after their fall.
            Some((attack, defence)) if front => {
                (attack, defence - walls_share(defender.kind(), city))
            }
            Some(forecast) => forecast,
            None => (
                f64::from(kind.stats().bombard),
                estimated_defence(view, defender.kind(), city, city.walls && !front),
            ),
        };
        let cap = left(index, &removed);
        removed[index] += (on_units
            * expected_capped_hits(
                kind.stats().rate_of_fire.max(1),
                shot_chance(attack, defence),
                cap.ceil() as i32,
            ))
        .min(cap);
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
    pub(super) fn of(note: &CampaignNote) -> Self {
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
pub(super) fn assumed_kind(defenders: &[Defender]) -> Option<UnitKind> {
    defenders.first().map(Defender::kind)
}

/// The assault walk ([`odds::assault`]) for `attackers` against
/// `defenders` (best first), each defender softened by `removed` first,
/// with the Walls standing or fallen (`walls`). Attackers attack best
/// chance first; one whose chance against the first defender is below
/// `floor` (`ASSAULT_FLOOR_ODDS` to launch, `COMMITTED_FLOOR_ODDS` once
/// under way) is left out (a siege does not send it), and so is
/// a unit outside the assault role (for example, a Spearman
/// escorts the force but is not counted on for kills). Returns the walk and
/// the attackers' indices in the order it took them.
pub(super) fn walk(
    view: &SeatView<'_>,
    attackers: &[Attacker<'_>],
    defenders: &[Defender],
    city: &SeenCity,
    removed: &[f64],
    walls: bool,
    policy: AssaultPolicy,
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
        .filter(|&index| can_assault(attackers[index].kind(), policy.directed))
        .map(|index| (index, first(index)))
        .filter(|&(_, p)| p >= policy.floor)
        .map(|(index, p)| (index, policy.rank(attackers[index].kind(), p)))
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
    policy: AssaultPolicy,
) -> f64 {
    forecast(view, attackers, defenders, city, policy).kills
}

/// Totals can be combined across different attack orders even when
/// attributing a loss to a particular attacker would be misleading.
#[derive(Clone, Copy)]
pub(crate) struct Estimate {
    pub(crate) kills: f64,
    pub(crate) capture: f64,
    pub(crate) losses: f64,
}

impl Estimate {
    fn from_walk(walk: Assault) -> Self {
        Self {
            kills: walk.kills,
            capture: walk.capture,
            losses: walk.lost.iter().sum(),
        }
    }

    fn mixed(self, standing: Self, down: f64, directed: bool) -> Self {
        let mix = |a: f64, b: f64| down * a + (1.0 - down) * b;
        Self {
            kills: mix(self.kills, standing.kills),
            capture: mix(self.capture, standing.capture),
            // The old seat reported no loss estimate when walls could
            // fall. Keep that diagnostic stable for baseline comparisons.
            losses: if directed {
                mix(self.losses, standing.losses)
            } else {
                0.0
            },
        }
    }

    /// Rank ready forces by the losses they can sustain. In particular,
    /// half an army is an expensive trade during a rebuild even when it
    /// could take a city. Never grant credit for imaginary surplus kills.
    pub(crate) fn value_factor(self, memory: &Memory, defenders: usize) -> f64 {
        let d = &memory.director;
        if !d.enabled || defenders == 0 {
            return 1.;
        }
        let cost = if d.recovering || d.crisis {
            0.18
        } else if d.priorities.offense >= 70 {
            0.05
        } else {
            0.10
        };
        let losses = (self.losses / defenders as f64).clamp(0., 2.);
        1. - 0.15 * (1. - self.capture.clamp(0., 1.)) - cost * losses
    }
}

/// The assault walk after one bombardment, as [`kills`] weighs it.
pub(crate) fn forecast(
    view: &SeatView<'_>,
    attackers: &[Attacker<'_>],
    defenders: &[Defender],
    city: &SeenCity,
    policy: AssaultPolicy,
) -> Estimate {
    let softening = bombardment(view, attackers, defenders, city);
    let down = softening.walls_down;
    let estimate = |removed: &[f64], walls| {
        Estimate::from_walk(walk(view, attackers, defenders, city, removed, walls, policy).0)
    };
    if down <= 0.0 {
        return estimate(&softening.removed, city.walls);
    }
    let after: Vec<f64> = softening
        .removed
        .iter()
        .map(|&removed| removed / down)
        .collect();
    let fallen = estimate(&after, false);
    if down >= 1.0 {
        return fallen;
    }
    let standing = estimate(&vec![0.0; defenders.len()], true);
    fallen.mixed(standing, down, policy.directed)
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
pub(super) fn military_ratio(view: &SeatView<'_>, memory: &Memory, rival: usize) -> f64 {
    let ours: f64 = view
        .units()
        .iter()
        .filter(|unit| unit.kind.is_military())
        .map(own_strength)
        .sum();
    ours / rival_strength(view, memory, rival).max(1e-6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncertain_walls_carry_losses_into_directed_cost_but_not_baseline_diagnostics() {
        let down = Estimate {
            kills: 2.0,
            capture: 1.,
            losses: 0.25,
        };
        let up = Estimate {
            kills: 1.0,
            capture: 0.5,
            losses: 1.25,
        };
        let mut m = Memory::default();
        let estimate = down.mixed(up, 0.25, true);
        assert_eq!(estimate.losses, 1.);
        assert_eq!(estimate.kills, 1.25);
        assert_eq!(down.mixed(up, 0.25, false).losses, 0.);
        assert_eq!(estimate.value_factor(&m, 1), 1.);
        m.director.enabled = true;
        let usual = estimate.value_factor(&m, 1);
        m.director.recovering = true;
        assert!(estimate.value_factor(&m, 1) < usual);
        assert!(estimate.value_factor(&m, 1) < down.value_factor(&m, 1));
    }
}
