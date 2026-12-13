//! The tactics layer: concrete commands, unit by unit, for the jobs the plan
//! layer gave. It saves nothing of its own beyond each unit's status.

use super::Actor;
use super::constants::{HUT_BONUS, PATH_TRIES, SEARCH_RADIUS};
use super::geometry::{distance, ring};
use super::heal;
use super::memory::{Goal, Memory, PlanKind, Role, Status};
use super::plans::{is_land_military, plan_settler};
use civcraft_sim::agent_api::{Base, Command, OwnUnit, SeatView, UnitId, WorkKind, WorkOption};

/// Commands for every unit: settlers first (escorts follow them), then
/// workers and soldiers.
pub(crate) fn run(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    let units = actor.view().units();
    let (settlers, others): (Vec<&OwnUnit>, Vec<&OwnUnit>) =
        units.iter().partition(|unit| unit.kind.stats().can_found);
    for unit in settlers {
        if let Some(unit) = own_unit(&actor.view(), unit.id) {
            settle(actor, memory, &unit);
        }
    }
    for unit in others {
        let Some(unit) = own_unit(&actor.view(), unit.id) else {
            continue;
        };
        if unit.kind.stats().can_work {
            work(actor, &unit);
        } else if unit.kind.is_military() {
            soldier(actor, memory, &unit);
        }
    }
}

fn own_unit(view: &SeatView<'_>, id: UnitId) -> Option<OwnUnit> {
    view.units().into_iter().find(|unit| unit.id == id)
}

fn found_here(actor: &mut Actor<'_, '_>, unit: &OwnUnit) -> bool {
    actor.view().can_found_at(unit.x, unit.y) && actor.apply(Command::FoundCity(unit.id))
}

/// Carries out the settler's Settle plan: walk to the site and found there.
/// A site that can no longer be founded is given up and another chosen at
/// once, a single time per turn.
fn settle(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit) {
    // The first city is founded where the game placed the settler.
    if actor.view().cities().is_empty() && found_here(actor, unit) {
        return;
    }
    for attempt in 0..2 {
        let plan = memory
            .plan_of(unit.id)
            .filter(|plan| plan.kind == PlanKind::Settle)
            .map(|plan| (plan.id, plan.goal));
        let Some((id, goal)) = plan else {
            plan_settler(&actor.view(), memory, unit);
            continue;
        };
        match goal {
            Goal::Tile(x, y) => {
                if (unit.x, unit.y) == (x, y) {
                    if found_here(actor, unit) {
                        return;
                    }
                } else if actor.view().can_found_at(x, y) {
                    if unit.busy || unit.moves_left <= 0 {
                        return;
                    }
                    if actor.apply(Command::GoTo(unit.id, x, y)) {
                        if let Some(arrived) = own_unit(&actor.view(), unit.id)
                            && (arrived.x, arrived.y) == (x, y)
                            && arrived.moves_left > 0
                        {
                            found_here(actor, &arrived);
                        }
                        return;
                    }
                }
                memory.close_plan(id);
                if attempt == 0 {
                    plan_settler(&actor.view(), memory, unit);
                }
            }
            Goal::None | Goal::City(_) => {
                if !unit.busy && unit.moves_left > 0 {
                    let view = actor.view();
                    let targets = frontier_targets(&view, unit);
                    go_to_first(actor, unit, targets);
                }
                return;
            }
        }
    }
}

fn soldier(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit) {
    // E19: a wounded unit heals before its job.
    if heal::tend(actor, memory, unit) {
        return;
    }
    let Some(job) = memory.assignment(unit.id).copied() else {
        return;
    };
    match job.role {
        Role::Garrison => {
            let city = memory.plan(job.plan).and_then(|plan| match plan.goal {
                Goal::City(city) => Some(city),
                _ => None,
            });
            let place = city.and_then(|city| {
                actor
                    .view()
                    .cities()
                    .into_iter()
                    .find(|own| own.id == city)
                    .map(|own| (own.x, own.y))
            });
            match place {
                Some(place) => hold(actor, memory, unit, place),
                None => memory.unassign(unit.id),
            }
        }
        Role::Explore => explore(actor, memory, unit, job.plan),
        Role::Escort => escort(actor, memory, unit, job.plan),
        // Campaigns start in a later step; until then their units wait in
        // the nearest city like the reserve.
        Role::Campaign | Role::Reserve => reserve(actor, memory, unit),
    }
}

/// Holds `place`: walks there, then fortifies once (the status remembers
/// it, so a fortified unit is not ordered again and refused).
fn hold(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit, place: (i32, i32)) {
    let status = memory.assignment(unit.id).map(|job| job.status);
    if (unit.x, unit.y) == place {
        if status != Some(Status::Fortified) {
            let order = if unit.kind.can_fortify() {
                Command::Fortify(unit.id)
            } else {
                Command::Sentry(unit.id)
            };
            // Refused, it is most likely fortified already; do not ask again.
            actor.apply(order);
            memory.set_status(unit.id, Status::Fortified);
        }
        return;
    }
    if (unit.busy && status == Some(Status::Moving)) || unit.moves_left <= 0 {
        return;
    }
    if actor.apply(Command::GoTo(unit.id, place.0, place.1)) {
        memory.set_status(unit.id, Status::Moving);
        if own_unit(&actor.view(), unit.id).is_some_and(|moved| (moved.x, moved.y) == place) {
            memory.set_status(unit.id, Status::Idle);
        }
    } else {
        // No route: the plan layer picks another job next turn.
        memory.unassign(unit.id);
    }
}

/// The reserve waits fortified in the nearest of our cities; ships and
/// aircraft stay where they are.
fn reserve(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit) {
    if !is_land_military(unit.kind) {
        if unit.kind.is_naval()
            && memory.assignment(unit.id).map(|job| job.status) != Some(Status::Fortified)
        {
            actor.apply(Command::Sentry(unit.id));
            memory.set_status(unit.id, Status::Fortified);
        }
        return;
    }
    let cities = actor.view().cities();
    let here = (unit.x, unit.y);
    if cities.iter().any(|city| (city.x, city.y) == here) {
        hold(actor, memory, unit, here);
        return;
    }
    let nearest = cities
        .iter()
        .map(|city| (distance(here, (city.x, city.y)), city.id, (city.x, city.y)))
        .min();
    if let Some((_, _, place)) = nearest {
        hold(actor, memory, unit, place);
    }
}

/// Follows the settler the escort guards.
fn escort(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit, plan: u16) {
    let settler = memory
        .plan(plan)
        .and_then(|plan| plan.units.iter().copied().find(|&member| member != unit.id));
    let Some(settler) = settler.and_then(|id| own_unit(&actor.view(), id)) else {
        return;
    };
    let target = (settler.x, settler.y);
    if (unit.x, unit.y) != target && unit.moves_left > 0 {
        actor.apply(Command::GoTo(unit.id, target.0, target.1));
    }
}

/// E17: heads for the frontier tile that would reveal most, a hut counting
/// `HUT_BONUS`, over the travel. With no frontier left in reach the plan
/// ends and the unit returns to the reserve.
fn explore(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit, plan: u16) {
    if unit.busy || unit.moves_left <= 0 {
        return;
    }
    let view = actor.view();
    let targets = frontier_targets(&view, unit);
    if go_to_first(actor, unit, targets).is_some() {
        memory.set_status(unit.id, Status::Moving);
    } else {
        memory.close_plan(plan);
    }
}

/// Reachable frontier tiles (known land outside rival borders next to
/// unknown tiles, or with a hut), best first.
fn frontier_targets(view: &SeatView<'_>, unit: &OwnUnit) -> Vec<(i32, i32)> {
    let here = (unit.x, unit.y);
    let moves = unit.kind.stats().moves.max(1);
    let seat = view.seat();
    let mut scored: Vec<(f64, (i32, i32))> = (1..=SEARCH_RADIUS)
        .flat_map(|radius| ring(here, radius))
        .filter(|&(x, y)| x >= 0 && y >= 0)
        .filter_map(|(x, y)| {
            let tile = view.tile(x, y)?;
            if tile.terrain.is_water() || tile.owner.is_some_and(|owner| owner != seat) {
                return None;
            }
            let unknown = ring((x, y), 1)
                .filter(|&(nx, ny)| ny >= 0 && view.tile(nx, ny).is_none())
                .count();
            if unknown == 0 && !tile.hut {
                return None;
            }
            let gain = unknown as f64 + if tile.hut { HUT_BONUS } else { 0.0 };
            let travel = f64::from(distance(here, (x, y))) / f64::from(moves);
            Some((gain / (1.0 + travel), (x, y)))
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut reachable = Vec::new();
    for (_, (x, y)) in scored.into_iter().take(3 * PATH_TRIES) {
        if view.move_path(unit.id, x, y).is_some() {
            reachable.push((x, y));
            if reachable.len() == PATH_TRIES {
                break;
            }
        }
    }
    reachable
}

fn go_to_first(
    actor: &mut Actor<'_, '_>,
    unit: &OwnUnit,
    destinations: Vec<(i32, i32)>,
) -> Option<(i32, i32)> {
    destinations
        .into_iter()
        .find(|&(x, y)| actor.apply(Command::GoTo(unit.id, x, y)))
}

/// Whether the job is worth a turn: it can raise the tile's yield without
/// undoing other work, so a worker does not swap improvements for ever.
fn improves(view: &SeatView<'_>, unit: &OwnUnit, job: &WorkOption) -> bool {
    let Some(tile) = view.tile(unit.x, unit.y) else {
        return false;
    };
    match job.kind {
        WorkKind::Mine => !tile.irrigation && !tile.farmland,
        WorkKind::Irrigation => !tile.mine,
        WorkKind::Colony
        | WorkKind::Plant
        | WorkKind::BuildBase(Base::Fort | Base::Fortress | Base::Airstrip | Base::Airbase) => {
            false
        }
        _ => true,
    }
}

/// Workers take the job on their tile with the most food, shields and
/// commerce; with none they walk to the nearest tile in our borders that
/// lacks a road. (The scripted agent's rule; step 3 replaces it.)
fn work(actor: &mut Actor<'_, '_>, unit: &OwnUnit) {
    if unit.busy || unit.moves_left <= 0 {
        return;
    }
    let view = actor.view();
    let job = view
        .worker_jobs(unit.id)
        .into_iter()
        .filter(|job| improves(&view, unit, job))
        .min_by_key(|job| std::cmp::Reverse(job.yields));
    if let Some(job) = job {
        actor.apply(Command::Work(unit.id, job.kind));
        return;
    }
    let cities = view.cities();
    let seat = view.seat();
    let here = (unit.x, unit.y);
    let mut candidates: Vec<(i32, i32)> = (1..=SEARCH_RADIUS)
        .flat_map(|radius| ring(here, radius))
        .filter(|&(x, y)| x >= 0 && y >= 0)
        .filter(|&(x, y)| !cities.iter().any(|city| (city.x, city.y) == (x, y)))
        .filter(|&(x, y)| {
            view.tile(x, y).is_some_and(|tile| {
                tile.owner == Some(seat) && !tile.road && !tile.terrain.is_water()
            })
        })
        .collect();
    candidates.truncate(3 * PATH_TRIES);
    let reachable: Vec<(i32, i32)> = candidates
        .into_iter()
        .filter(|&(x, y)| view.move_path(unit.id, x, y).is_some())
        .take(PATH_TRIES)
        .collect();
    go_to_first(actor, unit, reachable);
}
