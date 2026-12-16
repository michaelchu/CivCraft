//! Unit checks and fixtures for private simulation behavior.

use super::*;

impl Simulation {
    pub fn run_disaster_test(&mut self, nuclear: bool) {
        let index = self
            .cities
            .iter()
            .position(|city| city.owner == HUMAN)
            .unwrap();
        self.cities[index].size = 2;
        let plant = if nuclear {
            Building::NUCLEAR_PLANT
        } else {
            Building::MFG_PLANT
        };
        self.cities[index].buildings.push(plant);
        // Native C oracle: the fifth/ fourth frequency draw is 183/738.
        self.set_random_seed(if nuclear { 171 } else { 1110 });
        self.check_disasters();
        let city = &self.cities[index];
        let contamination = if nuclear {
            Contamination::Fallout
        } else {
            Contamination::Pollution
        };
        let nearby_contamination =
            super::super::pollution::CITY_MAP_RADIUS_5
                .iter()
                .any(|&(dx, dy)| {
                    self.map_wrap
                        .offset(city.x, city.y, dx, dy)
                        .is_some_and(|(x, y)| self.tile(x, y).has_contamination(contamination))
                });
        assert_eq!(city.size, 2);
        assert!(!nearby_contamination);
    }
}
