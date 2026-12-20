//! Civ III domestic trade: Harbors join coastal cities into one trade network
//! (Conquests Civilopedia `GCON_Trade`, "Trade Route Connections"), so a
//! resource held by one port is shared with the other.
use crate::scenarios::{Control, RuntimeWorld, ScenarioKind};
use crate::sim::CityId;

use crate::sim::fixtures::{CivPreset, TilePreset, WorldBuilder};
use serde::Serialize;
use serde_json::{Value, json};

use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::{Building, Tech},
    sim::Simulation,
    world::{GeneratedMap, Resource, Terrain, TerrainBase},
};

/// A luxury the Grassland city tile under the remote port can carry.
const SHARED: Resource = Resource::Wine;

pub(super) const SCENARIO: Scenario = Scenario::new(
    "harbor-trade-route",
    3,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup,
    },
)
.turns(1);

/// Cities in one staging: a port, the port holding the resource, and a
/// coastal city without a Harbor.
#[derive(Clone, Copy)]
struct Staging {
    home: CityId,
    remote: CityId,
    control: CityId,
}

fn setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            // Astronomy lets England's Harbors link across Sea.
            CivPreset {
                id: "england",
                technologies: Some(&[Tech::MAP_MAKING, Tech::ASTRONOMY]),
            },
            // Without it Germany's identical ports stay apart.
            CivPreset {
                id: "germany",
                technologies: Some(&[Tech::MAP_MAKING]),
            },
            CivPreset {
                id: "rome",
                technologies: Some(&[Tech::MAP_MAKING]),
            },
        ],
    );
    let wrap = game.map_wrap();
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, 1200);
    // One land tile per city, all surrounded by the same body of sea.
    let stage = |world: &mut WorldBuilder<'_>, owner, positions: [(i32, i32); 3]| {
        let [home, remote, control] = positions;
        for position in positions {
            world.tile(
                position,
                TilePreset {
                    resource: (position == remote).then_some(SHARED),
                    ..TilePreset::new(Terrain::Grassland, TerrainBase::Grassland)
                },
            );
        }
        let staging = Staging {
            home: world.city(owner, home, 1),
            remote: world.city(owner, remote, 1),
            control: world.city(owner, control, 1),
        };
        world.city_improvement(staging.home, Building::HARBOR);
        world.city_improvement(staging.remote, Building::HARBOR);
        // No gold to buy a Harbor for the control city during the turn.
        world.treasury(owner, 0);
        staging
    };
    let england = stage(&mut world, 0, [(7, 6), (19, 29), (31, 42)]);
    let germany = stage(&mut world, 1, [(7, 42), (31, 6), (31, 24)]);
    world.grassland((19, 17));
    world.city(2, (19, 17), 1);
    // A sea route runs only over water its owner has explored (TRD-03), so
    // both nations know the whole map and only Astronomy tells them apart.
    for owner in [0, 1] {
        for y in 0..wrap.height() {
            for x in 0..wrap.width() {
                world.mark_known(owner, (x, y));
            }
        }
    }
    world.finish();

    let initial = State::capture(&game, england, germany);
    (
        game,
        Box::new(HarborTrade {
            england,
            germany,
            initial,
            first_turn: None,
        }),
    )
}

struct HarborTrade {
    england: Staging,
    germany: Staging,
    initial: State,
    first_turn: Option<State>,
}

#[derive(Serialize)]
struct Side {
    /// Harbors in home, remote and control.
    harbors: [bool; 3],
    /// Whether home, remote and control have the remote port's resource.
    shared: [bool; 3],
}

impl Side {
    fn capture(game: &Simulation, staging: Staging) -> Self {
        let cities = [staging.home, staging.remote, staging.control];
        Self {
            harbors: cities.map(|id| {
                game.city_by_id(id)
                    .is_some_and(|city| city.has_building(Building::HARBOR))
            }),
            shared: cities.map(|id| game.city_has_connected_resource(id, SHARED)),
        }
    }
}

#[derive(Serialize)]
struct State {
    england: Side,
    germany: Side,
}

impl State {
    fn capture(game: &Simulation, england: Staging, germany: Staging) -> Self {
        Self {
            england: Side::capture(game, england),
            germany: Side::capture(game, germany),
        }
    }
}

impl ScenarioRun for HarborTrade {
    fn observe_turn(&mut self, game: &Simulation, completed_turns: u32) -> Value {
        let state = State::capture(game, self.england, self.germany);
        let observation = json!({
            "england_city_ids": [self.england.home, self.england.remote, self.england.control],
            "germany_city_ids": [self.germany.home, self.germany.remote, self.germany.control],
            "initial": (completed_turns == 1).then_some(&self.initial),
            "current": state,
        });
        if completed_turns == 1 {
            self.first_turn = Some(state);
        }
        observation
    }

    fn finish(self: Box<Self>, _completed_turns: u32) -> Vec<Check> {
        let start = &self.initial;
        let end = self.first_turn.as_ref();
        let staged = |s: &State| {
            s.england.harbors == [true, true, false] && s.germany.harbors == [true, true, false]
        };
        let describe = |s: &State| {
            format!(
                "England harbors {:?} shared {:?}; Germany harbors {:?} shared {:?}",
                s.england.harbors, s.england.shared, s.germany.harbors, s.germany.shared,
            )
        };
        let after = || {
            end.map_or_else(
                || "The first campaign turn was not observed".into(),
                |s| format!("After turn 1: {}", describe(s)),
            )
        };
        vec![
            Check {
                name: "harbor_network_starts_staged",
                passed: staged(start) && start.england.shared[1] && start.germany.shared[1],
                detail: format!("At setup: {}", describe(start)),
            },
            Check {
                name: "harbors_share_resources_across_sea",
                passed: [start].into_iter().chain(end).count() == 2
                    && [start]
                        .into_iter()
                        .chain(end)
                        .all(|s| staged(s) && s.england.shared[..2] == [true, true]),
                detail: after(),
            },
            Check {
                name: "harbor_network_excludes_city_without_harbor",
                passed: end.is_some_and(|s| !s.england.harbors[2] && !s.england.shared[2]),
                detail: after(),
            },
            Check {
                name: "harbor_network_needs_sea_navigation_tech",
                passed: end.is_some_and(|s| {
                    s.germany.harbors[..2] == [true, true]
                        && s.germany.shared == [false, true, false]
                }),
                detail: after(),
            },
        ]
    }
}
