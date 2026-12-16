//! Private-rule checks and fixtures used by ordinary Rust unit tests.

use super::*;
use crate::sim::{Government, Terrain, offset_native_by_map};

impl super::Simulation {
    fn building_happiness_want(&self, city: &City, building: Building) -> f64 {
        self.building_happiness_want_with_luxury(city, building, self.city_forecast(city).luxury)
    }

    pub fn ai_happiness_effects_test(&mut self) {
        self.units.clear();
        self.cities.clear();
        self.completed_wonders.clear();
        self.flatten_terrain(Terrain::Grassland);
        self.create_city(1, 10, 24);
        self.cities[0].size = 5;
        self.players[1].government = Government::MONARCHY;
        self.players[1].known.push(Tech::MYSTICISM);
        let independent = self.building_happiness_want(&self.cities[0], Building::TEMPLE) > 0.0;
        self.cities[0].size = 2;
        self.players[1].government = Government::REPUBLIC;
        let id = self.cities[0].id;
        let field = offset_native_by_map(10, 24, 8, 0);
        // Keep these units inside national borders so this scenario measures
        // the city building effects without the separate Freeciv field-unit
        // unhappiness contribution.
        self.tile_mut(field.0, field.1).owner = Some(1);
        for _ in 0..4 {
            self.spawn_unit(1, UnitKind::Warrior, field.0, field.1);
            self.units.last_mut().unwrap().home_city = Some(id);
        }
        let wartime = self.building_happiness_want(&self.cities[0], Building::TEMPLE) == 0.0
            && self.building_happiness_want(&self.cities[0], Building::UNIVERSAL_SUFFRAGE) > 0.0
            && self.building_happiness_want(&self.cities[0], Building::POLICE_STATION) > 0.0;
        self.players[1].government = Government::DEMOCRACY;
        self.cities[0].buildings.push(Building::POLICE_STATION);
        let removal =
            self.building_happiness_want(&self.cities[0], Building::UNIVERSAL_SUFFRAGE) == 0.0;
        self.units.clear();
        self.cities[0].buildings.clear();
        self.cities[0].size = 1;
        self.players[1].government = Government::MONARCHY;
        for step in [4, 8] {
            let (x, y) = offset_native_by_map(10, 24, step, 0);
            self.create_city(1, x, y);
            self.cities.last_mut().unwrap().size = 10;
        }
        let ranged = self.building_happiness_want(&self.cities[0], Building::HANGING_GARDENS) > 0.0
            && self.building_happiness_want(&self.cities[0], Building::SISTINE_CHAPEL) == 0.0;
        assert!(independent);
        assert!(wartime);
        assert!(removal);
        assert!(ranged);
    }
}
