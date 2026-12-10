//! Sentry wake-up when a non-allied unit comes into sight.

use super::{Simulation, UnitState};

impl Simulation {
    pub(in crate::sim) fn set_unit_sentry(&mut self, unit_id: u32) -> bool {
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return false;
        };
        if unit.state == UnitState::Sentry
            || (unit.transport.is_none() && !self.unit_can_survive_at_tile(&unit, unit.x, unit.y))
        {
            return false;
        }
        let Some(unit) = self.units.iter_mut().find(|unit| unit.id == unit_id) else {
            return false;
        };
        unit.clear_work();
        unit.moves_left = 0;
        unit.state = UnitState::Sentry;
        true
    }

    pub(in crate::sim) fn wake_unit(&mut self, unit_id: u32) -> bool {
        let Some(unit) = self.units.iter_mut().find(|unit| unit.id == unit_id) else {
            return false;
        };
        if unit.state == UnitState::Idle {
            return false;
        }
        unit.state = UnitState::Idle;
        true
    }

    pub(in crate::sim) fn wake_neighbor_sentries(&mut self, unit_id: u32) {
        let Some(moving) = self.unit_by_id(unit_id).cloned() else {
            return;
        };
        let alone_in_city = self.city_at(moving.x, moving.y).is_some()
            && self
                .units
                .iter()
                .filter(|unit| (unit.x, unit.y) == (moving.x, moving.y) && unit.transport.is_none())
                .count()
                == 1;
        let candidates: Vec<_> = self
            .units
            .iter()
            .filter(|unit| {
                unit.id != unit_id
                    && unit.state == UnitState::Sentry
                    && unit.transport.is_none()
                    && moving.owner != unit.owner
                    && self.map_distance(moving.x, moving.y, unit.x, unit.y) <= 3
            })
            .map(|unit| unit.id)
            .collect();

        for sentry_id in candidates {
            let Some(sentry) = self.unit_by_id(sentry_id).cloned() else {
                continue;
            };
            let distance = self.map_distance(moving.x, moving.y, sentry.x, sentry.y);
            let radius_sq =
                self.unit_vision_radius_sq_for(sentry.owner, sentry.kind, sentry.x, sentry.y);
            if !self.within_vision_distance_sq(distance, radius_sq)
                || (!alone_in_city && !self.unit_is_visible_from_sources(sentry.owner, &moving))
            {
                continue;
            }
            if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == sentry_id) {
                unit.state = UnitState::Idle;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::Pact;
    use super::super::{HUMAN, MoveResult, Terrain, UnitKind, WorkKind};
    use super::*;
    use crate::sim::UnitId;

    #[test]
    fn waking_a_resting_unit_leaves_it_idle() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 20);
        for state in [
            UnitState::Fortifying,
            UnitState::Fortified,
            UnitState::Sentry,
        ] {
            game.units.iter_mut().find(|u| u.id == id).unwrap().state = state;
            assert!(game.wake_unit(id));
            assert_eq!(game.unit_by_id(id).unwrap().state, UnitState::Idle);
        }
        assert!(!game.wake_unit(id));
    }

    fn place_sentry(game: &mut Simulation, at: (i32, i32)) -> u32 {
        let id = game.spawn_unit(1, UnitKind::Warrior, at.0, at.1);
        let unit = game.unit_by_id(id).unwrap();
        assert!(unit.moves_left > 0);
        game.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .unwrap()
            .state = UnitState::Sentry;
        game.units
            .iter_mut()
            .find(|unit| unit.id == id)
            .unwrap()
            .moves_left = 0;
        id
    }

    #[test]
    fn entering_sentry_vision_wakes_the_sentry() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let sentry_at = (10, 20);
        let sentry = place_sentry(&mut game, sentry_at);
        let arrival = game
            .map_wrap
            .eight_way_neighbor(sentry_at.0, sentry_at.1, 0)
            .unwrap();
        let start = game
            .map_wrap
            .eight_way_neighbors(arrival.0, arrival.1)
            .find(|&(x, y)| {
                game.map_distance(sentry_at.0, sentry_at.1, x, y) > 1
                    && game.map_distance(sentry_at.0, sentry_at.1, x, y) <= 3
            })
            .unwrap();
        let mover = game.spawn_unit(HUMAN, UnitKind::Warrior, start.0, start.1);
        assert_eq!(game.unit_by_id(sentry).unwrap().state, UnitState::Sentry);
        let direction = game
            .map_wrap
            .eight_way_neighbors(start.0, start.1)
            .position(|position| position == arrival)
            .unwrap();

        assert_ne!(game.try_move_unit(mover, direction), MoveResult::Blocked);
        assert_eq!(game.unit_by_id(sentry).unwrap().state, UnitState::Idle);
    }

    #[test]
    fn sentry_does_not_wake_for_units_outside_its_sight() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let sentry_at = (10, 20);
        let sentry = place_sentry(&mut game, sentry_at);
        let radius_sq =
            game.unit_vision_radius_sq_for(1, UnitKind::Warrior, sentry_at.0, sentry_at.1);
        let outside = (0..game.map_wrap.height())
            .flat_map(|y| (0..game.map_wrap.width()).map(move |x| (x, y)))
            .find(|&(x, y)| {
                let distance = game.map_distance(sentry_at.0, sentry_at.1, x, y);
                distance <= 3 && !game.within_vision_distance_sq(distance, radius_sq)
            })
            .unwrap();

        game.spawn_unit(HUMAN, UnitKind::Warrior, outside.0, outside.1);
        assert_eq!(game.unit_by_id(sentry).unwrap().state, UnitState::Sentry);
    }

    #[test]
    fn an_allys_units_wake_sentries_like_any_foreign_unit() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let sentry_at = (10, 20);
        let sentry = place_sentry(&mut game, sentry_at);
        game.sign_pact(HUMAN, 1, Pact::Peace);
        game.ally_for_test(HUMAN, 1);
        let adjacent = game
            .map_wrap
            .eight_way_neighbor(sentry_at.0, sentry_at.1, 0)
            .unwrap();

        game.spawn_unit(HUMAN, UnitKind::Warrior, adjacent.0, adjacent.1);
        assert_ne!(game.unit_by_id(sentry).unwrap().state, UnitState::Sentry);
    }

    #[test]
    fn sentry_command_rejects_units_that_cannot_survive_on_their_tile() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let fighter = game.spawn_unit(HUMAN, UnitKind::Fighter, 10, 20);
        let unit = game.unit_by_id(fighter).unwrap().clone();
        assert!(!game.unit_can_survive_at_tile(&unit, unit.x, unit.y));

        assert!(!game.apply(crate::sim::Command::Sentry(UnitId::new(fighter))));
        let unit = game.unit_by_id(fighter).unwrap();
        assert_eq!(unit.state, UnitState::Idle);
        assert!(unit.moves_left > 0);
    }

    #[test]
    fn sentry_command_clears_work_and_consumes_remaining_movement() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 20);
        let unit = game.unit_by_id(worker).unwrap();
        assert!(unit.moves_left > 0);
        let unit = game
            .units
            .iter_mut()
            .find(|unit| unit.id == worker)
            .unwrap();
        unit.work_kind = Some(WorkKind::Road);
        unit.work_left = 3;

        assert!(game.apply(crate::sim::Command::Sentry(UnitId::new(worker))));
        let unit = game.unit_by_id(worker).unwrap();
        assert_eq!(unit.state, UnitState::Sentry);
        assert_eq!(unit.moves_left, 0);
        assert_eq!(unit.work_left, 0);
        assert_eq!(unit.work_kind, None);
    }

    #[test]
    fn sentry_command_rejects_a_unit_already_on_sentry() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let sentry = place_sentry(&mut game, (10, 20));

        assert!(!game.apply(crate::sim::Command::Sentry(UnitId::new(sentry))));
        assert_eq!(game.unit_by_id(sentry).unwrap().state, UnitState::Sentry);
    }
}
