//! Campaign tactical execution: marching, escorting, sieging, bombardment, and assault.

use super::AssaultPolicy;
use super::forecast::{
    Attacker, Defender, Frozen, city_defenders, city_value, defenders_of, kills, walk,
};
use super::planning::{bar, end_campaign};
use super::reinforcement::shortfall;
use super::targeting::assault_tile;
use super::{
    MARCH, MUSTER, SAIL, at_war_with, can_take, direction, is_attacker, is_siege, land_military,
    should_attack, value_self,
};
use crate::sonata::Actor;
use crate::sonata::air;
use crate::sonata::audit;
use crate::sonata::constants::{
    AMPHIBIOUS_HOLD_SHARE, ASSAULT_CAPTURE_ODDS, ATTACK_MIN_ODDS, COMMITTED_CAPTURE_ODDS,
    GUN_DANGER_RADIUS, MARCH_GATHER_RADIUS, SIEGE_MIN_ODDS, SIEGE_SAMPLES, SIEGES_IMAGINED,
};
use crate::sonata::geometry::Grid;
use crate::sonata::heal;
use crate::sonata::memory::{CampaignNote, Goal, Memory, Role, Status};
use crate::sonata::naval;
use civcraft_sim::agent_api::{
    Assumptions, CityId, Command, ImaginedGame, OwnUnit, SeatView, SeenUnit, TilePos, UnitId,
};
use std::collections::{BTreeMap, BTreeSet};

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
                let convoyed = if memory.director.enabled {
                    convoy(actor, memory, &active, note.staging)
                } else {
                    BTreeSet::new()
                };
                for &id in &active {
                    if convoyed.contains(&id) {
                        continue;
                    }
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
                let (guns, others) = split_guns(&actor.view(), &active);
                let note = if memory.director.enabled && !guns.is_empty() {
                    let assault = gun_rally(&actor.view(), &note, &[], &guns);
                    move_assault(memory, note, assault)
                } else {
                    note
                };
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
    let k = kills(
        view,
        &present,
        &defenders,
        &city,
        AssaultPolicy::committed(memory),
    );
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
    if memory.director.enabled {
        memory.director.fronts.failed(note.target, true);
    }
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
    move_assault(memory, note, assault)
}

/// The note with its assault tile moved, in memory too.
fn move_assault(memory: &mut Memory, note: CampaignNote, assault: (i32, i32)) -> CampaignNote {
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
        let pilot = pilot_of(memory, &with);
        step_towards(actor, memory, leader, place, steps, pilot);
    }
    let Some(at) = own(&actor.view(), leader.id).map(|unit| (unit.x, unit.y)) else {
        return;
    };
    if !memory.director.enabled {
        for unit in with.iter().chain(&apart) {
            if at == (unit.x, unit.y) {
                stand(actor, memory, unit);
            } else {
                go(actor, memory, unit, at);
            }
        }
        return;
    }
    // The siege units go first. One of the soldiers beside those that
    // could not follow stays, since anyone may take an unguarded gun.
    let (guns, soldiers): (Vec<&OwnUnit>, Vec<&OwnUnit>) = with
        .iter()
        .chain(&apart)
        .partition(|unit| is_siege(unit.kind));
    for unit in &guns {
        if at == (unit.x, unit.y) {
            stand(actor, memory, unit);
        } else if (unit.x, unit.y) == here || !waits_in_city(&actor.view(), unit) {
            go(actor, memory, unit, at);
        }
    }
    let mut unguarded: BTreeSet<(i32, i32)> = {
        let view = actor.view();
        guns.iter()
            .filter_map(|gun| own(&view, gun.id))
            .map(|gun| (gun.x, gun.y))
            .filter(|&tile| tile != at && !in_own_city(&view, tile))
            .collect()
    };
    for unit in soldiers {
        let here = (unit.x, unit.y);
        let guards = unit.kind.stats().defense > 0 && unguarded.remove(&here);
        if at == here || guards {
            stand(actor, memory, unit);
        } else {
            go(actor, memory, unit, at);
        }
    }
}

/// The siege unit whose route a stack takes: wheeled guns cannot cross
/// ground that infantry can.
fn pilot_of(memory: &Memory, with: &[OwnUnit]) -> Option<UnitId> {
    memory
        .director
        .enabled
        .then(|| with.iter().find(|unit| is_siege(unit.kind)))
        .flatten()
        .map(|unit| unit.id)
}

fn in_own_city(view: &SeatView<'_>, tile: (i32, i32)) -> bool {
    view.cities().iter().any(|city| (city.x, city.y) == tile)
}

/// Whether a siege unit on its own stays in its city: an enemy soldier is
/// in sight near enough to take it on the road.
fn waits_in_city(view: &SeatView<'_>, gun: &OwnUnit) -> bool {
    let here = (gun.x, gun.y);
    let grid = Grid::new(view);
    in_own_city(view, here)
        && view.seen_units().iter().any(|unit| {
            at_war_with(view, unit.owner)
                && land_military(unit.kind)
                && unit.kind.stats().attack > 0
                && grid.distance((unit.x, unit.y), here) <= GUN_DANGER_RADIUS
        })
}

/// Brings siege units to the staging city together with the campaign's
/// soldiers from the same tile. One without company waits in its city while
/// an enemy is near. Returns the units it gave orders to.
fn convoy(
    actor: &mut Actor<'_, '_>,
    memory: &mut Memory,
    active: &[UnitId],
    staging: (i32, i32),
) -> BTreeSet<UnitId> {
    let view = actor.view();
    let (guns, others) = split_guns(&view, active);
    let mut groups: BTreeMap<(i32, i32), Vec<UnitId>> = BTreeMap::new();
    for gun in guns.iter().filter_map(|&id| own(&view, id)) {
        if (gun.x, gun.y) != staging {
            groups.entry((gun.x, gun.y)).or_default().push(gun.id);
        }
    }
    let mut ordered = BTreeSet::new();
    for (tile, group) in groups {
        let view = actor.view();
        let beside: Vec<UnitId> = others
            .iter()
            .copied()
            .filter(|&id| own(&view, id).is_some_and(|unit| (unit.x, unit.y) == tile))
            .collect();
        if let Some(escort) = escort_of(&view, &beside, &group) {
            let following: Vec<UnitId> = group
                .iter()
                .chain(&beside)
                .copied()
                .filter(|&id| id != escort.id)
                .collect();
            ordered.extend(&beside);
            ordered.extend(&group);
            march_together(actor, memory, Some(&escort), &following, staging);
            continue;
        }
        for id in group {
            let view = actor.view();
            if let Some(gun) = own(&view, id)
                && waits_in_city(&view, &gun)
            {
                ordered.insert(id);
                stand(actor, memory, &gun);
            }
        }
    }
    ordered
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
        let pilot = pilot_of(memory, &with);
        step_towards(actor, memory, escort, goal, steps, pilot);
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
    pilot: Option<UnitId>,
) {
    if unit.moves_left <= 0 {
        return;
    }
    if unit.busy {
        actor.apply(Command::CancelOrder(unit.id));
    }
    let route = |id: UnitId| actor.view().move_path(id, place.0, place.1);
    let Some(path) = pilot.and_then(route).or_else(|| route(unit.id)) else {
        stand(actor, memory, unit);
        return;
    };
    memory.set_status(unit.id, Status::Moving);
    // The route's steps are moves on the doubled grid (`EIGHT_WAY_DIRS`).
    for &step in path.iter().take(steps.max(0) as usize) {
        let view = actor.view();
        if own(&view, unit.id).is_none_or(|now| now.moves_left <= 0) {
            return;
        }
        let Some(direction) = civcraft_sim::agent_api::EIGHT_WAY_DIRS
            .iter()
            .position(|&known| known == step)
        else {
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
    if unit.moves_left <= 0 || !unit.can_attack || !is_attacker(unit.kind) {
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
    air::siege_strikes(actor, memory, target);
    // A defending escort stays with the siege units rather than attack.
    let guarding = escort
        .as_ref()
        .filter(|guard| {
            !guns.is_empty()
                && guard.kind.stats().attack <= guard.kind.stats().defense
                && !(memory.director.enabled && super::can_assault(guard.kind, true))
        })
        .map(|guard| guard.id);
    let assaulting: Vec<UnitId> = present
        .iter()
        .copied()
        .filter(|&id| Some(id) != guarding)
        .collect();
    let arriving = present.len() < active.len();
    let wait = if shots > 0 {
        next_attack(
            &actor.view(),
            &assaulting,
            target,
            value,
            AssaultPolicy::committed(memory),
        )
        .is_none()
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
        assault(
            actor,
            &assaulting,
            target,
            value,
            AssaultPolicy::committed(memory),
        );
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
/// assault: at the Walls in front of a town while they stand (which then no
/// longer strengthen the defenders), then at the defenders. A gun hits a
/// unit while any can be damaged; once none can, its shots would fall on
/// the citizens and buildings of the prize, so it holds its fire. Returns
/// the runs fired.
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
        let defenders = city_defenders(&view, &city);
        if defenders.is_empty() {
            return fired;
        }
        let Some(unit) = own(&view, id) else {
            continue;
        };
        if !is_siege(unit.kind) || unit.moves_left <= 0 {
            continue;
        }
        let worth = view
            .bombard_city_odds(id, target)
            .is_some_and(|odds| odds.fortification.is_some())
            || defenders.iter().any(|defender| {
                view.bombard_odds(id, defender.id)
                    .is_some_and(|odds| odds.expected_hp_removed > 0.0)
            });
        if worth && board.apply(Command::Bombard(id, TilePos::new(city.x, city.y))) {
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
    policy: AssaultPolicy,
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
                && unit.can_attack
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
                .then_some((unit.id, policy.rank(unit.kind, p)))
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
    let (walk, order) = walk(view, &attackers, &ordered, &city, &none, city.walls, policy);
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
    accepts_assault(policy, walk.capture, ev)
        .then(|| order.first().map(|&index| ready[index].id))
        .flatten()
}

/// Whether a siege takes the assault walk's offer: a likely capture that
/// pays, or, for the Director, a capture likely enough to take the losses.
fn accepts_assault(policy: AssaultPolicy, capture: f64, ev: f64) -> bool {
    capture >= ASSAULT_CAPTURE_ODDS
        && (ev > 0.0 || (policy.directed && capture >= COMMITTED_CAPTURE_ODDS))
}

/// Attacks while E2 allows, then walks a unit into the city once it is
/// empty. Returns the attacks made.
fn assault<B: Board>(
    board: &mut B,
    units: &[UnitId],
    target: CityId,
    value: f64,
    policy: AssaultPolicy,
) -> usize {
    let mut attacks = 0;
    // Each attack spends the attacker's move or the defender, so the loop
    // ends; the bound guards against a refused command repeating.
    for _ in 0..units.len() * 2 {
        let view = board.view();
        let Some(id) = next_attack(&view, units, target, value, policy) else {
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
    if next_attack(
        &view,
        present,
        target,
        value,
        AssaultPolicy::committed(memory),
    )
    .is_none()
    {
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
    let k = kills(
        &view,
        &here,
        &defenders,
        &city,
        AssaultPolicy::committed(memory),
    );
    if arriving && k + 1e-9 < memory.profile.campaign.launch_margin * defenders.len() as f64 {
        return true;
    }
    // The Director waits only for units still on their way. With everyone in
    // place the imagined turn of waiting could look better on every turn, so
    // some sieges never attacked before their campaign expired.
    if memory.director.enabled && !arriving {
        return false;
    }
    if !memory.profile.campaign.siege_imagining || *sieges >= SIEGES_IMAGINED {
        return false;
    }
    *sieges += 1;
    let Some((now, wait)) = imagine_siege(
        &view,
        note,
        target,
        (present, roster),
        value,
        AssaultPolicy::committed(memory),
    ) else {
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
    policy: AssaultPolicy,
) -> Option<(f64, f64)> {
    let mut totals = [0.0, 0.0];
    for sample in 0..SIEGE_SAMPLES {
        for (option, wait) in [false, true].into_iter().enumerate() {
            let seed = u64::from(view.turn()) << 24 ^ u64::from(note.plan.get()) << 8 ^ sample;
            let assumptions = Assumptions {
                seed,
                ..Assumptions::default()
            };
            let mut game = view.imagine(&assumptions)?;
            totals[option] += play_siege(&mut game, note, target, force, value, wait, policy);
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
    policy: AssaultPolicy,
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
        assault(game, present, target, value, policy);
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
        assault(game, &arrived, target, value, policy);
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
        .filter(|unit| !naval::reserved(memory, unit.id))
        .filter(|unit| !memory.director.enabled || view.transport_of(unit.id).is_none())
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
            shots.push(Command::Bombard(shooter.id, TilePos::new(enemy.x, enemy.y)));
        }
    }
    for shot in shots {
        actor.apply(shot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::UnitKind;

    #[test]
    fn only_the_director_takes_a_likely_city_at_a_loss() {
        let mut memory = Memory::default();
        let sonata = AssaultPolicy::committed(&memory);
        assert!(accepts_assault(sonata, 0.5, 1.0));
        assert!(!accepts_assault(sonata, 1.0, -1.0));
        memory.director.enabled = true;
        let director = AssaultPolicy::committed(&memory);
        assert!(accepts_assault(director, 0.5, 1.0));
        assert!(accepts_assault(director, 0.75, -1.0));
        // An uncertain assault must still pay, and a poor one never goes.
        assert!(!accepts_assault(director, 0.7, -1.0));
        assert!(!accepts_assault(director, 0.4, 1.0));
    }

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
            uses_support: true,
            can_attack: true,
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
}
