//! Regression tests for the behavior of the parent module.

use super::*;
use crate::sim::Command;
use crate::sim::HUMAN;

#[test]
fn gated_resource_becomes_visible_after_required_technology_is_discovered() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.players[HUMAN].known.clear();

    assert!(!sim.resource_visible_to(HUMAN, Resource::Oil));

    sim.discover(HUMAN, Tech::REFINING);

    assert!(sim.resource_visible_to(HUMAN, Resource::Oil));
}

#[test]
fn unset_goal_is_distinct_and_clears_on_gift_and_negative_advisor_values() {
    let sim = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(sim.native_unset_research_goal_test(), (true, true, true));
}

#[test]
fn human_gift_clears_goal_without_allowing_unset_as_active_research() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.players[HUMAN].known.clear();
    sim.players[HUMAN].research_goal = Tech::POTTERY;
    sim.players[HUMAN].researching = Tech::BRONZE_WORKING;
    sim.players[HUMAN].research = 9;
    sim.discover(HUMAN, Tech::POTTERY);
    assert_eq!(sim.players[HUMAN].research_goal, Tech::UNSET);
    assert_eq!(sim.players[HUMAN].researching, Tech::BRONZE_WORKING);
    assert_eq!(sim.players[HUMAN].research, 9);
    assert!(!sim.apply(Command::Research(Tech::UNSET)));
    assert_eq!(sim.players[HUMAN].research_goal, Tech::UNSET);
    assert!(sim.apply(Command::Research(Tech::ALPHABET)));
    assert_eq!(sim.players[HUMAN].research_goal, Tech::ALPHABET);
}

#[test]
fn actual_human_science_completion_clears_goal_and_retains_valid_automatic_target() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.players[HUMAN].known.clear();
    sim.players[HUMAN].research_goal = Tech::POTTERY;
    sim.players[HUMAN].researching = Tech::POTTERY;
    sim.players[HUMAN].research = 0;
    let cost = sim.target_cost(HUMAN, Tech::POTTERY);
    sim.resolve_research_turn(HUMAN, cost);
    assert!(sim.has_tech(HUMAN, Tech::POTTERY));
    assert_eq!(sim.players[HUMAN].research_goal, Tech::UNSET);
    assert_ne!(sim.players[HUMAN].researching, Tech::UNSET);
    assert!(sim.tech_available(HUMAN, sim.players[HUMAN].researching));
}

/// Mirrors Freeciv behavior.
#[test]
fn goal_less_research_matches_reference_random_frontier_and_draw_order() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].research_goal = Tech::UNSET;
    game.players[HUMAN].researching = Tech::UNSET;

    let mut expected = game.clone();
    let mut expected_choice = Tech::FUTURE;
    let mut count = 0;
    for tech in Tech::all() {
        if expected.tech_available(HUMAN, tech) {
            count += 1;
            if expected.rand_below(count) == 0 {
                expected_choice = tech;
            }
        }
    }

    let actual = game.choose_research_target(HUMAN);

    assert_eq!(actual, expected_choice);
    assert!(game.tech_available(HUMAN, actual));
    assert_eq!(game.random_snapshot(), expected.random_snapshot());
}

#[test]
fn campaign_starts_with_no_hard_coded_goal_and_a_ruleset_progression_target() {
    let game = Simulation::new(crate::test_support::seeded_map());
    for owner in 0..game.civilization_count {
        assert_eq!(game.players[owner].research_goal, Tech::UNSET);
        assert!(game.tech_available(owner, game.players[owner].researching));
    }
}

#[test]
fn future_research_retains_its_project_but_clears_its_advisor_goal() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.players[1].known = Tech::all().collect();
    sim.players[1].researching = Tech::FUTURE;
    sim.players[1].research_goal = Tech::FUTURE;
    assert_eq!(sim.select_ai_research(1), (Tech::FUTURE, 1, 1));
    assert_eq!(sim.players[1].research_goal, Tech::UNSET);
    sim.discover(1, Tech::FUTURE);
    assert_eq!(sim.players[1].researching, Tech::FUTURE);
    assert_eq!(sim.players[1].research_goal, Tech::UNSET);
    assert_eq!(sim.players[1].future_techs, 1);
}

#[test]
fn native_research_integer_and_float_compound_vectors_match_c() {
    let sim = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(sim.native_research_arithmetic_test(), (true, true, true));
    let paths = vec![
        vec![],
        vec![Tech(1)],
        vec![Tech(1), Tech(2)],
        vec![Tech(1), Tech(3)],
    ];
    assert_eq!(
        Simulation::source_research_scores(&[1.75, -1.5, 7.75, -3.125], &paths),
        (vec![0, 0, 7, -3], vec![-1, 0, 3, -1])
    );
    // Native choice.want is assigned an INTEGER per-city quotient.
    let (values, _) = Simulation::source_research_scores(
        &[-4.75, 2.5, -7.75, 3.125],
        &[
            vec![Tech(0)],
            vec![Tech(1)],
            vec![Tech(0), Tech(1), Tech(2)],
            vec![Tech(1), Tech(3)],
        ],
    );
    assert_eq!(
        values.iter().map(|value| value / 2).collect::<Vec<_>>(),
        vec![-3, 0, -3, 1]
    );
}

#[test]
fn player_research_keeps_the_selected_goal_after_an_advance() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();
    game.players[HUMAN].research_goal = Tech::GUNPOWDER;
    game.players[HUMAN].researching = game.research_target(HUMAN);
    let first = game.players[HUMAN].researching;
    game.discover(HUMAN, first);
    let expected = game.research_target(HUMAN);
    assert_eq!(game.next_ai_research_target(HUMAN), expected);
    assert_eq!(game.players[HUMAN].research_goal, Tech::GUNPOWDER);
}

#[test]
fn switching_respects_investment_and_exempts_discovery_overflow() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_research_switching_test();
}

/// Conquests research switching forfeits accumulated bulbs with no saved carryover.
#[test]
fn ruleset_tech_switch_forfeits_accumulated_bulbs_without_carryover() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();
    game.players[HUMAN].researching = Tech::ALPHABET;
    game.players[HUMAN].research = 40;

    game.choose_research_tech(HUMAN, Tech::POTTERY, 0);
    assert_eq!(game.players[HUMAN].researching, Tech::POTTERY);
    assert_eq!(game.players[HUMAN].researching_saved, None);
    assert_eq!(game.players[HUMAN].research_saved, 0);
    assert_eq!(game.players[HUMAN].research, 0);

    game.players[HUMAN].research = 15;
    game.choose_research_tech(HUMAN, Tech::ALPHABET, 0);
    assert_eq!(game.players[HUMAN].researching, Tech::ALPHABET);
    assert_eq!(game.players[HUMAN].researching_saved, None);
    assert_eq!(game.players[HUMAN].research_saved, 0);
    assert_eq!(game.players[HUMAN].research, 0);
}

#[test]
fn research_income_applies_gross_science_without_saved_project_carryover() {
    // Civ III has no technology upkeep: every city that knows many advances
    // still puts its whole science output into the current project.
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 10);
    game.players[HUMAN].known = Tech::all().collect();
    game.players[HUMAN].researching = Tech::FUTURE;
    game.players[HUMAN].researching_saved = Some(Tech::ALPHABET);
    game.players[HUMAN].research_saved = 40;
    game.players[HUMAN].research = 100;

    game.apply_research_income(HUMAN, 20);

    assert_eq!(game.players[HUMAN].research_saved, 0);
    assert_eq!(game.players[HUMAN].research, 120);
    assert_eq!(game.players[HUMAN].last_science, 20);
    assert_eq!(game.players[HUMAN].researching_saved, None);
}

#[test]
fn switching_keeps_free_discovery_bulbs_out_of_the_penalty() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();
    game.players[HUMAN].researching = Tech::ALPHABET;
    game.players[HUMAN].research = 17;

    game.choose_research_tech(HUMAN, Tech::POTTERY, 12);
    assert_eq!(game.players[HUMAN].researching_saved, None);
    assert_eq!(game.players[HUMAN].research_saved, 0);
    assert_eq!(game.players[HUMAN].research, 12);
}

#[test]
fn conquests_tech_cost_scales_with_map_rate_contacted_civs_and_difficulty() {
    use crate::mapgen::{MapSize, generate_for_map_size};
    use crate::rules::game_rules::{Difficulty, GameRules};

    let mut tiny = Simulation::new(generate_for_map_size(11, MapSize::Tiny));
    tiny.diplomacy.relations.clear();
    for owner in 0..tiny.civilization_count {
        tiny.players[owner].known.clear();
    }
    // Tiny Tech Rate = 160, Pottery cost = 2 => 160 * 2 / 10 = 32.
    assert_eq!(tiny.target_cost(HUMAN, Tech::POTTERY), 32);

    // Standard Tech Rate = 240, Alphabet cost = 5 => 240 * 5 / 10 = 120.
    let mut standard = Simulation::new(generate_for_map_size(11, MapSize::Standard));
    standard.diplomacy.relations.clear();
    for owner in 0..standard.civilization_count {
        standard.players[owner].known.clear();
    }
    assert_eq!(standard.target_cost(HUMAN, Tech::ALPHABET), 120);

    // Uncontacted civs knowing Pottery do not discount it.
    tiny.players[1].known.push(Tech::POTTERY);
    assert_eq!(tiny.target_cost(HUMAN, Tech::POTTERY), 32);

    // Contacting 1 of 4 alive civs knowing Pottery: 32 * (1 - 1 / (4 * 1.75)) = 27.42 -> 27.
    tiny.make_diplomatic_contact(HUMAN, 1);
    assert_eq!(tiny.target_cost(HUMAN, Tech::POTTERY), 27);

    // Difficulty AI cost factor: Sid = 40% for AI, 100% for human.
    let mut sid = Simulation::new_chosen(
        generate_for_map_size(11, MapSize::Tiny),
        &Default::default(),
        GameRules {
            difficulty: Difficulty::Sid,
            ..Default::default()
        },
    );
    sid.diplomacy.relations.clear();
    for owner in 0..sid.civilization_count {
        sid.players[owner].known.clear();
    }
    assert_eq!(sid.target_cost(HUMAN, Tech::ALPHABET), 80);
    assert_eq!(sid.target_cost(1, Tech::ALPHABET), 32);
}

#[test]
fn great_library_grants_advances_known_by_two_contacted_civs_until_education() {
    use crate::sim::Building;

    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.diplomacy.relations.clear();
    for owner in 0..game.civilization_count {
        game.players[owner].known.clear();
    }
    game.create_city(HUMAN, 10, 10);
    let city_id = game.cities[0].id;

    // Only 1 contacted civ knows Pottery; civ 2 knows Pottery & Bronze Working but is uncontacted.
    game.make_diplomatic_contact(HUMAN, 1);
    game.players[1].known.push(Tech::POTTERY);
    game.players[2]
        .known
        .extend([Tech::POTTERY, Tech::BRONZE_WORKING]);
    game.players[3].known.push(Tech::MASONRY);
    game.make_diplomatic_contact(HUMAN, 3);

    // Completing Great Library does NOT grant a cheapest advance; it checks 2+ contacted civs.
    game.finish_building(city_id, HUMAN, Building::GREAT_LIBRARY, 300);
    assert!(!game.has_tech(HUMAN, Tech::POTTERY));
    assert!(!game.has_tech(HUMAN, Tech::BRONZE_WORKING));
    assert!(!game.has_tech(HUMAN, Tech::MASONRY));

    // Once civ 2 is contacted, 2 contacted civs (1 and 2) know Pottery -> granted on turn!
    game.make_diplomatic_contact(HUMAN, 2);
    game.resolve_research_turn(HUMAN, 0);
    assert!(game.has_tech(HUMAN, Tech::POTTERY));
    assert!(!game.has_tech(HUMAN, Tech::BRONZE_WORKING));
    assert!(!game.has_tech(HUMAN, Tech::MASONRY));

    // Education obsoletes Great Library so future 2-civ techs are not granted.
    game.players[HUMAN].known.push(Tech::EDUCATION);
    game.players[1].known.push(Tech::MASONRY);
    game.resolve_research_turn(HUMAN, 0);
    assert!(!game.has_tech(HUMAN, Tech::MASONRY));
}

#[test]
fn later_era_research_waits_for_critical_advances_in_prior_eras() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();

    assert_eq!(Tech::FEUDALISM.era(), crate::rules::TechEra::MiddleAges);
    assert_eq!(game.research_era(HUMAN), crate::rules::TechEra::Ancient);
    assert!(Tech::FEUDALISM.catalog_prerequisites().unwrap().is_empty());
    assert!(!game.tech_available(HUMAN, Tech::FEUDALISM));
    let path = game.research_path(HUMAN, Tech::FEUDALISM);
    assert!(path.contains(&Tech::FEUDALISM));
    assert!(
        Tech::all()
            .filter(
                |tech| tech.era() == crate::rules::TechEra::Ancient && tech.is_required_for_era()
            )
            .all(|tech| path.contains(&tech))
    );

    let modern_path = game.research_path(HUMAN, Tech::COMPUTERS);
    assert!(
        Tech::all()
            .filter(|tech| tech.era() < crate::rules::TechEra::Modern && tech.is_required_for_era())
            .all(|tech| modern_path.contains(&tech))
    );
}

#[test]
fn research_cannot_be_switched_to_a_later_era_technology_early() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();
    game.players[HUMAN].researching = Tech::ALPHABET;
    game.players[HUMAN].research = 37;

    assert!(!game.tech_available(HUMAN, Tech::FEUDALISM));
    game.choose_research_tech(HUMAN, Tech::FEUDALISM, 0);

    assert_eq!(game.players[HUMAN].researching, Tech::ALPHABET);
    assert_eq!(game.players[HUMAN].research, 37);
    assert_eq!(game.players[HUMAN].researching_saved, None);
}

#[test]
fn era_advances_only_after_every_critical_advance_of_each_age_is_known() {
    use crate::rules::TechEra;

    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();

    for (era, next_era) in [
        (TechEra::Ancient, TechEra::MiddleAges),
        (TechEra::MiddleAges, TechEra::Industrial),
        (TechEra::Industrial, TechEra::Modern),
    ] {
        let required: Vec<_> = Tech::all()
            .filter(|tech| tech.era() == era && tech.is_required_for_era())
            .collect();
        assert!(
            !required.is_empty(),
            "expected critical advances for {era:?}"
        );

        for &tech in &required[..required.len() - 1] {
            game.discover(HUMAN, tech);
            assert_eq!(game.research_era(HUMAN), era);
        }
        game.discover(HUMAN, *required.last().unwrap());
        assert!(
            Tech::all()
                .filter(|tech| tech.era() == era && tech.optional_for_era())
                .all(|tech| !game.has_tech(HUMAN, tech))
        );
        assert_eq!(game.research_era(HUMAN), next_era);
    }
}

#[test]
fn research_selection_rejects_a_technology_with_unknown_biq_prerequisites() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].known.clear();
    game.players[1].research = 0;
    game.players[1].researching = Tech::ALPHABET;
    assert!(!game.tech_available(1, Tech::ADVANCED_FLIGHT));

    game.choose_research_tech(1, Tech::ADVANCED_FLIGHT, 0);
    assert_eq!(game.players[1].researching, Tech::ALPHABET);
    assert_eq!(game.players[1].research, 0);
}

#[test]
fn completed_project_follows_goal_without_running_advisor_selection() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].known.clear();
    game.players[1].research_goal = Tech::GUNPOWDER;
    game.players[1].researching = Tech::BRONZE_WORKING;
    game.discover(1, Tech::BRONZE_WORKING);
    assert_eq!(game.players[1].research_goal, Tech::GUNPOWDER);
    assert!(game.tech_available(1, game.players[1].researching));
    assert!(
        game.research_path(1, Tech::GUNPOWDER)
            .contains(&game.players[1].researching)
    );
}

#[test]
fn completed_goal_uses_reservoir_sampling_in_reference_draw_order() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].known.clear();
    game.players[1].research_goal = Tech::BRONZE_WORKING;
    game.players[1].researching = Tech::BRONZE_WORKING;
    let initial_rng = game.random_snapshot();
    game.players[1].known.push(Tech::BRONZE_WORKING);
    let mut sampled = Tech::FUTURE;
    let mut count = 0;
    for tech in Tech::all() {
        if game.tech_available(1, tech) {
            count += 1;
            if game.rand_below(count) == 0 {
                sampled = tech;
            }
        }
    }
    let expected_rng = game.random_snapshot();
    game.restore_random(initial_rng);
    game.players[1].known.clear();
    game.discover(1, Tech::BRONZE_WORKING);
    assert_eq!(game.players[1].researching, sampled);
    assert_eq!(game.random_snapshot(), expected_rng);
    assert_eq!(game.players[1].research_goal, Tech::UNSET);
}

#[test]
fn unrelated_discovery_does_not_exempt_existing_research() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai.memory.free_bulbs.clear();
    game.players[1].researching = Tech::BRONZE_WORKING;
    game.players[1].research = 12;
    game.discover(1, Tech::POTTERY);
    assert!(!game.ai.memory.free_bulbs.contains_key(&1));
    game.discover(1, Tech::BRONZE_WORKING);
    assert_eq!(game.ai.memory.free_bulbs.get(&1), Some(&12));
}

#[test]
fn discovery_overflow_can_complete_the_next_goal_in_the_same_update() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].known = Tech::all()
        .filter(|&tech| tech != Tech::BRONZE_WORKING && tech != Tech::ALPHABET)
        .collect();
    game.players[1].research_goal = Tech::ALPHABET;
    game.players[1].researching = Tech::BRONZE_WORKING;
    game.players[1].research =
        game.target_cost(1, Tech::BRONZE_WORKING) + game.target_cost(1, Tech::ALPHABET) + 7;
    game.resolve_research_turn(1, 0);
    assert!(game.has_tech(1, Tech::BRONZE_WORKING));
    assert!(game.has_tech(1, Tech::ALPHABET));
    assert_eq!(game.players[1].researching, Tech::FUTURE);
    assert_eq!(game.players[1].research, 7);
    assert_eq!(game.ai.memory.free_bulbs[&1], 7);
}

#[test]
fn completed_ai_tree_continues_with_future_technology() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].known = Tech::all().collect();
    game.players[1].researching = Tech::FUTURE;
    assert_eq!(game.next_ai_research_target(1), Tech::FUTURE);
}

#[test]
fn shared_research_paths_follow_gains_and_losses_of_knowledge() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();
    let original = game.shared_research_path(HUMAN, Tech::FEUDALISM);
    assert!(std::sync::Arc::ptr_eq(
        &original,
        &game.shared_research_path(HUMAN, Tech::FEUDALISM)
    ));
    let first = original[0];
    game.players[HUMAN].known.push(first);
    assert!(
        !game
            .shared_research_path(HUMAN, Tech::FEUDALISM)
            .contains(&first)
    );
    game.players[HUMAN].known.clear();
    assert_eq!(game.shared_research_path(HUMAN, Tech::FEUDALISM), original);
}

/// Researching a tech first in the world can earn a Scientific Great Leader;
/// being second, or buying the tech, never does.
#[test]
fn only_the_first_researcher_can_earn_a_scientific_leader() {
    let leaders = |game: &Simulation| {
        game.units
            .iter()
            .filter(|unit| unit.owner == HUMAN && unit.kind == UnitKind::Leader && unit.scientific)
            .count()
    };
    let mut base = Simulation::new(crate::test_support::seeded_map());
    base.units.clear();
    base.cities.clear();
    let research = |seed: u32, rival_knows: bool, forgotten: bool| {
        let mut sim = base.clone();
        sim.units.clear();
        sim.cities.clear();
        sim.create_city(HUMAN, 20, 24);
        sim.set_random_seed(seed);
        // Nobody starts knowing the technology, so the researcher is first.
        for player in &mut sim.players {
            player.known.clear();
        }
        sim.global_advances.retain(|&tech| tech != Tech::POTTERY);
        if rival_knows {
            sim.players[1].known.push(Tech::POTTERY);
        }
        if forgotten {
            // Discovered earlier and since lost: nobody knows it now, but
            // it is not a world first.
            sim.global_advances.push(Tech::POTTERY);
        }
        sim.players[HUMAN].research_goal = Tech::POTTERY;
        sim.players[HUMAN].researching = Tech::POTTERY;
        sim.players[HUMAN].research = 0;
        let cost = sim.target_cost(HUMAN, Tech::POTTERY);
        sim.resolve_research_turn(HUMAN, cost);
        assert!(sim.has_tech(HUMAN, Tech::POTTERY));
        leaders(&sim)
    };
    assert!(
        (0..600).any(|seed| research(seed, false, false) == 1),
        "a first discovery eventually earns a Scientific Leader"
    );
    assert!(
        (0..600).all(|seed| research(seed, true, false) == 0),
        "a tech another civilization already knew never earns one"
    );
    assert!(
        (0..600).all(|seed| research(seed, false, true) == 0),
        "a tech that was discovered before and later forgotten is not a world first"
    );
}

/// Only an actual advance can be a world first: the sentinels never are, even
/// though no nation "knows" them.
#[test]
fn only_real_advances_can_be_world_first_discoveries() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    for player in &mut sim.players {
        player.known.clear();
    }
    sim.global_advances.clear();
    assert!(sim.is_world_first_discovery(Tech::POTTERY));
    assert!(
        !sim.is_world_first_discovery(Tech::UNSET),
        "an unset research project is not a discovery"
    );
    assert!(
        !sim.is_world_first_discovery(Tech::FUTURE),
        "a future technology is never a world first"
    );
    sim.global_advances.push(Tech::POTTERY);
    assert!(
        !sim.is_world_first_discovery(Tech::POTTERY),
        "already discovered"
    );
    sim.global_advances.clear();
    sim.players[1].known.push(Tech::POTTERY);
    assert!(
        !sim.is_world_first_discovery(Tech::POTTERY),
        "someone knows it"
    );
}

#[test]
fn goal_branch_follows_prerequisites_and_the_era_gate() {
    assert!(Simulation::research_goal_branch(Tech::UNSET).is_empty());

    let branch = Simulation::research_goal_branch(Tech::COMPUTERS);
    assert_eq!(branch[0], Tech::COMPUTERS);
    for tech in Tech::COMPUTERS.prerequisites() {
        assert!(branch.contains(tech), "missing prerequisite {tech:?}");
    }
    let gate: Vec<_> = Tech::all()
        .filter(|tech| tech.era() < Tech::COMPUTERS.era() && tech.is_required_for_era())
        .collect();
    assert!(!gate.is_empty(), "fixture must exercise the era gate");
    assert!(gate.iter().all(|tech| branch.contains(tech)));
    let mut indices: Vec<_> = branch.iter().map(|tech| tech.0).collect();
    indices.sort_unstable();
    indices.dedup();
    assert_eq!(indices.len(), branch.len());

    let future = Simulation::research_goal_branch(Tech::FUTURE);
    assert!(future.contains(&Tech::FUTURE));
    assert!(Tech::all().all(|tech| future.contains(&tech)));
}

#[test]
fn goal_branch_of_a_non_advance_is_empty() {
    let retired: Vec<_> = (0..Tech::storage_len())
        .map(Tech)
        .filter(|tech| !tech.is_researchable_advance() && *tech != Tech::FUTURE)
        .collect();
    assert!(!retired.is_empty(), "fixture needs a retired index");
    for tech in retired.into_iter().chain([
        Tech::UNSET,
        Tech(Tech::storage_len() + 1000),
        Tech(usize::MAX),
    ]) {
        assert!(
            Simulation::research_goal_branch(tech).is_empty(),
            "{tech:?} names no advance"
        );
    }
}

/// Mirrors `techtools.c:found_new_tech`, which frees a finished project's
/// overflow for every research owner: choosing the next advance right after a
/// discovery (the Science Advisor's question) costs the human nothing.
#[test]
fn a_human_redirecting_overflow_after_a_discovery_keeps_every_bulb() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    sim.players[HUMAN].known.clear();
    sim.players[HUMAN].research_goal = Tech::UNSET;
    sim.players[HUMAN].researching = Tech::POTTERY;
    sim.players[HUMAN].research = sim.target_cost(HUMAN, Tech::POTTERY) + 5;
    sim.resolve_research_turn(HUMAN, 0);
    assert!(sim.has_tech(HUMAN, Tech::POTTERY));
    let overflow = sim.players[HUMAN].research;
    let other = [Tech::ALPHABET, Tech::BRONZE_WORKING]
        .into_iter()
        .find(|&tech| tech != sim.players[HUMAN].researching)
        .unwrap();
    assert!(sim.apply(Command::Research(other)));
    assert_eq!(sim.players[HUMAN].researching, other);
    assert_eq!(sim.players[HUMAN].research, overflow);
}

#[test]
fn advances_gained_without_research_are_kept_for_the_science_advisor() {
    use crate::sim::GainedAdvance;
    use research_observation::TechnologySource;

    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[HUMAN].known.clear();
    game.discover_with_source(HUMAN, Tech::POTTERY, TechnologySource::Research, None);
    game.discover_with_source(HUMAN, Tech::ALPHABET, TechnologySource::Trade, Some(2));
    game.discover_with_source(HUMAN, Tech::MASONRY, TechnologySource::FreeAdvance, None);
    // Learned twice, told once; a rival's gains are not ours to hear.
    game.discover_with_source(HUMAN, Tech::ALPHABET, TechnologySource::Trade, Some(3));
    game.discover_with_source(1, Tech::CEREMONIAL_BURIAL, TechnologySource::Trade, Some(0));

    assert_eq!(
        game.advances_gained_for_human,
        [
            GainedAdvance {
                tech: Tech::ALPHABET,
                from: vec![2],
            },
            GainedAdvance {
                tech: Tech::MASONRY,
                from: vec![],
            },
        ]
    );
}

#[test]
fn the_great_library_names_two_civilizations_it_learned_from() {
    use crate::sim::Building;

    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.diplomacy.relations.clear();
    for owner in 0..game.civilization_count {
        game.players[owner].known.clear();
    }
    game.create_city(HUMAN, 10, 10);
    let city_id = game.cities[0].id;
    for other in 1..=3 {
        game.make_diplomatic_contact(HUMAN, other);
        game.players[other].known.push(Tech::POTTERY);
    }
    game.finish_building(city_id, HUMAN, Building::GREAT_LIBRARY, 300);
    game.resolve_research_turn(HUMAN, 0);

    let gained = &game.advances_gained_for_human;
    assert_eq!(gained.len(), 1);
    assert_eq!(gained[0].tech, Tech::POTTERY);
    assert_eq!(gained[0].from, [1, 2]);
}

#[test]
fn a_discovery_that_retires_our_wonder_says_so() {
    use crate::sim::Building;

    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 10);
    let city_id = game.cities[0].id;
    game.finish_building(city_id, HUMAN, Building::GREAT_LIBRARY, 300);
    game.players[HUMAN]
        .known
        .retain(|&tech| tech != Tech::EDUCATION);
    let before = game.last_notification_id();

    game.discover(HUMAN, Tech::EDUCATION);

    let texts = game.notification_texts_since(before);
    assert!(
        texts
            .iter()
            .any(|text| text == "The discovery of Education has rendered Great Library obsolete."),
        "{texts:?}"
    );
}

fn philosophy() -> Tech {
    Tech::from_name("Philosophy").expect("Philosophy is in the catalog")
}

/// A research turn that discovers Philosophy first in the world.
fn philosophy_first(owner: usize) -> Simulation {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    for player in &mut sim.players {
        player.known.clear();
    }
    sim.players[owner]
        .known
        .extend([Tech::ALPHABET, Tech::WRITING]);
    sim.players[owner].researching = philosophy();
    sim.players[owner].research_goal = Tech::UNSET;
    sim.players[owner].research = sim.target_cost(owner, philosophy());
    sim.resolve_research_turn(owner, 0);
    sim
}

#[test]
fn the_human_chooses_philosophys_free_advance_among_the_eras_available_advances() {
    let mut sim = philosophy_first(HUMAN);
    assert!(sim.has_tech(HUMAN, philosophy()));
    assert_eq!(sim.players[HUMAN].pending_free_advance, Some(philosophy()));
    let choices = sim.free_advance_choices(HUMAN);
    assert!(choices.len() > 1, "a real choice: {choices:?}");
    assert!(choices.iter().all(|&tech| tech.era() == philosophy().era()));
    assert!(choices.iter().all(|&tech| sim.tech_available(HUMAN, tech)));
    let known_before = sim.players[HUMAN].known.len();

    // An advance outside the choices is refused.
    let outside = Tech::all()
        .find(|tech| tech.is_researchable_advance() && !choices.contains(tech))
        .unwrap();
    assert!(!sim.apply(Command::ChooseFreeAdvance(outside)));
    assert_eq!(sim.players[HUMAN].known.len(), known_before);

    let pick = *choices.last().unwrap();
    assert!(sim.apply(Command::ChooseFreeAdvance(pick)));
    assert!(sim.has_tech(HUMAN, pick));
    assert_eq!(sim.players[HUMAN].pending_free_advance, None);
    assert!(sim.free_advance_choices(HUMAN).is_empty());
    assert!(
        !sim.apply(Command::ChooseFreeAdvance(pick)),
        "nothing pending"
    );
}

#[test]
fn an_unmade_free_advance_choice_is_picked_automatically_next_research_turn() {
    let mut sim = philosophy_first(HUMAN);
    let known = sim.players[HUMAN].known.len();
    sim.resolve_research_turn(HUMAN, 0);
    assert_eq!(sim.players[HUMAN].pending_free_advance, None);
    assert_eq!(sim.players[HUMAN].known.len(), known + 1);
}

#[test]
fn the_ai_takes_philosophys_free_advance_at_once() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    assert!(sim.is_classic(1));
    for player in &mut sim.players {
        player.known.clear();
    }
    sim.players[1].known.extend([Tech::ALPHABET, Tech::WRITING]);
    sim.players[1].researching = philosophy();
    sim.players[1].research = sim.target_cost(1, philosophy());
    sim.resolve_research_turn(1, 0);
    assert_eq!(sim.players[1].pending_free_advance, None);
    assert_eq!(
        sim.players[1].known.len(),
        4,
        "Philosophy plus its free advance"
    );
}

#[test]
fn future_technology_costs_the_civ3_rule_record_times_the_map_rate() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    for player in &mut sim.players {
        player.known = Tech::all()
            .filter(|t| t.is_researchable_advance())
            .collect();
        player.future_techs = 0;
    }
    // Tiny rate 160 x future_tech_cost 400 / 10, with no contact discount.
    let rate = sim.map_tech_rate();
    assert_eq!(rate, 160, "the 36x48 campaign map resolves to Tiny");
    assert_eq!(sim.target_cost(HUMAN, Tech::FUTURE), rate * 400 / 10);
}

fn make_agent(sim: &mut Simulation, owner: usize) {
    sim.players[owner].control = crate::sim::ControlMode::Agent(crate::sim::AgentId(1));
}

#[test]
fn an_agent_free_advance_takes_the_cheapest_choice() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    make_agent(&mut sim, 1);
    for player in &mut sim.players {
        player.known.clear();
    }
    sim.players[1].known.extend([Tech::ALPHABET, Tech::WRITING]);
    sim.players[1].researching = philosophy();
    sim.players[1].research_goal = Tech::UNSET;
    sim.players[1].research = sim.target_cost(1, philosophy());
    let mut probe = sim.clone();
    probe.discover(1, philosophy());
    let cheapest = probe
        .free_advance_choices_in(1, philosophy().era())
        .into_iter()
        .min_by_key(|&tech| probe.target_cost(1, tech))
        .unwrap();

    sim.resolve_research_turn(1, 0);

    assert!(sim.has_tech(1, philosophy()));
    assert!(
        sim.has_tech(1, cheapest),
        "the stub brain's neutral default"
    );
    assert_eq!(sim.players[1].known.len(), 4);
    assert_eq!(sim.players[1].pending_free_advance, None);
}

#[test]
fn an_unmade_agent_free_advance_is_settled_by_its_brain() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    make_agent(&mut sim, 1);
    sim.players[1].known.clear();
    sim.players[1]
        .known
        .extend([Tech::ALPHABET, Tech::WRITING, philosophy()]);
    sim.players[1].pending_free_advance = Some(philosophy());
    let cheapest = sim
        .free_advance_choices(1)
        .into_iter()
        .min_by_key(|&tech| sim.target_cost(1, tech))
        .unwrap();

    sim.resolve_research_turn(1, 0);

    assert!(sim.has_tech(1, cheapest));
    assert_eq!(sim.players[1].pending_free_advance, None);
}

#[test]
fn an_agent_research_finishing_takes_the_cheapest_tech() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    make_agent(&mut sim, 1);
    sim.players[1].research_goal = Tech::UNSET;
    let current = sim.players[1].researching;
    assert!(sim.tech_available(1, current));
    // Another nation knows it already, so no world-first roll happens.
    sim.players[2].known.push(current);
    sim.players[1].research = sim.target_cost(1, current);
    let random = sim.random_snapshot();

    sim.resolve_research_turn(1, 0);

    assert!(sim.has_tech(1, current));
    let cheapest = Tech::all()
        .filter(|&tech| tech.is_researchable_advance() && sim.tech_available(1, tech))
        .min_by_key(|&tech| sim.target_cost(1, tech))
        .unwrap();
    assert_eq!(sim.players[1].researching, cheapest);
    assert_eq!(
        sim.random_snapshot(),
        random,
        "the agent's choice draws no dice"
    );
}

/// Seat 1 as an agent knowing only Alphabet and Writing, researching
/// Alphabet's neighbour with the bulbs to finish it, under `goal`.
fn agent_researching_towards(goal: Tech) -> (Simulation, Tech) {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    make_agent(&mut sim, 1);
    for player in &mut sim.players {
        player.known.clear();
    }
    sim.players[1].known.extend([Tech::ALPHABET, Tech::WRITING]);
    sim.players[1].research_goal = goal;
    let first = sim
        .shared_research_path(1, goal)
        .first()
        .copied()
        .unwrap_or_else(|| {
            Tech::all()
                .find(|&tech| tech.is_researchable_advance() && sim.tech_available(1, tech))
                .unwrap()
        });
    sim.players[1].researching = first;
    sim.players[1].research = sim.target_cost(1, first);
    // Another nation knows it already, so no world-first roll happens.
    sim.players[2].known.push(first);
    (sim, first)
}

fn cheapest_for_seat_1(sim: &Simulation) -> Tech {
    Tech::all()
        .filter(|&tech| tech.is_researchable_advance() && sim.tech_available(1, tech))
        .min_by_key(|&tech| sim.target_cost(1, tech))
        .unwrap()
}

#[test]
fn an_agent_keeps_to_its_research_goal_after_a_discovery() {
    // A multi-step goal whose next step, once the first is found, is not the
    // stub brain's cheapest pick, so the two cannot be confused.
    let goal = Tech::all()
        .filter(|tech| tech.is_researchable_advance())
        .find(|&goal| {
            let (mut probe, first) = agent_researching_towards(goal);
            let path = probe.shared_research_path(1, goal);
            if path.len() < 3 || path[0] != first {
                return false;
            }
            probe.discover(1, first);
            probe.shared_research_path(1, goal).first().copied()
                != Some(cheapest_for_seat_1(&probe))
        })
        .expect("some goal leads away from the cheapest advance");
    let (mut sim, first) = agent_researching_towards(goal);
    let path = sim.shared_research_path(1, goal);
    let random = sim.random_snapshot();

    sim.resolve_research_turn(1, 0);

    assert!(sim.has_tech(1, first));
    let next = sim.players[1].researching;
    assert_eq!(Some(&next), sim.shared_research_path(1, goal).first());
    assert!(path.contains(&next), "{next:?} is on the way to {goal:?}");
    assert_eq!(sim.players[1].research_goal, goal);
    assert_eq!(
        sim.random_snapshot(),
        random,
        "following the goal draws no dice"
    );
}

#[test]
fn an_agent_without_a_goal_or_past_it_asks_its_brain() {
    // A seat that never set a goal holds `Tech::UNSET`.
    let fresh = Simulation::new(crate::test_support::seeded_map());
    assert_eq!(fresh.players[1].research_goal, Tech::UNSET);
    let (mut sim, _) = agent_researching_towards(Tech::UNSET);
    sim.resolve_research_turn(1, 0);
    assert_eq!(sim.players[1].researching, cheapest_for_seat_1(&sim));

    // A one-step goal is reached by the discovery and cleared.
    let mut probe = Simulation::new(crate::test_support::seeded_map());
    for player in &mut probe.players {
        player.known.clear();
    }
    probe.players[1]
        .known
        .extend([Tech::ALPHABET, Tech::WRITING]);
    let near = Tech::all()
        .find(|&tech| tech.is_researchable_advance() && probe.tech_available(1, tech))
        .unwrap();
    let (mut sim, first) = agent_researching_towards(near);
    assert_eq!(first, near);
    sim.resolve_research_turn(1, 0);
    assert_eq!(sim.players[1].research_goal, Tech::UNSET);
    assert_eq!(sim.players[1].researching, cheapest_for_seat_1(&sim));
}

#[test]
fn an_agent_free_advance_with_nothing_to_choose_is_dropped() {
    let mut sim = Simulation::new(crate::test_support::seeded_map());
    make_agent(&mut sim, 1);
    sim.players[1].known = Tech::all()
        .filter(|tech| tech.is_researchable_advance())
        .collect();
    sim.players[1].pending_free_advance = Some(philosophy());
    assert!(sim.free_advance_choices(1).is_empty());

    sim.resolve_research_turn(1, 0);

    assert_eq!(sim.players[1].pending_free_advance, None);
}
