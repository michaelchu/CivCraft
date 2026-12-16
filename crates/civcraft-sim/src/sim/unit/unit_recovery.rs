//! Civ III hitpoint recovery rules.

use crate::sim::{Building, Simulation, Unit, UnitKind};

impl Simulation {
    /// Calculate Civ III hitpoint gain for a unit at `(x, y)`. An Army
    /// recovers a share of its hit points, the program's divisions truncated.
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
        let army = unit.kind == UnitKind::Army;
        let medicine = || {
            self.cities.iter().any(|city| {
                city.owner == unit.owner && city.has_building(Building::BATTLEFIELD_MEDICINE)
            })
        };

        if let Some(city) = self.city_at(x, y) {
            let full_heal = if unit.kind.is_naval() {
                city.has_building(Building::HARBOR)
            } else if unit.kind.is_aircraft() {
                city.has_building(Building::AIRPORT)
            } else {
                self.active_barracks(city)
            };
            return match (full_heal, army) {
                (true, false) => base,
                (false, false) => 2,
                (true, true) => base - 1,
                (false, true) if medicine() => (base - 1) * 2 / 3,
                (false, true) => (base - 1) / 2,
            };
        }
        // Ships recover only in port.
        if unit.kind.is_naval() {
            return 0;
        }

        // Land of our own, of nobody, or of a nation with a Right of Passage
        // with us.
        let welcome = self.tile(x, y).owner.is_none_or(|owner| {
            owner == unit.owner || self.diplomacy.passage_granted(owner, unit.owner)
        });
        if army {
            let share = match (welcome, medicine()) {
                (true, true) => 2,
                (true, false) | (false, true) => 3,
                (false, false) => 4,
            };
            (base - 1) / share
        } else {
            i32::from(welcome || medicine())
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

        // Our own land: no more than that, fortified or not.
        game.tile_mut(x, y).owner = Some(HUMAN);
        assert_eq!(game.unit_hitpoint_gain_at(&warrior, x, y), 1);
        warrior.state = UnitState::Fortified;
        assert_eq!(game.unit_hitpoint_gain_at(&warrior, x, y), 1);

        // Foreign land: 0 HP without Battlefield Medicine, +1 HP with it.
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

    /// An Army of three veterans: 12 hit points, recovering from 11.
    #[test]
    fn an_army_recovers_a_share_of_its_hit_points() {
        let mut game = site_game();
        let (x, y) = (10, 20);
        let mut army = Unit::new(UnitId::new(999), HUMAN, UnitKind::Army, x, y);
        army.army_max_hp = 12;
        army.hp = 1;
        let rates = |game: &mut Simulation| {
            let mut rates = Vec::new();
            for owner in [None, Some(HUMAN), Some(1)] {
                game.tile_mut(x, y).owner = owner;
                rates.push(game.unit_hitpoint_gain_at(&army, x, y));
            }
            rates
        };
        assert_eq!(rates(&mut game), [3, 3, 2]);
        game.create_city(HUMAN, 14, 20);
        game.create_city(HUMAN, 18, 20);
        game.cities[0].buildings.push(Building::BARRACKS);
        let in_city = |game: &Simulation| {
            [14, 18].map(|city| {
                let mut army = army.clone();
                army.x = city;
                game.unit_hitpoint_gain_at(&army, city, y)
            })
        };
        assert_eq!(in_city(&game), [11, 5]);
        game.cities[0]
            .buildings
            .push(Building::BATTLEFIELD_MEDICINE);
        assert_eq!(in_city(&game), [11, 7]);
        assert_eq!(rates(&mut game), [5, 5, 3]);
    }

    #[test]
    fn ships_recover_only_in_port() {
        let mut game = site_game();
        let (x, y) = (10, 20);
        let mut ship = Unit::new(UnitId::new(999), HUMAN, UnitKind::Galley, x, y);
        ship.hp = 1;
        game.tile_mut(x, y).terrain = Terrain::Sea;
        for owner in [None, Some(HUMAN)] {
            game.tile_mut(x, y).owner = owner;
            assert_eq!(game.unit_hitpoint_gain_at(&ship, x, y), 0);
        }
    }
}
