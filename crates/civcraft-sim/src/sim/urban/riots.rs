//! A mob may destroy a building while a city stays in disorder (GOV-13,
//! `0x4c56b3`).

use crate::rules::native::{LABOR_RULES, economy};
use crate::sim::{Building, CityId, Simulation};

impl Simulation {
    /// Record the city turn after meltdown checks have read yesterday's state.
    pub(in crate::sim) fn resolve_city_disorder(&mut self, id: CityId) {
        let Some(index) = self.city_index_by_id(id) else {
            return;
        };
        let city = &self.cities[index];
        if !self.city_forecast(city).disorder {
            self.cities[index].anarchy = 0;
            return;
        }
        let owner = city.owner;
        let streak = city.anarchy.saturating_add(1);
        self.cities[index].anarchy = streak;
        if streak >= 2 {
            self.mob_attacks_buildings(index);
        }
        self.check_disorder_overthrow(owner, streak);
    }

    /// Call on each further turn of disorder, not the first.
    pub(in crate::sim) fn mob_attacks_buildings(&mut self, index: usize) {
        let chance = LABOR_RULES.chance_of_rioting;
        if self.rand_below(100) >= chance || self.cities[index].has_building(Building::PALACE) {
            return;
        }
        let size = self.cities[index].size;
        if size <= economy().city.town_max_size && self.rand_below(100) >= 2 * chance {
            return;
        }
        // Any building type at a time, so a city with few of them often loses none.
        for _ in 0..size + 21 {
            let pick = self.rand_below(Building::count() as i32) as usize;
            let building = Building::all().nth(pick).expect("a building type");
            if building.data().genus == crate::rules::Genus::Improvement
                && building != Building::AQUEDUCT
                && building != Building::HOSPITAL
                && self.cities[index].has_building(building)
            {
                return self.lose_building_to_mob(index, building);
            }
        }
    }

    fn lose_building_to_mob(&mut self, index: usize, building: Building) {
        let city = &mut self.cities[index];
        city.buildings.retain(|&standing| standing != building);
        city.forget_culture_building(building);
        let (owner, city, building) = (city.owner, city.name.clone(), building.data().name);
        self.ai.advisor_cache.memos().clear_connected_resources();
        if self.is_viewer(owner) {
            self.add_event(format!(
                "Civil Disorder intensifies in {city}! The mob has destroyed {building}!"
            ));
            self.in_script_words(
                "CIVIL_DISORDER_INTENSIFIES",
                &[("$CITYNAME0", city), ("$IMPROVEMENT1", building.to_owned())],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::rules::Genus;
    use crate::sim::{Building, HUMAN, Simulation, Terrain};

    /// Of 2,000 turns, how many cost the city a building.
    fn losses(size: i32, buildings: &[Building]) -> i32 {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        game.cities[0].size = size;
        (0..2000)
            .filter(|_| {
                game.cities[0].buildings = buildings.to_vec();
                game.mob_attacks_buildings(0);
                game.cities[0].buildings.len() < buildings.len()
            })
            .count() as i32
    }

    #[test]
    fn a_mob_strikes_one_turn_in_five_and_towns_less() {
        // With every ordinary building standing, the search nearly always finds one.
        let all: Vec<_> = Building::all()
            .filter(|b| b.data().genus == Genus::Improvement)
            .collect();
        assert!((330..=470).contains(&losses(8, &all)));
        assert!((110..=210).contains(&losses(6, &all)));
    }

    #[test]
    fn a_mob_spares_the_capital_wonders_and_what_lets_a_city_grow() {
        assert_eq!(losses(8, &[Building::PALACE, Building::TEMPLE]), 0);
        assert_eq!(
            losses(
                8,
                &[Building::ORACLE, Building::AQUEDUCT, Building::HOSPITAL]
            ),
            0
        );
    }

    #[test]
    fn the_first_turn_of_disorder_costs_no_building() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        let id = game.cities[0].id;
        game.cities[0].size = 12;
        let mut lost = 0;
        for _ in 0..200 {
            game.cities[0].buildings = vec![Building::BARRACKS, Building::GRANARY];
            game.cities[0].anarchy = 0;
            assert!(game.city_forecast(&game.cities[0]).disorder);
            game.resolve_city_disorder(id);
            assert_eq!(game.cities[0].buildings.len(), 2);
            game.resolve_city_disorder(id);
            lost += 2 - game.cities[0].buildings.len();
        }
        assert!(lost > 0);
    }
}
