//! Unit checks and fixtures for private simulation behavior.

use super::super::*;

impl Simulation {
    pub fn native_defensive_effects_test(&mut self) -> (bool, bool, bool) {
        self.units.clear();
        // Germany does not take to others for living in Despotism as it does.
        self.players[1].civilization_id = Some("germany".into());
        self.cities.clear();
        self.diplomacy.relations.clear();
        self.flatten_terrain(Terrain::Grassland);
        self.create_city(1, 10, 24);
        self.cities[0].buildings.retain(|&b| b != Building::PALACE);
        let value =
            |sim: &Self, building| sim.defensive_building_effect_want(&sim.cities[0], building);
        self.sign_pact(1, HUMAN, crate::sim::Pact::War);
        let quiet =
            value(self, Building::CITY_WALLS) == 0.0 && value(self, Building::SAM_BATTERY) == 0.0;
        let near = offset_native_by_map(10, 24, 1, 0);
        self.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
        let land =
            value(self, Building::CITY_WALLS) > 0.0 && value(self, Building::SAM_BATTERY) == 0.0;
        self.units.clear();
        self.tile_mut(near.0, near.1).terrain = Terrain::Sea;
        self.spawn_unit(HUMAN, UnitKind::Battleship, near.0, near.1);
        let sea =
            value(self, Building::CITY_WALLS) > 0.0 && value(self, Building::SAM_BATTERY) == 0.0;
        (quiet, land, sea)
    }

    pub fn native_city_defense_advisor_test(&mut self) -> (bool, bool, bool, bool) {
        self.units.clear();
        // Germany does not take to others for living in Despotism as it does.
        self.players[1].civilization_id = Some("germany".into());
        self.cities.clear();
        self.diplomacy.relations.clear();
        self.flatten_terrain(Terrain::Grassland);
        self.players[1].known = vec![Tech::BRONZE_WORKING];
        self.players[1].government = Government::DESPOTISM;
        self.create_city(1, 10, 24);
        let quiet = !self.city_defense_alarm(&self.cities[0]);
        let near = offset_native_by_map(10, 24, 1, 0);
        self.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
        let first = self.best_city_defender(&self.cities[0]).is_some();
        self.spawn_unit(1, UnitKind::Spearman, 10, 24);
        let defended_assessment = self.advisor_guard_city_assessment(&self.cities[0]);
        let defended = defended_assessment.danger > 0
            && defended_assessment.defense > 0
            && self.city_defenders(&self.cities[0]).next().is_some();
        self.units.clear();
        self.cities[0].size = 3;
        self.cities[0].specialists[2] = 1;
        let police = self.city_martial_law_want(&self.cities[0]) > 0.0;
        (quiet, first, defended, police)
    }

    pub fn ai_growth_expansion_test(&mut self) {
        self.units.clear();
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Plains;
            tile.resource = Some(Resource::Wheat);
            tile.irrigation = true;
            tile.river = false;
            tile.hut = false;
        }
        self.create_city(1, 10, 24);
        self.cities[0].size = 6;
        self.cities[0].buildings.extend([
            Building::TEMPLE,
            Building::CATHEDRAL,
            Building::COLOSSEUM,
        ]);
        self.spawn_unit(1, UnitKind::Warrior, 10, 24);
        self.players[1]
            .known
            .extend([Tech::POTTERY, Tech::CONSTRUCTION]);
        self.reconcile_city_workers();
        let city = self.cities[0].clone();
        let size_limit = self.city_size_limit(&city);
        let mut with_aqueduct = city.clone();
        with_aqueduct.buildings.push(Building::AQUEDUCT);
        let aqueduct_extends_city_limit =
            size_limit == 6 && self.city_size_limit(&with_aqueduct) == 12;
        let aqueduct_available = self.building_blocker(&city, Building::AQUEDUCT).is_none();
        assert!(aqueduct_extends_city_limit);
        assert!(aqueduct_available);
    }
}
