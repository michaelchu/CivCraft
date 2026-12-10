//! Pillage target selection and improvement removal.

#[cfg(test)]
use super::WorkKind;
use super::{Base, Simulation, Unit};
use crate::rules::engine_rules::ActionId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PillageTarget {
    Road,
    Railroad,
    Irrigation,
    Farmland,
    Mine,
    OilWell,
    OilPlatform,
    Base(Base),
}

impl PillageTarget {
    pub const ALL: [Self; 7] = [
        Self::Road,
        Self::Railroad,
        Self::Irrigation,
        Self::Farmland,
        Self::Mine,
        Self::OilWell,
        Self::OilPlatform,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Road => "Road",
            Self::Railroad => "Railroad",
            Self::Irrigation => "Irrigation",
            Self::Farmland => "Farmland",
            Self::Mine => "Mine",
            Self::OilWell => "Oil Well",
            Self::OilPlatform => "Oil Platform",
            Self::Base(base) => base.name(),
        }
    }
}

impl Simulation {
    pub(crate) fn can_pillage(&self, unit: &Unit, target: PillageTarget) -> bool {
        if unit.transport.is_some()
            || unit.moves_left <= 0
            || !self.action_available_for_unit_fail_closed(
                unit,
                ActionId::Pillage,
                (unit.x, unit.y),
            )
        {
            return false;
        }
        self.pillage_target_present(unit.x, unit.y, target)
    }

    fn pillage_target_present(&self, x: i32, y: i32, target: PillageTarget) -> bool {
        let tile = self.tile(x, y);
        let city = self.city_at(x, y);
        match target {
            PillageTarget::Road => tile.road && !tile.railroad && city.is_none(),
            // City-center road extras are automatic in the selected C2C3
            // ruleset, so their road/railroad presentation is not a pillage
            // target. Technology no longer decides whether the extra exists.
            PillageTarget::Railroad => tile.railroad && city.is_none(),
            PillageTarget::Irrigation => tile.irrigation && !tile.farmland,
            PillageTarget::Farmland => tile.farmland,
            PillageTarget::Mine => tile.mine && !tile.oil_well,
            PillageTarget::OilWell => tile.oil_well,
            PillageTarget::OilPlatform => tile.oil_platform,
            PillageTarget::Base(base) => tile.base == Some(base),
        }
    }

    pub(in crate::sim) fn finish_pillage(
        &mut self,
        owner: usize,
        x: i32,
        y: i32,
        target: PillageTarget,
    ) {
        if !self.pillage_target_present(x, y, target) {
            return;
        }
        self.tile_mut(x, y).remove_improvement(target);
        if self.is_viewer(owner) {
            self.add_event(format!("Your unit pillaged {}.", target.name()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, Terrain, UnitKind, offset_native_by_map};
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::UnitId;

    #[test]
    fn pillaging_respects_dependencies_city_roads_and_unit_class() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        game.create_city(HUMAN, x, y);
        let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        assert!(!game.apply(Command::Work(
            UnitId::new(warrior),
            WorkKind::Pillage(PillageTarget::Road)
        )));
        let (x, y) = offset_native_by_map(x, y, 1, 0);
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Plains;
        tile.road = true;
        tile.railroad = true;
        tile.irrigation = true;
        tile.farmland = true;

        let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let other = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let cannon = game.spawn_unit(HUMAN, UnitKind::Cannon, x, y);
        for target in [PillageTarget::Road, PillageTarget::Irrigation] {
            assert!(!game.apply(Command::Work(
                UnitId::new(warrior),
                WorkKind::Pillage(target)
            )));
        }
        let railroad = WorkKind::Pillage(PillageTarget::Railroad);
        assert!(!game.apply(Command::Work(UnitId::new(cannon), railroad)));
        assert!(game.apply(Command::Work(UnitId::new(warrior), railroad)));
        assert!(!game.tile(x, y).railroad && game.tile(x, y).road);
        assert_eq!(game.unit_by_id(warrior).unwrap().moves_left, 0);
        // Unit with 0 MP left cannot pillage again on the same turn.
        assert!(!game.apply(Command::Work(
            UnitId::new(warrior),
            WorkKind::Pillage(PillageTarget::Road)
        )));
        assert!(!game.apply(Command::Work(UnitId::new(other), railroad)));
        assert!(game.apply(Command::Work(
            UnitId::new(other),
            WorkKind::Pillage(PillageTarget::Farmland)
        )));
        let tile = game.tile(x, y);
        assert!(tile.road && tile.irrigation && !tile.railroad && !tile.farmland);
        assert_eq!(game.unit_by_id(other).unwrap().moves_left, 0);
    }
}
