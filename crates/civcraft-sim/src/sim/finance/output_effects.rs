//! Ruleset effects that modify city and player output.

#[cfg(test)]
use crate::sim::Government;
use crate::sim::{City, Simulation};

impl Simulation {
    #[cfg(test)]
    pub(in crate::sim) fn shield_output_bonus(&self, city: &City) -> i32 {
        self.city_output_bonus_percent(city, "Shield", self.players[city.owner].government, None)
    }

    pub(in crate::sim) fn base_city_celebrating(&self, city: &City) -> bool {
        city.size
            >= crate::sim::economy::ruleset::CityEconomySettings::campaign().celebrate_size_limit
            && city.was_happy
    }

    #[cfg(test)]
    pub(in crate::sim) fn government_food_output(
        &self,
        city: &City,
        gross: i32,
        government: Government,
    ) -> i32 {
        self.city_output_after_bonus(city, gross, "Food", government, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Building, Government, HUMAN};

    #[test]
    fn industry_and_power_apply_real_shield_bonuses_without_stacking_plants() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        assert_eq!(Building::POWER_PLANT.data().name, "Power Plant");
        game.industrial_output_test();
    }

    /// Civilopedia improvements and the CivFanatics power plant guide (cited in
    /// `effect_table.rs`): bonuses add on the base shields, a plant needs a
    /// Factory and applies once, the Manufacturing Plant adds its own +50%.
    #[test]
    fn shield_bonuses_add_and_plants_need_a_factory() {
        let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
        game.create_city(HUMAN, 10, 24);
        let bonus = |game: &Simulation| game.shield_output_bonus(&game.cities[0]);
        let base = 32;
        let shields = |game: &Simulation| base * bonus(game) / 100;
        // A plant without a Factory gives nothing.
        game.cities[0].buildings.push(Building::POWER_PLANT);
        assert_eq!(bonus(&game), 100);
        // Factory + Coal Plant + Manufacturing Plant: 32 * 2.5 = 80.
        game.cities[0]
            .buildings
            .extend([Building::FACTORY, Building::MFG_PLANT]);
        assert_eq!(shields(&game), 80);
        // Nuclear replaces Coal: 32 * (1 + .5 + .5 + 1) = 96.
        game.cities[0]
            .buildings
            .retain(|&b| b != Building::POWER_PLANT);
        game.cities[0].buildings.push(Building::NUCLEAR_PLANT);
        assert_eq!(shields(&game), 96);
        // Hydro + Solar + Nuclear together still count only the Nuclear Plant.
        game.cities[0]
            .buildings
            .extend([Building::HYDRO_PLANT, Building::SOLAR_PLANT]);
        assert_eq!(shields(&game), 96);
        // Without the Factory nothing but the Manufacturing Plant row's
        // prerequisite fails: no bonus at all.
        game.cities[0].buildings.retain(|&b| b != Building::FACTORY);
        assert_eq!(bonus(&game), 100);
    }

    /// conquests.biq BLDG "Hoover Dam" `gain_on_continent` = Hydro Plant
    /// (tests/fixtures/civ3_building_records.json): the owner's Factory cities
    /// on the wonder's continent get the plant's +50%, not other continents'.
    #[test]
    fn hoover_shield_bonus_reaches_the_owners_factory_cities_on_its_continent() {
        let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
        game.create_city(HUMAN, 10, 24);
        game.create_city(HUMAN, 16, 24);
        game.cities[1].buildings.push(Building::FACTORY);
        assert_eq!(game.shield_output_bonus(&game.cities[1]), 150);
        game.cities[0].buildings.push(Building::HOOVER_DAM);
        game.completed_wonders.push(Building::HOOVER_DAM);
        assert_eq!(game.shield_output_bonus(&game.cities[1]), 200);
        // A real Hydro Plant does not count twice.
        game.cities[1].buildings.push(Building::HYDRO_PLANT);
        assert_eq!(game.shield_output_bonus(&game.cities[1]), 200);
        // Another player's Factory city gets nothing.
        game.create_city(1, 20, 24);
        game.cities[2].buildings.push(Building::FACTORY);
        assert_eq!(game.shield_output_bonus(&game.cities[2]), 150);
        // The virtual Hydro Plant needs the city's Factory.
        game.create_city(HUMAN, 22, 24);
        assert_eq!(game.shield_output_bonus(&game.cities[3]), 100);
    }

    #[test]
    fn shield_waste_includes_factory_output_before_integer_rounding() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.industrial_output_test();
        let mut city = game.cities[0].clone();
        city.buildings = vec![Building::FACTORY];
        let tiles: Vec<_> = Simulation::city_radius(&city)
            .map(|(_, _, x, y)| (x, y))
            .collect();
        let mut distinguished_order = false;
        for workers in 1..=tiles.len() {
            city.size = workers as i32;
            city.specialists = [0; 3];
            city.worked_tiles = tiles[..workers].to_vec();
            game.players[HUMAN].government = Government::COMMUNISM;
            game.cities[0].buildings = vec![Building::PALACE];
            city.buildings = vec![Building::PALACE];
            let raw = game.city_yields(&city).1;
            game.cities[0].buildings.clear();
            city.buildings = vec![Building::FACTORY];
            game.players[HUMAN].government = Government::DEMOCRACY;
            // Democracy's base shield waste is 25%; this city is on its
            // capital tile, without a courthouse/palace relief in the query.
            let boosted = raw * 150 / 100;
            let expected = boosted - ((f64::from(boosted) * 0.25).round() as i32);
            assert_eq!(game.city_yields(&city).1, expected);
            distinguished_order |=
                expected != (raw - ((f64::from(raw) * 0.25).round() as i32)) * 150 / 100;
        }
        assert!(distinguished_order);
    }
}

#[cfg(test)]
mod city_output_tests {
    use super::*;
    use crate::sim::{BARBARIANS, Building, Government, Terrain, offset_native_by_map};

    fn fixture() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.city_records.clear_rapture();
        game.use_output_neutral_civilization(1);
        game.players[1].government = Government::COMMUNISM;
        game.players[1].known.clear();
        game.players[1].gold = 100_000;
        for tile in &mut game.tiles {
            tile.terrain = Terrain::Grassland;
            tile.resource = None;
            tile.owner = None;
            tile.clear_improvements();
            tile.river = false;
            tile.pollution = false;
            tile.fallout = false;
            tile.hut = false;
        }
        game.create_city(1, 12, 24);
        game
    }

    /// conquests.biq BLDG: Copernicus' Observatory carries `doublesResearchOutput`
    /// (+100% science in its own city); the Great Library has no science effect
    /// of its own, only its technology grant (owner decision 2026-12-11).
    #[test]
    fn copernicus_doubles_science_in_its_city_and_the_great_library_adds_none() {
        let mut game = fixture();
        // The Great Library bonus has a World + survives requirement. Keep
        // every civilization below its obsolescence advance in this fixture.
        for player in &mut game.players {
            player.known.clear();
        }
        game.players[1].rates = [100, 0, 0];
        let city_id = game.cities[0].id;
        let center = (game.cities[0].x, game.cities[0].y);
        let worked = offset_native_by_map(center.0, center.1, 1, 0);
        game.cities[0].size = 2;
        game.cities[0].worked_tiles.push(worked);
        game.cities[0].buildings.push(Building::LIBRARY);
        game.finish_building(city_id, 1, Building::GREAT_LIBRARY, 300);
        assert_eq!(
            game.city_output_additions(&game.cities[0], "Science", game.players[1].government,),
            0
        );
        game.create_city(
            1,
            offset_native_by_map(center.0, center.1, 8, 0).0,
            center.1,
        );
        let rival_id = game.cities[1].id;
        game.cities[1].buildings.push(Building::LIBRARY);
        // Library +50% only, in both cities.
        assert_eq!(game.city_trade(&game.cities[0], 10)[0], 15);
        assert_eq!(game.city_trade(&game.cities[1], 10)[0], 15);

        game.cities[0]
            .buildings
            .push(Building::COPERNICUS_OBSERVATORY);
        game.completed_wonders
            .push(Building::COPERNICUS_OBSERVATORY);
        // Library 50% + Copernicus 100%, own city only.
        assert_eq!(game.city_trade(&game.cities[0], 10)[0], 25);
        assert_eq!(game.city_trade(&game.cities[1], 10)[0], 15);
        assert_eq!(game.cities[1].id, rival_id);
    }

    #[test]
    fn shared_city_output_fixture() {
        let mut game = fixture();
        game.city_output_rules_test();
    }

    #[test]
    fn harbor_feeds_every_water_tile_and_offshore_platform_respects_deep_ocean_oil() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        city.buildings
            .extend([Building::HARBOR, Building::OFFSHORE_PLATFORM]);
        let point = offset_native_by_map(city.x, city.y, 1, 0);
        for (terrain, food, shields) in [
            (Terrain::Sea, 2, 1),
            // Conquests Ocean has no food of its own; Harbor adds one.
            (Terrain::Ocean, 1, 0),
            (Terrain::Lake, 2, 1),
            (Terrain::Coast, 2, 1),
        ] {
            game.tile_mut(point.0, point.1).terrain = terrain;
            let output = game.city_tile_yields(&city, point.0, point.1, false, None);
            assert_eq!((output.0, output.1), (food, shields), "{terrain:?}");
        }
        game.tile_mut(point.0, point.1).terrain = Terrain::Ocean;
        game.tile_mut(point.0, point.1).oil_platform = true;
        assert_eq!(
            game.city_tile_yields(&city, point.0, point.1, false, None)
                .1,
            1
        );
    }

    #[test]
    fn pyramids_add_no_tile_shields_but_railroad_still_does() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        city.buildings.push(Building::PYRAMIDS);
        let point = offset_native_by_map(city.x, city.y, 1, 0);
        assert_eq!(
            game.city_tile_yields(&city, point.0, point.1, false, None)
                .1,
            0
        );
        // The Pyramids' Freeciv +1 shield per tile is gone (they are a
        // Granary on their continent, `gainOnContinent`): a 0-shield centre
        // gets only the Civ III one-shield minimum.
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None).1,
            1
        );
        game.tile_mut(city.x, city.y).terrain = Terrain::Forest;
        game.tile_mut(city.x, city.y).railroad = true;
        // 2 terrain +1 railroad.
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None).1,
            3
        );
    }

    /// Civ III: a city square makes at least one shield, with no flat extra
    /// shield, and no minimum food or commerce.
    #[test]
    fn center_has_a_one_shield_minimum_and_zero_food_and_commerce_minimums() {
        let mut game = fixture();
        let city = game.cities[0].clone();
        game.tile_mut(city.x, city.y).terrain = Terrain::Forest;
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None),
            (1, 2, 0)
        );
        game.tile_mut(city.x, city.y).terrain = Terrain::Grassland;
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None).1,
            1
        );
        game.tile_mut(city.x, city.y).terrain = Terrain::Desert;
        game.tile_mut(city.x, city.y).mine = true;
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None).0,
            0
        );
    }

    #[test]
    fn farmland_penalty_and_contamination_follow_native_integer_order() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        game.players[1].government = Government::DESPOTISM;
        let point = offset_native_by_map(city.x, city.y, 1, 0);
        let tile = game.tile_mut(point.0, point.1);
        tile.irrigation = true;
        tile.farmland = true;
        tile.pollution = true;
        //3food *150%=4; penalty2 =>3;50%punishment =>2.
        assert_eq!(
            game.city_tile_yields(&city, point.0, point.1, false, None)
                .0,
            2
        );
        city.was_happy = true;
        city.size = 6;
        //was_happy alone is NOT CityStatus Celebration.
        assert_eq!(
            game.city_tile_yields(&city, point.0, point.1, false, None)
                .0,
            2
        );
        game.city_records.set_rapture(city.id, 1);
        game.tile_mut(point.0, point.1).pollution = false;
        assert_eq!(
            //3food *150%=4; Despotism tile penalty (>2 => -1) => 3.
            game.city_tile_yields(&city, point.0, point.1, false, None)
                .0,
            3
        );
    }

    #[test]
    fn stock_exchange_applies_before_percent_bonus() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        city.worked_tiles.clear();
        city.specialists = [0; 3];
        city.buildings.extend([
            Building::MARKETPLACE,
            Building::BANK,
            Building::STOCK_EXCHANGE,
        ]);
        assert_eq!(game.split_city_trade(&city, 4, [0, 50, 50]), [0, 5, 5]);
        game.players[1].government = Government::FEUDALISM;
        assert_eq!(game.split_city_trade(&city, 0, [100, 0, 0]), [0, 0, 0]);
    }

    #[test]
    fn hypothetical_government_center_uses_own_location_before_scanning_existing_centers() {
        let game = fixture();
        let mut city = game.cities[0].clone();
        city.buildings.clear();
        (city.x, city.y) = offset_native_by_map(city.x, city.y, 18, 0);
        assert_eq!(
            game.government_food_output(&city, 100, Government::DESPOTISM),
            100
        );
        assert_eq!(
            game.government_output_waste_under(&city, 100, 100, None, Government::DESPOTISM),
            (36, 36)
        );
        city.buildings.push(Building::FORBIDDEN_PALACE);
        // city.c:nearest_gov_center's first branch uses evaluated city,
        // before the real city's building list has been changed in the map.
        assert_eq!(
            game.government_food_output(&city, 100, Government::DESPOTISM),
            100
        );
        assert_eq!(
            game.government_output_waste_under(&city, 100, 100, None, Government::DESPOTISM),
            (100, 100)
        );
    }

    #[test]
    fn food_waste_uses_distance_then_relief_with_native_rounding_and_no_center_rule() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        city.buildings
            .retain(|&building| building != Building::PALACE);
        (city.x, city.y) = offset_native_by_map(city.x, city.y, 18, 0);
        assert_eq!(
            game.government_food_output(&city, 100, Government::COMMUNISM),
            100
        );
        city.buildings.push(Building::GRANARY);
        assert_eq!(
            game.government_food_output(&city, 100, Government::COMMUNISM),
            100
        );
        city.buildings.push(Building::COURTHOUSE);
        assert_eq!(
            game.government_food_output(&city, 100, Government::COMMUNISM),
            100
        );
        game.cities[0].buildings.clear();
        assert_eq!(
            game.government_food_output(&city, 100, Government::COMMUNISM),
            100
        );
        assert_eq!(
            game.government_food_output(&city, 100, Government::ANARCHY),
            100
        );
        city.owner = BARBARIANS;
        assert_eq!(
            game.government_food_output(&city, 100, Government::DESPOTISM),
            100
        );
    }

    #[test]
    fn celebration_trade_uses_prior_happiness_while_tile_penalty_uses_rapture_history() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        // C2C3 Grassland has no base trade. Road trade makes the center's
        // positive output eligible for its celebration increment.
        game.tile_mut(city.x, city.y).road = true;
        game.players[1].government = Government::MONARCHY;
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None).2,
            1
        );
        city.was_happy = true;
        city.size = 6;
        // GOVT commerce_bonus is false for Monarchy: no celebration trade.
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None).2,
            1
        );
        game.players[1].government = Government::REPUBLIC;
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None).2,
            3
        );
        city.size = 5;
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None).2,
            2
        );
    }

    /// Shakespeare's Theater no longer adds luxury to city centres (Freeciv
    /// rows removed; the Pedia's 8 content in its city replaces them); only the
    /// specialist effect stays, still World+survives.
    #[test]
    fn shakespeare_adds_no_luxury_tiles_and_keeps_world_scoped_specialists() {
        let mut game = fixture();
        game.create_city(1, 20, 24);
        game.create_city(2, 30, 24);
        game.cities[0]
            .buildings
            .push(Building::SHAKESPEARES_THEATER);

        let luxury =
            |game: &Simulation, city: &City| game.split_city_trade(city, 0, [100, 0, 0])[2];
        for city in 0..3 {
            assert_eq!(luxury(&game, &game.cities[city]), 0);
        }
        game.cities[2].specialists[2] = 1;
        assert_eq!(luxury(&game, &game.cities[2]), 1);
        game.completed_wonders.push(Building::SHAKESPEARES_THEATER);
        assert_eq!(luxury(&game, &game.cities[2]), 2);
    }
}
