//! Military base construction and effects.

use crate::sim::UnitId;
use crate::sim::{Base, EffectKind, HUMAN, Simulation, Unit, UnitKind, WorkKind};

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
        let attacker = Unit::new(UnitId::VIRTUAL, HUMAN, attacker, x, y);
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
    use super::*;

    use crate::sim::{Command, HUMAN, PillageTarget, Tech, Terrain, UnitKind};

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
        assert_eq!(game.defense_power(&game.units[1], x, y), initial + 50);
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
        assert_eq!(game.defense_power(&game.units[1], x, y), initial + 50);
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

    /// R1: base defense is the effect table's DefendBonus, not a private
    /// copy. Fort and Fortress give RULE `fortressDefenceBonus` 50 and do not
    /// stack (fort_defense excludes a Fortress, which stands on its Fort); a
    /// Barricade gives the Civilopedia's 100, its Fortress's 50 among them;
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
            (Base::Barricade, 100, 100),
            (Base::RadarTower, 0, 0),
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

    /// Civilopedia `TFRM_Barricade`: a fortified unit on grassland stands at
    /// 10 + 50 + 25 over its defense in a Fortress and 10 + 100 + 25 behind
    /// a Barricade, which is only built on a Fortress and pillaged back to it.
    #[test]
    fn a_barricade_is_built_on_a_fortress_and_doubles_its_defense() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (10, 20);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        let guard = game.spawn_unit(HUMAN, UnitKind::Spearman, x, y);
        let build = || Command::Work(worker, WorkKind::BuildBase(Base::Barricade));
        game.players[HUMAN].known.clear();
        game.tile_mut(x, y).base = Some(Base::Fortress);
        assert!(!game.apply(build()), "needs Construction");
        game.players[HUMAN].known.push(Tech::CONSTRUCTION);
        for base in [None, Some(Base::Fort), Some(Base::RadarTower)] {
            game.tile_mut(x, y).base = base;
            assert!(!game.apply(build()), "{base:?}");
        }
        game.tile_mut(x, y).base = Some(Base::Fortress);
        game.tile_mut(x, y).terrain = Terrain::Marsh;
        assert!(!game.apply(build()), "not on Marsh");
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.units.iter_mut().find(|u| u.id == guard).unwrap().state =
            crate::sim::UnitState::Fortified;
        let strength = |game: &Simulation| {
            let guard = game.unit_by_id(guard).unwrap();
            game.defense_power_against(guard, x, y, UnitKind::Swordsman)
        };
        assert_eq!(strength(&game), 2 * 185);
        assert!(game.apply(build()));
        for _ in 0..16 {
            game.update_activities_and_restore();
        }
        assert_eq!(game.tile(x, y).base, Some(Base::Barricade));
        assert!(game.unit_by_id(worker).is_some(), "the Worker stays");
        assert_eq!(strength(&game), 2 * 235);
        for done in [Base::Fort, Base::Fortress, Base::Barricade] {
            assert!(!game.apply(Command::Work(worker, WorkKind::BuildBase(done))));
        }
        assert!(game.apply(Command::Work(
            guard,
            WorkKind::Pillage(PillageTarget::Base(Base::Barricade))
        )));
        assert_eq!(game.tile(x, y).base, Some(Base::Fortress));
    }

    /// A Barricade takes all the moves of whoever enters it, road or not,
    /// unless it lies in the mover's territory or in that of a civilization
    /// that granted it Right of Passage. Every path cost agrees.
    #[test]
    fn a_barricade_stops_all_but_its_masters() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let from = (10, 20);
        let east = game.map_wrap.eight_way_neighbor(from.0, from.1, 2).unwrap();
        for at in [from, east] {
            let tile = game.tile_mut(at.0, at.1);
            tile.road = true;
            tile.known_by.fill(true);
        }
        game.tile_mut(east.0, east.1).base = Some(Base::Barricade);
        let id = game.spawn_unit(HUMAN, UnitKind::Horseman, from.0, from.1);
        let full = game.unit_move_rate(game.unit_by_id(id).unwrap());
        let one_step = |game: &mut Simulation, owner, stops: bool, why: &str| {
            game.tile_mut(east.0, east.1).owner = owner;
            game.refresh_visibility();
            let unit = game.unit_by_id(id).unwrap().clone();
            let cost = game.movement_cost_for(&unit, east.0, east.1).unwrap();
            assert_eq!(cost >= full, stops, "{why}");
            let remembered = game.observed_route_tile(HUMAN, east.0, east.1);
            let profile = game.step_movement_profile(unit.kind);
            let observed = game.observed_move_cost_with_profile(
                HUMAN, &unit, east.0, east.1, remembered, &profile,
            );
            assert_eq!(observed, Some(cost), "{why}");
            assert_eq!(
                game.worker_route_step_cost(
                    &unit,
                    game.map_wrap.index(from.0, from.1),
                    game.map_wrap.index(east.0, east.1),
                    2,
                    game.pact_masks(HUMAN).1,
                    full,
                    &game.worker_route_movement_profile(unit.kind),
                ),
                cost,
                "{why}"
            );
            let mut paths = crate::sim::normal_paths::NormalPaths::goto_map(
                game,
                &unit,
                crate::sim::normal_paths::GotoTask::None,
            );
            assert_eq!(
                paths.movement_cost(game, east.0, east.1),
                Some(cost),
                "{why}"
            );
        };
        one_step(&mut game, Some(HUMAN), false, "our own land");
        one_step(&mut game, None, true, "land nobody claims");
        one_step(&mut game, Some(1), true, "a rival's land");
        game.add_deal(crate::sim::diplomacy::deals::Deal {
            parties: (HUMAN, 1),
            passage: [false, true],
            ..Default::default()
        });
        one_step(&mut game, Some(1), false, "with Right of Passage");
        game.tile_mut(east.0, east.1).owner = None;
        assert!(game.apply(Command::MoveByDirection(id, 2)));
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!(((unit.x, unit.y), unit.moves_left), (east, 0));
    }
}
