//! Wounded units (design E19).
//!
//! A unit below `HEAL_AT` of its hit points that is not needed this turn
//! heals: where it stands in one of our cities or a fortress, otherwise in
//! the nearest of our cities within `HEAL_TRAVEL_MAX` turns, otherwise where
//! it stands. It keeps its assignment with the status `Healing` and rejoins
//! its job at `HEAL_DONE`.
//!
//! A garrison's unit is not moved: it heals in its city, or walks there.
//! (No attack is planned yet, so no unit is "needed" for one.)

use super::Actor;
use super::constants::{HEAL_AT, HEAL_DONE, HEAL_TRAVEL_MAX, PATH_TRIES};
use super::geometry::Grid;
use super::memory::{Memory, Role, Status};
use civcraft_sim::agent_api::{Base, Command, OwnUnit};

/// The unit's full hit points as far as the view tells: its kind's regular
/// hit points, or more for a unit that has more (a veteran). A wounded
/// veteran is read against the regular figure (the view gives no rank).
pub(crate) fn max_hp(unit: &OwnUnit) -> i32 {
    unit.kind.stats().hp.max(unit.hp).max(1)
}

/// Below `HEAL_AT` of its hit points.
pub(crate) fn needs_healing(hp: i32, max: i32) -> bool {
    f64::from(hp) < HEAL_AT * f64::from(max)
}

/// At least `HEAL_DONE` of its hit points.
pub(crate) fn healed(hp: i32, max: i32) -> bool {
    f64::from(hp) >= HEAL_DONE * f64::from(max)
}

/// Whether a unit with this status and hit points heals this turn: a unit
/// already healing until `HEAL_DONE`, another from below `HEAL_AT`.
pub(crate) fn heals(status: Status, hp: i32, max: i32) -> bool {
    if status == Status::Healing {
        !healed(hp, max)
    } else {
        needs_healing(hp, max)
    }
}

/// Carries out E19 for `unit`; true when the unit is healing and its job
/// waits this turn. A unit whose healing is done goes back to its job.
pub(crate) fn tend(actor: &mut Actor<'_, '_>, memory: &mut Memory, unit: &OwnUnit) -> bool {
    let Some(job) = memory.assignment(unit.id).copied() else {
        return false;
    };
    if job.role == Role::Garrison {
        return false;
    }
    let max = max_hp(unit);
    if !heals(job.status, unit.hp, max) {
        if job.status == Status::Healing {
            memory.set_status(unit.id, Status::Idle);
        }
        return false;
    }
    let starting = job.status != Status::Healing;
    memory.set_status(unit.id, Status::Healing);
    if starting && unit.busy {
        // Drop the job's own goto before choosing where to heal.
        actor.apply(Command::CancelOrder(unit.id));
    } else if !starting && unit.busy {
        // On its way to a city.
        return true;
    }
    let view = actor.view();
    let here = (unit.x, unit.y);
    let cities = view.cities();
    let sheltered = cities.iter().any(|city| (city.x, city.y) == here)
        || view
            .tile(here.0, here.1)
            .is_some_and(|tile| tile.base.is_some_and(Base::has_fortress));
    if sheltered {
        if starting {
            rest(actor, unit);
        }
        return true;
    }
    let grid = Grid::new(&view);
    let mut nearest: Vec<(i32, (i32, i32))> = cities
        .iter()
        .map(|city| (grid.distance(here, (city.x, city.y)), (city.x, city.y)))
        .collect();
    nearest.sort_unstable();
    let shelter = nearest
        .into_iter()
        .take(PATH_TRIES)
        .filter_map(|(_, place)| Some((view.travel_turns(unit.id, place.0, place.1)?, place)))
        .filter(|&(turns, _)| turns <= HEAL_TRAVEL_MAX)
        .min();
    match shelter {
        Some((_, (x, y))) if unit.moves_left > 0 => {
            actor.apply(Command::GoTo(unit.id, x, y));
        }
        // Nowhere near to go: it heals where it stands.
        None if starting => rest(actor, unit),
        _ => {}
    }
    true
}

/// Stays put to heal: fortified where it can be, else on sentry.
fn rest(actor: &mut Actor<'_, '_>, unit: &OwnUnit) {
    let order = if unit.kind.can_fortify() {
        Command::Fortify(unit.id)
    } else {
        Command::Sentry(unit.id)
    };
    actor.apply(order);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_heals_below_half_and_rejoins_at_nine_tenths() {
        // Three hit points: 1 is below half, 2 is not.
        assert!(needs_healing(1, 3));
        assert!(!needs_healing(2, 3));
        // 2.7 is needed of 3: only full health rejoins.
        assert!(!healed(2, 3));
        assert!(healed(3, 3));
        // Ten hit points: 4 heals, 5 does not; 9 rejoins.
        assert!(needs_healing(4, 10) && !needs_healing(5, 10));
        assert!(!healed(8, 10) && healed(9, 10));
    }

    #[test]
    fn healing_lasts_from_heal_at_to_heal_done() {
        // Not yet healing: only a badly hurt unit starts.
        assert!(heals(Status::Idle, 4, 10));
        assert!(!heals(Status::Moving, 6, 10));
        // Healing: it goes on past half until nine tenths.
        assert!(heals(Status::Healing, 6, 10));
        assert!(heals(Status::Healing, 8, 10));
        assert!(!heals(Status::Healing, 9, 10));
    }
}
