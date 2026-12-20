//! Unit checks and fixtures for private simulation behavior.

use super::*;

impl Simulation {
    pub fn submarine_fixture(&mut self) -> (UnitId, UnitId, UnitId, bool) {
        let (submarine, missile, target) = self.cruise_missile_fixture();
        let ship = self
            .units
            .iter_mut()
            .find(|unit| unit.id == submarine)
            .unwrap();
        ship.kind = UnitKind::Submarine;
        ship.hp = UnitKind::Submarine.stats().hp;
        ship.moves_left = UnitKind::Submarine.stats().moves * MOVE_FRAGMENTS;
        let mut destroyer = self
            .units
            .iter()
            .find(|unit| unit.id == target)
            .unwrap()
            .clone();
        destroyer.kind = UnitKind::Destroyer;
        let defense =
            |attacker| self.defense_power_against(&destroyer, destroyer.x, destroyer.y, attacker);
        let doubled = defense(UnitKind::Submarine) == 2 * defense(UnitKind::Cruiser);
        (submarine, missile, target, doubled)
    }
}
