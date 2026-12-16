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
        // The City Walls row is +50 (conquests.biq Walls defence_bonus)
        // against land units and ships; Coastal Defense has none. The SAM is
        // valued as one +100 Air row for its anti-air shot.
        let quiet = value(self, Building::CITY_WALLS) == 1.0
            && value(self, Building::COASTAL_DEFENSE) == 0.0
            && value(self, Building::SAM_BATTERY) == 3.0;
        // is_capital includes the secondary Capital_City value1 as well as
        // the primary Palace value2; it is not is_primary_capital.
        self.cities[0].buildings.push(Building::FORBIDDEN_PALACE);
        let quiet = quiet
            && value(self, Building::CITY_WALLS) == 5.0
            && value(self, Building::COASTAL_DEFENSE) == 0.0;
        self.cities[0]
            .buildings
            .retain(|&b| b != Building::FORBIDDEN_PALACE);
        let remote = offset_native_by_map(10, 24, 4, 0);
        self.spawn_unit(HUMAN, UnitKind::Marine, remote.0, remote.1);
        let unit_only = value(self, Building::CITY_WALLS) == 1.0;
        self.create_city(HUMAN, remote.0, remote.1);
        let cities = unit_only
            && value(self, Building::CITY_WALLS) == 41.0
            && value(self, Building::SAM_BATTERY) == 83.0;
        self.cities.retain(|city| city.owner == 1);
        self.units.clear();
        let coast = offset_native_by_map(10, 24, 1, 0);
        self.tile_mut(coast.0, coast.1).terrain = Terrain::Sea;
        self.spawn_unit(HUMAN, UnitKind::Battleship, coast.0, coast.1);
        let ocean = value(self, Building::COASTAL_DEFENSE) == 0.0
            && value(self, Building::SAM_BATTERY) == 19.0;
        self.spawn_unit(HUMAN, UnitKind::Transport, coast.0, coast.1);
        let rows = ocean
            && value(self, Building::CITY_WALLS) == 12.0
            && value(self, Building::COASTAL_DEFENSE) == 0.0
            && value(self, Building::SAM_BATTERY) == 25.0;
        (quiet, cities, rows)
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
        let quiet = self.native_city_defense_choice(&self.cities[0]).0.is_none();
        let near = offset_native_by_map(10, 24, 1, 0);
        self.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
        let first = self
            .native_city_defense_choice(&self.cities[0])
            .0
            .is_some_and(|choice| choice.want > 0.0);
        self.spawn_unit(1, UnitKind::Spearman, 10, 24);
        // Danger rating2 => total4 => qdanger16; fortified Spearman
        // defense rating10 => defense100, giving a native16 percent bid.
        let defended_assessment = self.advisor_guard_city_assessment(&self.cities[0]);
        let defended = defended_assessment.danger > 0
            && defended_assessment.defense > 0
            && self.native_city_defense_choice(&self.cities[0]).0.is_some();
        self.units.clear();
        self.cities[0].size = 3;
        self.cities[0].specialists[2] = 1;
        let police = self
            .native_city_defense_choice(&self.cities[0])
            .0
            .is_some_and(|choice| choice.want > 0.0);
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
