//! Sentry wake-up when a visible foreign unit comes into sight.

use super::{Simulation, UnitState};
use crate::sim::UnitId;

impl Simulation {
    pub(in crate::sim) fn set_unit_sentry(&mut self, unit_id: UnitId) -> bool {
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

    pub(in crate::sim) fn wake_unit(&mut self, unit_id: UnitId) -> bool {
        let Some(unit) = self.units.iter_mut().find(|unit| unit.id == unit_id) else {
            return false;
        };
        if unit.state == UnitState::Idle {
            return false;
        }
        unit.state = UnitState::Idle;
        true
    }

    pub(in crate::sim) fn wake_neighbor_sentries(&mut self, unit_id: UnitId) {
        let Some(contact) = self.unit_by_id(unit_id) else {
            return;
        };
        if contact.transport.is_some() {
            return;
        }
        // A watch uses its own line of sight and its owner's detection.
        // Never consult the computer player's strategic knowledge.
        let mut visibility = std::collections::BTreeMap::new();
        let mut alerts = Vec::new();
        for (index, watch) in self.units.iter().enumerate() {
            if watch.state == UnitState::Sentry
                && watch.transport.is_none()
                && watch.owner != contact.owner
                && self.unit_sees(watch, (contact.x, contact.y))
                && *visibility
                    .entry(watch.owner)
                    .or_insert_with(|| self.unit_visible_to(watch.owner, contact))
            {
                alerts.push(index);
            }
        }
        for index in alerts {
            self.units[index].state = UnitState::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HUMAN, MoveResult, Terrain, UnitKind, WorkKind};
    use super::*;
    use crate::sim::Pact;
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

    fn place_sentry(game: &mut Simulation, at: (i32, i32)) -> UnitId {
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
    fn foreign_city_hides_even_a_single_arrival() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 20);
        let sentry = place_sentry(&mut game, (11, 20));
        let visitor = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        game.wake_neighbor_sentries(visitor);
        assert_eq!(game.unit_by_id(sentry).unwrap().state, UnitState::Sentry);
    }

    #[test]
    fn resting_ship_wakes_at_three_water_steps_but_needs_detection() {
        let mut game = Simulation::flat_world(Terrain::Sea);
        let ship = game.spawn_unit(1, UnitKind::Galley, 10, 20);
        assert!(game.set_unit_sentry(ship));
        game.spawn_unit(HUMAN, UnitKind::Submarine, 11, 20);
        assert_eq!(game.unit_by_id(ship).unwrap().state, UnitState::Sentry);
        game.spawn_unit(HUMAN, UnitKind::Galley, 13, 20);
        assert_eq!(game.unit_by_id(ship).unwrap().state, UnitState::Idle);
    }

    #[test]
    fn cargo_cannot_trigger_a_watch() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let carrier = game.spawn_unit(HUMAN, UnitKind::Transport, 10, 20);
        let passenger = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
        let index = game.unit_index_by_id(passenger).unwrap();
        game.set_transport(index, Some(carrier));
        let sentry = place_sentry(&mut game, (11, 20));
        game.wake_neighbor_sentries(passenger);
        assert_eq!(game.unit_by_id(sentry).unwrap().state, UnitState::Sentry);
    }

    #[test]
    fn sentry_does_not_wake_for_units_outside_its_sight() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let sentry_at = (10, 20);
        let sentry = place_sentry(&mut game, sentry_at);
        let lookout = game.lookout_of_kind(UnitKind::Warrior, sentry_at);
        let outside = (0..game.map_wrap.height())
            .flat_map(|y| (0..game.map_wrap.width()).map(move |x| (x, y)))
            .find(|&(x, y)| {
                let distance = game.map_distance(sentry_at.0, sentry_at.1, x, y);
                distance <= 3 && !game.lookout_sees(lookout, (x, y))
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

        assert!(!game.apply(crate::sim::Command::Sentry(fighter)));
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

        assert!(game.apply(crate::sim::Command::Sentry(worker)));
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

        assert!(!game.apply(crate::sim::Command::Sentry(sentry)));
        assert_eq!(game.unit_by_id(sentry).unwrap().state, UnitState::Sentry);
    }
}
