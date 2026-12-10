//! Military base construction and effects.

use super::{Simulation, Unit, WorkKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Base {
    Fort,
    Fortress,
    Airstrip,
    Airbase,
}

impl Base {
    /// Every base kind, in declaration order.
    pub const ALL: [Self; 4] = [Self::Fort, Self::Fortress, Self::Airstrip, Self::Airbase];
    pub(in crate::sim) const COUNT: usize = Self::ALL.len();

    pub fn name(self) -> &'static str {
        match self {
            Self::Fort => "Fort",
            Self::Fortress => "Fortress",
            Self::Airstrip => "Airstrip",
            Self::Airbase => "Airbase",
        }
    }

    /// The tile model stores one base even though C2C3's Fortress and Airbase
    /// extras sit on top of Fort and Airstrip. Preserve that underlay when the
    /// higher extra is pillaged.
    pub(in crate::sim) fn underlying_after_removal(self) -> Option<Self> {
        match self {
            Self::Fortress => Some(Self::Fort),
            Self::Airbase => Some(Self::Airstrip),
            _ => None,
        }
    }

    pub(in crate::sim) fn defense_bonus(self) -> i32 {
        match self {
            Self::Fort => 50,
            Self::Fortress => 50,
            Self::Airstrip => 0,
            Self::Airbase => 50,
        }
    }
}

impl Simulation {
    pub(crate) fn base_work_time(&self, unit: &Unit, base: Base) -> Option<i32> {
        let tile = self.tile(unit.x, unit.y);
        if unit.transport.is_some()
            || self
                .cities
                .iter()
                .any(|city| (city.x, city.y) == (unit.x, unit.y))
            || !self.work_action_available_for_unit_fail_closed(
                unit,
                WorkKind::BuildBase(base),
                (unit.x, unit.y),
            )
        {
            return None;
        }
        let time = self.work_activity_time_fail_closed(WorkKind::BuildBase(base), tile.terrain);
        (time > 0).then_some(time)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, HUMAN, PillageTarget, Tech, Terrain, UnitKind};
    use super::*;

    #[test]
    fn bases_require_their_prerequisites_and_fortresses_apply_selected_healing() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Plains;
        game.tile_mut(x, y).river = false;
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let build = |base| Command::Work(worker, WorkKind::BuildBase(base));
        assert!(!game.apply(build(Base::Fort)));
        game.players[HUMAN]
            .known
            .extend([Tech::CONSTRUCTION, Tech::FLIGHT]);
        assert!(!game.apply(build(Base::Fortress)));
        assert!(game.apply(build(Base::Fort)));
        let initial = game.defense_power(&game.units[1], x, y);
        game.update_activities_and_restore();
        assert_eq!(game.tile(x, y).base, None);
        game.update_activities_and_restore();
        assert_eq!(game.tile(x, y).base, Some(Base::Fort));
        assert_eq!(game.defense_power(&game.units[1], x, y), initial * 3 / 2);
        // The selected C2C3 action allows Airstrip to replace a conflicting
        // Fort; leave it unstarted here so the following Fortress checks keep
        // their Fort prerequisite. A separate test exercises the replacement.
        assert!(
            game.work_action_available(worker, WorkKind::BuildBase(Base::Airstrip), (x, y))
                .unwrap()
        );
        game.tile_mut(x, y).river = true;
        assert!(!game.apply(build(Base::Fortress)));
        game.tile_mut(x, y).river = false;
        assert!(game.apply(build(Base::Fortress)));
        for _ in 0..16 {
            game.update_activities_and_restore();
        }
        assert_eq!(game.defense_power(&game.units[1], x, y), initial * 3 / 2);
        game.units[1].hp = 1;
        game.update_activities_and_restore();
        assert_eq!(game.units[1].hp, 2);
        game.update_activities_and_restore();
        assert!(game.apply(Command::Work(
            warrior,
            WorkKind::Pillage(PillageTarget::Base(Base::Fortress))
        )));
        game.update_activities_and_restore();
        assert_eq!(game.tile(x, y).base, Some(Base::Fort));
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn ruleset_airstrip_requirements_replace_a_conflicting_fort() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Plains;
        game.tile_mut(x, y).base = Some(Base::Fort);
        game.players[HUMAN].known.push(Tech::FLIGHT);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);

        assert!(
            game.base_work_time(game.unit_by_id(worker).unwrap(), Base::Airstrip)
                .is_some()
        );
        assert!(game.apply(Command::Work(worker, WorkKind::BuildBase(Base::Airstrip))));
        for _ in 0..10 {
            game.update_activities_and_restore();
        }
        assert_eq!(game.tile(x, y).base, Some(Base::Airstrip));
    }
}
