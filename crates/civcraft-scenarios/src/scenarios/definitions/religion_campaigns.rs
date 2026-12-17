//! Religion founded through research and controlled spread.
use super::{Check, Scenario, ScenarioRun};
use crate::sim::CityId;
use crate::sim::ReligionId;
use crate::{
    rules::{Building, Tech},
    scenarios::{Control, RuntimeWorld, ScenarioKind},
    sim::{FaithPolicy, Government, Simulation, drive::Drive, fixtures::WorldBuilder},
    world::GeneratedMap,
};
use serde_json::{Value, json};

const FAITH_TECHS: [Tech; 7] = [
    Tech::MYSTICISM,
    Tech::POLYTHEISM,
    Tech::MONOTHEISM,
    Tech(12),
    Tech(58),
    Tech::THEOLOGY,
    Tech::EDUCATION,
];
pub(super) const RACE: Scenario = Scenario::new(
    "religion-ai-research-race",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: research,
    },
);
pub(super) const SPREAD: Scenario = Scenario::new(
    "religion-ai-missionary",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: spread,
    },
)
.turns(5);

/// A computer nation that lacks only the faith advances.
fn research(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut g, ids) = super::religion_strategy::base(map);
    let known: Vec<_> = Tech::all()
        .filter(|t| t.is_researchable_advance() && !FAITH_TECHS.contains(t))
        .collect();
    let mut w = WorldBuilder::new(&mut g);
    w.ai_control(2, false);
    w.ai_control(3, false);
    w.known_technologies(1, &known);
    // Isolate the research race from an unrelated opening revolution/unrest.
    w.government(1, Government::DEMOCRACY);
    w.city_buildings(ids[1], &[Building::PALACE, Building::TEMPLE]);
    w.research_goal(1, Tech::UNSET);
    w.finish();
    (g, Box::new(Research::default()))
}

#[derive(Default)]
struct Research {
    chosen: Option<Tech>,
    selected_legally: bool,
    researched: bool,
    founded: bool,
    dropped: bool,
    last_sequence: Option<u64>,
    discovery_event: bool,
    founding_event: bool,
}
impl ScenarioRun for Research {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["religion.*", "research.*"]
    }
    fn before_turn(&mut self, g: &mut Simulation, completed: u32) {
        if completed != 0 {
            return;
        }
        g.ensure_research_observation();
        let chosen = g.best_research(1);
        self.chosen = Some(chosen);
        self.selected_legally = g.tech_available(1, chosen) && FAITH_TECHS.contains(&chosen);
        if !self.selected_legally {
            return;
        }
        // Prepare the final beaker only after recording the AI's own choice.
        // Discovery and founding still happen in the ordinary turn pipeline.
        let progress = g.target_cost(1, chosen) - 1;
        WorldBuilder::new(g).research_project(1, chosen, progress);
    }
    fn observe_turn(&mut self, g: &Simulation, completed: u32) -> Value {
        self.dropped |= g.trace().dropped() > 0;
        for event in g.trace().pending_events() {
            if self.last_sequence.is_some_and(|n| event.sequence <= n) {
                continue;
            }
            self.last_sequence = Some(event.sequence);
            if event.kind == "research.technology_changed"
                && event.payload["owner"] == 1
                && event.payload["action"] == "acquired"
                && event.payload["source"] == "research"
                && self
                    .chosen
                    .is_some_and(|t| event.payload["technology_id"] == t.0)
            {
                self.discovery_event = true;
            }
            if event.kind == "religion.change"
                && event.payload["owner"] == 1
                && event.payload["action"] == "founded"
            {
                self.founding_event = true;
            }
        }
        if let Some(chosen) = self.chosen {
            self.researched = g.has_tech(1, chosen);
            if let Some(index) = FAITH_TECHS.iter().position(|t| *t == chosen) {
                self.founded = g
                    .religion_catalog()
                    .iter()
                    .any(|f| f.founder == 1 && f.id == ReligionId::new(index as u32 + 1));
            }
        }
        json!({"completed":completed,"chosen":self.chosen.map(|t|t.name()),"researched":self.researched,"founded":self.founded,"research":g.observe_research(),"government":format!("{:?}",g.players()[1].government),"rates":g.players()[1].rates,"cities":g.observe_cities(),"religion":g.observe_religion()})
    }
    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        vec![Check {
            name: "religion_ai_research_and_found",
            passed: completed >= 1
                && self.selected_legally
                && !self.dropped
                && self.researched
                && self.founded
                && self.discovery_event
                && self.founding_event,
            detail: format!(
                "chosen={:?}, legal={}, researched={}, founded={}, trace_dropped={}",
                self.chosen, self.selected_legally, self.researched, self.founded, self.dropped
            ),
        }]
    }
}

fn spread(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut g, ids) = super::religion_strategy::base(map);
    let mut w = WorldBuilder::new(&mut g);
    w.ai_control(2, false);
    w.ai_control(3, false);
    w.known_technologies(1, &[Tech::POLYTHEISM]);
    let a = w.founding_city(1, (14, 24));
    let b = w.founding_city(1, (16, 24));
    w.finish();
    assert!(g.found_religion(1, ids[1], ReligionId::new(2)));
    let mut w = WorldBuilder::new(&mut g);
    w.city_religion(a, &[(ReligionId::new(2), 90)], None);
    w.city_religion(b, &[(ReligionId::new(2), 90)], None);
    w.finish();
    let mut control = g.clone();
    assert!(control.declare_faith(1, Some(ReligionId::new(2)), FaithPolicy::Tolerant));
    (
        g,
        Box::new(Spread {
            control,
            targets: [a, b],
            missionary: false,
            converted: false,
            control_unconverted: false,
            conversion_events: 0,
            last_sequence: None,
            dropped: false,
        }),
    )
}
struct Spread {
    control: Simulation,
    targets: [CityId; 2],
    missionary: bool,
    converted: bool,
    control_unconverted: bool,
    conversion_events: usize,
    last_sequence: Option<u64>,
    dropped: bool,
}
impl ScenarioRun for Spread {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["religion.*"]
    }
    fn comparison_game(&mut self) -> Option<&mut Simulation> {
        Some(&mut self.control)
    }
    fn observe_turn(&mut self, g: &Simulation, completed: u32) -> Value {
        self.missionary |= g.national_faith(1).policy == FaithPolicy::Missionary;
        self.converted = self
            .targets
            .iter()
            .all(|id| g.city_dominant_faith(*id) == Some(ReligionId::new(2)));
        self.control_unconverted = self
            .targets
            .iter()
            .all(|id| self.control.city_dominant_faith(*id).is_none());
        self.dropped |= g.trace().dropped() > 0;
        for event in g.trace().pending_events() {
            if self.last_sequence.is_some_and(|n| event.sequence <= n) {
                continue;
            }
            self.last_sequence = Some(event.sequence);
            if event.kind == "religion.change"
                && event.payload["action"] == "converted"
                && event.payload["faith"] == 2
                && event.payload["city"]
                    .as_u64()
                    .is_some_and(|id| self.targets.contains(&CityId::new(id as u32)))
            {
                self.conversion_events += 1;
            }
        }
        json!({"completed":completed,"missionary":self.missionary,"converted":self.converted,"control_unconverted":self.control_unconverted,"conversion_events":self.conversion_events,"religion":g.observe_religion(),"control":self.control.observe_religion()})
    }
    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        vec![Check {
            name: "religion_ai_missionary_accelerates_conversion",
            passed: completed >= 5
                && self.missionary
                && self.converted
                && self.control_unconverted
                && self.conversion_events >= 2
                && self.control.national_faith(1).policy == FaithPolicy::Tolerant
                && !self.dropped,
            detail: format!(
                "turns={completed}, Missionary={}, targets converted={}, control unconverted={}, conversion events={}, dropped={}",
                self.missionary,
                self.converted,
                self.control_unconverted,
                self.conversion_events,
                self.dropped
            ),
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check_seed(seed: u64) {
        let mut failures = Vec::new();
        for (scenario, turns) in [(RACE, 1), (SPREAD, 5)] {
            let ScenarioKind::Runtime { setup, .. } = scenario.kind else {
                unreachable!()
            };
            let (mut g, mut audit) = setup(crate::mapgen::generate(seed));
            g.set_trace(crate::sim::trace::Collector::enabled(
                ["*".into()].into(),
                10000,
            ));
            for n in 0..turns {
                audit.before_turn(&mut g, n);
                g.simulate_turn();
                if let Some(c) = audit.comparison_game() {
                    c.simulate_turn();
                }
                audit.observe_turn(&g, n + 1);
                g.trace_mut().drain();
            }
            for check in audit.finish(turns) {
                if !check.passed {
                    failures.push(format!("seed {seed}, {}: {}", scenario.id, check.detail));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn religion_campaigns_cover_research_and_spread_at_seed_42() {
        check_seed(42);
    }

    #[test]
    fn religion_campaigns_cover_research_and_spread_at_seed_7() {
        check_seed(7);
    }

    #[test]
    fn religion_campaigns_cover_research_and_spread_at_seed_99() {
        check_seed(99);
    }
}
