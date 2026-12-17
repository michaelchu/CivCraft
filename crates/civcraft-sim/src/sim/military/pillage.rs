//! Pillage target selection and improvement removal.

use crate::rules::engine_rules::ActionId;
#[cfg(test)]
use crate::sim::WorkKind;
use crate::sim::state::war_damage::damage;
use crate::sim::{BARBARIANS, PillageTarget, Simulation, Unit};

impl Simulation {
    pub(crate) fn can_pillage(&self, unit: &Unit, target: PillageTarget) -> bool {
        // 0x5c2404 accepts Blitz on the unit or its uniform Army membership.
        if !Self::may_attack_again(unit) {
            let mut members = self.army_members(unit);
            let Some(first) = members.next() else {
                return false;
            };
            if !first
                .kind
                .conquests_rule()
                .has_capability(crate::rules::unit_capabilities::Capability::Blitz)
                || members.any(|member| member.kind != first.kind)
            {
                return false;
            }
        }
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
        // On another's land at peace only a person pillages, which is war;
        // a unit that hides its nationality pillages without one.
        let tile_owner = self.tile(unit.x, unit.y).owner;
        let at_peace = tile_owner.is_some_and(|them| {
            them != unit.owner && them != BARBARIANS && !self.at_war(unit.owner, them)
        });
        (!at_peace
            || unit.kind.hides_nationality()
            || (self.is_human_controlled(unit.owner) && self.peace_broken_on_land(unit).is_some()))
            && self.pillage_target_present(unit.x, unit.y, target)
    }

    fn pillage_target_present(&self, x: i32, y: i32, target: PillageTarget) -> bool {
        let tile = self.tile(x, y);
        let city = self.city_at(x, y);
        match target {
            PillageTarget::Road => tile.road && !tile.railroad && city.is_none(),
            // A city's own road and railroad are no pillage target.
            PillageTarget::Railroad => tile.railroad && city.is_none(),
            PillageTarget::Irrigation => tile.irrigation,
            PillageTarget::Mine => tile.mine,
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
        self.remember_attack(owner, self.tile(x, y).owner, (x, y));
        self.record_improvement_loss(owner, x, y);
        if self.is_viewer(owner) {
            self.add_event(format!("Your unit pillaged {}.", target.name()));
        }
    }

    /// War damage for an improvement `doer` pillaged or bombarded away: the
    /// tile's owner suffers it.
    pub(in crate::sim) fn record_improvement_loss(&mut self, doer: usize, x: i32, y: i32) {
        if let Some(victim) = self.tile(x, y).owner {
            self.diplomacy
                .record_war_damage(doer, victim, damage::IMPROVEMENT_LOST);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    use crate::sim::{Command, Terrain, UnitKind, offset_native_by_map};

    #[test]
    fn pillaging_uses_the_attack_and_blitz_allows_another() {
        for (kind, again) in [(UnitKind::Cavalry, false), (UnitKind::ModernArmor, true)] {
            let mut game = Simulation::empty_grassland_world();
            game.tile_mut(10, 20).road = true;
            game.tile_mut(10, 20).railroad = true;
            let id = game.spawn_unit(HUMAN, kind, 10, 20);
            assert!(game.apply(Command::Work(
                id,
                WorkKind::Pillage(PillageTarget::Railroad)
            )));
            let unit = game.unit_by_id(id).unwrap();
            assert!(unit.attacked && unit.moves_left > 0);
            assert_eq!(game.can_pillage(unit, PillageTarget::Road), again);
        }
    }

    #[test]
    fn pillaging_respects_dependencies_city_roads_and_unit_class() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        game.create_city(HUMAN, x, y);
        let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        assert!(!game.apply(Command::Work(
            warrior,
            WorkKind::Pillage(PillageTarget::Road)
        )));
        let (x, y) = offset_native_by_map(x, y, 1, 0);
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Plains;
        tile.road = true;
        tile.railroad = true;
        tile.irrigation = true;

        let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let other = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let cannon = game.spawn_unit(HUMAN, UnitKind::Cannon, x, y);
        let road = WorkKind::Pillage(PillageTarget::Road);
        assert!(!game.apply(Command::Work(warrior, road)));
        let railroad = WorkKind::Pillage(PillageTarget::Railroad);
        assert!(!game.apply(Command::Work(cannon, railroad)));
        assert!(game.apply(Command::Work(warrior, railroad)));
        assert!(!game.tile(x, y).railroad && game.tile(x, y).road);
        assert_eq!(game.unit_by_id(warrior).unwrap().moves_left, 0);
        // Unit with 0 MP left cannot pillage again on the same turn.
        assert!(!game.apply(Command::Work(
            warrior,
            WorkKind::Pillage(PillageTarget::Road)
        )));
        assert!(!game.apply(Command::Work(other, railroad)));
        assert!(game.apply(Command::Work(
            other,
            WorkKind::Pillage(PillageTarget::Irrigation)
        )));
        let tile = game.tile(x, y);
        assert!(tile.road && !tile.irrigation && !tile.railroad);
        assert_eq!(game.unit_by_id(other).unwrap().moves_left, 0);
    }
}
