//! Complete research and treaty transfer through engine operations.
use super::{Checks, Scenario};
use crate::scenarios::{Control, ScenarioKind};
use crate::sim::drive::Drive;
use crate::{
    rules::Tech,
    sim::{Simulation, fixtures::WorldBuilder, research_observation::TechnologySource},
};
pub(super) const SCENARIO: Scenario = Scenario::new(
    "research-history",
    1,
    ScenarioKind::Actions {
        control: Control::AllAi,
        execute,
    },
);
fn execute(game: &mut Simulation, checks: &mut Checks) {
    game.ensure_research_observation();
    let tech = Tech::all()
        .find(|t| {
            t.is_researchable_advance()
                && !game.has_tech(0, *t)
                && !game.has_tech(1, *t)
                && game.tech_available(0, *t)
                && game.tech_available(1, *t)
                && !t.data().unwrap().first_discovery_bonus
        })
        .expect("fixture has a common available advance");
    WorldBuilder::new(game).research_project(0, tech, 0);
    let science = game.target_cost(0, tech);
    // An advance takes at least four turns of science.
    for _ in 0..4 {
        game.resolve_research_turn(0, science);
    }
    let traded = game.transfer_treaty_technology(0, 1, tech);
    game.reconcile_research_observation();
    let s = game.observe_research();
    checks.extend([
        (
            "research_completed",
            s.changes.iter().any(|c| {
                c.owner == 0 && c.technology_id == tech.0 && c.source == TechnologySource::Research
            }),
            "Completed science identifies its technology and owner".into(),
        ),
        (
            "technology_traded",
            traded
                && s.changes.iter().any(|c| {
                    c.owner == 1 && c.source == TechnologySource::Trade && c.other_owner == Some(0)
                }),
            "Technology transfer is distinct from research".into(),
        ),
        (
            "research_history_complete",
            s.complete_since_start,
            "Knowledge changes reconcile with live player knowledge".into(),
        ),
    ]);
}
