//! Which outdated units a computer nation gives up (LAT-31).

use crate::sim::{HUMAN, Pact, Resource, Simulation, Tech, Terrain, UnitId, UnitKind};

const TOWN: (i32, i32) = (20, 24);

/// One town with the two defenders it wants, so one attacker and one warship
/// are enough.
fn town(terrain: Terrain, advances: &[&str]) -> Simulation {
    let mut game = Simulation::flat_world(terrain);
    for tile in &mut game.tiles {
        tile.hut = false;
        tile.resource = None;
    }
    game.tile_mut(TOWN.0, TOWN.1).terrain = Terrain::Grassland;
    game.create_city(1, TOWN.0, TOWN.1);
    game.players[1].known = advances
        .iter()
        .map(|name| Tech::from_name(name).unwrap())
        .collect();
    put(&mut game, UnitKind::Spearman, 2);
    game
}

fn supply(game: &mut Simulation, terrain: Terrain, resource: Resource) {
    let tile = game.tile_mut(TOWN.0, TOWN.1);
    (tile.terrain, tile.resource) = (terrain, Some(resource));
}

fn put(game: &mut Simulation, kind: UnitKind, count: usize) -> Vec<UnitId> {
    (0..count)
        .map(|_| game.spawn_unit(1, kind, TOWN.0, TOWN.1))
        .collect()
}

fn left(game: &mut Simulation, kind: UnitKind) -> usize {
    game.disband_outdated_units(1);
    game.units_owned_by(1)
        .filter(|unit| unit.kind == kind)
        .count()
}

/// Longbowmen attack at 4 and nothing can be made of a Warrior without Iron.
const MEDIEVAL: [&str; 4] = ["Bronze Working", "Warrior Code", "Feudalism", "Invention"];

#[test]
fn attackers_far_behind_go_until_a_quarter_of_the_cities_and_one_are_left() {
    let mut game = town(Terrain::Grassland, &MEDIEVAL);
    put(&mut game, UnitKind::Warrior, 4);
    assert_eq!(left(&mut game, UnitKind::Warrior), 1);
}

#[test]
fn attackers_stay_for_a_war_a_short_garrison_an_upgrade_or_outside_a_city() {
    let warriors_left = |change: &dyn Fn(&mut Simulation)| {
        let mut game = town(Terrain::Grassland, &MEDIEVAL);
        put(&mut game, UnitKind::Warrior, 3);
        change(&mut game);
        left(&mut game, UnitKind::Warrior)
    };
    assert_eq!(warriors_left(&|_| {}), 1);
    assert_eq!(
        warriors_left(&|game| {
            let far = game.east_by(TOWN, 10);
            game.create_city(HUMAN, far.0, far.1);
            game.make_diplomatic_contact(1, HUMAN);
            game.sign_pact(1, HUMAN, Pact::War);
        }),
        3
    );
    let spearman = |game: &Simulation| {
        game.units
            .iter()
            .position(|unit| unit.kind == UnitKind::Spearman)
            .unwrap()
    };
    assert_eq!(
        warriors_left(&|game| {
            let one = spearman(game);
            game.units.remove(one);
        }),
        3
    );
    assert_eq!(
        warriors_left(&|game| {
            let beside = game.east_by(TOWN, 1);
            for unit in &mut game.units {
                if unit.kind == UnitKind::Warrior {
                    (unit.x, unit.y) = beside;
                }
            }
        }),
        3
    );
    // With Iron they could become Swordsmen.
    assert_eq!(
        warriors_left(&|game| {
            supply(game, Terrain::Hills, Resource::Iron);
            let iron = Tech::from_name("Iron Working").unwrap();
            game.players[1].known.push(iron);
        }),
        3
    );
}

#[test]
fn an_attacker_at_half_the_best_attack_goes_only_if_it_is_slower() {
    // Horseman and Longbowman: 2 x 2 = 4, but it is the faster one.
    let mut game = town(Terrain::Grassland, &MEDIEVAL);
    put(&mut game, UnitKind::Horseman, 3);
    assert_eq!(left(&mut game, UnitKind::Horseman), 3);
    // Warrior and Horseman: 2 x 1 = 2, and it is the slower one.
    let mut game = town(Terrain::Grassland, &["Horseback Riding", "The Wheel"]);
    supply(&mut game, Terrain::Grassland, Resource::Horses);
    put(&mut game, UnitKind::Warrior, 3);
    assert_eq!(left(&mut game, UnitKind::Warrior), 1);
}

#[test]
fn warships_go_below_a_quarter_of_the_best_strength_wherever_they_are() {
    // A Battleship is 18 + 12 = 30. A Frigate is 2 + 2, an Ironclad 5 + 6.
    let fleet = |advances: &[&str], kind: UnitKind| {
        let mut game = town(Terrain::Coast, advances);
        supply(&mut game, Terrain::Desert, Resource::Oil);
        let ships = put(&mut game, kind, 3);
        let at = game.east_by(TOWN, 6);
        let away = game
            .units
            .iter_mut()
            .find(|unit| unit.id == ships[0])
            .unwrap();
        (away.x, away.y) = at;
        left(&mut game, kind)
    };
    let modern = ["Refining", "Steel", "Combustion", "Mass Production"];
    assert_eq!(fleet(&modern, UnitKind::Frigate), 1);
    assert_eq!(fleet(&modern, UnitKind::Ironclad), 3);
    assert_eq!(fleet(&modern, UnitKind::Privateer), 3);
    assert_eq!(fleet(&[], UnitKind::Frigate), 3);
}
