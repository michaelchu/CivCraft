//! Civ III hitpoint recovery rules.

use crate::sim::{Building, Simulation, Unit};

impl Simulation {
    /// Calculate Civ III hitpoint gain for a unit at `(x, y)`.
    pub fn unit_hitpoint_gain_at(&self, unit: &Unit, x: i32, y: i32) -> i32 {
        let base = unit.max_hit_points();
        if base <= 0 {
            return 0;
        }
        (unit.hp + self.unit_hitpoint_delta_per_turn(unit, x, y)).clamp(0, base) - unit.hp
    }

    fn unit_hitpoint_delta_per_turn(&self, unit: &Unit, x: i32, y: i32) -> i32 {
        let base = unit.max_hit_points();
        if base <= 0 || unit.moved || unit.transport.is_some() {
            return 0;
        }

        if let Some(city) = self.city_at(x, y) {
            let full_heal = if unit.kind.is_naval() {
                city.has_building(Building::HARBOR)
            } else if unit.kind.is_aircraft() {
                city.has_building(Building::AIRPORT)
            } else {
                self.active_barracks(city)
                    || self.has_active_wonder(city.owner, Building::SUN_TZUS_WAR_ACADEMY)
            };
            return if full_heal { base } else { 2 };
        }

        match self.tile(x, y).owner {
            Some(owner) if owner == unit.owner => 2,
            None => 1,
            Some(_) => {
                let has_battlefield_medicine = self.cities.iter().any(|city| {
                    city.owner == unit.owner && city.has_building(Building::BATTLEFIELD_MEDICINE)
                });
                i32::from(has_battlefield_medicine)
            }
        }
    }

    /// Net recovery per stationary turn for planning an aircraft's repair
    /// destination. This intentionally ignores current damage so the planner
    /// can estimate the number of turns needed to reach full HP.
    pub(in crate::sim) fn stationary_unit_hp_recovery_at(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
    ) -> i32 {
        let mut stationary = unit.clone();
        stationary.moved = false;
        self.unit_hitpoint_delta_per_turn(&stationary, x, y).max(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::UnitId;
    use crate::sim::{Building, HUMAN, Terrain, UnitKind, UnitState};

    fn site_game() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.units.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(x, y).owner = None;
        game
    }

    #[test]
    fn civ3_city_healing_requires_domain_building_for_full_recovery() {
        let mut game = site_game();
        let airport_city = (14, 20);
        game.create_city(HUMAN, airport_city.0, airport_city.1);
        game.cities
            .last_mut()
            .unwrap()
            .buildings
            .push(Building::AIRPORT);

        let harbor_city = (16, 20);
        game.create_city(HUMAN, harbor_city.0, harbor_city.1);
        game.cities
            .last_mut()
            .unwrap()
            .buildings
            .push(Building::HARBOR);

        let barracks_city = (18, 20);
        game.create_city(HUMAN, barracks_city.0, barracks_city.1);
        game.cities
            .last_mut()
            .unwrap()
            .buildings
            .push(Building::BARRACKS);

        let ordinary_city = (20, 20);
        game.create_city(HUMAN, ordinary_city.0, ordinary_city.1);

        let fighter = Unit::new(
            UnitId::new(1),
            HUMAN,
            UnitKind::Fighter,
            airport_city.0,
            airport_city.1,
        );
        let hp = fighter.max_hit_points();
        assert_eq!(
            game.stationary_unit_hp_recovery_at(&fighter, airport_city.0, airport_city.1),
            hp
        );
        assert_eq!(
            game.stationary_unit_hp_recovery_at(&fighter, ordinary_city.0, ordinary_city.1),
            2
        );

        let galley = Unit::new(
            UnitId::new(2),
            HUMAN,
            UnitKind::Galley,
            harbor_city.0,
            harbor_city.1,
        );
        assert_eq!(
            game.stationary_unit_hp_recovery_at(&galley, harbor_city.0, harbor_city.1),
            galley.max_hit_points()
        );
        assert_eq!(
            game.stationary_unit_hp_recovery_at(&galley, barracks_city.0, barracks_city.1),
            2
        );

        let warrior = Unit::new(
            UnitId::new(3),
            HUMAN,
            UnitKind::Warrior,
            barracks_city.0,
            barracks_city.1,
        );
        assert_eq!(
            game.stationary_unit_hp_recovery_at(&warrior, barracks_city.0, barracks_city.1),
            warrior.max_hit_points()
        );
        assert_eq!(
            game.stationary_unit_hp_recovery_at(&warrior, ordinary_city.0, ordinary_city.1),
            2
        );

        let carrier = game.spawn_unit(HUMAN, UnitKind::Carrier, 22, 20);
        let mut aboard = fighter;
        aboard.transport = Some(carrier);
        assert_eq!(game.stationary_unit_hp_recovery_at(&aboard, 22, 20), 0);
    }

    #[test]
    fn civ3_field_healing_depends_on_moved_and_territory_ownership() {
        let mut game = site_game();
        let (x, y) = (10, 20);
        let mut warrior = Unit::new(UnitId::new(999), HUMAN, UnitKind::Warrior, x, y);
        warrior.set_experience_rank(3);
        warrior.hp = 1;

        // Neutral territory: +1 HP.
        assert_eq!(game.unit_hitpoint_gain_at(&warrior, x, y), 1);

        // Friendly territory: +2 HP (fortification does not change Civ III healing).
        game.tile_mut(x, y).owner = Some(HUMAN);
        assert_eq!(game.unit_hitpoint_gain_at(&warrior, x, y), 2);
        warrior.state = UnitState::Fortified;
        assert_eq!(game.unit_hitpoint_gain_at(&warrior, x, y), 2);

        // Enemy territory: 0 HP without Battlefield Medicine, +1 HP with it.
        game.tile_mut(x, y).owner = Some(1);
        assert_eq!(game.unit_hitpoint_gain_at(&warrior, x, y), 0);

        game.create_city(HUMAN, 14, 20);
        game.cities
            .last_mut()
            .unwrap()
            .buildings
            .push(Building::BATTLEFIELD_MEDICINE);
        assert_eq!(game.unit_hitpoint_gain_at(&warrior, x, y), 1);

        // Moved units never heal.
        warrior.moved = true;
        assert_eq!(game.unit_hitpoint_gain_at(&warrior, x, y), 0);
    }
}
