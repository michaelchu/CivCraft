//! Military base construction and effects.

use super::{EffectKind, HUMAN, Simulation, Unit, UnitKind, WorkKind};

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
}

impl Simulation {
    /// The DefendBonus percent the base on (x, y) gives a defender against
    /// `attacker`, read from the ruleset effect table rather than a private
    /// copy: `fort_defense`, `fortress_defense`, `airstrip_defense` and
    /// `airbase_defense` (Fortress = RULE `fortressDefenceBonus` 50). A
    /// Fortress stands on its Fort and an Airbase on its Airstrip, so the
    /// evaluator sees both extras, as the effect table models them. It is the
    /// tile's whole DefendBonus minus that of the same tile without the base,
    /// so any city effects on the tile cancel out.
    pub(in crate::sim) fn base_defend_bonus_at(&self, x: i32, y: i32, attacker: UnitKind) -> i32 {
        let tile = self.tile(x, y);
        if tile.base.is_none() {
            return 0;
        }
        let mut bare = tile.clone();
        bare.base = None;
        let attacker = Unit::new(0, HUMAN, attacker, x, y);
        let with_base = crate::sim::action_rules::SimulationRequirementContext::for_unit_at(
            self,
            &attacker,
            (x, y),
        )
        .effect(EffectKind::DefendBonus);
        let without_base = crate::sim::action_rules::SimulationRequirementContext::for_unit_at(
            self,
            &attacker,
            (x, y),
        )
        .with_tile_override((x, y), &bare)
        .effect(EffectKind::DefendBonus);
        i32::try_from(with_base - without_base).expect("campaign base defense bonus fits in i32")
    }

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
    use crate::sim::UnitId;

    #[test]
    fn bases_require_their_prerequisites_and_fortresses_apply_selected_healing() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Plains;
        game.tile_mut(x, y).river = false;
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let build = |base| Command::Work(UnitId::new(worker), WorkKind::BuildBase(base));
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
            UnitId::new(warrior),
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
        assert!(game.apply(Command::Work(
            UnitId::new(worker),
            WorkKind::BuildBase(Base::Airstrip)
        )));
        for _ in 0..10 {
            game.update_activities_and_restore();
        }
        assert_eq!(game.tile(x, y).base, Some(Base::Airstrip));
    }

    /// R1: base defense is the effect table's DefendBonus, not a private
    /// copy. Fort and Fortress give RULE `fortressDefenceBonus` 50 and do not
    /// stack (fort_defense excludes a Fortress, which stands on its Fort);
    /// Airstrip defends only Aerial targets; an Airbase stands on its
    /// Airstrip. Every value equals what combat applies on the same tile.
    #[test]
    fn base_defense_reads_the_effect_table_like_combat() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Plains;
        game.tile_mut(x, y).river = false;
        let expected = [
            (Base::Fort, 50, 0),
            (Base::Fortress, 50, 50),
            (Base::Airstrip, 0, 50),
            (Base::Airbase, 50, 100),
        ];
        for (base, ground, aerial) in expected {
            game.tile_mut(x, y).base = Some(base);
            for (attacker, value) in [(UnitKind::Swordsman, ground), (UnitKind::Bomber, aerial)] {
                assert_eq!(
                    game.base_defend_bonus_at(x, y, attacker),
                    value,
                    "{base:?} vs {attacker:?}"
                );
                assert_eq!(
                    game.base_defend_bonus_at(x, y, attacker),
                    game.defend_bonus_against(1, attacker, x, y, None),
                    "{base:?} vs {attacker:?}: combat disagrees"
                );
            }
        }
        // City effects on the tile cancel out: only the base is counted.
        game.create_city(1, x, y);
        game.cities.last_mut().unwrap().size = 13;
        game.tile_mut(x, y).base = Some(Base::Fortress);
        assert_eq!(
            game.defend_bonus_against(1, UnitKind::Swordsman, x, y, None),
            150
        );
        assert_eq!(game.base_defend_bonus_at(x, y, UnitKind::Swordsman), 50);
        game.tile_mut(x, y).base = None;
        assert_eq!(game.base_defend_bonus_at(x, y, UnitKind::Swordsman), 0);
    }
}
