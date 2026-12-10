//! Shared deterministic campaign setups reused by both simulation unit tests
//! and runnable headless scenarios.

use super::{CivPreset, TilePreset, TileSurface, WorldBuilder};
use crate::sim::CityId;
use crate::{
    rules::{Building, Tech},
    sim::{Government, HUMAN, Pact, Simulation, UnitKind},
    world::{GeneratedMap, Resource, Terrain, TerrainBase},
};

/// Two contacted rivals with balanced starting tech and treasury for strategy
/// and research-choice tests.
pub fn strategy_pair_fixture(game: &mut Simulation) -> (CityId, Tech) {
    let mut world = WorldBuilder::new(game);
    world.clear_campaign_entities();
    let mut cities = Vec::new();
    for (owner, position) in [(1, (10, 24)), (2, (18, 30))] {
        cities.push(world.founding_city(owner, position));
        world.ai_control(owner, true);
        world.known_technologies(owner, &[Tech::ALPHABET]);
        world.research_project(owner, Tech::POTTERY, 0);
        world.research_goal(owner, Tech::UNSET);
        world.last_science(owner, 20);
        world.treasury(owner, 5000);
    }
    let city = cities[0];
    game.make_diplomatic_contact(1, 2);
    game.sign_pact(1, 2, Pact::Peace);
    let writing = Tech::all().find(|tech| tech.name() == "Writing").unwrap();
    WorldBuilder::new(game).add_technology(2, writing);
    WorldBuilder::new(game).research_wants(1, &[(Tech::POTTERY, 100.0), (writing, 100.0)]);
    WorldBuilder::new(game).civilization_identity(1, "korea");
    (city, writing)
}

/// Three established grassland cities under Monarchy for funding, upkeep, and
/// wartime-reserve tests.
pub fn funding_campaign_fixture(game: &mut Simulation) {
    let turn = game.turn();
    let mut world = WorldBuilder::new(game);
    world.clear_units_and_cities();
    world.clear_relationships();
    world.clear_purchase_reserves();
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Grassland),
        resource: Some(None),
        river: Some(true),
        road: Some(true),
        hut: Some(false),
        ..Default::default()
    });
    for (owner, position) in [(1, (10, 24)), (1, (18, 30)), (2, (26, 24))] {
        world.founding_city(owner, position);
    }
    // Rush eligibility requires an established city; this is a fixture clock preset.
    world.start_turn(turn + 1);
    world.ai_control(1, true);
    world.civilization_identity(1, "korea");
    world.government_state(1, Government::MONARCHY);
    world.known_technologies(1, &[Tech::ALPHABET, Tech::BRONZE_WORKING, Tech::MONARCHY]);
    world.research_project(1, Tech::POTTERY, 0);
    world.last_science(1, 0);
    world.treasury(1, 5000);
    world.tax_rates(1, [60, 40, 0]);
    game.reconcile_city_workers();
    game.make_diplomatic_contact(1, 2);
    game.sign_pact(1, 2, Pact::Peace);
}

/// Late-game industrial contender missing only Space Flight and Superconductor,
/// returning `(game, capital_city_id, frontier_city_id)`.
///
/// The Roman rival lacks the same two advances, so both nations start the
/// space race level and the contender's larger industrial base decides it.
/// A rival that already knew every advance began with a head start in the
/// race and won it with two cities before the contender could research
/// Superconductor.
pub fn space_victory_campaign(map: GeneratedMap) -> (Simulation, CityId, CityId) {
    const CONTENDER: usize = 1;
    const MISSING: [Tech; 2] = [Tech::SPACE_FLIGHT, Tech::SUPERCONDUCTOR];

    let known: Vec<_> = Tech::all()
        .filter(|tech| tech.is_researchable_advance() && !MISSING.contains(tech))
        .collect();
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "rome",
                technologies: Some(&known),
            },
            CivPreset {
                id: "greece",
                technologies: Some(&known),
            },
        ],
    );
    // The staged war only pressures the contender's frontier. With two
    // nations, an early capitulation (docs/VASSAL_STATES.md) would leave one
    // independent civilization and end the race by conquest before any part.
    game.game_rules.victories.conquest = false;
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(350, 1800);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Plains),
        resource: Some(Some(Resource::Cattle)),
        road: Some(true),
        river: Some(true),
        irrigation: Some(true),
        ..Default::default()
    });
    for owner in [HUMAN, CONTENDER] {
        world.government_state(owner, Government::DEMOCRACY);
        world.economy(owner, 2000, [50, 30, 20]);
    }
    world.completed_great_wonders();

    let capital_location = (12, 16);
    let frontier_location = (22, 16);
    let enemy_border = (28, 16);
    let mut capital = None;
    let mut frontier = None;
    for (owner, position) in [
        (CONTENDER, capital_location),
        (CONTENDER, frontier_location),
        (CONTENDER, (5, 8)),
        (CONTENDER, (12, 8)),
        (CONTENDER, (19, 8)),
        (CONTENDER, (5, 16)),
        (CONTENDER, (5, 24)),
        (CONTENDER, (12, 24)),
        (CONTENDER, (19, 24)),
        (CONTENDER, (12, 32)),
        (HUMAN, (28, 24)),
        (HUMAN, enemy_border),
    ] {
        let city = world.city(owner, position, 12);
        let mut buildings = vec![
            Building::AQUEDUCT,
            Building::FACTORY,
            Building::HYDRO_PLANT,
            Building::MFG_PLANT,
            Building::LIBRARY,
            Building::UNIVERSITY,
            Building::MARKETPLACE,
            Building::BANK,
            Building::CATHEDRAL,
            Building::COLOSSEUM,
            Building::MASS_TRANSIT,
        ];
        if position == capital_location || position == (28, 24) {
            buildings.push(Building::PALACE);
        }
        if owner != CONTENDER {
            buildings.push(Building::RESEARCH_LAB);
        }
        world.city_buildings(city, &buildings);
        world.city_workers(city, 12);
        world.unit(owner, UnitKind::MechInfantry, position);
        if position == capital_location {
            capital = Some(city);
        }
        if position == frontier_location {
            frontier = Some(city);
            for _ in 0..3 {
                world.unit(owner, UnitKind::MechInfantry, position);
            }
        }
        if position == enemy_border {
            for _ in 0..3 {
                world.unit(owner, UnitKind::Tank, (26, 16));
            }
        }
        // Rail corridors support developed cities using ordinary tile outputs.
        for x in position.0 - 2..=position.0 + 2 {
            for y in position.1 - 3..=position.1 + 3 {
                let mut tile = TilePreset::new(Terrain::Plains, TerrainBase::Plains);
                tile.resource = Some(Resource::Cattle);
                tile.railroad = true;
                tile.road = true;
                tile.river = true;
                // Civ III spaceship parts need connected strategic resources.
                // Each resource sits on terrain that can actually hold it.
                match (x - position.0, y - position.1) {
                    (1, 0) => {
                        tile.terrain = Terrain::Hills;
                        tile.resource = Some(Resource::Aluminum);
                    }
                    (-1, 0) => {
                        tile.terrain = Terrain::Mountains;
                        tile.resource = Some(Resource::Uranium);
                    }
                    (0, 1) => {
                        tile.terrain = Terrain::Forest;
                        tile.resource = Some(Resource::Rubber);
                    }
                    _ => {}
                }
                world.tile((x, y), tile);
            }
        }
    }
    world.diplomacy(CONTENDER, HUMAN, Pact::War, 1, [-10_000, -10_000]);
    world.mark_known(HUMAN, frontier_location);
    world.mark_known(CONTENDER, enemy_border);
    world.research_project(CONTENDER, Tech::UNSET, 0);
    world.finish();
    (
        game,
        capital.expect("capital city"),
        frontier.expect("frontier city"),
    )
}
