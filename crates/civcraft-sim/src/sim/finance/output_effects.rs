//! Ruleset effects that modify city and player output.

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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Building, HUMAN};

    #[test]
    fn industry_and_power_apply_real_shield_bonuses_without_stacking_plants() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        assert_eq!(Building::POWER_PLANT.data().name, "Power Plant");
        game.industrial_output_test();
    }

    /// Civilopedia improvements and the CivFanatics power plant guide (cited in
    /// the economy audit): bonuses add on the base shields, a plant needs a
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
}

#[cfg(test)]
mod city_output_tests {
    use super::*;
    use crate::sim::{Building, Government, Terrain, offset_native_by_map};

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
        assert_eq!(game.city_trade(&game.cities[0], 0)[0], 0);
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
    fn harbor_feeds_every_water_tile_and_offshore_platform_works_on_all_water() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        city.buildings
            .extend([Building::HARBOR, Building::OFFSHORE_PLATFORM]);
        let point = offset_native_by_map(city.x, city.y, 1, 0);
        for (terrain, food, shields) in [
            (Terrain::Sea, 2, 1),
            // Conquests Ocean has no food of its own; Harbor adds one.
            (Terrain::Ocean, 1, 1),
            (Terrain::Lake, 2, 1),
            (Terrain::Coast, 2, 1),
        ] {
            game.tile_mut(point.0, point.1).terrain = terrain;
            let output = game.city_tile_yields(&city, point.0, point.1, false, None);
            assert_eq!((output.0, output.1), (food, shields), "{terrain:?}");
        }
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
        // Founding adds a road. Remove its commerce to isolate the center minimum.
        assert!(game.tile(city.x, city.y).road);
        assert_eq!(
            game.city_tile_yields(&city, city.x, city.y, true, None),
            (1, 2, 1)
        );
        game.tile_mut(city.x, city.y).road = false;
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
    fn penalty_and_contamination_follow_native_integer_order() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        game.players[1].government = Government::DESPOTISM;
        let point = offset_native_by_map(city.x, city.y, 1, 0);
        let tile = game.tile_mut(point.0, point.1);
        tile.irrigation = true;
        tile.pollution = true;
        // 3 food, 2 after the Despotism penalty, 1 after pollution.
        assert_eq!(
            game.city_tile_yields(&city, point.0, point.1, false, None)
                .0,
            1
        );
        // Craters take one more, and production and commerce never fall below zero.
        game.tile_mut(point.0, point.1).craters = true;
        assert_eq!(
            game.city_tile_yields(&city, point.0, point.1, false, None),
            (0, 0, 0)
        );
        game.tile_mut(point.0, point.1).craters = false;
        city.was_happy = true;
        city.size = 6;
        // Happiness alone does not trigger a celebration below the size limit.
        assert_eq!(
            game.city_tile_yields(&city, point.0, point.1, false, None)
                .0,
            1
        );
        game.city_records.set_rapture(city.id, 1);
        game.tile_mut(point.0, point.1).pollution = false;
        assert_eq!(
            // 3 food; the Despotism tile penalty (>2 => -1) leaves 2.
            game.city_tile_yields(&city, point.0, point.1, false, None)
                .0,
            2
        );
    }

    #[test]
    fn projected_improvements_use_the_supplied_tile_and_government() {
        let game = fixture();
        let city = &game.cities[0];
        let point = offset_native_by_map(city.x, city.y, 1, 0);
        let mut tile = game.tile(point.0, point.1).clone();
        tile.craters = false;
        let yields = |tile: &crate::sim::Tile, gov| {
            game.ruleset_city_tile_yields(city, point, tile, false, None, gov)
        };
        tile.irrigation = true;
        for gov in [Government::DESPOTISM, Government::ANARCHY] {
            assert_eq!(yields(&tile, gov).0, 2);
        }
        for gov in [Government::REPUBLIC, Government::DEMOCRACY] {
            assert_eq!(yields(&tile, gov).0, 3);
            assert_eq!(yields(&tile, gov).2, 0);
            tile.road = true;
            assert_eq!(yields(&tile, gov).2, 2);
            tile.road = false;
        }
        tile.irrigation = false;
        let base = yields(&tile, Government::MONARCHY);
        tile.mine = true;
        assert_eq!(
            yields(&tile, Government::MONARCHY).1,
            base.1 + tile.terrain.mine_bonus()
        );
        tile.mine = false;
        tile.river = true;
        for terrain in [Terrain::Desert, Terrain::FloodPlains] {
            tile.terrain = terrain;
            tile.irrigation = false;
            let dry = yields(&tile, Government::MONARCHY).0;
            tile.irrigation = true;
            assert_eq!(
                yields(&tile, Government::MONARCHY).0,
                dry + 2 * terrain.irrigation_bonus()
            );
        }
    }

    #[test]
    fn tax_improvements_stack_without_multiplying_luxury() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        city.worked_tiles.clear();
        city.specialists = [0; 3];
        city.buildings.extend([
            Building::MARKETPLACE,
            Building::BANK,
            Building::STOCK_EXCHANGE,
        ]);
        assert_eq!(game.split_city_trade(&city, 4, [0, 50, 50]), [0, 5, 2]);
        game.players[1].government = Government::FEUDALISM;
        assert_eq!(game.split_city_trade(&city, 0, [100, 0, 0]), [0, 0, 0]);
    }

    #[test]
    fn food_is_never_lost_to_corruption() {
        let mut game = fixture();
        let (x, y) = offset_native_by_map(12, 24, 18, 0);
        game.create_city(1, x, y);
        for government in [Government::DESPOTISM, Government::ANARCHY] {
            let (food, shields, _) =
                game.finalize_city_outputs(&game.cities[1], (100, 100, 100), government, None);
            assert_eq!(food, 100);
            assert!(shields < 100);
        }
    }

    #[test]
    fn celebrating_does_not_double_the_government_commerce_bonus() {
        let mut game = fixture();
        let mut city = game.cities[0].clone();
        game.tile_mut(city.x, city.y).road = true;
        city.size = 6;
        for (government, trade) in [
            (Government::MONARCHY, 1),
            (Government::REPUBLIC, 2),
            (Government::DEMOCRACY, 2),
        ] {
            game.players[1].government = government;
            for happy in [false, true] {
                city.was_happy = happy;
                assert_eq!(
                    game.city_tile_yields(&city, city.x, city.y, true, None).2,
                    trade
                );
            }
        }
    }

    /// Shakespeare's Theater no longer adds luxury to city centres (Freeciv
    /// rows removed; the Pedia's 8 content in its city replaces them), nor to
    /// entertainers anywhere (owner decision 2026-12-15).
    #[test]
    fn shakespeare_adds_no_luxury_to_tiles_or_entertainers() {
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
        assert_eq!(luxury(&game, &game.cities[2]), 1);
    }
}
