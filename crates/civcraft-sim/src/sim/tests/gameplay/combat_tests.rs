//! Unit checks and fixtures for private simulation behavior.

use super::*;

impl Simulation {
    pub fn combat_population_test(&mut self) {
        self.units.clear();
        self.cities.clear();
        // Isolate population and automatic rearrangement from random terrain.
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Grassland;
            tile.resource = None;
            tile.river = false;
            tile.irrigation = false;
            tile.mine = false;
            tile.pollution = false;
            tile.fallout = false;
        }
        let (x, y) = (12, 20);
        let (nx, ny) = offset_native_by_map(x, y, 1, 0);
        self.tile_mut(nx, ny).terrain = Terrain::Grassland;
        self.create_city(1, nx, ny);

        let target = self.cities.len() - 1;
        self.cities[target].size = 5;
        self.cities[target].specialists = [0, 0, 3];
        self.cities[target].worked_tiles = Self::city_radius_at(nx, ny)
            .map(|(_, _, x, y)| (x, y))
            .filter(|&p| p != (nx, ny))
            .take(2)
            .collect();
        self.cities[target].food = Self::growth_box(5);
        self.spawn_unit(1, UnitKind::Warrior, nx, ny);

        let city_id = self.cities[target].id;
        assert!(self.reduce_city_population_from_bombard(city_id, HUMAN));
        let city = &self.cities[target];
        assert_eq!(city.size, 4);
        assert_eq!(city.food, Self::growth_box(4));
        assert_eq!(city.worked_tiles.len() as i32 + city.total_specialists(), 4);
    }
}
