//! Pollution, contamination, and cleanup rules.

use super::{Building, City, Simulation, Terrain, Tile};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Contamination {
    Pollution,
    Fallout,
    Craters,
}

impl Contamination {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pollution => "pollution",
            Self::Fallout => "fallout",
            Self::Craters => "craters",
        }
    }
}

// Pinned Freeciv `common/city.c::generate_city_map_indices` builds this
// radius-5 city map under C2C3's ISO|HEX topology, then sorts by (distance,
// dx, dy). The result is the full draw domain used by `cityturn.c::place_pollution`.
// C2C3's game.ruleset sets `init_city_radius_sq = 5`.
pub(in crate::sim) const CITY_MAP_RADIUS_5: [(i32, i32); 19] = [
    (0, 0),
    (-1, -1),
    (-1, 0),
    (0, -1),
    (0, 1),
    (1, 0),
    (1, 1),
    (-2, -2),
    (-2, -1),
    (-2, 0),
    (-1, -2),
    (-1, 1),
    (0, -2),
    (0, 2),
    (1, -1),
    (1, 2),
    (2, 0),
    (2, 1),
    (2, 2),
];

impl Tile {
    #[cfg(test)]
    pub(crate) fn contamination_output(&self, value: i32) -> i32 {
        let value = (value - i32::from(self.craters)).max(0);
        let penalty = match (self.pollution, self.fallout) {
            (true, true) => 75,
            (true, false) | (false, true) => 50,
            _ => 0,
        };
        value - super::percent_of(value, penalty)
    }

    pub(crate) fn has_contamination(&self, target: Contamination) -> bool {
        match target {
            Contamination::Pollution => self.pollution,
            Contamination::Fallout => self.fallout,
            Contamination::Craters => self.craters,
        }
    }
}

/// Citizens a city holds before each further citizen adds one population
/// pollution point (AGENTS.md "Pollution (Civ III model)": one point per
/// citizen above 12).
const POLLUTION_FREE_CITIZENS: i32 = 12;

/// Percent chance per city pollution point that a polluted tile appears this
/// turn. PROVISIONAL: AGENTS.md "Pollution (Civ III model)" records that no
/// definite source gives this chance; the owner chose 2%, the top of the
/// community estimate of 1-2% per point. Do not tune it without asking the
/// owner.
const POLLUTION_CHANCE_PER_POINT: i32 = 2;

/// A city's Civ III pollution points, split into its two pools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) struct CityPollution {
    /// Sum of the BIQ BLDG `pollution` values of the city's improvements,
    /// at most 1 with a Recycling Center (`reduceBldgPollution`).
    pub(in crate::sim) buildings: i32,
    /// One point per citizen above 12, at most 1 with Mass Transit
    /// (`removePopPollution`).
    pub(in crate::sim) population: i32,
}

impl CityPollution {
    pub(in crate::sim) fn total(self) -> i32 {
        self.buildings + self.population
    }
}

impl Simulation {
    /// Civ III city pollution (AGENTS.md "Pollution (Civ III model)"). The
    /// Solar Plant has no reduction flag in the BIQ, so it reduces nothing.
    pub(in crate::sim) fn city_pollution(city: &City) -> CityPollution {
        let mut buildings: i32 = city
            .buildings
            .iter()
            .map(|building| building.data().pollution)
            .sum();
        if city.has_building(Building::RECYCLING_CENTER) {
            buildings = buildings.min(1);
        }
        let mut population = (city.size - POLLUTION_FREE_CITIZENS).max(0);
        if city.has_building(Building::MASS_TRANSIT) {
            population = population.min(1);
        }
        CityPollution {
            buildings,
            population,
        }
    }

    /// Percent chance that this city places a polluted tile this turn.
    pub(in crate::sim) fn pollution_risk(&self, city: &City) -> i32 {
        (Self::city_pollution(city).total() * POLLUTION_CHANCE_PER_POINT).min(100)
    }

    pub(in crate::sim) fn check_city_pollution(&mut self, city: &City) {
        let risk = self.pollution_risk(city);
        if risk == 0 || self.rand_below(100) >= risk {
            return;
        }
        if self.place_contamination(city, Contamination::Pollution) && self.is_viewer(city.owner) {
            self.add_event(format!("Pollution appeared near {}.", city.name));
        }
    }

    pub(in crate::sim) fn place_contamination(
        &mut self,
        city: &City,
        target: Contamination,
    ) -> bool {
        if target == Contamination::Craters {
            // Craters are a Civ III-only state, with no corresponding C2C3
            // extra or `place_pollution` cause. Preserve the existing local
            // adapter if a Civ III caller uses it.
            return self.place_craters(city);
        }

        // Freeciv samples the full city-map index space on every attempt. A
        // slot that maps beyond CivCraft's bounded polar edge consumes its
        // random draw but does not consume one of the 100 real-tile attempts.
        let mut checked_tiles = 0;
        while checked_tiles < 100 {
            let slot = self.rand_below(CITY_MAP_RADIUS_5.len() as i32) as usize;
            let (dx, dy) = CITY_MAP_RADIUS_5[slot];
            let Some((x, y)) = self.map_wrap.offset(city.x, city.y, dx, dy) else {
                continue;
            };

            let mut requirement_tile = self.tile(x, y).clone();
            if requirement_tile.terrain == Terrain::Volcano {
                // Volcano is Civ III-only; evaluate the C2C3 terrain flag
                // requirement with the same Mountain fallback used by the
                // existing terrain adapter, while writing to the real tile.
                requirement_tile.terrain = Terrain::Mountains;
            }
            let eligible = self
                .extra_requirements_met_at(
                    city.owner,
                    target.name(),
                    (x, y),
                    Some(&requirement_tile),
                )
                .expect("selected C2C3 contamination extra requirements are supported");
            if eligible {
                let tile = self.tile_mut(x, y);
                match target {
                    Contamination::Pollution => tile.pollution = true,
                    Contamination::Fallout => tile.fallout = true,
                    Contamination::Craters => unreachable!("handled above"),
                }
                return true;
            }
            checked_tiles += 1;
        }
        false
    }

    /// Civ III nuclear/crater pollution placement.
    fn place_craters(&mut self, city: &City) -> bool {
        let candidates: Vec<_> = self
            .map_city_radius(city)
            .map(|(_, _, x, y)| (x, y))
            .filter(|&(x, y)| {
                let tile = self.tile(x, y);
                !tile.craters && !tile.terrain.is_water()
            })
            .collect();
        if candidates.is_empty() {
            return false;
        }
        let (x, y) = candidates[self.rand_below(candidates.len() as i32) as usize];
        self.tile_mut(x, y).craters = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, UnitKind, WorkKind};
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::UnitId;

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn ruleset_city_map_draw_slots_match_isohex_radius_five_order() {
        fn isohex_distance(dx: i32, dy: i32) -> i32 {
            if (dx < 0 && dy > 0) || (dx > 0 && dy < 0) {
                dx.abs() + dy.abs()
            } else {
                dx.abs().max(dy.abs())
            }
        }

        assert_eq!(CITY_MAP_RADIUS_5.len(), 19);
        let mut previous = None;
        for &(dx, dy) in &CITY_MAP_RADIUS_5 {
            let distance_squared = isohex_distance(dx, dy).pow(2);
            assert!(
                distance_squared <= 5,
                "offset ({dx},{dy}) is outside radius 5"
            );
            let key = (distance_squared, dx, dy);
            assert!(previous.is_none_or(|before| before < key));
            previous = Some(key);
        }
    }

    #[test]
    fn pollution_placement_counts_only_real_tiles_within_100_attempts() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.tile_mut(12, 0).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 12, 0);
        let city = game.cities[0].clone();

        // Every real source slot is ineligible or already polluted, so the
        // placement must exhaust 100 valid tile checks. Polar slots remain in
        // the draw domain and are skipped without reducing that budget.
        for &(dx, dy) in &CITY_MAP_RADIUS_5 {
            let Some((x, y)) = game.map_wrap.offset(city.x, city.y, dx, dy) else {
                continue;
            };
            let tile = game.tile_mut(x, y);
            if (dx, dy) == (0, 0) {
                tile.terrain = Terrain::Grassland;
                tile.pollution = true;
            } else {
                tile.terrain = Terrain::Lake;
                tile.pollution = false;
            }
        }

        let mut expected = game.clone();
        let mut valid_attempts = 0;
        let mut draws = 0;
        while valid_attempts < 100 {
            let slot = expected.rand_below(CITY_MAP_RADIUS_5.len() as i32) as usize;
            let (dx, dy) = CITY_MAP_RADIUS_5[slot];
            draws += 1;
            if expected.map_wrap.offset(city.x, city.y, dx, dy).is_some() {
                valid_attempts += 1;
            }
        }
        let expected_next = expected.rand_below(1_000_000);

        assert!(!game.place_contamination(&city, Contamination::Pollution));
        assert!(
            draws > valid_attempts,
            "the polar edge must skip source slots"
        );
        assert_eq!(game.rand_below(1_000_000), expected_next);
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn pollution_placement_uses_ruleset_terrain_flags_and_allows_ocean() {
        let mut game = Simulation::new(crate::mapgen::generate(43));
        game.tile_mut(12, 20).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 12, 20);
        let city = game.cities[0].clone();
        let ocean_pos = game
            .map_wrap
            .offset(city.x, city.y, 0, 1)
            .expect("interior city-map slot is on-map");

        for &(dx, dy) in &CITY_MAP_RADIUS_5 {
            if let Some((x, y)) = game.map_wrap.offset(city.x, city.y, dx, dy) {
                game.tile_mut(x, y).terrain = Terrain::Lake;
            }
        }
        game.tile_mut(ocean_pos.0, ocean_pos.1).terrain = Terrain::Sea;

        let mut expected = game.clone();
        loop {
            let slot = expected.rand_below(CITY_MAP_RADIUS_5.len() as i32) as usize;
            if CITY_MAP_RADIUS_5[slot] == (0, 1) {
                break;
            }
        }
        let expected_next = expected.rand_below(1_000_000);

        assert!(game.place_contamination(&city, Contamination::Pollution));
        assert!(game.tile(ocean_pos.0, ocean_pos.1).pollution);
        assert_eq!(game.rand_below(1_000_000), expected_next);
    }

    #[test]
    fn pollution_can_spawn_and_cleanup_restores_output_one_extra_at_a_time() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for (_, _, x, y) in Simulation::city_radius_at(10, 20) {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
        }
        game.create_city(HUMAN, 10, 20);
        let city = game.cities[0].clone();
        assert_eq!(game.pollution_risk(&city), 0);
        // Iron Works 4 + Factory 2 + Mfg. Plant 2 + Power Plant 2 = 10 building
        // points plus 40 from 52 citizens: 50 points make a polluted tile
        // certain at two percent per point.
        let mut city = city;
        city.size = 52;
        city.buildings.extend([
            Building::IRON_WORKS,
            Building::FACTORY,
            Building::MFG_PLANT,
            Building::POWER_PLANT,
        ]);
        assert_eq!(game.pollution_risk(&city), 100);
        game.check_city_pollution(&city);
        let (_, _, x, y) = Simulation::city_radius(&city)
            .find(|&(_, _, x, y)| game.tile(x, y).pollution)
            .unwrap();
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Plains;
        tile.fallout = true;
        assert_eq!(tile.contamination_output(8), 2);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        assert!(game.apply(Command::Work(
            UnitId::new(worker),
            WorkKind::Clean(Contamination::Pollution)
        )));
        for _ in 0..23 {
            game.update_activities_and_restore();
        }
        assert!(game.tile(x, y).pollution);
        game.update_activities_and_restore();
        assert!(!game.tile(x, y).pollution);
        assert_eq!(game.tile(x, y).contamination_output(8), 4);
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn craters_reduce_each_tile_yield_but_are_not_a_ruleset_clean_target() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.resource = None;
        tile.river = false;
        tile.road = false;
        tile.railroad = false;
        tile.irrigation = false;
        tile.mine = false;
        tile.craters = true;
        let yields = tile.yields();
        assert_eq!(yields, (2, 0, 0));
        assert_eq!(
            (
                tile.contamination_output(yields.0),
                tile.contamination_output(yields.1),
                tile.contamination_output(yields.2),
            ),
            (1, 0, 0)
        );

        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        assert!(!game.begin_work(worker, WorkKind::Clean(Contamination::Craters)));
        for _ in 0..3 {
            game.update_activities_and_restore();
        }
        assert!(game.tile(x, y).craters);
        assert_eq!(game.tile(x, y).yields(), (2, 0, 0));
    }

    fn city_with(size: i32, buildings: &[Building]) -> City {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.tile_mut(10, 20).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 10, 20);
        let mut city = game.cities[0].clone();
        city.size = size;
        city.buildings = buildings.to_vec();
        city
    }

    fn points(size: i32, buildings: &[Building]) -> (i32, i32) {
        let pollution = Simulation::city_pollution(&city_with(size, buildings));
        (pollution.buildings, pollution.population)
    }

    /// AGENTS.md "Pollution (Civ III model)": building pollution is the sum of
    /// the BIQ BLDG `pollution` values (Factory, Mfg. Plant, Coal Plant and
    /// Offshore Platform 2, Iron Works 4, Airport, Research Lab and Commercial
    /// Dock 1).
    #[test]
    fn building_pollution_sums_the_biq_values_of_the_city_improvements() {
        assert_eq!(points(1, &[]), (0, 0));
        assert_eq!(points(1, &[Building::TEMPLE, Building::LIBRARY]), (0, 0));
        assert_eq!(points(1, &[Building::FACTORY]), (2, 0));
        assert_eq!(
            points(
                1,
                &[
                    Building::FACTORY,
                    Building::MFG_PLANT,
                    Building::POWER_PLANT,
                    Building::OFFSHORE_PLATFORM,
                    Building::IRON_WORKS,
                    Building::AIRPORT,
                    Building::RESEARCH_LAB,
                    Building::COMMERCIAL_DOCK,
                ]
            ),
            (15, 0)
        );
    }

    /// Recycling Center (`reduceBldgPollution`) caps building pollution at 1;
    /// the Solar Plant has no reduction flag and lowers nothing.
    #[test]
    fn recycling_center_caps_building_pollution_and_solar_plant_does_not() {
        let industry = [Building::FACTORY, Building::MFG_PLANT, Building::IRON_WORKS];
        assert_eq!(points(1, &industry), (8, 0));
        let mut recycled = industry.to_vec();
        recycled.push(Building::RECYCLING_CENTER);
        assert_eq!(points(1, &recycled), (1, 0));
        assert_eq!(points(1, &[Building::RECYCLING_CENTER]), (0, 0));
        for plant in [
            Building::SOLAR_PLANT,
            Building::HYDRO_PLANT,
            Building::NUCLEAR_PLANT,
            Building::HOOVER_DAM,
        ] {
            let mut powered = industry.to_vec();
            powered.push(plant);
            assert_eq!(points(1, &powered), (8, 0), "{}", plant.data().name);
        }
    }

    /// One population point per citizen above 12; Mass Transit
    /// (`removePopPollution`) caps the pool at 1.
    #[test]
    fn population_pollution_counts_citizens_above_twelve_and_mass_transit_caps_it() {
        assert_eq!(points(12, &[]), (0, 0));
        assert_eq!(points(13, &[]), (0, 1));
        assert_eq!(points(20, &[]), (0, 8));
        assert_eq!(points(20, &[Building::MASS_TRANSIT]), (0, 1));
        assert_eq!(points(12, &[Building::MASS_TRANSIT]), (0, 0));
        assert_eq!(
            points(20, &[Building::FACTORY, Building::MASS_TRANSIT]),
            (2, 1)
        );
        // Each reduction applies only to its own pool.
        assert_eq!(
            points(20, &[Building::FACTORY, Building::RECYCLING_CENTER]),
            (1, 8)
        );
    }

    /// The per-point chance is the provisional POLLUTION_CHANCE_PER_POINT,
    /// capped at certainty; a clean city draws no random number.
    #[test]
    fn pollution_risk_is_the_provisional_chance_per_point_capped_at_certainty() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.tile_mut(10, 20).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 10, 20);
        let mut city = game.cities[0].clone();
        assert_eq!(game.pollution_risk(&city), 0);
        let mut expected = game.clone();
        game.check_city_pollution(&city);
        assert_eq!(game.rand_below(1_000_000), expected.rand_below(1_000_000));

        city.size = 15;
        city.buildings = vec![Building::FACTORY];
        assert_eq!(game.pollution_risk(&city), 5 * POLLUTION_CHANCE_PER_POINT);
        city.size = 70;
        assert_eq!(game.pollution_risk(&city), 100);
    }

    /// The city screen shows one warning sign per pollution point.
    #[test]
    fn city_pollution_view_shows_the_city_pollution_points() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.tile_mut(10, 20).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 10, 20);
        let id = game.cities[0].city_id();
        assert_eq!(game.city_pollution_view(id), 0);
        game.cities[0].size = 14;
        game.cities[0].buildings.push(Building::FACTORY);
        assert_eq!(game.city_pollution_view(id), 4);
        assert_eq!(
            game.city_pollution_view(crate::sim::CityId::new(u32::MAX)),
            0
        );
    }

    /// The reduction buildings are the only BIQ records with the
    /// `reduceBldgPollution` and `removePopPollution` flags
    /// (tests/fixtures/civ3_building_records.json); Solar Plant has neither.
    #[test]
    fn pollution_reduction_buildings_carry_the_biq_flags() {
        #[derive(serde::Deserialize)]
        struct Record {
            name: String,
            flags: Vec<String>,
        }
        let records: Vec<Record> = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/civ3_building_records.json"
        ))
        .unwrap();
        let with_flag = |flag: &str| {
            records
                .iter()
                .filter(|record| record.flags.iter().any(|f| f == flag))
                .map(|record| record.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(with_flag("reduceBldgPollution"), ["Recycling Center"]);
        assert_eq!(with_flag("removePopPollution"), ["Mass Transit System"]);
        assert_eq!(Building::RECYCLING_CENTER.data().name, "Recycling Center");
        assert_eq!(Building::MASS_TRANSIT.data().name, "Mass Transit");
    }
}
