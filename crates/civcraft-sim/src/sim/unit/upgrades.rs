//! Unit upgrade eligibility and costs.

use crate::sim::UnitId;
use crate::sim::{Building, Simulation, Unit, UnitKind, UnitState};

impl Simulation {
    fn can_upgrade_here(&self, unit: &Unit) -> bool {
        // 0x5d0670 checks remaining movement before 0x5cf1c0 checks the parent.
        if unit.moves_left <= 0 || self.is_army_member(unit) {
            return false;
        }
        if unit.kind == UnitKind::Galley
            && !self.tile(unit.x, unit.y).terrain.is_water()
            && !self
                .cities
                .iter()
                .any(|city| (city.x, city.y) == (unit.x, unit.y) && self.is_port(city))
        {
            return false;
        }
        true
    }

    /// What the city a unit stands in can upgrade it to, and the price. The
    /// city must be linked to the resources the new type needs (`0x4c7c50`).
    pub fn paid_upgrade(&self, unit: &Unit) -> Option<(UnitKind, i32)> {
        // Read-only: one check of the trade network serves every walk below.
        self.ai.advisor_cache.with_memos(|| {
            let city = self
                .cities
                .iter()
                .find(|city| city.owner == unit.owner && (city.x, city.y) == (unit.x, unit.y))?;
            if !self.has_training_facility(city, unit.kind) {
                return None;
            }
            let target = self
                .buildable_unit_successor(city, unit.kind)
                .filter(|_| self.can_upgrade_here(unit))?;
            Some((target, self.upgrade_price(unit.owner, unit.kind, target)))
        })
    }

    fn upgrade_price(&self, owner: usize, original: UnitKind, target: UnitKind) -> i32 {
        use crate::rules::game_rules::Difficulty;
        let cost = |kind| {
            self.production_cost(owner, crate::sim::Production::Unit(kind))
                .max(1)
        };
        let mut price = 3 * (cost(target) - cost(original)).max(0);
        if self.has_active_wonder(owner, Building::LEONARDOS_WORKSHOP) {
            price /= 2;
        }
        // 0x5cf136 applies this discount after rounding both builds separately.
        if self.ai_handicaps(owner).is_some() {
            price /= match self.game_rules.difficulty {
                Difficulty::Chieftain | Difficulty::Warlord | Difficulty::Regent => 1,
                Difficulty::Monarch => 4,
                Difficulty::Emperor => 6,
                _ => 8,
            };
        }
        price
    }

    // Conquests 0x576f90 scans global slots, including eligible units outside
    // the selected stack. The selected unit only identifies the original type.
    pub(in crate::sim) fn upgrade_all_quote(&self, owner: usize, kind: UnitKind) -> (usize, i64) {
        self.units
            .iter()
            .filter(|unit| unit.owner == owner && unit.kind == kind)
            .filter_map(|unit| self.paid_upgrade(unit))
            .fold((0, 0), |(count, total), (_, cost)| {
                (count + 1, total + i64::from(cost))
            })
    }

    pub(in crate::sim) fn upgrade_all(
        &mut self,
        id: UnitId,
        kind: UnitKind,
        count: usize,
        total: i64,
    ) -> bool {
        let Some(selected) = self.unit(id) else {
            return false;
        };
        let owner = selected.owner;
        if selected.kind != kind
            || count == 0
            || total > i64::from(self.players[owner].gold)
            || self.upgrade_all_quote(owner, kind) != (count, total)
        {
            return false;
        }

        // 0x5773b0 checks live eligibility again in ascending slot order.
        // In-place upgrades keep IDs, selection and storage positions stable.
        for index in 0..self.units.len() {
            let unit = &self.units[index];
            if unit.owner == owner
                && unit.kind == kind
                && let Some((target, price)) = self.paid_upgrade(unit)
                && price <= self.players[owner].gold
            {
                self.players[owner].gold -= price;
                self.transform_upgraded_unit(index, target, price);
            }
        }
        self.refresh_visibility();
        true
    }

    pub(in crate::sim) fn upgrade_unit(
        &mut self,
        id: UnitId,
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
        // The replacement starts without a parent (0x5ca5bb), even if the
        // passenger was aboard a ship in port. Preserve its fortification.
        let unit = &self.units[unit_index];
        self.trace.unit_upgraded(self.turn, unit, target);
        self.explorer_paths.remove(&unit.id);
        self.ai.memory.explorers.remove(&unit.id);
        let state = unit.state;
        if unit.transport.is_some() {
            self.set_transport(unit_index, None);
        }
        let unit = &mut self.units[unit_index];
        let original = unit.kind;
        unit.kind = target;
        unit.set_experience_rank(unit.veteran.min(2));
        // 0x5cf2e0–0x5cf4f6 builds a new unit and copies no damage (0x5ca5b5).
        unit.hp = unit.max_hit_points();
        unit.moves_left = 0;
        unit.moved = true;
        // The new unit takes over a fortified state whole (`0x5cf3c0`).
        if matches!(state, UnitState::Fortifying | UnitState::Fortified) {
            unit.state = UnitState::Fortified;
        }
        if unit.owner == viewer {
            let message = format!(
                "{} upgraded to {} for {price} gold.",
                original.name(),
                target.name()
            );
            self.add_event(message);
        }
        self.reload_upgrade_cargo(unit_index);
    }

    fn reload_upgrade_cargo(&mut self, carrier_index: usize) {
        // 0x5cf444 scans direct children in slot order. We reuse the carrier
        // ID, so empty the old hold before testing space on the replacement.
        let carrier = self.units[carrier_index].id;
        let cargo: Vec<_> = self
            .units
            .iter()
            .enumerate()
            .filter_map(|(index, unit)| (unit.transport == Some(carrier)).then_some(index))
            .collect();
        for &index in &cargo {
            self.set_transport(index, None);
        }
        for index in cargo {
            if self.can_board_ship(&self.units[index], &self.units[carrier_index]) {
                self.set_transport(index, Some(carrier));
                self.units[index].state = UnitState::Fortifying;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    use crate::sim::{Command, Production, Tech, Terrain, lifecycle};

    #[test]
    fn passenger_upgrade_requires_movement_and_detaches_in_port_unless_in_an_army() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].buildings.push(Building::BARRACKS);
        let passenger = game.upgrade_fixture();
        let index = game.unit_index_by_id(passenger).unwrap();
        let army = game.spawn_unit(HUMAN, UnitKind::Army, 10, 20);
        let ship = game.spawn_unit(HUMAN, UnitKind::Galley, 10, 20);
        let mut member = game.units[index].clone();
        member.transport = Some(army);
        assert!(game.paid_upgrade(&member).is_none());
        game.ai.memory.explorers.insert(passenger);
        game.set_transport(index, Some(ship));
        assert!(!game.ai.memory.explorers.contains(&passenger));
        game.units[index].state = UnitState::Fortifying;
        game.units[index].moves_left = 1;
        let (target, price) = game.paid_upgrade(&game.units[index]).unwrap();
        game.units[index].moves_left = 0;
        assert!(!game.upgrade_unit(passenger, target, price));
        assert_eq!(game.upgrade_all_quote(HUMAN, UnitKind::Warrior), (0, 0));
        assert_eq!(game.cargo_count(ship), 1);
        game.units[index].moves_left = 1;
        assert!(game.upgrade_unit(passenger, target, price));
        let unit = game.unit(passenger).unwrap();
        assert_eq!((unit.transport, unit.x, unit.y), (None, 10, 20));
        assert_eq!(unit.state, UnitState::Fortified);
        assert_eq!(game.cargo_count(ship), 0);
    }

    #[test]
    fn smaller_replacement_reloads_by_slot_and_leaves_overflow_idle_in_place() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 10, 20);
        let ship = game.spawn_unit(HUMAN, UnitKind::Galleon, 10, 20);
        let index = game.unit_index_by_id(ship).unwrap();
        let passengers = [(); 3].map(|_| {
            let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 10, 20);
            game.unit_index_by_id(id).unwrap()
        });
        for i in passengers.into_iter().rev() {
            game.set_transport(i, Some(ship));
            game.units[i].state = UnitState::Fortified;
        }
        // Exercise replacement directly to simulate a shrinking scenario hold.
        assert!(game.can_upgrade_here(&game.units[index]));
        game.ai.memory.explorers.insert(ship);
        game.transform_upgraded_unit(index, UnitKind::Galley, 0);
        assert!(!game.ai.memory.explorers.contains(&ship));
        for &i in &passengers[..2] {
            assert_eq!(game.units[i].transport, Some(ship));
            assert_eq!(game.units[i].state, UnitState::Fortifying);
        }
        let overflow = &game.units[passengers[2]];
        assert_eq!((overflow.transport, overflow.x, overflow.y), (None, 10, 20));
        assert_eq!(overflow.state, UnitState::Idle);
        assert_eq!(game.cargo_count(ship), 2);
        assert!(game.valid_cargo_order());
    }

    #[test]
    fn upgrade_all_checks_the_total_before_spending_and_preserves_selection_ids() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].buildings.push(Building::BARRACKS);
        let first = game.upgrade_fixture();
        let field = game.spawn_unit(HUMAN, UnitKind::Warrior, 11, 20);
        let foreign = game.spawn_unit(1, UnitKind::Warrior, 10, 20);
        let second = game.upgrade_fixture();
        let kind = UnitKind::Warrior;
        let (target, price) = game.paid_upgrade(game.unit(first).unwrap()).unwrap();
        let total = 2 * i64::from(price);
        assert_eq!(game.upgrade_all_quote(HUMAN, kind), (2, total));
        let order = |unit_id, count, total| Command::UpgradeAll {
            unit_id,
            kind,
            count,
            total,
        };
        game.players[HUMAN].gold = total as i32 - 1;
        assert!(!game.apply(order(first, 2, total)));
        assert_eq!(game.players[HUMAN].gold, total as i32 - 1);
        for id in [first, second] {
            assert_eq!(game.unit(id).unwrap().kind, kind);
        }
        game.players[HUMAN].gold += 1;
        assert!(!game.apply(order(foreign, 2, total)));
        assert!(!game.apply(order(first, 1, total)));
        assert!(!game.apply(order(first, 2, total - 1)));
        assert!(game.apply(order(second, 2, total)));
        assert_eq!(game.players[HUMAN].gold, 0);
        for id in [first, second] {
            let unit = game.unit(id).unwrap();
            assert_eq!(
                (unit.kind, unit.moves_left, unit.hp),
                (target, 0, unit.max_hit_points())
            );
        }
        for id in [foreign, field] {
            assert_eq!(game.unit(id).unwrap().kind, kind);
        }
        assert_eq!(game.upgrade_all_quote(HUMAN, kind), (0, 0));
        assert!(!game.apply(order(field, 0, 0)));
    }

    #[test]
    fn upgrade_all_rechecks_city_eligibility_even_when_selected_unit_is_in_the_field() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].buildings.push(Building::BARRACKS);
        let id = game.upgrade_fixture();
        let kind = UnitKind::Warrior;
        let unit_id = game.spawn_unit(HUMAN, kind, 11, 20);
        let (count, total) = game.upgrade_all_quote(HUMAN, kind);
        let order = || Command::UpgradeAll {
            unit_id,
            kind,
            count,
            total,
        };
        game.cities[0]
            .buildings
            .retain(|&b| b != Building::BARRACKS);
        assert!(!game.apply(order()));
        game.cities[0].buildings.push(Building::BARRACKS);
        assert!(game.apply(order()));
        assert_ne!(game.unit(id).unwrap().kind, kind);
        assert_eq!(game.unit(unit_id).unwrap().kind, kind);
    }

    #[test]
    fn upgrades_use_each_sides_costs_and_the_computer_discount() {
        use crate::rules::game_rules::Difficulty;
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for (level, ai) in [(Difficulty::Monarch, 13), (Difficulty::Emperor, 8)] {
            game.game_rules.difficulty = level;
            assert_eq!(
                game.upgrade_price(HUMAN, UnitKind::Warrior, UnitKind::Swordsman),
                60
            );
            assert_eq!(
                game.upgrade_price(1, UnitKind::Warrior, UnitKind::Swordsman),
                ai
            );
        }
    }

    #[test]
    fn upgrades_require_training_and_resources_and_leave_elites_veteran_and_spent() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        let id = game.upgrade_fixture();
        game.units.last_mut().unwrap().set_experience_rank(3);
        assert!(game.paid_upgrade(game.unit_by_id(id).unwrap()).is_none());
        game.cities[0].buildings.push(Building::BARRACKS);
        let iron = game.tile_mut(10, 20).resource.take();
        assert!(game.paid_upgrade(game.unit_by_id(id).unwrap()).is_none());
        game.tile_mut(10, 20).resource = iron;
        let (target, price) = game.paid_upgrade(game.unit_by_id(id).unwrap()).unwrap();
        assert!(game.upgrade_unit(id, target, price));
        let unit = game.unit_by_id(id).unwrap();
        assert_eq!((unit.veteran, unit.moves_left), (2, 0));
    }

    #[test]
    fn paid_upgrades_preserve_veteran_rank_and_require_own_city() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].buildings.push(Building::BARRACKS);
        let id = game.upgrade_fixture();
        game.units.last_mut().unwrap().set_experience_rank(2);
        game.units.last_mut().unwrap().hp = 1;
        let original = game.units.last().unwrap().clone();
        game.start_lifecycle_observation();
        let missing = UnitKind::Legionary.stats().cost - UnitKind::Warrior.stats().cost;
        let price = 3 * missing;
        let expected_hp = UnitKind::Legionary.hit_points_at_rank(original.veteran);
        assert_eq!(
            game.paid_upgrade(&original),
            Some((UnitKind::Legionary, price))
        );
        assert!(!game.apply(Command::UpgradeUnit {
            unit_id: id,
            target: UnitKind::Legionary,
            price: price - 1,
        }));
        let gold = game.players[HUMAN].gold;
        assert!(game.apply(Command::UpgradeUnit {
            unit_id: id,
            target: UnitKind::Legionary,
            price,
        }));
        let unit = game.units.last().unwrap();
        assert_eq!(unit.veteran, 2);
        assert_eq!(unit.veteran_level, 2);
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
            unit_id: field,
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
        game.cities[0].buildings.push(Building::BARRACKS);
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
