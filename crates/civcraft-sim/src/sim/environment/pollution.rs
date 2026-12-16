//! Pollution, contamination, and cleanup rules.

use crate::sim::{Building, City, Contamination, Simulation, Terrain, Tile};

// Pinned Freeciv `common/city.c::generate_city_map_indices` builds this
// radius-5 city map under C2C3's ISO|HEX topology, then sorts by (distance,
// dx, dy). The result is the full draw domain used by `cityturn.c::place_pollution`.
// C2C3's game.ruleset sets `init_city_radius_sq = 5`.
// City pollution itself follows Civ III and does not use this area.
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
    /// What pollution and craters each take from the tile's food, shields and
    /// commerce (Civilopedia `GCON_Craters`: "Like pollution ... by one").
    /// Fallout is Civ III's pollution from a nuclear blast.
    pub(in crate::sim) fn contamination_loss(&self) -> i32 {
        i32::from(self.pollution || self.fallout) + i32::from(self.craters)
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
/// turn. Read from the original program (ECO-11, `0x4b9f00`) and approved by
/// the owner on 2026-12-15; see AGENTS.md "Pollution (Civ III model)".
const POLLUTION_CHANCE_PER_POINT: i32 = 1;

/// Tiles in a city's work area, without the city's own tile.
const WORK_AREA_TILES: usize = 20;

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
            self.in_script_words("POLLUTION", &[("$CITY0", city.name.clone())]);
            self.caption_last_notice_at(city.x, city.y);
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
        if target == Contamination::Pollution {
            return self.place_city_pollution(city);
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
                    Contamination::Fallout => tile.fallout = true,
                    Contamination::Pollution | Contamination::Craters => {
                        unreachable!("handled above")
                    }
                }
                return true;
            }
            checked_tiles += 1;
        }
        false
    }

    /// Civ III city pollution (ECO-21, `0x4b9f00`): from a random start, step
    /// round the 20 work-area tiles and take the first land tile a citizen of
    /// this city works, who leaves it. Returns whether that tile became polluted: a pick that
    /// is already polluted is not replaced by another tile.
    fn place_city_pollution(&mut self, city: &City) -> bool {
        let area: Vec<_> = self
            .map_city_radius(city)
            .filter(|&(dx, dy, _, _)| (dx, dy) != (0, 0))
            .map(|(_, _, x, y)| (x, y))
            .collect();
        let workers = city.tile_workers() as usize;
        let start = self.rand_below(WORK_AREA_TILES as i32) as usize;
        // Near a pole `area` is short. Its missing tiles are neighbours in the
        // circle, so treating them as the last slots keeps every tile's odds.
        let pick = (0..WORK_AREA_TILES)
            .filter_map(|step| area.get((start + step) % WORK_AREA_TILES).copied())
            .find(|&(x, y)| {
                !self.tile(x, y).terrain.is_water()
                    && city
                        .worked_tiles
                        .iter()
                        .take(workers)
                        .any(|&at| at == (x, y))
            });
        let Some((x, y)) = pick else {
            return false;
        };
        if std::mem::replace(&mut self.tile_mut(x, y).pollution, true) {
            return false;
        }
        self.leave_polluted_tile(city.id, (x, y));
        true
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
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::{Command, UnitKind, WorkKind};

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
    fn fallout_placement_counts_only_real_tiles_within_100_attempts() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.tile_mut(12, 0).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 12, 0);
        let city = game.cities[0].clone();

        // Every real source slot is ineligible or already has fallout, so the
        // placement must exhaust 100 valid tile checks. Polar slots remain in
        // the draw domain and are skipped without reducing that budget.
        for &(dx, dy) in &CITY_MAP_RADIUS_5 {
            let Some((x, y)) = game.map_wrap.offset(city.x, city.y, dx, dy) else {
                continue;
            };
            let tile = game.tile_mut(x, y);
            if (dx, dy) == (0, 0) {
                tile.terrain = Terrain::Grassland;
                tile.fallout = true;
            } else {
                tile.terrain = Terrain::Lake;
                tile.fallout = false;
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

        assert!(!game.place_contamination(&city, Contamination::Fallout));
        assert!(
            draws > valid_attempts,
            "the polar edge must skip source slots"
        );
        assert_eq!(game.rand_below(1_000_000), expected_next);
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn fallout_placement_uses_ruleset_terrain_flags_and_allows_ocean() {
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

        assert!(game.place_contamination(&city, Contamination::Fallout));
        assert!(game.tile(ocean_pos.0, ocean_pos.1).fallout);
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
        // points plus 90 from 102 citizens: 100 points make a polluted tile
        // certain at one percent per point.
        let mut city = city;
        city.size = 102;
        city.buildings.extend([
            Building::IRON_WORKS,
            Building::FACTORY,
            Building::MFG_PLANT,
            Building::POWER_PLANT,
        ]);
        assert_eq!(game.pollution_risk(&city), 100);
        game.check_city_pollution(&city);
        let (x, y) = game
            .map_wrap
            .position(game.tiles.iter().position(|tile| tile.pollution).unwrap());
        assert!(game.tile(x, y).pollution);
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Plains;
        tile.fallout = true;
        assert_eq!(tile.contamination_loss(), 1);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        assert!(game.apply(Command::Work(
            worker,
            WorkKind::Clean(Contamination::Pollution)
        )));
        for _ in 0..11 {
            game.update_activities_and_restore();
        }
        assert!(game.tile(x, y).pollution);
        game.update_activities_and_restore();
        assert!(!game.tile(x, y).pollution);
        assert_eq!(game.tile(x, y).contamination_loss(), 1);
    }

    #[test]
    fn craters_reduce_each_tile_yield_until_workers_clear_damage() {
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
                (yields.0 - tile.contamination_loss()).max(0),
                (yields.1 - tile.contamination_loss()).max(0),
                (yields.2 - tile.contamination_loss()).max(0),
            ),
            (1, 0, 0)
        );

        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        assert!(game.begin_work(worker, WorkKind::Clean(Contamination::Craters)));
        for _ in 0..11 {
            game.update_activities_and_restore();
        }
        assert!(game.tile(x, y).craters);
        game.update_activities_and_restore();
        assert!(!game.tile(x, y).craters);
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

    /// One percent per point, capped at certainty; a clean city draws no
    /// random number.
    #[test]
    fn pollution_risk_is_one_percent_per_point_capped_at_certainty() {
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
        assert_eq!(game.pollution_risk(&city), 5);
        city.size = 120;
        assert_eq!(game.pollution_risk(&city), 100);
    }

    /// A city on open grassland whose citizens work exactly `worked`, given as
    /// work-area offsets.
    fn city_working(y: i32, worked: &[(i32, i32)]) -> (Simulation, City) {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.flatten_terrain(Terrain::Grassland);
        game.create_city(HUMAN, 10, y);
        let mut city = game.cities[0].clone();
        city.worked_tiles = worked
            .iter()
            .map(|&offset| work_tile(&game, &city, offset).expect("the worked tile is on the map"))
            .collect();
        city.size = city.total_specialists() + worked.len() as i32;
        game.cities[0] = city.clone();
        (game, city)
    }

    fn work_tile(game: &Simulation, city: &City, offset: (i32, i32)) -> Option<(i32, i32)> {
        game.map_city_radius(city)
            .find(|&(dx, dy, _, _)| (dx, dy) == offset)
            .map(|(_, _, x, y)| (x, y))
    }

    /// Every tile that placement pollutes over many seeds.
    fn polluted_over_seeds(
        game: &Simulation,
        city: &City,
    ) -> std::collections::BTreeSet<(i32, i32)> {
        (1..=400)
            .filter_map(|seed| {
                let mut trial = game.clone();
                trial.set_random_seed(seed);
                trial
                    .place_contamination(city, Contamination::Pollution)
                    .then(|| {
                        let mut polluted =
                            (0..trial.tiles.len()).filter(|&index| trial.tiles[index].pollution);
                        let index = polluted.next().expect("a tile was polluted");
                        assert_eq!(polluted.next(), None, "only one tile is polluted");
                        trial.map_wrap.position(index)
                    })
            })
            .collect()
    }

    /// ECO-11 worked example: size 15 with 4 building pollution is 7 points,
    /// a 7% chance, and only a 0-99 draw below 7 pollutes.
    #[test]
    fn size_fifteen_with_four_building_pollution_has_a_seven_percent_chance() {
        let (game, mut city) = city_working(20, &[(1, 1)]);
        city.size = 15;
        city.buildings = vec![Building::FACTORY, Building::MFG_PLANT];
        assert_eq!(Simulation::city_pollution(&city).total(), 7);
        assert_eq!(game.pollution_risk(&city), 7);

        let mut draws_seen = std::collections::BTreeSet::new();
        for seed in 1..=2000 {
            let mut trial = game.clone();
            trial.set_random_seed(seed);
            let draw = trial.clone().rand_below(100);
            draws_seen.insert(draw);
            trial.check_city_pollution(&city);
            assert_eq!(
                trial.tiles.iter().any(|tile| tile.pollution),
                draw < 7,
                "draw {draw}"
            );
        }
        assert!(draws_seen.contains(&6) && draws_seen.contains(&7));
    }

    /// ECO-21: any of the 20 work-area tiles can be picked, never the center.
    #[test]
    fn pollution_can_pick_each_worked_tile_but_not_the_city_center() {
        let (game, mut city) = city_working(20, &[]);
        city.worked_tiles = game
            .map_city_radius(&city)
            .map(|(_, _, x, y)| (x, y))
            .collect();
        city.size = city.total_specialists() + city.worked_tiles.len() as i32;
        let mut expected: std::collections::BTreeSet<_> =
            city.worked_tiles.iter().copied().collect();
        assert!(expected.remove(&(city.x, city.y)));
        assert_eq!(expected.len(), WORK_AREA_TILES);
        assert_eq!(polluted_over_seeds(&game, &city), expected);
    }

    #[test]
    fn pollution_never_picks_unworked_or_water_tiles() {
        let land = (1, 1);
        let water = [(-1, -1), (2, 0), (0, 2), (-1, 3)];
        let worked: Vec<_> = water.into_iter().chain([land]).collect();
        let (mut game, city) = city_working(20, &worked);
        for (offset, terrain) in
            water
                .into_iter()
                .zip([Terrain::Coast, Terrain::Sea, Terrain::Ocean, Terrain::Lake])
        {
            let (x, y) = work_tile(&game, &city, offset).unwrap();
            game.tile_mut(x, y).terrain = terrain;
        }
        let land = work_tile(&game, &city, land).unwrap();
        assert_eq!(
            polluted_over_seeds(&game, &city),
            std::collections::BTreeSet::from([land])
        );
    }

    #[test]
    fn a_city_without_a_worked_land_tile_gets_no_pollution() {
        let (game, idle) = city_working(20, &[]);
        assert!(polluted_over_seeds(&game, &idle).is_empty());

        let (mut game, fishing) = city_working(20, &[(1, 1)]);
        let (x, y) = work_tile(&game, &fishing, (1, 1)).unwrap();
        game.tile_mut(x, y).terrain = Terrain::Coast;
        assert!(polluted_over_seeds(&game, &fishing).is_empty());
    }

    /// An already polluted pick uses up the turn's pollution.
    #[test]
    fn an_already_polluted_pick_does_not_move_to_another_tile() {
        let (mut game, city) = city_working(20, &[(1, 1), (-1, -1)]);
        let (x, y) = work_tile(&game, &city, (1, 1)).unwrap();
        game.tile_mut(x, y).pollution = true;
        let mut wasted = 0;
        for seed in 1..=100 {
            let mut trial = game.clone();
            trial.set_random_seed(seed);
            let placed = trial.place_contamination(&city, Contamination::Pollution);
            let polluted = trial.tiles.iter().filter(|tile| tile.pollution).count();
            assert_eq!(polluted, 1 + usize::from(placed));
            wasted += usize::from(!placed);
        }
        assert!((1..100).contains(&wasted), "{wasted}");
    }

    /// ECO-47: the citizen goes to the best free clean tile, and to
    /// entertaining when there is none; the player may put it back.
    #[test]
    fn a_citizen_leaves_the_tile_that_becomes_polluted() {
        let (mut game, city) = city_working(20, &[(1, 1)]);
        let id = city.id;
        let polluted = work_tile(&game, &city, (1, 1)).unwrap();
        let best = work_tile(&game, &city, (-1, -1)).unwrap();
        for (_, _, x, y) in game.map_city_radius(&city) {
            let tile = game.tile_mut(x, y);
            tile.owner = Some(HUMAN);
            tile.resource = None;
            tile.river = false;
            tile.terrain = Terrain::Tundra;
        }
        game.tile_mut(best.0, best.1).terrain = Terrain::Grassland;
        let mut crowded = game.clone();

        assert!(game.place_contamination(&city, Contamination::Pollution));
        assert!(game.tile(polluted.0, polluted.1).pollution);
        assert_eq!(game.cities[0].worked_tiles, [best]);
        assert_eq!(game.cities[0].total_specialists(), city.total_specialists());

        for (_, _, x, y) in crowded.map_city_radius(&city) {
            if (x, y) != polluted {
                crowded.tile_mut(x, y).pollution = true;
            }
        }
        assert!(crowded.place_contamination(&city, Contamination::Pollution));
        assert!(crowded.cities[0].worked_tiles.is_empty());
        assert_eq!(crowded.cities[0].entertainers(), city.entertainers() + 1);
        assert!(crowded.toggle_city_tile(id, polluted.0, polluted.1));
        assert_eq!(crowded.cities[0].worked_tiles, [polluted]);
    }

    /// Beside a polar edge the missing slots are stepped over.
    #[test]
    fn pollution_steps_over_slots_beyond_the_polar_edge() {
        for y in [0, crate::sim::MAP_H - 1] {
            let (game, mut city) = city_working(y, &[]);
            city.worked_tiles = game
                .map_city_radius(&city)
                .map(|(_, _, x, y)| (x, y))
                .filter(|&at| at != (city.x, city.y))
                .collect();
            assert!(city.worked_tiles.len() < WORK_AREA_TILES);
            city.size = city.total_specialists() + city.worked_tiles.len() as i32;
            let expected = city.worked_tiles.iter().copied().collect();
            assert_eq!(polluted_over_seeds(&game, &city), expected);
        }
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
