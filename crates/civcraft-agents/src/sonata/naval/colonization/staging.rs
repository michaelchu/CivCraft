//! Match work to a single origin. Never draft a city's required garrison,
//! duplicate a newly completed order in a prompt, or split the crossing.
use super::{
    Actor, CityId, Command, Memory, Mission, OwnCity, SeatView, Stage, Survey, Tile, UnitId,
    UnitKind, own, sites,
};
use crate::sonata::{
    campaigns::Land,
    defense,
    memory::{PlanKind, Role, Status},
    naval::{Reached, Sea, VOYAGE_MAX_RISK, claim, danger, free_ships, release, reserved},
    plans::{
        best_defender, can_spare, cheapest_unit, citizens_free, is_land_military, is_settler,
        settler_leaves,
    },
};
use civcraft_sim::agent_api::{OwnUnit, Production};
use std::cmp::Reverse;

fn carries_party(kind: UnitKind) -> bool {
    kind.is_naval()
        && kind.transport_capacity() >= 2
        && kind.can_carry(UnitKind::Settler)
        && kind.can_carry(UnitKind::Spearman)
}

fn escort(kind: UnitKind) -> bool {
    is_land_military(kind)
        && kind.can_fortify()
        && kind.stats().defense > 0
        && kind.transport_capacity() == 0
}

pub(super) fn carrier(city: &OwnCity) -> Option<UnitKind> {
    city.build_choices
        .iter()
        .filter_map(|p| match *p {
            Production::Unit(k) if carries_party(k) => Some(k),
            _ => None,
        })
        .min_by_key(|k| (k.stats().cost, -k.stats().moves, k.index()))
}

// Prefer an empty, locally available transport to building a second one.
// A slower or earlier hull may only take the job if it can sail the charted route.
pub(super) fn nearby_ship(
    view: &SeatView<'_>,
    ships: &[OwnUnit],
    reached: &Reached,
    anchor: Tile,
    kind: UnitKind,
) -> Option<UnitId> {
    let planned = view.sea_safety(kind);
    let distance = reached.get(&anchor)?.0;
    ships
        .iter()
        .filter(|u| carries_party(u.kind))
        .filter_map(|u| {
            let steps = reached.get(&(u.x, u.y))?.0;
            let safety = view.sea_safety(u.kind);
            let compatible = (!planned.sea || safety.sea) && (!planned.ocean || safety.ocean);
            if !compatible
                && ![anchor, (u.x, u.y)].into_iter().all(|at| {
                    Sea::route(reached, at).is_some_and(|path| {
                        path.iter().all(|&(x, y)| {
                            view.tile(x, y)
                                .is_some_and(|tile| safety.allows(tile.terrain))
                        })
                    })
                })
            {
                return None;
            }
            let moves = u.kind.stats().moves.max(1);
            (steps <= 7 * moves && distance <= 12 * moves).then_some((steps, Reverse(u.hp), u.id))
        })
        .min()
        .map(|(_, _, id)| id)
}

fn affordable(memory: &Memory, survey: &Survey, city: &OwnCity) -> Option<UnitKind> {
    let kind = cheapest_unit(city, is_settler)?;
    (citizens_free(memory, survey, city)
        && can_spare(survey, city, kind, settler_leaves(memory, survey))
        && survey.can_train(city.id, kind))
    .then_some(kind)
}

pub(super) fn supplier(
    memory: &Memory,
    survey: &Survey,
    land: &Land,
    port: &OwnCity,
) -> Option<CityId> {
    let origin = (port.x, port.y);
    let local = |where_| {
        land.component(where_) == land.component(origin)
            && survey.grid.distance(where_, origin) <= 7
    };
    if survey
        .units
        .iter()
        .any(|u| is_settler(u.kind) && local((u.x, u.y)))
    {
        return Some(port.id);
    }
    survey
        .cities
        .iter()
        .filter(|c| local((c.x, c.y)) && !survey.at_risk(c.id) && !survey.threatened(c.id))
        .filter_map(|c| {
            let kind = affordable(memory, survey, c)?;
            let state = survey.state(c.id)?;
            let steps = survey.grid.distance((c.x, c.y), origin);
            let rate = state.shield_surplus.max(1);
            let delay = (kind.stats().cost + rate - 1) / rate + steps;
            (delay <= super::STALLED as i32 + 3).then_some((
                c.production != Production::Unit(kind),
                delay + 6 * i32::from(c.id == port.id),
                c.id,
            ))
        })
        .min()
        .map(|(_, _, id)| id)
}

/// A production prompt can arrive after completion but before the next
/// reservation pass. Check the live unit list as well as the saved slots.
pub(crate) fn order(memory: &Memory, survey: &Survey, city: &OwnCity) -> Option<UnitKind> {
    let m = memory.maritime.colonies.mission.as_ref()?;
    if m.stage != Stage::Muster
        || m.overdue(survey.turn)
        || memory.relief_due
        || (city.id != m.port && city.id != m.supplier)
    {
        return None;
    }
    let waiting = |test: fn(UnitKind) -> bool| {
        survey.units.iter().any(|u| {
            (u.x, u.y) == (city.x, city.y) && test(u.kind) && memory.assignment(u.id).is_none()
        })
    };
    if m.port == city.id
        && m.ship.is_none()
        && !waiting(carries_party)
        && let Some(kind) = carrier(city)
    {
        return Some(kind);
    }
    if m.ship.is_none()
        && !survey
            .cities
            .iter()
            .any(|c| c.id == m.port && hull_queued(c))
    {
        return None;
    }
    if m.supplier == city.id
        && m.founder.is_none()
        && !waiting(is_settler)
        && let Some(kind) = affordable(memory, survey, city)
    {
        return Some(kind);
    }
    if m.port == city.id && m.guard.is_none() && !waiting(escort) {
        return best_defender(city).filter(|&kind| escort(kind));
    }
    None
}

fn hull_queued(port: &OwnCity) -> bool {
    matches!(port.production, Production::Unit(kind) if carries_party(kind))
}

fn holds_home(
    memory: &Memory,
    view: &SeatView<'_>,
    survey: &Survey,
    units: &[OwnUnit],
    place: Tile,
    depart: Option<UnitId>,
) -> bool {
    let Some(city) = survey.cities.iter().find(|c| (c.x, c.y) == place) else {
        return true;
    };
    units
        .iter()
        .filter(|u| {
            Some(u.id) != depart
                && (u.x, u.y) == place
                && escort(u.kind)
                && !reserved(memory, u.id)
                && memory
                    .assignment(u.id)
                    .is_some_and(|a| matches!(a.role, Role::Garrison | Role::Reserve))
                && view.transport_of(u.id).is_none()
        })
        .count()
        >= survey.need_of(city.id)
}

impl Mission {
    fn recruit(
        &mut self,
        actor: &mut Actor<'_, '_>,
        memory: &mut Memory,
        survey: &Survey,
        port: &OwnCity,
    ) {
        let view = actor.view();
        let at = (port.x, port.y);
        let units = view.units();
        let before = (self.ship, self.founder, self.guard);
        if self.ship.is_none()
            && let Some(kind) = carrier(port)
        {
            let ships = free_ships(&view, memory);
            if ships.iter().any(|u| carries_party(u.kind)) {
                let reached = sites::waters(&view, kind).charted(&view, kind, at, sites::MAX_STEPS);
                self.ship = nearby_ship(&view, &ships, &reached, self.anchor, kind);
            }
        }
        if let Some(ship) = self.ship {
            claim(memory, ship);
        } else if !hull_queued(port) {
            // A proposal waiting behind an investment must not immobilize
            // citizens or a defender for the lifetime of that investment.
            return;
        }
        let near = |u: &&OwnUnit| {
            survey.grid.distance((u.x, u.y), at) <= 7 && view.transport_of(u.id).is_none()
        };
        let eta = |u: &OwnUnit| {
            if (u.x, u.y) == at {
                Some(0)
            } else {
                view.travel_turns(u.id, port.x, port.y)
                    .filter(|n| (0..=8).contains(n))
            }
        };
        if self.founder.is_none() {
            self.founder = units
                .iter()
                .filter(|u| is_settler(u.kind))
                .filter(near)
                .filter_map(|u| Some((eta(u)?, u.id)))
                .min()
                .map(|(_, id)| id);
            if let Some(id) = self.founder {
                if let Some(plan) = memory.plan_of(id).filter(|p| p.kind == PlanKind::Settle) {
                    memory.close_plan(plan.id);
                }
                memory.unassign(id);
            }
        }
        if self.guard.is_none() {
            let ship = self
                .ship
                .and_then(|id| own(&view, id))
                .map(|u| u.kind)
                .or_else(|| carrier(port));
            let pool: Vec<_> = units
                .iter()
                .filter(|u| {
                    !reserved(memory, u.id)
                        && memory.director.fronts.post(u.id).is_none()
                        && memory
                            .assignment(u.id)
                            .is_some_and(|a| a.role == Role::Reserve && a.status != Status::Healing)
                        && escort(u.kind)
                        && view.transport_of(u.id).is_none()
                })
                .collect();
            let home = defense::guarded_units(survey.grid, &memory.home_guard, &pool);
            self.guard = pool
                .into_iter()
                .filter(|u| {
                    !home.contains(&u.id)
                        && u.hp * 2 > u.kind.stats().hp
                        && ship.is_some_and(|k| k.can_carry(u.kind))
                })
                .filter(near)
                .filter(|u| holds_home(memory, &view, survey, &units, (u.x, u.y), Some(u.id)))
                .filter_map(|u| Some((eta(u)?, Reverse(u.kind.stats().defense), u.id)))
                .min()
                .map(|(_, _, id)| id);
            if let Some(id) = self.guard {
                claim(memory, id);
            }
        }
        if before != (self.ship, self.founder, self.guard) {
            self.transition(actor, Stage::Muster);
        }
    }

    /// Return true only after both passengers are on the same available
    /// ship and the departure route is safe.
    pub(super) fn assemble(
        &mut self,
        actor: &mut Actor<'_, '_>,
        memory: &mut Memory,
        survey: &Survey,
    ) -> bool {
        let Some(port) = survey.cities.iter().find(|c| c.id == self.port) else {
            return false;
        };
        self.recruit(actor, memory, survey, port);
        let at = (port.x, port.y);
        for id in [self.guard, self.founder, self.ship].into_iter().flatten() {
            let Some(u) = own(&actor.view(), id) else {
                continue;
            };
            if u.busy || actor.view().is_sentry(id) {
                actor.apply(Command::Wake(id));
            }
            let from = (u.x, u.y);
            if from == at || u.moves_left <= 0 {
                continue;
            }
            if self.ship == Some(id) {
                let sea = sites::waters(&actor.view(), u.kind);
                if let Some(path) = Sea::route(
                    &sea.charted(&actor.view(), u.kind, from, sites::MAX_STEPS),
                    at,
                ) && danger(&actor.view(), survey.grid, &path, Some((u.kind, u.hp)))
                    <= VOYAGE_MAX_RISK
                {
                    let _ = self.travel(actor, &u, &path);
                }
            } else if actor.view().transport_of(id).is_none() {
                actor.apply(Command::GoTo(id, port.x, port.y));
            }
            if own(&actor.view(), id).is_some_and(|after| (after.x, after.y) != from) {
                self.progress = survey.turn;
            }
        }
        let (Some(ship), Some(guard), Some(founder)) = (self.ship, self.guard, self.founder) else {
            if survey.turn.saturating_sub(self.progress).is_multiple_of(6) {
                actor.turn.trace(
                    "colony_wait",
                    &format!(
                        "port={} need_ship={} need_settler={} need_guard={}",
                        self.port.get(),
                        self.ship.is_none(),
                        self.founder.is_none(),
                        self.guard.is_none()
                    ),
                );
            }
            return false;
        };
        let view = actor.view();
        if ![ship, guard, founder]
            .iter()
            .all(|&id| own(&view, id).is_some_and(|u| (u.x, u.y) == at))
            || !holds_home(memory, &view, survey, &view.units(), at, Some(guard))
        {
            return false;
        }
        // The boarding command selects the first compatible carrier. An Army can
        // accept the guard irreversibly. Check both passenger targets
        // before boarding anyone. Another available ship in port is fine.
        let Some(selected) = view.boarding_target(founder) else {
            return false;
        };
        if view.boarding_target(guard) != Some(selected) {
            return false;
        }
        let vessel = if selected == ship {
            own(&view, ship)
        } else {
            free_ships(&view, memory)
                .into_iter()
                .find(|u| u.id == selected && carries_party(u.kind))
        };
        let Some(vessel) = vessel else { return false };
        let sea = sites::waters(&view, vessel.kind);
        let Some(path) = Sea::route(
            &sea.charted(&view, vessel.kind, at, sites::MAX_STEPS),
            self.anchor,
        ) else {
            return false;
        };
        if danger(&view, survey.grid, &path, Some((vessel.kind, vessel.hp))) > VOYAGE_MAX_RISK {
            return false;
        }
        if selected != ship {
            release(memory, ship);
            claim(memory, selected);
            self.ship = Some(selected);
            if view.is_sentry(selected) {
                actor.apply(Command::Wake(selected));
            }
        }
        for id in [founder, guard] {
            if actor.view().boarding_target(id) != Some(selected)
                || !actor.apply(Command::BoardOrDeboard(id))
                || actor.view().transport_of(id) != Some(selected)
            {
                for other in [founder, guard] {
                    if actor.view().transport_of(other).is_some() {
                        actor.apply(Command::BoardOrDeboard(other));
                    }
                }
                return false;
            }
        }
        self.transition(actor, Stage::Sailing);
        true
    }
}

#[test]
fn a_civilian_hull_needs_two_real_cargo_slots_and_a_land_guard() {
    assert!(carries_party(UnitKind::Galley));
    assert!(carries_party(UnitKind::Caravel));
    assert!(!carries_party(UnitKind::Frigate));
    assert!(!escort(UnitKind::Galley));
    assert!(escort(UnitKind::Spearman));
    assert!(!escort(UnitKind::Settler));
}
