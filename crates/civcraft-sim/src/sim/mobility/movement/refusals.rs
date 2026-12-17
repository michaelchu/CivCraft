//! Why one of our orders was refused, said in Civ III's words: the
//! `script.txt` sections Civ III pops up for an illegal move or order
//! (`ALREADYMOVED`, `NONCOMBATANT`, `NOTAMPHIB`, `COMBATCONQUER`,
//! `NOALLIANCE_AGGRESSION`, `SETTLEMENTTOONEAR`).

use super::Simulation;
use crate::sim::UnitId;
use crate::world::topology::EightWayDirection;

impl Simulation {
    /// The Civ III section that says why our unit's step in `direction`
    /// cannot be made, when it is one Civ III has words for.
    pub(in crate::sim) fn move_refusal(
        &self,
        unit_id: UnitId,
        direction: EightWayDirection,
    ) -> Option<&'static str> {
        let unit = self.unit_by_id(unit_id)?;
        let (x, y) = self
            .map_wrap
            .neighbor_in_direction(unit.x, unit.y, direction)?;
        let us = unit.owner;
        if unit.moves_left <= 0 {
            return Some("ALREADYMOVED");
        }
        let from_sea = unit.transport.is_some() && self.tile(unit.x, unit.y).terrain.is_water();
        let marine = unit.kind.has_marine_attack() || unit.kind.is_missile();
        let them = self
            .units
            .iter()
            .find(|other| (other.x, other.y) == (x, y) && other.owner != us)
            .map(|other| other.owner);
        if let Some(them) = them {
            if self.allied(us, them) {
                return Some("NOALLIANCE_AGGRESSION");
            }
            if !self.at_war(us, them) {
                return None;
            }
            if self.unit_attack_strength(unit) <= 0 {
                return Some("NONCOMBATANT");
            }
            if from_sea && !marine {
                return Some("NOTAMPHIB");
            }
            return None;
        }
        self.city_at(x, y)
            .filter(|city| self.at_war(city.owner, us))?;
        if !self.class_can_occupy_city(unit.kind) {
            return Some("COMBATCONQUER");
        }
        (from_sea && !marine).then_some("NOTAMPHIB")
    }

    /// Our step in `direction` was refused: says why, when Civ III would.
    /// Only the viewer's units are explained; another seat's refusal is not
    /// news for the screen.
    pub(in crate::sim) fn explain_refused_move(
        &mut self,
        unit_id: UnitId,
        direction: EightWayDirection,
    ) {
        if !self
            .unit_by_id(unit_id)
            .is_some_and(|unit| self.is_viewer(unit.owner))
        {
            return;
        }
        let Some(tag) = self.move_refusal(unit_id, direction) else {
            return;
        };
        let text = match tag {
            "ALREADYMOVED" => "This unit has already moved.",
            "NONCOMBATANT" => "Non-combat units may not attack.",
            "NOTAMPHIB" => "Only Marine units can attack from the sea.",
            "COMBATCONQUER" => "Only combat units can capture cities.",
            _ => "No aggression against an ally.",
        };
        self.add_event(text);
        self.in_script_words(tag, &[]);
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{HUMAN, Pact, Simulation, UnitId, UnitKind};

    /// The direction from our unit to `to`.
    fn towards(game: &Simulation, unit: UnitId, to: (i32, i32)) -> usize {
        let at = game.unit_by_id(unit).map(|unit| (unit.x, unit.y)).unwrap();
        (0..8)
            .find(|&direction| game.map_wrap.eight_way_neighbor(at.0, at.1, direction) == Some(to))
            .unwrap()
    }

    fn refused(game: &mut Simulation, unit: UnitId, to: (i32, i32)) -> Vec<String> {
        let seen = game.last_notification_id();
        let direction = towards(game, unit, to);
        assert!(!game.apply(crate::sim::Command::MoveByDirection(unit, direction)));
        game.script_tags_since(seen)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn refused_moves_say_why_in_civ_iii_words() {
        let mut game = Simulation::empty_grassland_world();
        let next = game.east_by((10, 10), 1);
        game.spawn_unit(1, UnitKind::Warrior, next.0, next.1);
        game.sign_pact(HUMAN, 1, Pact::War);

        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 10);
        assert_eq!(refused(&mut game, worker, next), ["NONCOMBATANT"]);

        let tired = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 10);
        game.units
            .iter_mut()
            .find(|unit| unit.id == tired)
            .unwrap()
            .moves_left = 0;
        assert_eq!(refused(&mut game, tired, next), ["ALREADYMOVED"]);

        // Their empty city: only combat units take it.
        game.units.retain(|unit| unit.owner == HUMAN);
        game.create_city(1, next.0, next.1);
        game.units.retain(|unit| unit.owner == HUMAN);
        game.sign_pact(HUMAN, 1, Pact::War);
        assert_eq!(refused(&mut game, worker, next), ["COMBATCONQUER"]);
    }

    #[test]
    fn a_settler_too_near_another_city_is_told_so() {
        let mut game = Simulation::empty_grassland_world();
        game.create_city(HUMAN, 10, 10);
        let near = game.east_by((10, 10), 1);
        let settler = game.spawn_unit(HUMAN, UnitKind::Settler, near.0, near.1);
        let seen = game.last_notification_id();
        assert!(!game.apply(crate::sim::Command::FoundCity(settler)));
        assert_eq!(game.script_tags_since(seen), ["SETTLEMENTTOONEAR"]);
    }
}
