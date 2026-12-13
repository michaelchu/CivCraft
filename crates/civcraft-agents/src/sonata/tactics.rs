//! The tactics layer: concrete commands, unit by unit, for the jobs the plan
//! layer gave. It saves nothing of its own beyond each unit's status.

use super::Actor;
use super::campaigns;
use super::constants::{PATH_TRIES, SEARCH_RADIUS};
use super::explore;
use super::geometry::{distance, ring};
use super::heal;
use super::memory::{Goal, Memory, PlanKind, Role, Status};
use super::plans::{is_land_military, plan_settler};
use civcraft_sim::agent_api::{Base, Command, OwnUnit, SeatView, UnitId, WorkKind, WorkOption};

/// Commands for every unit: campaigns first (their units move as a force,
/// see [`campaigns::execute`]), then settlers (escorts follow them), then
/// workers and the other soldiers, and last the bombard units and aircraft
/// free to fire at enemies in reach (E18).
pub(crate) fn run(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    campaigns::execute(actor, memory);
    campaigns::bombard_outside(actor, memory);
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
        } else if unit.kind.is_military() || campaigns::is_siege(unit.kind) {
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
            plan_settler(&actor.view(), memory, unit, None);
            continue;
        };
        match goal {
            Goal::Tile(x, y) => {
                if (unit.x, unit.y) == (x, y) {
                    if found_here(actor, unit) {
                        return;
                    }
                } else if actor.view().can_found_at(x, y) {
                    if unit.moves_left <= 0 {
                        return;
                    }
                    // The order is given again each turn, even to a unit
                    // already on its way: a go-to blocked on the way keeps
                    // the unit busy without moving it. A unit that cannot
                    // take a step towards the site gives the site up.
                    if actor.apply(Command::GoTo(unit.id, x, y))
                        && let Some(moved) = own_unit(&actor.view(), unit.id)
                        && (moved.x, moved.y) != (unit.x, unit.y)
                    {
                        if (moved.x, moved.y) == (x, y) && moved.moves_left > 0 {
                            found_here(actor, &moved);
                        }
                        return;
                    }
                }
                memory.close_plan(id);
                if attempt == 0 {
                    let unreachable = (unit.x, unit.y) == (x, y) || actor.view().can_found_at(x, y);
                    plan_settler(&actor.view(), memory, unit, unreachable.then_some((x, y)));
                }
            }
            Goal::None | Goal::City(_) => {
                if !unit.busy && unit.moves_left > 0 {
                    let targets = explore::targets(&actor.view(), unit);
                    go_to_first(actor, unit, targets);
                }
                return;
            }
        }
    }
}

fn soldier(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit) {
    // Campaign units were run with their force.
    if memory
        .assignment(unit.id)
        .is_some_and(|job| job.role == Role::Campaign)
    {
        return;
    }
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
        Role::Campaign => {}
        Role::Reserve => reserve(actor, memory, unit),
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

/// The reserve waits fortified in the nearest of our cities (the strike
/// force's attackers and siege units in its staging city); ships and
/// aircraft stay where they are.
fn reserve(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit) {
    let siege = campaigns::is_siege(unit.kind);
    if !is_land_military(unit.kind) && !siege {
        if unit.kind.is_naval()
            && memory.assignment(unit.id).map(|job| job.status) != Some(Status::Fortified)
        {
            actor.apply(Command::Sentry(unit.id));
            memory.set_status(unit.id, Status::Fortified);
        }
        return;
    }
    // Wave 4A: the strike force waits in its staging city.
    if (campaigns::is_strike_kind(unit.kind) || siege)
        && let Some(staging) = campaigns::strike_staging(&actor.view(), memory)
    {
        hold(actor, memory, unit, staging);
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
/// `HUT_BONUS`, over the travel (see [`explore`]). With no frontier left in
/// reach the plan ends and the unit returns to the reserve.
fn explore(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit, plan: u16) {
    if unit.busy || unit.moves_left <= 0 {
        return;
    }
    let targets = explore::targets(&actor.view(), unit);
    if go_to_first(actor, unit, targets).is_some() {
        memory.set_status(unit.id, Status::Moving);
    } else {
        memory.close_plan(plan);
    }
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
