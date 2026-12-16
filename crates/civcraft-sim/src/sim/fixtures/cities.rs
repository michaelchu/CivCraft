//! Typed cities preparation for deterministic fixtures.

use super::WorldBuilder;
use crate::sim::CityId;
use crate::{
    rules::{Building, Genus},
    world::Terrain,
};

impl WorldBuilder<'_> {
    /// Assign citizens through the normal city worker reconciler during setup.
    pub fn reconcile_workers(&mut self) {
        self.game.reconcile_city_workers();
    }

    pub fn city_food(&mut self, city_id: CityId, food: i32) {
        assert!(food >= 0);
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city exists");
        self.game.cities[index].food = food;
    }

    /// Exclude globally unique wonders from an isolated production comparison.
    pub fn completed_great_wonders(&mut self) {
        self.game.completed_wonders = Building::all()
            .filter(|building| building.data().genus == Genus::GreatWonder)
            .collect();
    }

    pub fn city(&mut self, owner: usize, position: (i32, i32), size: i32) -> CityId {
        assert!(
            owner < self.game.civilization_count,
            "inactive scenario city owner {owner}"
        );
        assert!(size > 0, "scenario city size must be positive");
        assert!(
            !self.game.tile(position.0, position.1).terrain.is_water(),
            "scenario city must start on land"
        );
        assert!(
            self.game.city_at(position.0, position.1).is_none(),
            "scenario city tile already occupied"
        );
        self.game.create_city(owner, position.0, position.1);
        let city = self.game.cities.last_mut().expect("city was just created");
        city.size = size;
        *city.entertainers_mut() = size;
        city.id
    }

    /// Install a regular city improvement already in place at the start.
    pub fn city_improvement(&mut self, city_id: CityId, building: Building) {
        assert_eq!(
            building.data().genus,
            Genus::Improvement,
            "expected a regular city improvement"
        );
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city must exist");
        if let Some(reason) = self
            .game
            .building_blocker(&self.game.cities[index], building)
        {
            panic!(
                "cannot preset {} in city {city_id}: {reason}",
                building.data().name
            );
        }
        self.game.cities[index].buildings.push(building);
    }

    /// Select a deterministic initial assignment of ordinary workable tiles.
    pub fn city_workers(&mut self, city_id: CityId, count: usize) {
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city exists");
        // Workers need owned tiles. Borders come only from culture, so a
        // fixture city that works more than its 3×3 square holds the first
        // culture expansion (the 21-tile fat X, equal to its work radius).
        if count > 0 && self.game.city_culture_score(&self.game.cities[index]) < 10 {
            self.game.cities[index].history = 10;
        }
        self.game.rebuild_city_ownership();
        let city = &self.game.cities[index];
        let worked: Vec<_> = self
            .game
            .map_city_radius(city)
            .map(|(_, _, x, y)| (x, y))
            .filter(|&(x, y)| self.game.tile_can_support_worker(city, x, y))
            .take(count)
            .collect();
        assert_eq!(worked.len(), count, "fixture needs enough worker tiles");
        self.game.cities[index].worked_tiles = worked;
        self.game.cities[index].specialists = [0; 3];
        self.game.cities[index].food = 0;
    }

    /// Toggle all existing governors atomically, preserving citizen assignments.
    pub fn governors_active(&mut self, active: bool) {
        for governor in self.game.governors.cities.values_mut() {
            governor.active = active;
        }
    }

    /// Preset the founding governor without recomputing citizen assignments.
    pub fn founding_governor(&mut self, city_id: CityId) {
        assert!(self.game.city_by_id(city_id).is_some());
        self.game.governors.cities.insert(
            city_id,
            crate::sim::CityGovernor {
                active: true,
                settings: crate::sim::GovernorSettings::FOUNDING,
            },
        );
    }

    /// Override installed improvements for a controlled economic stress fixture.
    pub fn city_buildings(&mut self, city_id: CityId, buildings: &[Building]) {
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city exists");
        self.game.cities[index].buildings = buildings.to_vec();
    }

    /// Install a culture-producing building and record its source age at the
    /// campaign's current year.
    pub fn culture_building(&mut self, city_id: CityId, building: Building) {
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city exists");
        let owner = self.game.cities[index].owner;
        if !self.game.cities[index].buildings.contains(&building) {
            self.game.cities[index].buildings.push(building);
        }
        self.game.cities[index].record_culture_building(building, owner, self.game.year);
    }

    pub fn production_stock(
        &mut self,
        city_id: CityId,
        production: crate::sim::Production,
        shields: i32,
    ) {
        assert!(shields >= 0);
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city exists");
        self.game.cities[index].production = production;
        self.game.cities[index].shields = shields;
    }

    /// Place a city with the simulation's ordinary founding defaults.
    pub fn founding_city(&mut self, owner: usize, position: (i32, i32)) -> CityId {
        self.founding_city_on(owner, position, Terrain::Grassland)
    }

    pub fn founding_city_on(
        &mut self,
        owner: usize,
        position: (i32, i32),
        terrain: Terrain,
    ) -> CityId {
        assert!(owner < self.game.civilization_count);
        assert!(!terrain.is_water());
        assert_eq!(
            self.game.map_wrap.normalize(position.0, position.1),
            Some(position),
            "fixture city must be founded on a canonical map tile"
        );
        self.game.tile_mut(position.0, position.1).terrain = terrain;
        self.game.create_city(owner, position.0, position.1);
        self.game.cities.last().expect("city was just created").id
    }

    pub fn city_population(&mut self, city_id: CityId, size: i32, specialists: Option<[i32; 3]>) {
        assert!(size > 0);
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city exists");
        self.game.cities[index].size = size;
        if let Some(specialists) = specialists {
            assert!(specialists.iter().all(|&n| n >= 0));
            self.game.cities[index].specialists = specialists;
        }
    }

    pub fn city_history(&mut self, city_id: CityId, history: i32) {
        assert!(history >= 0);
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city exists");
        self.game.cities[index].history = history;
    }

    /// Date the cities a turn apart, in the order they were placed. The older
    /// city wins a contested tile.
    pub fn cities_founded_in_order(&mut self) {
        let mut cities: Vec<_> = self.game.cities.iter_mut().collect();
        cities.sort_by_key(|city| city.id);
        for (city, turn) in cities.into_iter().zip(1..) {
            city.founded_turn = turn;
        }
    }

    /// Set a city's consecutive turns of disorder, as if it had been rioting.
    pub fn city_disorder_streak(&mut self, city_id: CityId, turns: i32) {
        assert!(turns >= 0);
        let index = self
            .game
            .city_index_by_id(city_id)
            .expect("fixture city exists");
        self.game.cities[index].anarchy = turns;
    }
}
