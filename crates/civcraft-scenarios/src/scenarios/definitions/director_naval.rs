//! Normal-turn tests for Sonata Director. Use non-Seafaring Rome except
//! for the mixed fleet, which needs the Portuguese Carrack.
//! No ship, city or order is placed for the agent during normal play.

use super::super::{Control, RuntimeWorld, ScenarioKind, ScenarioSetup};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::Tech,
    sim::{
        Government, HUMAN, Simulation, UnitKind,
        fixtures::{CivPreset, TilePreset, TileSurface, WorldBuilder, capture_known_tiles},
    },
    world::{GeneratedMap, Resource, Terrain, TerrainBase, topology::offset_native_by_map},
};

mod colony;
mod delivery;
mod expedition;
mod muster;
mod patrol;
mod siege;

const ROME: usize = 1;
const PORT: (i32, i32) = (10, 24);
const SHORE: i32 = 9;

const fn scenario(name: &'static str, turns: u32, setup: ScenarioSetup) -> Scenario {
    Scenario::new(
        name,
        1,
        ScenarioKind::Runtime {
            control: Control::Human,
            world: RuntimeWorld::Custom,
            setup,
        },
    )
    .turns(turns)
    .agents(&[(ROME, "sonata-director")])
}

pub(super) const COLONY: Scenario = scenario("director-colony", 35, colony::settle);
pub(super) const DIVERT: Scenario = scenario("director-colony-divert", 15, colony::divert);
pub(super) const ESCAPE: Scenario = scenario("director-colony-escape", 10, colony::escape);
pub(super) const LOST_PORT: Scenario = scenario("director-colony-lost-port", 12, colony::lost_port);
pub(super) const RETARGET: Scenario = scenario("director-colony-retarget", 18, colony::retarget);
pub(super) const POOR: Scenario = scenario("director-colony-poor", 10, colony::domestic);

pub(super) const EXPLORE: Scenario = scenario("director-sea-explore", 6, patrol::explore);
pub(super) const INTERCEPT: Scenario = scenario("director-intercept", 1, patrol::intercept);

pub(super) const BUILD: Scenario = scenario("director-overseas-build", 20, expedition::prepare);
// Use the same tight support limit as the original invasion. Its ordinary
// registration runs undirected Sonata, which uses a different budget.
pub(super) const FIRST_TRANSPORT: Scenario = Scenario {
    id: "director-first-transport",
    agents: &[(ROME, "sonata-director")],
    ..super::sonata_naval::INVASION
};
pub(super) const SECOND_WAVE: Scenario =
    scenario("director-second-wave", 25, expedition::reinforce);

pub(super) const SIEGE: Scenario = scenario("director-siege-relief", 20, siege::reinforce);
pub(super) const MUSTER: Scenario = scenario("director-mixed-muster", 8, muster::assemble);
pub(super) const FERRY: Scenario = scenario("director-foothold", 12, delivery::reinforce);
pub(super) const RECALL: Scenario = scenario("director-ferry-recall", 8, delivery::recall);
pub(super) const ISOLATED: Scenario = scenario("director-isolated-front", 4, delivery::isolated);

fn at(dx: i32, dy: i32) -> (i32, i32) {
    offset_native_by_map(PORT.0, PORT.1, dx, dy)
}

#[derive(PartialEq, Eq)]
enum Chart {
    Fertile,
    Barren,
    Uncharted,
    Rival,
    Alternative,
}

/// A safe Coast channel and an already settled home island. No routes require
/// risking a Galley on Sea or Ocean before Astronomy. A remote city keeps the
/// passive nation alive independently of the theatre under test.
fn islands(map: GeneratedMap, chart: Chart) -> Simulation {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: None,
            },
            CivPreset {
                id: "rome",
                technologies: Some(&[
                    Tech::BRONZE_WORKING,
                    Tech::WARRIOR_CODE,
                    Tech::IRON_WORKING,
                    Tech::ALPHABET,
                    Tech::MAP_MAKING,
                    Tech::MONARCHY,
                ]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, -3000);
    world.completed_great_wonders();
    let refuge = (30, 4);
    world.grassland(refuge);
    world.founding_city(HUMAN, refuge);
    for dx in -10..=SHORE + 4 {
        for dy in -5..=5 {
            world.tile(
                at(dx, dy),
                TilePreset::new(Terrain::Coast, TerrainBase::Sea),
            );
            if chart == Chart::Uncharted && dx < 4 {
                world.mark_known(ROME, at(dx, dy));
            }
        }
    }
    // Include the ring of deep water so the charted coast offers no
    // scouting opportunities except in the exploration case.
    if chart != Chart::Uncharted {
        for dx in -11..=SHORE + 5 {
            for dy in -6..=6 {
                world.mark_known(ROME, at(dx, dy));
            }
        }
    }
    // At least fifteen workable land tiles allow Settler production.
    let west = match chart {
        Chart::Barren => -9,
        Chart::Rival => -7,
        _ => -4,
    };
    for dx in west..=0 {
        for dy in -1..=1 {
            world.grassland(at(dx, dy));
            world.tile_surface(
                at(dx, dy),
                TileSurface {
                    terrain: Some(Terrain::Plains),
                    irrigation: Some(true),
                    road: Some(true),
                    river: Some(true),
                    ..Default::default()
                },
            );
        }
    }
    if chart == Chart::Barren {
        world.grassland(at(SHORE, 0));
        world.terrain(at(SHORE, 0), Terrain::Desert);
    } else {
        for dx in SHORE..=SHORE + 2 {
            for dy in -1..=1 {
                world.grassland(at(dx, dy));
                world.tile_surface(
                    at(dx, dy),
                    TileSurface {
                        river: Some(true),
                        resource: Some(match dy {
                            0 => Some(Resource::Wheat),
                            1 => Some(Resource::Cattle),
                            _ => None,
                        }),
                        ..Default::default()
                    },
                );
            }
        }
    }
    if chart == Chart::Alternative {
        // An unclaimed, less productive second island, still in safe waters.
        for dx in SHORE + 2..=SHORE + 4 {
            for dy in 3..=5 {
                world.grassland(at(dx, dy));
            }
        }
    }
    world.government(ROME, Government::MONARCHY);
    world.treasury(ROME, 1000);
    let towns = if chart == Chart::Rival { 3 } else { 2 };
    for i in 0..towns {
        let town = at(-3 * i, 0);
        let city = world.city(ROME, town, 5);
        world.city_workers(city, 5);
        for _ in 0..2 {
            world.unit(ROME, UnitKind::Spearman, town);
        }
    }
    world.unit(ROME, UnitKind::Spearman, PORT);
    world.reconcile_workers();
    world.finish();
    capture_known_tiles(&mut game, ROME);
    game
}
