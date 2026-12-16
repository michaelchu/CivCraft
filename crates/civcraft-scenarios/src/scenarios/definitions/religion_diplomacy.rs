//! A faith-only counterfactual exercises actual war planning.
use super::{Check, Scenario, ScenarioRun};
use crate::sim::ReligionId;
use crate::{
    scenarios::{Control, RuntimeWorld, ScenarioKind},
    sim::{FaithPolicy, HUMAN, Pact, Simulation, drive::Drive, fixtures::WorldBuilder},
    world::GeneratedMap,
};
use serde_json::{Value, json};

pub(super) const WAR: Scenario = Scenario::new(
    "religion-diplomacy-war",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup,
    },
)
.turns(1);

fn setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut g, ids) = super::religion_strategy::base(map);
    let mut w = WorldBuilder::new(&mut g);
    w.ai_control(2, false);
    w.ai_control(3, false);
    w.start_at(30, -2500);
    w.diplomacy(HUMAN, 1, Pact::Peace, 1, [0; 2]);
    w.embassy(HUMAN, 1);
    w.embassy(1, HUMAN);
    for owner in [HUMAN, 1] {
        w.diplomacy(owner, 2, Pact::Peace, 1, [0, 0]);
    }
    w.treasury(HUMAN, 10000);
    w.finish();
    assert!(g.found_religion(HUMAN, ids[0], ReligionId::new(1)));
    assert!(g.found_religion(1, ids[1], ReligionId::new(3)));
    // Both declarations are legal in the identical city population. Only the
    // national declaration/policy changes between each pair of campaigns.
    WorldBuilder::new(&mut g).city_religion(
        ids[1],
        &[(ReligionId::new(1), 150), (ReligionId::new(3), 300)],
        Some(ReligionId::new(3)),
    );
    assert!(g.declare_faith(HUMAN, Some(ReligionId::new(1)), FaithPolicy::Devout));
    let mut control = g.clone();
    assert!(g.declare_faith(1, Some(ReligionId::new(3)), FaithPolicy::Devout));
    // Lock the undeclared control's policy for the same ten-turn cooldown,
    // so its ordinary AI cannot erase the experimental condition.
    assert!(control.declare_faith(1, None, FaithPolicy::Devout));
    let initial = json!({"main":g.observe_diplomacy(),"control":control.observe_diplomacy()});
    (
        g,
        Box::new(Audit {
            control,
            initial,
            result: false,
            events: 0,
            dropped: false,
            last_sequence: None,
            diagnostics: Value::Null,
        }),
    )
}
struct Audit {
    control: Simulation,
    initial: Value,
    result: bool,
    events: usize,
    dropped: bool,
    last_sequence: Option<u64>,
    diagnostics: Value,
}
impl ScenarioRun for Audit {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["diplomacy.*", "religion.*"]
    }
    fn comparison_game(&mut self) -> Option<&mut Simulation> {
        Some(&mut self.control)
    }
    fn observe_turn(&mut self, g: &Simulation, completed: u32) -> Value {
        self.dropped |= g.trace().dropped() > 0;
        for event in g.trace().pending_events() {
            if self.last_sequence.is_some_and(|s| event.sequence <= s) {
                continue;
            }
            self.last_sequence = Some(event.sequence);
            if event.kind == "diplomacy.transition"
                && ((event.payload["actor"] == 1 && event.payload["other"] == HUMAN)
                    || (event.payload["actor"] == HUMAN && event.payload["other"] == 1))
                && event.payload["action"] == "war_plan_started"
            {
                self.events += 1;
            }
        }
        let main = g
            .observe_diplomacy()
            .into_iter()
            .find(|p| p.players == [HUMAN, 1])
            .unwrap();
        let control = self
            .control
            .observe_diplomacy()
            .into_iter()
            .find(|p| p.players == [HUMAN, 1])
            .unwrap();
        self.result = main.war_plans[1]
            .as_ref()
            .is_some_and(|p| p.reason == "hatred" && p.countdown > 0)
            && control.war_plans[1].is_none()
            && main.pact == Some(Pact::Peace)
            && control.pact == Some(Pact::Peace)
            && main.religion_attitude == [-4, -4]
            && control.religion_attitude == [0, 0];
        self.diagnostics = json!({"completed":completed,"initial":self.initial,"main":main,"control":control,"strategy":g.strategic_priorities(1),"events":self.events});
        self.diagnostics.clone()
    }
    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        vec![Check {
            name: "religious_tension_tips_preparation_without_instant_war",
            passed: completed >= 1 && self.result && !self.dropped && self.events > 0,
            detail: format!("{}, dropped={}", self.diagnostics, self.dropped),
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check_seed(seed: u64) {
        let ScenarioKind::Runtime { setup, .. } = WAR.kind else {
            unreachable!()
        };
        let (mut g, mut audit) = setup(crate::mapgen::generate(seed));
        g.set_trace(crate::sim::trace::Collector::enabled(
            ["*".into()].into(),
            10000,
        ));
        g.simulate_turn();
        audit.comparison_game().unwrap().simulate_turn();
        audit.observe_turn(&g, 1);
        for check in audit.finish(1) {
            assert!(check.passed, "seed {seed}: {}", check.detail);
        }
    }

    #[test]
    fn faith_changes_diplomatic_decisions_in_controlled_campaigns_at_seed_42() {
        check_seed(42);
    }

    #[test]
    fn faith_changes_diplomatic_decisions_in_controlled_campaigns_at_seed_7() {
        check_seed(7);
    }

    #[test]
    fn faith_changes_diplomatic_decisions_in_controlled_campaigns_at_seed_99() {
        check_seed(99);
    }
}
