//! Unit checks and fixtures for private simulation behavior.

use super::*;

impl Simulation {
    pub fn government_ui_fixture(&mut self) {
        // Start from an unlocked government so the UI scenario can exercise
        // a real change to Despotism while Monarchy remains tech-locked.
        let player = &mut self.players[HUMAN];
        player.government = Government::REPUBLIC;
        if !player.known.contains(&Tech::THE_REPUBLIC) {
            player.known.push(Tech::THE_REPUBLIC);
        }
        player.known.retain(|&tech| tech != Tech::MONARCHY);
        player.revolution_target = None;
        player.revolution_turn = None;
    }

    pub fn despotism_upkeep_test(&mut self) {
        // Conquests charges excess unit support in gold. Run this in an
        // isolated unit tests copy so fixture units and turn advancement do not
        // alter the UI review campaign.
        self.players[HUMAN].government = Government::DESPOTISM;
        self.players[HUMAN].revolution_target = None;
        self.players[HUMAN].revolution_turn = None;
        let Some(city) = self.cities.iter().find(|city| city.owner == HUMAN) else {
            panic!("despotism_upkeep_test: no match for `Some(city)`");
        };
        let (city_id, x, y) = (city.id, city.x, city.y);
        // Equalize the workable land so reassignment cannot change tax income.
        for (_, _, tx, ty) in self.map_city_radius_at(x, y) {
            let tile = self.tile_mut(tx, ty);
            tile.terrain = crate::sim::Terrain::Grassland;
            tile.resource = None;
            tile.river = false;
            tile.river_edges = 0;
            tile.road = true;
        }
        // Isolate the unit-support check from the opening UI city's current
        // population and specialist mix; a size-four city can represent the
        // C2C3 military-content rules without falling into disorder.
        if let Some(city) = self.cities.iter_mut().find(|city| city.id == city_id) {
            city.size = 4;
            city.specialists = [0; 3];
            city.food = 10;
            city.was_happy = false;
        }
        self.reconcile_city_workers();
        self.players[HUMAN].gold = 100;

        self.units.retain(|unit| unit.owner != HUMAN);
        let supported_units: Vec<UnitId> = (0..5)
            .map(|_| self.spawn_unit(HUMAN, UnitKind::Warrior, x, y))
            .collect();
        for unit_id in supported_units.iter().rev().take(3) {
            if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == *unit_id) {
                unit.home_city = Some(city_id);
                unit.home_order = unit.id.get();
            }
        }
        self.reconcile_city_workers();

        let city = self.cities.iter().find(|city| city.id == city_id).unwrap();
        let upkeep = self.city_unit_upkeep(city);
        let (_, _, trade) = self.city_yields(city);
        let [_, gold, luxury] = self.city_trade(city, trade);
        let disorder = self.city_in_disorder(city, luxury);
        assert_eq!((upkeep.gold, upkeep.shields), (1, 0));
        assert!(!disorder);

        let revenue = if disorder { 0 } else { gold };
        let expected_treasury =
            self.players[HUMAN].gold + revenue - self.building_upkeep(city) - upkeep.gold;
        assert!(self.apply(super::Command::EndTurn));
        assert_eq!(self.players[HUMAN].gold, expected_treasury);
        assert!(self.cities.iter().any(|city| city.id == city_id));
    }
}
