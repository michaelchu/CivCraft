//! The tactics layer: concrete commands, unit by unit, for the jobs the plan
//! layer gave. It saves nothing of its own beyond each unit's status.

use super::Actor;
use super::campaigns;
use super::civilization::Strategy;
use super::constants::{PATH_TRIES, SEARCH_RADIUS, WORKER_DANGER_STEPS};
use super::explore;
use super::geometry::Grid;
use super::heal;
use super::memory::{Goal, Memory, PlanId, PlanKind, Role, Status};
use super::plans::{is_land_military, plan_settler};
use super::sites::site_still_good;
use civcraft_sim::agent_api::{Command, OwnUnit, Pact, SeatView, UnitId, WorkKind, WorkOption};

/// Commands for every unit: campaigns first (their units move as a force,
/// see [`campaigns::execute`]), then settlers (escorts follow them), then
/// workers and the other soldiers, and last the bombard units and aircraft
/// free to fire at enemies in reach (E18).
pub(crate) fn run(actor: &mut Actor<'_, '_>, memory: &mut Memory) {
    campaigns::execute(actor, memory);
    campaigns::bombard_outside(actor, memory);
    let units = actor.view().units();
    let (settlers, others): (Vec<&OwnUnit>, Vec<&OwnUnit>) = units
        .iter()
        .filter(|unit| {
            !super::naval::reserved(memory, unit.id)
                && (!memory.director.enabled || actor.view().transport_of(unit.id).is_none())
        })
        .partition(|unit| unit.kind.stats().can_found);
    for unit in settlers {
        if let Some(unit) = own_unit(&actor.view(), unit.id) {
            settle(actor, memory, &unit);
        }
    }
    let assigned = connect_input(actor, memory);
    let mut crew =
        super::economy::work::Crew::for_seat(&actor.view(), memory, assigned.map(|(_, tile)| tile));
    let strategy = Strategy::read(&actor.view());
    for unit in others {
        if Some(unit.id) == assigned.map(|(id, _)| id) {
            continue;
        }
        let Some(unit) = own_unit(&actor.view(), unit.id) else {
            continue;
        };
        if actor.view().can_start_age_of_science(unit.id) {
            // Born in the capital, a Scientific Leader is spent where he stands.
            actor.apply(Command::StartAgeOfScience(unit.id));
        } else if unit.kind.stats().can_work {
            work(actor, &unit, &strategy, crew.as_mut());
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
    let mut unit = unit.clone();
    for attempt in 0..2 {
        let plan = memory
            .plan_of(unit.id)
            .filter(|plan| plan.kind == PlanKind::Settle)
            .map(|plan| (plan.id, plan.goal, plan.phase));
        let Some((id, goal, failures)) = plan else {
            plan_settler(&actor.view(), memory, &unit, None);
            continue;
        };
        match goal {
            Goal::Tile(x, y)
                if at_war(&actor.view()) && !site_still_good(&actor.view(), memory, (x, y)) =>
            {
                memory.close_plan(id);
                // Wave 12 (review finding 2): the go-to towards the site
                // given up would carry the settler on after our turn, when
                // the game follows standing orders.
                unit = stop(actor, &unit);
                if attempt == 0 {
                    plan_settler(&actor.view(), memory, &unit, Some(((x, y), 1)));
                }
            }
            Goal::Tile(x, y) => {
                if (unit.x, unit.y) == (x, y) {
                    // Refused where our own check allows it and the unit
                    // can still act: a city we cannot see stands too near.
                    let surprise = unit.moves_left > 0 && actor.view().can_found_at(x, y);
                    if found_here(actor, &unit) {
                        return;
                    }
                    if surprise {
                        for suspect in super::sites::suspect_cities(&actor.view(), (x, y)) {
                            memory.note_refused_site(suspect);
                        }
                        actor.turn.trace(
                            "site_refused",
                            &format!("({x}, {y}) unit {}", unit.id.get()),
                        );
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
                unit = stop(actor, &unit);
                if attempt == 0 {
                    let unreachable = (unit.x, unit.y) == (x, y) || actor.view().can_found_at(x, y);
                    plan_settler(
                        &actor.view(),
                        memory,
                        &unit,
                        unreachable.then_some(((x, y), failures.saturating_add(1))),
                    );
                }
            }
            Goal::None | Goal::City(_) => {
                // Wave 8C: at war a settler with no safe site waits in the
                // nearest of our cities rather than walking into the fog.
                if at_war(&actor.view()) {
                    shelter(actor, &unit);
                } else if !unit.busy && unit.moves_left > 0 {
                    let targets = explore::targets(&actor.view(), &unit);
                    go_to_first(actor, &unit, targets);
                }
                return;
            }
        }
    }
}

/// Whether we are at war with anyone.
fn at_war(view: &SeatView<'_>) -> bool {
    view.relations()
        .iter()
        .any(|relation| relation.pact == Pact::War)
}

/// Wave 12: cancels the unit's standing order (a go-to towards a site
/// given up) and returns it as the view now shows it.
fn stop(actor: &mut Actor<'_, '_>, unit: &OwnUnit) -> OwnUnit {
    if unit.busy {
        actor.apply(Command::CancelOrder(unit.id));
    }
    own_unit(&actor.view(), unit.id).unwrap_or_else(|| unit.clone())
}

/// Wave 8C: walks a civilian to the nearest of our cities and leaves it
/// there. Wave 12: a go-to it still follows (towards a site given up on an
/// earlier turn, or out of the city) is cancelled first, so the game does
/// not carry it on after our turn.
fn shelter(actor: &mut Actor<'_, '_>, unit: &OwnUnit) {
    let in_city = actor
        .view()
        .cities()
        .iter()
        .any(|city| (city.x, city.y) == (unit.x, unit.y));
    // A new go-to replaces the old one; without one, the old is cancelled.
    if in_city || unit.moves_left <= 0 || flee(actor, unit).is_none() {
        stop(actor, unit);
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
    match (job.role, job.plan) {
        (Role::Garrison, Some(id)) => {
            let city = memory.plan(id).and_then(|plan| match plan.goal {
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
        (Role::Explore, Some(id)) => explore(actor, memory, unit, id),
        (Role::Escort, Some(id)) => escort(actor, memory, unit, id),
        (Role::Campaign, _) => {}
        (Role::Reserve, _) => reserve(actor, memory, unit),
        (_, None) => memory.unassign(unit.id),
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
    // An active regional post has first call on this uncommitted reserve,
    // even when a peacetime objective outlived a declaration this turn.
    if memory.director.enabled
        && let Some(home) = memory.director.fronts.post(unit.id)
    {
        hold(actor, memory, unit, home);
        return;
    }
    // Wave 4A: the strike force waits in its staging city.
    if (campaigns::can_assault(unit.kind, memory.director.enabled) || siege)
        && let Some(staging) = campaigns::strike_staging(&actor.view(), memory, unit)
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
    if ((memory.profile.planning.wartime
        && (memory.wartime.recovering || memory.wartime.critical || memory.relief_due))
        || (memory.director.enabled && memory.director.fronts.threatened_fronts() > 0))
        && unit.can_attack
        && unit.moves_left > 0
        && !unit.busy
        && campaigns::can_assault(unit.kind, memory.director.enabled)
        && let Some((step, enemy)) = intercept(&actor.view(), memory, unit)
        && actor.apply(Command::MoveByDirection(unit.id, step))
    {
        actor.turn.trace(
            "reserve_intercept",
            &format!("unit {} enemy {}", unit.id.get(), enemy.get()),
        );
        return;
    }
    let grid = Grid::new(&actor.view());
    let nearest = cities
        .iter()
        .map(|city| {
            (
                grid.distance(here, (city.x, city.y)),
                city.id,
                (city.x, city.y),
            )
        })
        .min();
    if let Some((_, _, place)) = nearest {
        hold(actor, memory, unit, place);
    }
}

/// Follows the settler the escort guards.
fn escort(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit, plan: PlanId) {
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
fn explore(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit, plan: PlanId) {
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
        WorkKind::Mine => !tile.irrigation,
        WorkKind::Irrigation => !tile.mine,
        WorkKind::Colony | WorkKind::Plant | WorkKind::BuildBase(_) => false,
        _ => true,
    }
}

/// Wave 7B: a seen land attacker of a nation at war with us (one we have
/// no relation with counts, as the barbarians do) and the tiles it could
/// step onto before our next move: its moves plus `WORKER_DANGER_STEPS`.
fn worker_threats(view: &SeatView<'_>) -> Vec<((i32, i32), i32)> {
    let relations = view.relations();
    let seat = view.seat();
    view.seen_units()
        .into_iter()
        .filter(|enemy| enemy.owner != seat && is_land_military(enemy.kind))
        .filter(|enemy| enemy.kind.stats().attack > 0)
        .filter(|enemy| {
            relations
                .iter()
                .find(|rel| rel.rival == enemy.owner)
                .is_none_or(|rel| rel.pact == Pact::War && rel.master != Some(seat))
        })
        .map(|enemy| {
            (
                (enemy.x, enemy.y),
                enemy.kind.stats().moves.max(1) + WORKER_DANGER_STEPS,
            )
        })
        .collect()
}

/// Wave 7B: whether a worker on `tile` could be captured before our next
/// move: no city of ours and none of our soldiers with a defence stand
/// there, and a seen enemy (`worker_threats`) could reach it. In the
/// 12-seed games two seeds lost 27 and 55 Workers to the same few enemy
/// units, each rebuilt for a citizen of a young city.
fn exposed(
    view: &SeatView<'_>,
    grid: Grid,
    threats: &[((i32, i32), i32)],
    tile: (i32, i32),
) -> bool {
    if threats.is_empty() || view.cities().iter().any(|city| (city.x, city.y) == tile) {
        return false;
    }
    let guarded = view.units().iter().any(|own| {
        (own.x, own.y) == tile && is_land_military(own.kind) && own.kind.stats().defense > 0
    });
    !guarded
        && threats
            .iter()
            .any(|&(enemy, reach)| grid.distance(enemy, tile) <= reach)
}

/// Wave 7B: walks an exposed worker to the nearest of our cities it can
/// reach (the nearest few by distance are tried). Wave 8C: the one it
/// reaches soonest by its route, not by distance: a city across a river or
/// hills kept Workers walking for four turns in sight of the enemy.
fn flee(actor: &mut Actor<'_, '_>, unit: &OwnUnit) -> Option<(i32, i32)> {
    let view = actor.view();
    let grid = Grid::new(&view);
    let here = (unit.x, unit.y);
    let mut cities: Vec<(i32, (i32, i32))> = view
        .cities()
        .iter()
        .map(|city| (grid.distance(here, (city.x, city.y)), (city.x, city.y)))
        .collect();
    cities.sort();
    let mut places: Vec<((i32, i32), (i32, i32))> = cities
        .into_iter()
        .take(PATH_TRIES)
        .map(|(distance, place)| {
            let turns = view
                .travel_turns(unit.id, place.0, place.1)
                .unwrap_or(i32::MAX);
            ((turns, distance), place)
        })
        .collect();
    places.sort();
    go_to_first(
        actor,
        unit,
        places.into_iter().map(|(_, place)| place).collect(),
    )
}

/// Divert at most one worker, never an exposed worker or an active job.
/// In sight of enemies the same one-turn restriction applies as in work().
fn connect_input(actor: &mut Actor<'_, '_>, memory: &Memory) -> Option<(UnitId, (i32, i32))> {
    let view = actor.view();
    let workers: Vec<_> = view
        .units()
        .into_iter()
        .filter(|u| u.kind.stats().can_work)
        .collect();
    if !workers.iter().any(|u| !u.busy && u.moves_left > 0) {
        return None;
    }
    let (target, resource) = super::resources::project_for(&view, memory)?;
    let grid = Grid::new(&view);
    let threats = worker_threats(&view);
    if exposed(&view, grid, &threats, target)
        || workers.iter().any(|u| u.busy && (u.x, u.y) == target)
    {
        return None;
    }
    let mut candidates: Vec<_> = workers
        .iter()
        .filter(|u| {
            !u.busy
                && u.moves_left > 0
                && grid.distance((u.x, u.y), target) <= SEARCH_RADIUS
                && !exposed(&view, grid, &threats, (u.x, u.y))
        })
        .collect();
    candidates.sort_by_key(|u| (grid.distance((u.x, u.y), target), u.id));
    let (x, y) = target;
    let command = candidates.into_iter().take(PATH_TRIES).find_map(|u| {
        if (u.x, u.y) == target {
            view.worker_jobs(u.id)
                .iter()
                .any(|job| job.kind == WorkKind::Road)
                .then_some((u.id, Command::Work(u.id, WorkKind::Road), "road"))
        } else {
            view.travel_turns(u.id, x, y)
                .filter(|&turns| threats.is_empty() || turns <= 1)
                .map(|_| (u.id, Command::GoTo(u.id, x, y), "move"))
        }
    })?;
    let (id, order, action) = command;
    if actor.apply(order) {
        actor.turn.trace(
            "resource_project",
            &format!("resource={resource:?} x={x} y={y} action={action}"),
        );
        Some((id, target))
    } else {
        None
    }
}

/// Score the extra output delivered during two review intervals. Worker
/// speed and government penalties are already reflected by SeatView. Keep
/// the ordinary yield ordering on ties or when no specialization applies.
fn work_priority(
    strategy: &Strategy,
    now: (i32, i32, i32),
    job: &WorkOption,
) -> (i32, (i32, i32, i32)) {
    let (food, shields, trade) = job.yields;
    let gain = (food - now.0) * if strategy.agricultural { 5 } else { 3 }
        + (shields - now.1) * if strategy.industrious { 4 } else { 2 }
        + trade
        - now.2;
    let productive = (2 * super::constants::REVIEW_TURNS as i32 - job.turns).max(1);
    (productive * gain, job.yields)
}

/// Workers take the job on their tile with the most food, shields and
/// commerce; with none they walk to the nearest tile in our borders that
/// lacks a road. (The scripted agent's rule; step 3 replaces it.) Wave 7B:
/// a worker an enemy at war with us could capture walks to the nearest of
/// our cities instead, and none starts a job or walks to a tile so exposed.
fn work(
    actor: &mut Actor<'_, '_>,
    unit: &OwnUnit,
    strategy: &Strategy,
    crew: Option<&mut super::economy::work::Crew>,
) {
    if unit.moves_left <= 0 {
        return;
    }
    let view = actor.view();
    let grid = Grid::new(&view);
    let threats = worker_threats(&view);
    let here = (unit.x, unit.y);
    if exposed(&view, grid, &threats, here) {
        flee(actor, unit);
        return;
    }
    if unit.busy {
        return;
    }
    let jobs = view.worker_jobs(unit.id);
    let now = (jobs.len() > 1 && (strategy.industrious || strategy.agricultural || crew.is_some()))
        .then(|| view.tile_yield(unit.x, unit.y))
        .flatten()
        .map(|tile| tile.now);
    let job = jobs
        .into_iter()
        .filter(|job| improves(&view, unit, job))
        .min_by_key(|job| {
            std::cmp::Reverse(now.map_or((0, job.yields), |base| {
                crew.as_ref()
                    .and_then(|c| c.priority(here, base, job))
                    .unwrap_or_else(|| work_priority(strategy, base, job))
            }))
        });
    if let Some(job) = job {
        if actor.apply(Command::Work(unit.id, job.kind))
            && let Some(crew) = crew
        {
            crew.reserve(here);
        }
        return;
    }
    let cities = view.cities();
    let seat = view.seat();
    let mut candidates: Vec<(i32, i32)> = (1..=SEARCH_RADIUS)
        .flat_map(|radius| grid.ring(here, radius))
        .filter(|&(x, y)| !cities.iter().any(|city| (city.x, city.y) == (x, y)))
        .filter(|&(x, y)| {
            view.tile(x, y).is_some_and(|tile| {
                tile.owner == Some(seat) && !tile.road && !tile.terrain.is_water()
            })
        })
        .filter(|&tile| !exposed(&view, grid, &threats, tile))
        .collect();
    if let Some(crew) = &crew {
        crew.rank(grid, here, &mut candidates);
    }
    candidates.truncate(3 * PATH_TRIES);
    // Wave 8C: with an enemy in sight, only a tile reached this turn: a
    // longer walk stops on tiles the check above never saw, and in seed 7
    // the same Archer beside such a stop took five Workers in seven turns.
    let wartime = !threats.is_empty();
    let reachable: Vec<(i32, i32)> = candidates
        .into_iter()
        .filter(|&(x, y)| {
            if wartime {
                view.travel_turns(unit.id, x, y)
                    .is_some_and(|turns| turns <= 1)
            } else {
                view.move_path(unit.id, x, y).is_some()
            }
        })
        .take(PATH_TRIES)
        .collect();
    if let Some(target) = go_to_first(actor, unit, reachable)
        && let Some(crew) = crew
    {
        crew.reserve(target);
    }
}

/// A mobile field reserve can catch a lone invader threatening a friendly
/// city without launching a conquest campaign. Never pull a unit out of a
/// city, interrupt a go-to or attack into a stack. Leave city sorties to E7.
fn intercept(view: &SeatView<'_>, memory: &Memory, unit: &OwnUnit) -> Option<(usize, UnitId)> {
    if view.transport_of(unit.id).is_some() {
        return None;
    }
    let grid = Grid::new(view);
    let here = (unit.x, unit.y);
    let seen = view.seen_units();
    let cities = view.cities();
    let known = view.known_cities();
    for enemy in &seen {
        let tile = (enemy.x, enemy.y);
        if enemy.owner == view.seat()
            || !campaigns::land_military(enemy.kind)
            || grid.distance(here, tile) != 1
            || !campaigns::at_war_with(view, enemy.owner)
            || !cities
                .iter()
                .any(|city| grid.distance((city.x, city.y), tile) == 1)
            || known.iter().any(|city| (city.x, city.y) == tile)
            || seen.iter().any(|other| {
                other.id != enemy.id
                    && other.owner != view.seat()
                    && grid.distance((other.x, other.y), tile) <= 1
            })
        {
            continue;
        }
        let Some(odds) = view.combat_odds(unit.id, enemy.id) else {
            continue;
        };
        if campaigns::should_attack(
            odds.attacker_wins,
            f64::from(enemy.kind.stats().cost),
            campaigns::value_self(unit.kind, unit.hp),
            memory.profile.defense.counter_min_odds,
        ) && let Some(direction) = campaigns::direction(view, here, tile)
        {
            return Some((direction, enemy.id));
        }
    }
    None
}

#[test]
fn workers_compare_real_output_and_completion_time() {
    let farm = Strategy {
        agricultural: true,
        ..Strategy::default()
    };
    let industry = Strategy {
        industrious: true,
        ..Strategy::default()
    };
    let irrigate = WorkOption {
        kind: WorkKind::Irrigation,
        turns: 3,
        yields: (3, 0, 0),
    };
    let mine = WorkOption {
        kind: WorkKind::Mine,
        turns: 4,
        yields: (2, 1, 0),
    };
    let rank = |policy: &Strategy, job: &WorkOption| work_priority(policy, (2, 0, 0), job);
    assert!(rank(&farm, &irrigate) > rank(&farm, &mine));
    assert!(rank(&industry, &mine) > rank(&industry, &irrigate));
    assert!(rank(&industry, &WorkOption { turns: 12, ..mine }) < rank(&industry, &irrigate));
    assert!(
        rank(
            &farm,
            &WorkOption {
                yields: (2, 0, 0),
                ..irrigate
            }
        ) < rank(&farm, &mine)
    );
}
