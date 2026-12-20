//! A computer nation at peace leaves Monarchy for the better Republic (AI-01).
//!
//! The nation is handed The Republic as the run opens. An advance that some
//! government requires makes a computer review at once, so the revolution
//! does not wait on the turn's chance, which a war planned early (LAT-42)
//! could hold off for the whole run.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::Tech,
    sim::{
        Government, Pact, Simulation, UnitKind,
        drive::Drive,
        fixtures::{CivPreset, TileSurface, WorldBuilder},
    },
    world::{GeneratedMap, Terrain},
};
use serde_json::{Value, json};

const RIVAL: usize = 0;
const SUBJECT: usize = 1;

pub(super) const SCENARIO: Scenario = Scenario::new(
    "government-review",
    2,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup,
    },
)
.turns(80);

fn setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    // Everything The Republic needs, so that the nation can be given it.
    let named = |name| Tech::from_name(name).expect("a Civ III advance");
    let (laws, philosophy) = (named("Code of Laws"), named("Philosophy"));
    let subject = [
        Tech::ALPHABET,
        Tech::BRONZE_WORKING,
        Tech::MONARCHY,
        Tech::WRITING,
        laws,
        Tech::CEREMONIAL_BURIAL,
        Tech::MYSTICISM,
        philosophy,
    ];
    let rival = [
        Tech::ALPHABET,
        Tech::BRONZE_WORKING,
        Tech::MONARCHY,
        Tech::WRITING,
        laws,
        Tech::CEREMONIAL_BURIAL,
        Tech::MYSTICISM,
        philosophy,
        Tech::THE_REPUBLIC,
    ];
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(&rival),
            },
            CivPreset {
                id: "india",
                technologies: Some(&subject),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(100, -1000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::GrasslandShield),
        road: Some(true),
        ..Default::default()
    });
    for (owner, position, size) in [
        (SUBJECT, (10, 24), 4),
        (SUBJECT, (14, 24), 4),
        (RIVAL, (10, 40), 3),
    ] {
        let city = world.city(owner, position, size);
        world.city_workers(city, size as usize);
        world.unit(owner, UnitKind::Spearman, position);
    }
    world.diplomacy(SUBJECT, RIVAL, Pact::Peace, 1, [0; 2]);
    world.government(SUBJECT, Government::MONARCHY);
    world.finish();
    (game, Box::new(Review(vec![Government::MONARCHY])))
}

/// The governments the nation has had, in order.
struct Review(Vec<Government>);

impl ScenarioRun for Review {
    fn before_turn(&mut self, game: &mut Simulation, completed_turns: u32) {
        if completed_turns == 0 {
            let given = game.transfer_treaty_technology(RIVAL, SUBJECT, Tech::THE_REPUBLIC);
            assert!(given, "the subject can be given The Republic");
        }
    }

    fn observe_turn(&mut self, game: &Simulation, _turn: u32) -> Value {
        let government = game.players()[SUBJECT].government;
        if self.0.last() != Some(&government) {
            self.0.push(government);
        }
        json!({"government": government})
    }

    fn finish(self: Box<Self>, _turns: u32) -> Vec<Check> {
        vec![Check {
            name: "one_revolution_to_the_better_government",
            passed: self.0
                == [
                    Government::MONARCHY,
                    Government::ANARCHY,
                    Government::REPUBLIC,
                ],
            detail: format!(
                "Governments in order: {:?}",
                self.0.iter().map(|g| g.name()).collect::<Vec<_>>()
            ),
        }]
    }
}
