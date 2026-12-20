//! National upkeep as Conquests charges and settles it (docs/civ3-rules-audit).

use crate::rules::game_rules::Difficulty;
use crate::sim::{Building, Government, HUMAN, Simulation, Terrain, UnitKind};

/// One city of each size in a row on open land, with no units or buildings.
fn nation(owner: usize, sizes: &[i32]) -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for (index, &size) in sizes.iter().enumerate() {
        game.create_city(owner, 6 + 4 * index as i32, 24);
        let city = game.cities.last_mut().unwrap();
        city.size = size;
        city.buildings.clear();
    }
    game.units.clear();
    game
}

/// The game's copies after 0, 1, 2... extra draws, to see each random outcome.
fn rolls(game: &Simulation) -> impl Iterator<Item = Simulation> + '_ {
    (0..200).map(|draws| {
        let mut copy = game.clone();
        for _ in 0..draws {
            copy.rand_below(1000);
        }
        copy
    })
}

#[test]
fn units_past_the_free_ones_cost_gold_but_captured_ones_do_not() {
    let mut game = nation(HUMAN, &[3, 4, 6, 8, 12, 14]);
    for _ in 0..20 {
        game.spawn_unit(HUMAN, UnitKind::Warrior, 6, 24);
    }
    for unit in &mut game.units[..2] {
        unit.nationality = 1;
    }
    // 3 towns x 1 + 2 cities x 3 + 1 metropolis x 4 = 13 free of 18, 2 gold each.
    game.players[HUMAN].government = Government::REPUBLIC;
    assert_eq!(game.national_unit_gold(HUMAN), 10);
    game.players[HUMAN].government = Government::ANARCHY;
    assert_eq!(game.national_unit_gold(HUMAN), 0);
    game.players[HUMAN].government = Government::DEMOCRACY;
    assert_eq!(game.national_unit_gold(HUMAN), 18);
    game.cities.clear();
    assert_eq!(
        game.national_unit_gold(HUMAN),
        0,
        "no cities, no unit upkeep"
    );
}

#[test]
fn communism_pays_for_one_gold_buildings() {
    let mut game = nation(HUMAN, &[4]);
    game.cities[0].buildings = vec![Building::TEMPLE, Building::LIBRARY];
    game.players[HUMAN].government = Government::COMMUNISM;
    assert_eq!(game.national_building_upkeep(HUMAN), 2);
    game.players[HUMAN].government = Government::ANARCHY;
    assert_eq!(game.national_building_upkeep(HUMAN), 0);
}

/// BLDG `gainOnContinent`: the Temple of Artemis pays for the Temples on its
/// landmass, real ones included, until Education.
#[test]
fn a_wonders_gift_costs_nothing_on_its_landmass() {
    let mut game = nation(HUMAN, &[4, 4, 4]);
    for x in 10..=12 {
        for y in 0..game.map_wrap.height() {
            game.tile_mut(x, y).terrain = Terrain::Ocean;
        }
    }
    for x in 20..=24 {
        for y in 0..game.map_wrap.height() {
            game.tile_mut(x, y).terrain = Terrain::Ocean;
        }
    }
    game.cities[2].x = 16;
    game.cities[1].x = 8;
    for city in &mut game.cities {
        city.buildings = vec![Building::TEMPLE, Building::LIBRARY];
    }
    let costs =
        |game: &Simulation| [0, 1, 2].map(|index| game.building_upkeep(&game.cities[index]));
    assert_eq!(costs(&game), [2, 2, 2]);
    let artemis = Building::from_id("building_temple_of_artemis").unwrap();
    game.cities[0].buildings.push(artemis);
    assert_eq!(costs(&game), [1, 1, 2]);
    game.players[HUMAN]
        .known
        .push(crate::sim::Tech::from_name("Education").unwrap());
    assert_eq!(costs(&game), [2, 2, 2], "obsolete");
}

#[test]
fn a_forced_sale_uses_the_sellers_discounted_cost() {
    let mut game = nation(1, &[4]);
    game.game_rules.difficulty = Difficulty::Sid;
    game.cities[0].buildings.push(Building::GRANARY);
    game.players[1].gold = 0;
    game.sell_building_for_upkeep(0, Building::GRANARY);
    assert_eq!(game.players[1].gold, 6); // 60 shields at 40%, divided by four
}

/// Treasury 10, buildings 14, units 8: the buildings cannot be paid, whichever
/// comes first, and one Temple is sold for 15.
#[test]
fn a_shortfall_sells_one_building_and_keeps_its_price() {
    let mut game = nation(HUMAN, &[4; 4]);
    for city in &mut game.cities {
        city.buildings = vec![Building::TEMPLE, Building::AQUEDUCT, Building::HOSPITAL];
    }
    game.cities[0].buildings.pop();
    game.players[HUMAN].government = Government::DESPOTISM;
    game.players[HUMAN].gold = 10;
    for _ in 0..24 {
        game.spawn_unit(HUMAN, UnitKind::Warrior, 6, 24);
    }
    assert_eq!(game.national_building_upkeep(HUMAN), 14);
    assert_eq!(game.national_unit_gold(HUMAN), 8);
    let mut ends = Vec::new();
    let mut sellers = std::collections::BTreeSet::new();
    for mut copy in rolls(&game) {
        copy.pay_upkeep(HUMAN);
        assert_eq!(copy.units.len(), 24);
        let sold: Vec<_> = (0..4)
            .filter(|&index| !copy.cities[index].has_building(Building::TEMPLE))
            .collect();
        assert_eq!(sold.len(), 1);
        sellers.extend(sold);
        assert!(
            copy.cities
                .iter()
                .all(|city| city.has_building(Building::AQUEDUCT))
        );
        assert!(
            copy.cities[1..]
                .iter()
                .all(|city| city.has_building(Building::HOSPITAL))
        );
        ends.push(copy.players[HUMAN].gold);
    }
    assert_eq!(sellers.len(), 4, "any city can be the one that sells");
    let buildings_first = ends.iter().filter(|&&gold| gold == 7).count();
    let units_first = ends.iter().filter(|&&gold| gold == 15).count();
    assert_eq!(buildings_first + units_first, ends.len());
    assert!((120..=180).contains(&buildings_first), "{buildings_first}");
}

#[test]
fn one_building_and_one_unit_can_go_in_the_same_turn() {
    let mut game = nation(1, &[4]);
    game.cities[0].buildings = vec![Building::TEMPLE, Building::LIBRARY];
    game.players[1].government = Government::DEMOCRACY;
    for _ in 0..40 {
        game.spawn_unit(1, UnitKind::Warrior, 6, 24);
    }
    game.players[1].gold = 1;
    for mut copy in rolls(&game) {
        copy.pay_upkeep(1);
        assert_eq!(copy.cities[0].buildings.len(), 1);
        assert_eq!(copy.units.len(), 39);
    }
}

#[test]
fn only_a_human_on_chieftain_loses_nothing_but_gold() {
    for owner in [HUMAN, 1] {
        let mut game = nation(owner, &[4]);
        game.cities[0].buildings = vec![Building::TEMPLE, Building::LIBRARY];
        game.players[owner].government = Government::DEMOCRACY;
        game.game_rules.difficulty = Difficulty::Chieftain;
        // Keep the unit bill above even a Chieftain AI Library sale (160 / 4).
        for _ in 0..41 {
            game.spawn_unit(owner, UnitKind::Warrior, 6, 24);
        }
        game.players[owner].gold = 1;
        game.pay_upkeep(owner);
        let lost = usize::from(owner != HUMAN);
        assert_eq!(game.cities[0].buildings.len(), 2 - lost);
        assert_eq!(game.units.len(), 41 - lost);
        if owner == HUMAN {
            assert_eq!(game.players[owner].gold, 0);
        }
    }
}

#[test]
fn growth_buildings_wonders_and_free_buildings_are_never_sold() {
    let mut game = nation(HUMAN, &[4]);
    game.cities[0].buildings = vec![
        Building::PALACE,
        Building::AQUEDUCT,
        Building::HOSPITAL,
        Building::A_SMITHS_TRADING_CO,
        Building::MARKETPLACE,
    ];
    let before = game.cities[0].buildings.clone();
    for mut copy in rolls(&game) {
        copy.players[HUMAN].gold = 0;
        copy.pay_upkeep(HUMAN);
        assert_eq!(copy.cities[0].buildings, before);
        assert_eq!(copy.players[HUMAN].gold, 0);
    }
}

/// The treasury is only short once every city has paid in.
#[test]
fn income_from_every_city_comes_before_the_bill() {
    let mut game = nation(HUMAN, &[4, 4]);
    game.cities[0].buildings = vec![Building::TEMPLE, Building::LIBRARY, Building::COURTHOUSE];
    game.players[HUMAN].gold = 0;
    game.players[HUMAN].rates = [40, 60, 0];
    game.reconcile_city_workers();
    let income: i32 = game
        .cities
        .iter()
        .map(|city| game.city_forecast(city).gold)
        .sum();
    let bill = game.national_building_upkeep(HUMAN);
    assert!(game.city_forecast(&game.cities[0]).gold < bill);
    game.players[HUMAN].gold = (bill - income).max(0);
    game.process_cities();
    assert_eq!(game.cities[0].buildings.len(), 3);
}
