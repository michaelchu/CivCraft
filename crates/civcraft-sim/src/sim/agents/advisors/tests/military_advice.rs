//! Regression tests for advisors behavior and its interaction with the simulation.

use super::*;
use crate::sim::{Resource, Terrain, offset_native_by_map};

#[test]
fn production_defender_requires_defense_role_and_is_stable_under_training() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.players[1].known = vec![
        Tech::BRONZE_WORKING,
        Tech::GUNPOWDER,
        Tech::AMPHIBIOUS_WARFARE,
    ];
    game.create_city(1, 10, 24);
    let saltpeter = offset_native_by_map(10, 24, -1, 0);
    let tile = game.tile_mut(saltpeter.0, saltpeter.1);
    tile.terrain = Terrain::Desert;
    tile.resource = Some(Resource::Saltpeter);
    tile.owner = Some(1);
    tile.road = true;
    let choose = |game: &Simulation| {
        game.production_city_defender(&game.cities[0])
            .expect("fixture must offer an eligible defender")
    };
    let untrained = choose(&game);
    assert!(
        crate::sim::action_rules::unit_has_role(untrained, "DefendGood")
            || crate::sim::action_rules::unit_has_role(untrained, "DefendOk")
    );
    game.cities[0].buildings.push(Building::BARRACKS);
    assert_eq!(
        choose(&game),
        untrained,
        "training changed this selector's choice"
    );
    let is_source_defender = |game: &Simulation| {
        let kind = choose(game);
        crate::sim::action_rules::unit_has_role(kind, "DefendGood")
            || crate::sim::action_rules::unit_has_role(kind, "DefendOk")
    };
    // Knight is an imported Offense-role unit and is not a source defender.
    game.players[1].known.push(Tech::CHIVALRY);
    assert!(is_source_defender(&game));
    game.cities[0].shields = 20;
    assert!(is_source_defender(&game));
    // Fuelled aircraft remain excluded from the land/sea defense candidate list.
    game.players[1].known.extend([Tech::FLIGHT, Tech::STEALTH]);
    assert!(
        !game
            .production_city_defender(&game.cities[0])
            .unwrap()
            .is_aircraft()
    );
}
