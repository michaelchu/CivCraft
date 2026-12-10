//! Random and rules-driven disasters affecting cities and terrain.
//!
//! Freeciv's 6 random city disasters are disabled under Civ III: Conquests
//! rules; Civ III uses volcanic eruptions (`volcanoes.rs`) and Global Warming
//! (`climate.rs`) instead.

use crate::sim::Simulation;

impl Simulation {
    #[cfg(test)]
    pub(in crate::sim) fn check_disasters(&mut self) {
        // Freeciv's 6 random city disasters (earthquake, flood, fire,
        // industrial_accident, nuclear_accident, robbery) are disabled in Civ III.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Building, Contamination, HUMAN, Terrain};

    #[test]
    fn freeciv_city_disasters_are_disabled() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].size = 9;
        game.cities[0].food = 12;
        game.cities[0].shields = 17;
        game.cities[0].buildings.push(Building::NUCLEAR_PLANT);
        game.cities[0].buildings.push(Building::MFG_PLANT);
        game.cities[0].buildings.push(Building::GRANARY);
        game.tile_mut(10, 20).terrain = Terrain::Hills;
        game.players[HUMAN].gold = 1000;

        for seed in 1..=20 {
            game.set_random_seed(seed);
            game.check_disasters();
        }

        assert_eq!(game.cities[0].size, 9);
        assert_eq!(game.cities[0].food, 12);
        assert_eq!(game.cities[0].shields, 17);
        assert_eq!(game.players[HUMAN].gold, 1000);
        assert!(game.cities[0].has_building(Building::GRANARY));
        assert!(
            game.tiles
                .iter()
                .all(|tile| !tile.has_contamination(Contamination::Pollution)
                    && !tile.has_contamination(Contamination::Fallout))
        );
    }
}
