use crate::sim::fixtures::WorldBuilder;
use crate::sim::{HUMAN, Pact, Simulation, Terrain};

#[test]
fn joined_foreign_cities_are_linked_until_war() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.road = false;
        tile.railroad = false;
    }
    let ours = WorldBuilder::new(&mut game).founding_city(HUMAN, (10, 20));
    let also_ours = WorldBuilder::new(&mut game).founding_city(HUMAN, (16, 20));
    let theirs = WorldBuilder::new(&mut game).founding_city(1, (22, 20));
    game.sign_pact(HUMAN, 1, Pact::Peace);
    assert!(game.linked_foreign_cities().is_empty());

    for tile in &mut game.tiles {
        tile.road = true;
    }
    let linked = game.linked_foreign_cities();
    assert!(linked.contains(&(ours.min(theirs), ours.max(theirs))));
    assert!(linked.contains(&(also_ours.min(theirs), also_ours.max(theirs))));
    assert_eq!(linked.len(), 2);

    game.sign_pact(HUMAN, 1, Pact::War);
    assert!(game.linked_foreign_cities().is_empty());
}
