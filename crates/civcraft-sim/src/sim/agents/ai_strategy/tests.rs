use super::super::diplomacy;
use super::*;

#[test]
fn industrial_contender_commits_to_space_research_before_launch_infrastructure() {
    let (game, _, _) =
        crate::sim::fixtures::space_victory_campaign(crate::test_support::seeded_map());
    let strategy = game.strategic_priorities(1);
    assert_eq!(
        strategy.space_research_goal,
        Some(Tech::SPACE_FLIGHT),
        "era={:?}, productive sites={:?}, capital={}",
        game.research_era(1),
        game.cities_owned_by(1)
            .map(|city| game.city_forecast(city).shield_surplus())
            .collect::<Vec<_>>(),
        game.cities_owned_by(1)
            .any(|city| city.has_building(Building::PALACE)),
    );
}

#[test]
fn assessments_are_read_only_and_missing_identity_has_neutral_preferences() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].civilization_id = None;
    game.units.clear();
    game.cities.clear();
    game.diplomacy.relations.clear();
    game.ai.memory.war_plans.clear();
    game.players[1].gold = 5000;
    let before = game.clone();
    let assessment = game.strategic_priorities(1);
    assert_eq!(assessment, game.strategic_priorities(1));
    assert_eq!(
        (assessment.economy, assessment.science, assessment.military),
        (100, 100, 100)
    );
    assert_eq!(game.players[1].gold, before.players[1].gold);
    assert_eq!(game.players[1].known, before.players[1].known);
    assert_eq!(
        game.players[1].research_goal,
        before.players[1].research_goal
    );
}

#[test]
fn active_space_program_prioritizes_science_without_blocking_defense() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::strategy_pair_fixture(&mut game);
    let before = game.strategic_priorities(1);
    game.space_race.add_part(1, 0);
    let space = game.strategic_priorities(1);
    assert!(space.space_program);
    assert!(space.science > before.science);
    assert!(!space.can_start_optional_war(0));
    game.sign_pact(1, 2, Pact::War);
    assert_eq!(game.strategic_priorities(1).posture, Posture::Defend);
}

#[test]
fn human_private_state_does_not_change_public_technology_estimates() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::strategy_pair_fixture(&mut game);
    game.players[1].control = crate::sim::ControlMode::Inert;
    let before = game.diplomatic_technology_value(1, 2, Tech::POTTERY, false);
    game.players[1].research_goal = Tech::POTTERY;
    game.players[1].researching = Tech::POTTERY;
    game.players[1].research = 100;
    game.players[1].gold = 0;
    game.space_race.add_part(1, 0);
    assert_eq!(
        before,
        game.diplomatic_technology_value(1, 2, Tech::POTTERY, false)
    );
}

#[test]
fn unmet_targets_and_defeated_enemies_do_not_create_military_pressure() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    crate::sim::fixtures::strategy_pair_fixture(&mut game);
    game.diplomacy.relations.remove(&(1, 2));
    game.ai.memory.war_plans.insert(
        (1, 2),
        diplomacy::WarPlan {
            countdown: 3,
            reason: diplomacy::WarReason::Hatred,
            objective: None,
            readiness_waited: 0,
        },
    );
    let unmet = game.strategic_priorities(1);
    assert_eq!(unmet.wars, 0);
    assert!(!unmet.preparing);
    game.make_diplomatic_contact(1, 2);
    assert!(game.strategic_priorities(1).preparing);
    game.sign_pact(1, 2, Pact::War);
    game.cities.retain(|city| city.owner != 2);
    let defeated = game.strategic_priorities(1);
    assert_eq!(defeated.wars, 0);
    assert!(!defeated.preparing);
}
