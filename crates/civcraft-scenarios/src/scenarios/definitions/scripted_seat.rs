//! A seat played by the scripted agent among classic opponents. The runner
//! seats the agent, so this needs a binary that registers it.
use super::{Check, Scenario, ScenarioRun};
use crate::{
    scenarios::{Control, RuntimeWorld, ScenarioKind},
    sim::Simulation,
    world::GeneratedMap,
};

const SEAT: usize = 1;
const TURNS: u32 = 100;
const CITIES: usize = 3;

pub(super) const SCENARIO: Scenario = Scenario::new(
    "scripted-seat-survives",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Reference,
        setup,
    },
)
.turns(TURNS)
.agents(&[(SEAT, "scripted")]);

fn setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    (Simulation::new(map), Box::new(Runtime::default()))
}

/// The seat as last observed.
#[derive(Default)]
struct Runtime {
    agent: Option<&'static str>,
    cities: usize,
    /// The most cities it held at once. War may take some of them later.
    most_cities: usize,
}

impl ScenarioRun for Runtime {
    fn observe_turn(&mut self, game: &Simulation, _completed_turns: u32) -> serde_json::Value {
        self.agent = game.seat_agent_name(SEAT);
        self.cities = game.cities_owned_by(SEAT).count();
        self.most_cities = self.most_cities.max(self.cities);
        serde_json::json!({ "cities": self.cities })
    }

    fn finish(self: Box<Self>, completed_turns: u32) -> Vec<Check> {
        vec![
            Check {
                name: "scripted_plays_the_seat",
                passed: self.agent == Some("scripted"),
                detail: format!("seat {SEAT} is played by {:?}", self.agent),
            },
            Check {
                name: "scripted_founds_cities",
                passed: self.most_cities >= CITIES,
                detail: format!("{} cities at most, {CITIES} wanted", self.most_cities),
            },
            Check {
                name: "scripted_survives",
                passed: completed_turns >= TURNS && self.cities > 0,
                detail: format!("{} cities after {completed_turns} turns", self.cities),
            },
        ]
    }
}
