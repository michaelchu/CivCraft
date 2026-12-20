//! Civ III civilization trait advantages (Conquests Civilopedia
//! `GCON_Strengths`; amounts in `TRAIT_ADVANTAGES`).

use super::*;
use crate::rules::TechEra;
use crate::rules::native::{CivTrait, TRAIT_ADVANTAGES};

/// Japan (Militaristic, Religious) has none of the yield, corruption, ship
/// or era traits, so it is the control for each comparison.
const CONTROL: &str = "japan";

fn civ(game: &mut Simulation, owner: usize, id: &str) {
    let native = crate::rules::native::civilization(id).expect("catalog civilization");
    game.players[owner].civilization_id = Some(native.id.clone());
}

fn has(id: &str, civ_trait: CivTrait) -> bool {
    crate::rules::native::civilization(id)
        .unwrap()
        .has_trait(civ_trait)
}

fn building(name: &str) -> Building {
    Building::all()
        .find(|building| building.data().name == name)
        .unwrap_or_else(|| panic!("no building {name}"))
}

#[test]
fn control_and_comparison_civilizations_have_the_expected_traits() {
    for civ_trait in [
        CivTrait::Agricultural,
        CivTrait::Commercial,
        CivTrait::Industrious,
        CivTrait::Scientific,
        CivTrait::Seafaring,
    ] {
        assert!(!has(CONTROL, civ_trait), "{civ_trait:?}");
    }
    assert!(has("celts", CivTrait::Agricultural));
    assert!(has("india", CivTrait::Commercial));
    assert!(has("egypt", CivTrait::Industrious));
    assert!(has("babylon", CivTrait::Scientific));
    assert!(has("spain", CivTrait::Seafaring));
}

#[test]
fn flagged_improvements_cost_half_for_a_discount_trait_only() {
    let mut game = Simulation::flat_world(Terrain::Plains);
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    let cost = |game: &Simulation, name: &str| {
        game.production_cost(HUMAN, Production::Building(building(name)))
    };
    let full = |name: &str| building(name).data().cost;
    // Rome is Commercial and Militaristic.
    civ(&mut game, HUMAN, "rome");
    assert_eq!(
        cost(&game, "Barracks"),
        full("Barracks") * TRAIT_ADVANTAGES.building_cost_percent / 100
    );
    // Commercial flags do not make buildings cheaper (Civilopedia lists
    // only five discount traits).
    assert_eq!(cost(&game, "Marketplace"), full("Marketplace"));
    assert_eq!(cost(&game, "Temple"), full("Temple"));
    // Egypt is Religious: Temple is cheap, and the Religious-flagged
    // Pyramids, a Great Wonder, is not.
    civ(&mut game, HUMAN, "egypt");
    assert_eq!(cost(&game, "Temple"), full("Temple") / 2);
    assert_eq!(cost(&game, "Pyramids"), full("Pyramids"));
    assert_eq!(cost(&game, "Barracks"), full("Barracks"));
}

#[test]
fn a_discounted_improvement_completes_at_its_discounted_cost() {
    let mut game = Simulation::flat_world(Terrain::Plains);
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    civ(&mut game, HUMAN, "rome");
    game.create_city(HUMAN, 10, 20);
    let barracks = building("Barracks");
    game.cities[0].production = Production::Building(barracks);
    game.cities[0].shields = barracks.data().cost / 2;
    game.end_turn();
    assert!(game.cities[0].buildings.contains(&barracks));
}

struct Centre {
    terrain: Terrain,
    size: i32,
    coastal: bool,
    government: Government,
}

const MONARCHY_TOWN: Centre = Centre {
    terrain: Terrain::Plains,
    size: 3,
    coastal: false,
    government: Government::MONARCHY,
};

fn center_yields(id: &str, centre: Centre) -> (i32, i32, i32) {
    let mut game = Simulation::flat_world(centre.terrain);
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    game.players[HUMAN].government = centre.government;
    civ(&mut game, HUMAN, id);
    game.create_city(HUMAN, 10, 20);
    game.cities[0].size = centre.size;
    if centre.coastal {
        game.tile_mut(11, 20).terrain = Terrain::Coast;
    }
    let city = game.cities[0].clone();
    game.city_tile_yields(&city, city.x, city.y, true, None)
}

#[test]
fn agricultural_and_seafaring_centres_gain_at_any_size() {
    let (food, shields, trade) = center_yields(CONTROL, MONARCHY_TOWN);
    let amounts = TRAIT_ADVANTAGES;
    assert_eq!(
        center_yields("celts", MONARCHY_TOWN),
        (food + amounts.agricultural_food, shields, trade)
    );
    let coastal = || Centre {
        coastal: true,
        ..MONARCHY_TOWN
    };
    let (food, shields, trade) = center_yields(CONTROL, coastal());
    assert_eq!(
        center_yields("spain", coastal()),
        (food, shields, trade + amounts.seafaring_center_commerce)
    );
    // Seafaring commerce needs a sea coast.
    assert_eq!(
        center_yields("spain", MONARCHY_TOWN),
        center_yields(CONTROL, MONARCHY_TOWN)
    );
}

#[test]
fn commercial_and_industrious_centres_gain_per_size_tier() {
    for (size, tier) in [(6, 0), (7, 1), (12, 1), (13, 2)] {
        let centre = || Centre {
            size,
            ..MONARCHY_TOWN
        };
        let (food, shields, trade) = center_yields(CONTROL, centre());
        assert_eq!(
            center_yields("india", centre()),
            (food, shields, trade + tier),
            "Commercial at size {size}"
        );
        assert_eq!(
            center_yields("egypt", centre()),
            (food, shields + tier, trade),
            "Industrious at size {size}"
        );
    }
}

#[test]
fn a_city_square_makes_at_least_one_shield_which_masks_a_city_industrious_bonus() {
    let shields = |id: &str, terrain: Terrain, size: i32| {
        center_yields(
            id,
            Centre {
                terrain,
                size,
                ..MONARCHY_TOWN
            },
        )
        .1
    };
    // Civ III: no flat city-centre shield, but never fewer than one.
    assert_eq!(shields(CONTROL, Terrain::Grassland, 3), 1);
    assert_eq!(shields(CONTROL, Terrain::Plains, 3), 1);
    // On a 0-shield tile the city-size Industrious shield only reaches the
    // minimum; the metropolis bonus shows.
    assert_eq!(shields("egypt", Terrain::Grassland, 8), 1);
    assert_eq!(shields("egypt", Terrain::Grassland, 13), 2);
    assert_eq!(shields("egypt", Terrain::Plains, 8), 2);
    assert_eq!(shields("egypt", Terrain::Plains, 13), 3);
}

#[test]
fn dry_despotism_takes_back_the_agricultural_centre_food() {
    let despotic = || Centre {
        government: Government::DESPOTISM,
        ..MONARCHY_TOWN
    };
    assert_eq!(
        center_yields("celts", despotic()).0,
        center_yields(CONTROL, despotic()).0
    );
    assert!(center_yields("celts", MONARCHY_TOWN).0 > center_yields(CONTROL, MONARCHY_TOWN).0);
}

#[test]
fn agricultural_center_keeps_three_food_beside_fresh_water() {
    let mut game = Simulation::flat_world(Terrain::Plains);
    civ(&mut game, HUMAN, "celts");
    game.create_city(HUMAN, 10, 20);
    for government in [Government::DESPOTISM, Government::ANARCHY] {
        game.players[HUMAN].government = government;
        for (river, food) in [(false, 2), (true, 3)] {
            game.tile_mut(10, 20).river = river;
            assert_eq!(
                game.city_tile_yields(&game.cities[0], 10, 20, true, None).0,
                food
            );
        }
    }
}

#[test]
fn center_food_replaces_resources_and_improvements_before_traits() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.players[HUMAN].government = Government::MONARCHY;
    game.create_city(HUMAN, 10, 20);
    for (nation, expected) in [(CONTROL, 2), ("celts", 3)] {
        civ(&mut game, HUMAN, nation);
        for terrain in [Terrain::Desert, Terrain::Grassland, Terrain::FloodPlains] {
            let tile = game.tile_mut(10, 20);
            tile.terrain = terrain;
            tile.resource = Some(crate::sim::Resource::Wheat);
            tile.irrigation = true;
            tile.railroad = true;
            assert_eq!(
                game.city_tile_yields(&game.cities[0], 10, 20, true, Some(Tech::STEAM_POWER))
                    .0,
                expected
            );
        }
    }
}

#[test]
fn rail_food_needs_actual_irrigation_and_rail_technology() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    civ(&mut game, HUMAN, CONTROL);
    game.players[HUMAN].government = Government::MONARCHY;
    game.create_city(HUMAN, 10, 20);
    for (irrigated, tech, expected) in [
        (false, Some(Tech::STEAM_POWER), 2),
        (true, None, 3),
        (true, Some(Tech::STEAM_POWER), 4),
    ] {
        let tile = game.tile_mut(11, 20);
        tile.railroad = true;
        tile.irrigation = irrigated;
        assert_eq!(
            game.city_tile_yields(&game.cities[0], 11, 20, false, tech)
                .0,
            expected
        );
    }
}

#[test]
fn agricultural_irrigated_desert_gives_one_more_food() {
    let worked = |id: &str, irrigated: bool| {
        let mut game = Simulation::flat_world(Terrain::Plains);
        game.players[HUMAN].control = crate::sim::ControlMode::Human;
        civ(&mut game, HUMAN, id);
        game.create_city(HUMAN, 10, 20);
        let tile = game.tile_mut(11, 20);
        tile.terrain = Terrain::Desert;
        tile.irrigation = irrigated;
        let city = game.cities[0].clone();
        game.city_tile_yields(&city, 11, 20, false, None)
    };
    let (food, shields, trade) = worked(CONTROL, true);
    assert_eq!(
        worked("celts", true),
        (food + TRAIT_ADVANTAGES.agricultural_food, shields, trade)
    );
    assert_eq!(worked("celts", false), worked(CONTROL, false));
}

#[test]
fn commercial_civilizations_lose_less_to_corruption() {
    let lost = |id: &str| {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.players[HUMAN].control = crate::sim::ControlMode::Human;
        civ(&mut game, HUMAN, id);
        game.create_city(HUMAN, 10, 20);
        game.create_city(HUMAN, 35, 35);
        game.cities[1].size = 6;
        100 - game
            .city_output_after_waste(&game.cities[1], 0, 100, Government::REPUBLIC)
            .1
    };
    let control = lost(CONTROL);
    let commercial = lost("india");
    assert!(control > 4, "the distant city must suffer corruption");
    assert!(
        commercial < control,
        "commercial loss {commercial}, control {control}"
    );
}

#[test]
fn seafaring_ships_move_faster_and_land_units_do_not() {
    let rate = |id: &str, kind: UnitKind| {
        let mut game = Simulation::flat_world(Terrain::Ocean);
        civ(&mut game, HUMAN, id);
        let unit = game.spawn_unit(HUMAN, kind, 10, 20);
        let unit = game.unit_by_id(unit).unwrap().clone();
        game.unit_move_rate(&unit)
    };
    assert_eq!(
        rate("spain", UnitKind::Galley) - rate(CONTROL, UnitKind::Galley),
        TRAIT_ADVANTAGES.seafaring_ship_moves * MOVE_FRAGMENTS
    );
    assert_eq!(
        rate("spain", UnitKind::Warrior),
        rate(CONTROL, UnitKind::Warrior)
    );
}

/// Every Ancient advance the era gate needs but one, so discovering `last`
/// starts the Middle Ages.
fn on_the_eve_of_the_middle_ages(id: &str) -> (Simulation, Tech) {
    let mut game = Simulation::flat_world(Terrain::Plains);
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    civ(&mut game, HUMAN, id);
    let required: Vec<_> = Tech::all()
        .filter(|tech| tech.era() == TechEra::Ancient && tech.is_required_for_era())
        .collect();
    let last = *required.last().unwrap();
    game.players[HUMAN].known = Tech::all()
        .filter(|tech| tech.era() == TechEra::Ancient && *tech != last)
        .collect();
    assert_eq!(game.research_era(HUMAN), TechEra::Ancient);
    (game, last)
}

#[test]
fn scientific_civilizations_get_a_free_advance_at_each_new_era() {
    let gained = |id: &str| {
        let (mut game, last) = on_the_eve_of_the_middle_ages(id);
        let before = game.players[HUMAN].known.len();
        game.discover(HUMAN, last);
        assert_eq!(game.research_era(HUMAN), TechEra::MiddleAges);
        game.players[HUMAN].known.len() - before
    };
    assert_eq!(gained(CONTROL), 1);
    assert_eq!(gained("babylon"), 2);
}

#[test]
fn the_era_advance_is_a_first_tier_advance_of_the_new_era() {
    for seed_turn in 0..8 {
        let (mut game, last) = on_the_eve_of_the_middle_ages("babylon");
        // Vary the random stream between runs.
        for _ in 0..seed_turn {
            game.rand_below(97);
        }
        let before = game.players[HUMAN].known.clone();
        game.discover(HUMAN, last);
        let free: Vec<_> = game.players[HUMAN]
            .known
            .iter()
            .copied()
            .filter(|tech| *tech != last && !before.contains(tech))
            .collect();
        assert_eq!(free.len(), 1);
        let free = free[0];
        assert_eq!(free.era(), TechEra::MiddleAges, "{}", free.name());
        assert!(
            free.catalog_prerequisites()
                .unwrap_or(&[])
                .iter()
                .all(|req| req.era() < TechEra::MiddleAges),
            "{} needs a Middle Ages advance",
            free.name()
        );
    }
}

#[test]
fn computer_anarchy_is_capped_by_difficulty() {
    use crate::rules::game_rules::Difficulty;
    let anarchy = |difficulty: Difficulty, ai: bool, id: &str| {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.game_rules.difficulty = difficulty;
        for x in [10, 14, 18, 22, 26, 30, 34, 38] {
            game.create_city(1, x, 20);
        }
        game.players[1].control = if ai {
            crate::sim::ControlMode::Ai
        } else {
            crate::sim::ControlMode::Inert
        };
        civ(&mut game, 1, id);
        game.players[1].government = Government::DESPOTISM;
        game.players[1].known.push(Tech::MONARCHY);
        assert!(game.begin_revolution(1));
        game.players[1].revolution_turn.unwrap() - game.turn
    };
    // `DIFF` maximum government transition time.
    assert_eq!(anarchy(Difficulty::Sid, true, "india"), 2);
    assert_eq!(anarchy(Difficulty::Deity, true, CONTROL), 2);
    assert!(anarchy(Difficulty::Monarch, true, "rome") <= 4);
    // Regent has no cap; humans are never capped. Rome is not Religious and
    // eight cities contribute at least one extra turn on this map.
    assert!(anarchy(Difficulty::Regent, true, "rome") >= 3);
    assert!(anarchy(Difficulty::Sid, false, "rome") >= 3);
}

#[test]
fn a_scientific_advance_within_an_era_earns_nothing_extra() {
    let mut game = Simulation::flat_world(Terrain::Plains);
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    civ(&mut game, HUMAN, "babylon");
    game.players[HUMAN].known.clear();
    let before = game.players[HUMAN].known.len();
    game.discover(HUMAN, Tech::BRONZE_WORKING);
    assert_eq!(game.players[HUMAN].known.len(), before + 1);
}
