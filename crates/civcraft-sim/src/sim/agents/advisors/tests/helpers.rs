//! Private-rule checks and fixtures used by ordinary Rust unit tests.

use super::*;
use crate::sim::{Government, Resource, Terrain, offset_native_by_map};

impl super::Simulation {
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

    #[cfg(test)]
    pub fn ai_wonder_advisor_test(&mut self) {
        self.units.clear();
        self.cities.clear();
        self.completed_wonders.clear();
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Plains;
            tile.resource = Some(Resource::Wheat);
            tile.irrigation = true;
            tile.road = true;
            tile.river = true;
            tile.hut = false;
            tile.known_by.set(1, true);
        }
        self.players[1].known = self.research_path(1, Tech::LITERATURE);
        // The Great Library no longer has a science effect (owner decision
        // 2026-12-11), so give the wonder advisor an empire-wide wonder with
        // value: the Hanging Gardens' content in every city.
        let monarchy = self.research_path(1, Tech::MONARCHY);
        self.players[1].known.extend(monarchy);
        self.players[1]
            .known
            .extend([Tech::ECONOMICS, Tech::POTTERY]);
        self.players[1].government = Government::MONARCHY;
        self.players[1].rates = [80, 20, 0];
        for (dx, dy) in [(0, 0), (3, 0), (6, 0), (0, 3), (3, 3), (6, 3)] {
            let (x, y) = offset_native_by_map(10, 24, dx, dy);
            self.create_city(1, x, y);
            let city = self.cities.last_mut().unwrap();
            city.size = 4;
            city.buildings.extend([Building::LIBRARY, Building::TEMPLE]);
            self.spawn_unit(1, UnitKind::Warrior, x, y);
            self.spawn_unit(1, UnitKind::Warrior, x, y);
            self.spawn_unit(1, UnitKind::Worker, x, y);
        }
        self.reconcile_city_workers();
        let Some(id) = self.ai_wonder_city(1) else {
            panic!("ai_wonder_advisor_test: no match for `Some(id)`");
        };
        let city = self
            .cities
            .iter()
            .find(|city| city.id == id)
            .unwrap()
            .clone();
        let Some(choice) = self.wonder_build_choice(&city) else {
            panic!("ai_wonder_advisor_test: no match for `Some(choice)`");
        };
        let Production::Building(_) = choice.production else {
            panic!("ai_wonder_advisor_test: no match for `Production::Building(_)`");
        };
        let chosen = self.choose_ai_production(1, id) == choice.production;
        self.change_production(id, choice.production);
        assert!(chosen);
    }
}
