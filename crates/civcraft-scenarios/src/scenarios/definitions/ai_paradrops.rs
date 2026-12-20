//! Paratroopers come down on what an enemy has built, explored or not, through
//! normal turns.
use super::{Check, Scenario, ScenarioRun};
use crate::scenarios::{Control, RuntimeWorld, ScenarioKind};
use crate::sim::UnitId;
use crate::{
    rules::{Building, Tech},
    sim::{
        HUMAN, Pact, Production, Simulation, UnitKind,
        fixtures::{CivPreset, TileSurface, WorldBuilder},
    },
    world::{GeneratedMap, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const OWNER: usize = 1;
const DEADLINE: u32 = 2;

pub(super) const SCENARIO: Scenario = Scenario::new(
    "ai-paradrops",
    3,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup,
    },
);

fn setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let known = [Tech::ALPHABET, Tech::BRONZE_WORKING, Tech::ADVANCED_FLIGHT];
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "rome",
                technologies: None,
            },
            CivPreset {
                id: "inca",
                technologies: Some(&known),
            },
        ],
    );
    let home = (10, 24);
    let enemy = offset_native_by_map(home.0, home.1, -6, 0);
    let farm = offset_native_by_map(enemy.0, enemy.1, 1, 0);
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(16, -3000);
    world.completed_great_wonders();
    for (owner, position, population) in [(OWNER, home, 1), (HUMAN, enemy, 2), (HUMAN, (30, 4), 1)]
    {
        world.grassland(position);
        let city = world.founding_city(owner, position);
        world.city_population(city, population, None);
        world.production_stock(city, Production::Building(Building::COINAGE), 0);
        if position == home {
            world.city_buildings(city, &[Building::AIRPORT]);
        }
        world.mark_known(OWNER, position);
    }
    for (east, south) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
        world.grassland(offset_native_by_map(enemy.0, enemy.1, east, south));
    }
    world.tile_surface(
        farm,
        TileSurface {
            road: Some(true),
            irrigation: Some(true),
            ..TileSurface::default()
        },
    );
    let guards = [(); 3].map(|()| world.unit(OWNER, UnitKind::Spearman, home));
    let paratrooper = world.unit(OWNER, UnitKind::Paratrooper, home);
    world.treasury(OWNER, 0);
    world.treasury(HUMAN, 5000);
    world.diplomacy(OWNER, HUMAN, Pact::War, 1, [40; 2]);
    world.finish();
    let unexplored = !game.tile(farm.0, farm.1).known_by[OWNER];
    (
        game,
        Box::new(Raid {
            home,
            farm,
            guards,
            paratrooper,
            unexplored,
            landed: None,
            home_guarded: None,
        }),
    )
}

struct Raid {
    home: (i32, i32),
    farm: (i32, i32),
    guards: [UnitId; 3],
    paratrooper: UnitId,
    unexplored: bool,
    landed: Option<u32>,
    home_guarded: Option<u32>,
}

impl ScenarioRun for Raid {
    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let troop = game.unit_by_id(self.paratrooper);
        let at_home = self
            .guards
            .iter()
            .filter_map(|&guard| game.unit_by_id(guard))
            .filter(|guard| (guard.x, guard.y) == self.home)
            .count();
        let landed = troop.is_some_and(|unit| unit.paradropped && (unit.x, unit.y) == self.farm);
        if turn <= DEADLINE && landed {
            self.landed.get_or_insert(turn);
            if at_home > 0 {
                self.home_guarded.get_or_insert(turn);
            }
        }
        json!({
            "paratrooper": troop.map(|unit| json!({"id": unit.id, "position": [unit.x, unit.y], "paradropped": unit.paradropped})),
            "guards_at_home": at_home,
            "farm": {"position": self.farm, "unexplored_before": self.unexplored},
        })
    }

    fn finish(self: Box<Self>, completed_turns: u32) -> Vec<Check> {
        let milestone = |name, turn: Option<u32>| Check {
            name,
            passed: turn.is_some(),
            detail: turn.map_or_else(
                || {
                    format!(
                        "Not observed in {} of {DEADLINE} allowed turns",
                        completed_turns.min(DEADLINE)
                    )
                },
                |turn| format!("Observed on completed turn {turn}"),
            ),
        };
        vec![
            milestone("paradrop_landed_on_the_enemy_farm", self.landed),
            milestone(
                "paradrop_onto_unexplored_land",
                self.landed.filter(|_| self.unexplored),
            ),
            milestone("paradrop_preserved_home_guard", self.home_guarded),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_turns_drop_across_seeds_and_repeat_exactly() {
        let mut reference = None;
        for seed in [0, 1, 3, 18, 42, 99, u64::MAX, 42] {
            let (mut game, mut runtime) = SCENARIO.start(crate::mapgen::generate(seed));
            assert!(!runtime.has_actions());
            let mut observations = Vec::new();
            for turn in 1..=DEADLINE {
                assert!(
                    game.game_over().is_none(),
                    "seed {seed} ended before the deadline"
                );
                game.simulate_turn();
                observations.push(runtime.observe_turn(&game, turn));
            }
            for check in runtime.finish(DEADLINE) {
                assert!(
                    check.passed,
                    "seed {seed}: {}: {}. {observations:?}",
                    check.name, check.detail
                );
            }
            if seed == 42 {
                if let Some(first) = &reference {
                    assert_eq!(&observations, first);
                }
                reference = Some(observations);
            }
        }
    }

    #[test]
    fn finishing_before_any_turn_reports_unmet_milestones() {
        let (_, runtime) = SCENARIO.start(crate::test_support::seeded_map());
        assert!(runtime.finish(0).iter().all(|check| !check.passed));
    }
}
