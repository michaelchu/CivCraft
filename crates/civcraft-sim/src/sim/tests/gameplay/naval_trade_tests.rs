//! Unit checks and fixtures for private simulation behavior.

use super::*;

impl Simulation {
    pub fn ai_submarine_fixture(&mut self) -> (UnitId, UnitId, UnitId) {
        // No start may lie where the ships meet.
        self.units.clear();
        let (submarine, missile, target, _) = self.submarine_fixture();
        self.sign_pact(1, HUMAN, Pact::War);
        for unit in &mut self.units {
            if unit.id == submarine || unit.id == missile {
                unit.owner = 1;
            }
            if unit.id == target {
                unit.owner = HUMAN;
                unit.kind = UnitKind::Carrier;
                unit.moves_left = UnitKind::Carrier.stats().moves * MOVE_FRAGMENTS;
            }
            if unit.id == missile {
                unit.transport = Some(submarine);
            }
        }
        let (x, y) = self
            .units
            .iter()
            .find(|unit| unit.id == target)
            .map(|unit| (unit.x, unit.y))
            .unwrap();
        let (sx, sy) = self
            .units
            .iter()
            .find(|unit| unit.id == submarine)
            .map(|unit| (unit.x, unit.y))
            .unwrap();
        // dai_hunter_manage only pursues a faster target when the target's
        // observed last position forms an intercept vector (dist1 < dist2).
        self.ai
            .previous_naval_positions
            .insert(target, offset_native_by_map(sx, sy, 2, 0));
        self.spawn_unit(HUMAN, UnitKind::Fighter, x, y);
        self.units.last_mut().unwrap().transport = Some(target);
        (submarine, missile, target)
    }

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
