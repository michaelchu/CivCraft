//! Urgent reinforcement. The normal garrison pass uses straight distance and
//! keeps existing assignments. Under a warning first protect the cities that
//! could supply help, then prefer defenders with an actual route in time.

use super::Actor;
use super::constants::PATH_TRIES;
use super::defense::{CityThreat, city_defender};
use super::geometry::Grid;
use super::memory::{Memory, Role, Status};
use super::plans::{Survey, garrison_plan};
use civcraft_sim::agent_api::{
    Command, Departure, OwnUnit, SeatView, TilePos, TurnDuration, UnitId,
};
use std::cmp::Reverse;

// Threats still carry the signed ETA from the legacy forecast interface.
fn deadline(threat: &CityThreat) -> Option<TurnDuration> {
    u32::try_from(threat.war_arrival?)
        .ok()
        .map(TurnDuration::new)
}

fn urgent(threats: &[CityThreat]) -> Vec<&CityThreat> {
    let mut order: Vec<_> = threats.iter().filter(|t| t.war_arrival.is_some()).collect();
    order.sort_by(|a, b| {
        a.war_arrival
            .cmp(&b.war_arrival)
            .then(b.threat.total_cmp(&a.threat))
            .then(a.city.cmp(&b.city))
    });
    order
}

/// Keep real local defenders up to each donor's need. Units already
/// committed to a campaign are subject to the separate recall rules.
fn protect_donors(
    memory: &mut Memory,
    survey: &Survey,
    soldiers: &[&OwnUnit],
    targets: &[&CityThreat],
) {
    // A warning at a fully staffed city needs no outside help. Keep the
    // local defenders there without reallocating reserves at other cities.
    let needs_help = targets.iter().any(|target| {
        survey
            .cities
            .iter()
            .find(|c| c.id == target.city)
            .is_some_and(|c| {
                soldiers.iter().filter(|u| (u.x, u.y) == (c.x, c.y)).count() < target.need
            })
    });
    for city in &survey.cities {
        if !needs_help && !targets.iter().any(|t| t.city == city.id) {
            continue;
        }
        let Some(plan) = garrison_plan(memory, city.id) else {
            continue;
        };
        let place = (city.x, city.y);
        let mut standing: Vec<_> = soldiers
            .iter()
            .copied()
            .filter(|u| (u.x, u.y) == place)
            .collect();
        standing.sort_by_key(|u| {
            let stationed = memory
                .assignment(u.id)
                .is_some_and(|a| a.plan == Some(plan));
            (
                !stationed,
                Reverse(u.kind.stats().defense),
                Reverse(u.hp),
                u.id,
            )
        });
        let need = survey.need_of(city.id);
        let count = standing.len().min(need);
        if count == 0 {
            continue;
        }
        // Retain at most the remaining places for units still travelling.
        let travelling: Vec<_> = soldiers
            .iter()
            .copied()
            .filter(|u| {
                (u.x, u.y) != place
                    && memory
                        .assignment(u.id)
                        .is_some_and(|a| a.plan == Some(plan))
            })
            .skip(need - count)
            .map(|u| u.id)
            .collect();
        for id in travelling {
            memory.assign(id, Role::Reserve, None);
        }
        for unit in standing.into_iter().take(count) {
            memory.assign(unit.id, Role::Garrison, Some(plan));
        }
    }
}

/// The on-time shortlist is independent of garrison strength. A distant
/// strong candidate cannot take the place of a reachable weaker one.
fn rank_on_time(
    units: &[&OwnUnit],
    deadline: TurnDuration,
    mut travel: impl FnMut(UnitId) -> Option<TurnDuration>,
) -> Vec<UnitId> {
    let mut ranked: Vec<_> = units
        .iter()
        .filter_map(|unit| {
            let turns = travel(unit.id)?;
            (turns <= deadline).then(|| {
                (
                    turns,
                    Reverse(unit.kind.stats().defense),
                    Reverse(unit.hp),
                    unit.id,
                )
            })
        })
        .collect();
    ranked.sort_unstable();
    ranked.into_iter().map(|(.., id)| id).collect()
}

pub(super) fn allocate(view: &SeatView<'_>, memory: &mut Memory, survey: &Survey) {
    let targets = urgent(&survey.threats);
    if targets.is_empty() {
        return;
    }
    let grid = Grid::new(view);
    let soldiers: Vec<_> = survey
        .units
        .iter()
        .filter(|unit| city_defender(unit.kind) && unit.kind.can_fortify())
        .filter(|unit| {
            memory
                .assignment(unit.id)
                .is_none_or(|a| a.role != Role::Campaign)
        })
        .filter(|unit| view.transport_of(unit.id).is_none())
        .collect();
    protect_donors(memory, survey, &soldiers, &targets);
    for threat in targets {
        let Some(deadline) = deadline(threat) else {
            continue;
        };
        let Some(city) = survey.cities.iter().find(|c| c.id == threat.city) else {
            continue;
        };
        let Some(plan) = garrison_plan(memory, city.id) else {
            continue;
        };
        let place = (city.x, city.y);
        let assigned = |u: &&OwnUnit| {
            memory
                .assignment(u.id)
                .is_some_and(|a| a.plan == Some(plan))
        };
        let here = soldiers
            .iter()
            .copied()
            .filter(assigned)
            .filter(|u| (u.x, u.y) == place)
            .count();
        let missing = threat.need.saturating_sub(here);
        if missing == 0 {
            continue;
        }
        // Always check existing orders. Bound additional path searches, with
        // wrap-aware distance and this turn's remaining movement as the filter.
        let mut moving: Vec<_> = soldiers
            .iter()
            .copied()
            .filter(assigned)
            .filter(|u| (u.x, u.y) != place)
            .collect();
        let mut free: Vec<_> = soldiers
            .iter()
            .copied()
            .filter(|u| {
                memory
                    .assignment(u.id)
                    .is_none_or(|a| matches!(a.role, Role::Reserve | Role::Escort | Role::Explore))
            })
            .filter(|u| u.moves_left > 0 || deadline > TurnDuration::new(1))
            .collect();
        free.sort_by_key(|u| {
            let steps = grid.distance((u.x, u.y), place);
            (
                steps / u.kind.stats().moves.max(1),
                steps,
                Reverse(u.moves_left),
                u.id,
            )
        });
        let previous = moving.len();
        moving.extend(free.into_iter().take(PATH_TRIES));
        let destination = TilePos::new(city.x, city.y);
        let on_time = rank_on_time(&moving, deadline, |id| {
            view.travel_time(id, destination, Departure::CurrentTurn)
        });
        let chosen = &on_time[..on_time.len().min(missing)];
        // Keep late backup if nobody faster can fill its place. The response
        // and rush decision still count only arrivals before the deadline.
        for old in moving[..previous]
            .iter()
            .filter(|u| !chosen.contains(&u.id))
            .skip(missing - chosen.len())
        {
            memory.assign(old.id, Role::Reserve, None);
        }
        for &id in chosen {
            memory.assign(id, Role::Garrison, Some(plan));
        }
    }
}

/// Standing go-tos continue *after* the other seats act. Execute urgent
/// moves now, before deciding what the city still needs to hurry.
pub(super) fn dispatch(actor: &mut Actor<'_, '_>, memory: &mut Memory, survey: &Survey) {
    let (mut sent, mut arrived, mut refused) = (0, 0, 0);
    for threat in urgent(&survey.threats) {
        let Some(deadline) = deadline(threat) else {
            continue;
        };
        let Some(city) = survey.cities.iter().find(|c| c.id == threat.city) else {
            continue;
        };
        let Some(plan) = garrison_plan(memory, city.id) else {
            continue;
        };
        let place = (city.x, city.y);
        for unit in &survey.units {
            if (unit.x, unit.y) == place
                || unit.moves_left <= 0
                || !memory
                    .assignment(unit.id)
                    .is_some_and(|a| a.role == Role::Garrison && a.plan == Some(plan))
                || actor.view().transport_of(unit.id).is_some()
            {
                continue;
            }
            // The regular garrison pass can also assign a distant backup.
            // Leave it to normal tactics if it cannot affect this warning.
            let Some(eta) = actor.view().travel_time(
                unit.id,
                TilePos::new(city.x, city.y),
                Departure::CurrentTurn,
            ) else {
                memory.assign(unit.id, Role::Reserve, None);
                continue;
            };
            if eta > deadline {
                continue;
            }
            if actor.apply(Command::GoTo(unit.id, city.x, city.y)) {
                sent += 1;
                let there = actor
                    .view()
                    .units()
                    .iter()
                    .any(|u| u.id == unit.id && (u.x, u.y) == place);
                arrived += usize::from(there);
                memory.set_status(unit.id, if there { Status::Idle } else { Status::Moving });
            } else {
                refused += 1;
                memory.assign(unit.id, Role::Reserve, None);
            }
        }
    }
    if sent + refused > 0 {
        actor.turn.trace(
            "profile_relief",
            &format!("sent {sent} arrived {arrived} refused {refused}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::Turn;
    use civcraft_sim::agent_api::UnitKind;
    fn soldier(id: u32) -> OwnUnit {
        OwnUnit {
            id: UnitId::new(id),
            kind: UnitKind::Warrior,
            x: 0,
            y: 0,
            hp: 2,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        }
    }

    #[test]
    fn a_late_or_blocked_garrison_cannot_crowd_out_a_timely_one() {
        let mut strong = soldier(1);
        strong.hp = 5;
        let early = soldier(2);
        let blocked = soldier(3);
        let other = soldier(4);
        let soldiers = [&strong, &early, &blocked, &other];
        let travel = |id: UnitId| match id.get() {
            1 => Some(TurnDuration::new(2)),
            3 => None,
            _ => Some(TurnDuration::new(1)),
        };
        assert_eq!(
            rank_on_time(&soldiers, TurnDuration::new(1), travel),
            vec![early.id, other.id]
        );
        assert_eq!(
            rank_on_time(&soldiers, TurnDuration::new(2), travel),
            vec![early.id, other.id, strong.id]
        );
    }

    #[test]
    fn protect_the_donors_last_defender_only_when_another_city_needs_help() {
        use crate::sonata::memory::{Goal, PlanKind};
        use civcraft_sim::agent_api::{Building, CityId, OwnCity, Production};
        let mut memory = Memory::default();
        let donor = CityId::new(1);
        let plan = memory
            .open_plan(PlanKind::Garrison, Goal::City(donor), Turn::new(10))
            .unwrap();
        let crisis = memory
            .open_plan(
                PlanKind::Garrison,
                Goal::City(CityId::new(2)),
                Turn::new(10),
            )
            .unwrap();
        let local = soldier(1);
        let mut distant = soldier(2);
        distant.x = 8;
        let mut guard = soldier(3);
        guard.x = 4;
        memory.assign(guard.id, Role::Garrison, Some(crisis));
        memory.assign(local.id, Role::Reserve, None);
        memory.assign(distant.id, Role::Garrison, Some(plan));
        let mut survey = Survey::default();
        let city = |id, x| OwnCity {
            id,
            x,
            y: 0,
            size: 2,
            production: Production::Building(Building::COINAGE),
            build_choices: vec![],
        };
        survey
            .cities
            .extend([city(donor, 0), city(CityId::new(2), 4)]);
        survey.threats.push(CityThreat {
            city: CityId::new(2),
            war_arrival: Some(1),
            threat: 0.5,
            arrival: Some(1),
            need: 1,
            front: 2,
            adjusted_garrison: false,
        });
        let targets = urgent(&survey.threats);
        protect_donors(&mut memory, &survey, &[&local, &distant, &guard], &targets);
        assert_eq!(memory.plan(plan).unwrap().units, vec![distant.id]);
        assert_eq!(memory.assignment(local.id).unwrap().role, Role::Reserve);

        memory.unassign(guard.id);
        memory.assign(local.id, Role::Garrison, Some(crisis));
        protect_donors(&mut memory, &survey, &[&local, &distant], &targets);
        assert_eq!(memory.plan(plan).unwrap().units, vec![local.id]);
        assert!(memory.plan(crisis).unwrap().units.is_empty());
        assert_eq!(memory.assignment(distant.id).unwrap().role, Role::Reserve);
    }

    #[test]
    fn immediate_warnings_come_before_larger_later_threats() {
        use civcraft_sim::agent_api::CityId;
        let threat = |city, war_arrival, threat| CityThreat {
            city: CityId::new(city),
            war_arrival,
            threat,
            arrival: war_arrival,
            need: 3,
            front: 2,
            adjusted_garrison: false,
        };
        let warnings = [
            threat(2, Some(2), 8.0),
            threat(1, Some(1), 2.0),
            threat(3, None, 10.0),
        ];
        let order: Vec<_> = urgent(&warnings).iter().map(|t| t.city.get()).collect();
        assert_eq!(order, [1, 2]);
    }
}
