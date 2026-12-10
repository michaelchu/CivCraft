//! Unit upgrade eligibility and costs.

use super::{Building, Simulation, Unit, UnitKind};

impl Simulation {
    pub(in crate::sim) fn upgrade_target(&self, unit: &Unit) -> Option<UnitKind> {
        if self.is_army_member(unit) {
            return None;
        }
        let target = self.available_unit_successor(unit.owner, unit.kind)?;
        if unit.kind == UnitKind::Galley
            && !self.tile(unit.x, unit.y).terrain.is_water()
            && !self.cities.iter().any(|city| {
                (city.x, city.y) == (unit.x, unit.y) && self.naval_city_access(city, target)
            })
        {
            return None;
        }
        let cargo: Vec<_> = self
            .units
            .iter()
            .filter(|other| other.transport == Some(unit.id))
            .collect();
        if cargo.len() > target.transport_capacity()
            || cargo.iter().any(|other| !target.can_carry(other.kind))
        {
            return None;
        }
        if let Some(carrier) = unit.transport
            && !self
                .units
                .iter()
                .any(|other| other.id == carrier && other.kind.can_carry(target))
        {
            return None;
        }
        Some(target)
    }

    pub fn paid_upgrade(&self, unit: &Unit) -> Option<(UnitKind, i32)> {
        self.cities
            .iter()
            .find(|city| city.owner == unit.owner && (city.x, city.y) == (unit.x, unit.y))?;
        let target = self.upgrade_target(unit)?;
        let missing = (target.stats().cost - unit.kind.stats().cost).max(0);
        let price = if self.has_active_wonder(unit.owner, Building::LEONARDOS_WORKSHOP) {
            (3 * missing) / 2
        } else {
            3 * missing
        };
        Some((target, price))
    }

    pub(in crate::sim) fn upgrade_unit(
        &mut self,
        id: u32,
        target: UnitKind,
        quoted_price: i32,
    ) -> bool {
        let Some(index) = self.unit_index_by_id(id) else {
            return false;
        };
        let owner = self.units[index].owner;
        if self.paid_upgrade(&self.units[index]) != Some((target, quoted_price))
            || self.players[owner].gold < quoted_price
        {
            return false;
        }
        self.players[owner].gold -= quoted_price;
        self.transform_upgraded_unit(index, target, quoted_price);
        self.refresh_visibility();
        true
    }

    fn transform_upgraded_unit(&mut self, unit_index: usize, target: UnitKind, price: i32) {
        let viewer = self.viewer();
        let unit = &mut self.units[unit_index];
        let original = unit.kind;
        self.trace.unit_upgraded(self.turn, unit, target);
        let old_max_hp = unit.max_hit_points();
        let from = original.stats();
        let to = target.stats();
        unit.kind = target;
        let max_ruleset_veteran = super::veterancy::selected_veteran_system(target)
            .levels
            .len()
            .saturating_sub(1);
        let level = unit.veteran_level.min(max_ruleset_veteran);
        unit.set_veteran_level(level);
        let new_max_hp = unit.max_hit_points();
        unit.hp = (unit.hp * new_max_hp / old_max_hp).clamp(1, new_max_hp);
        unit.moves_left = unit.moves_left * to.moves / from.moves;
        if unit.owner == viewer {
            let message = format!(
                "{} upgraded to {} for {price} gold.",
                original.name(),
                target.name()
            );
            self.add_event(message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, Production, Tech, Terrain, lifecycle};
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::UnitId;

    #[test]
    fn paid_upgrades_preserve_veteran_rank_and_require_own_city() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        let id = game.upgrade_fixture();
        game.units.last_mut().unwrap().veteran_level = 3;
        let original = game.units.last().unwrap().clone();
        game.start_lifecycle_observation();
        let missing = UnitKind::Legionary.stats().cost - UnitKind::Warrior.stats().cost;
        let price = 3 * missing;
        let expected_hp = (original.hp * UnitKind::Legionary.hit_points_at_rank(original.veteran)
            / original.max_hit_points())
        .clamp(1, UnitKind::Legionary.hit_points_at_rank(original.veteran));
        assert_eq!(
            game.paid_upgrade(&original),
            Some((UnitKind::Legionary, price))
        );
        assert!(!game.apply(Command::UpgradeUnit {
            unit_id: UnitId::new(id),
            target: UnitKind::Legionary,
            price: price - 1,
        }));
        let gold = game.players[HUMAN].gold;
        assert!(game.apply(Command::UpgradeUnit {
            unit_id: UnitId::new(id),
            target: UnitKind::Legionary,
            price,
        }));
        let unit = game.units.last().unwrap();
        assert_eq!(unit.veteran, 2);
        assert_eq!(unit.veteran_level, 3);
        assert_eq!(unit.hp, expected_hp);
        assert_eq!(game.players[HUMAN].gold, gold - price);
        game.reconcile_lifecycle_observation();
        let history = game.observe_lifecycle();
        assert!(history.complete_since_start);
        assert!(history.changes.iter().any(|event| matches!(
            &event.change,
            lifecycle::Change::UnitUpgraded { unit, new_kind }
                if unit.id == id && unit.kind == "Warrior" && new_kind == UnitKind::Legionary.name()
        )));
        assert!(
            history
                .unit_totals
                .iter()
                .all(|u| u.built == 0 && u.destroyed == 0)
        );
        let field = game.spawn_unit(HUMAN, UnitKind::Warrior, 11, 20);
        assert!(!game.apply(Command::UpgradeUnit {
            unit_id: UnitId::new(field),
            target: UnitKind::Legionary,
            price,
        }));
    }

    #[test]
    fn a_workshop_does_not_upgrade_workers_without_a_conquests_successor() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 24);
        game.players[HUMAN]
            .known
            .extend([Tech::INVENTION, Tech::ENGINEERING]);
        game.cities[0].production = Production::Building(Building::LEONARDOS_WORKSHOP);
        game.cities[0].shields = 1000;
        game.cities[0].food = 10;
        let workers: Vec<_> = [11, 12]
            .into_iter()
            .map(|x| game.spawn_unit(HUMAN, UnitKind::Worker, x, 24))
            .collect();
        game.restore_player_units(HUMAN);
        game.process_cities();
        assert!(game.cities[0].has_building(Building::LEONARDOS_WORKSHOP));
        assert!(
            game.units
                .iter()
                .filter(|unit| workers.contains(&unit.id))
                .all(|unit| unit.kind == UnitKind::Worker)
        );
        game.restore_player_units(HUMAN);
        assert!(
            game.units
                .iter()
                .filter(|unit| workers.contains(&unit.id))
                .all(|unit| unit.kind == UnitKind::Worker)
        );
    }

    #[test]
    fn leonardo_halves_upgrade_cost_rounded_down_without_free_upgrades() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        let id = game.upgrade_fixture();
        game.cities[0].buildings.push(Building::LEONARDOS_WORKSHOP);
        let missing = UnitKind::Legionary.stats().cost - UnitKind::Warrior.stats().cost;
        assert_eq!(
            game.paid_upgrade(game.unit_by_id(id).unwrap()),
            Some((UnitKind::Legionary, (3 * missing) / 2))
        );
        // End-of-turn restore does not trigger free random upgrades.
        game.restore_player_units(HUMAN);
        assert_eq!(game.unit_by_id(id).unwrap().kind, UnitKind::Warrior);
    }
}
