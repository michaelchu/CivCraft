//! ECO-48 and ECO-51: how happy and content faces combine.

use super::*;
use crate::rules::game_rules::Difficulty;
use crate::sim::{HUMAN, Pact, UnitKind};

/// Happy, content and unhappy citizens among `size` laborers, two of them
/// born content.
fn faces(size: i32, content_faces: i32, happy_faces: i32) -> (i32, i32, i32) {
    let profile = CityMoodProfile {
        size,
        resisting: 0,
        base_content: 2,
        happy_cost: 1,
        celebrate_size_limit: 6,
        content_faces,
        happy_faces,
        anger: 0,
    };
    let (happy, unhappy) = profile.feelings(0, 0);
    (happy, size - happy - unhappy, unhappy)
}

#[test]
fn luxuries_and_weariness_cancel_before_content_faces_do() {
    for ((luxuries, weariness), expected) in [
        ((0, 8), (0, 0, 8)),
        ((5, 8), (0, 3, 5)),
        ((8, 8), (0, 6, 2)),
        ((5, 0), (5, 1, 2)),
    ] {
        assert_eq!(faces(8, 4, luxuries - weariness), expected);
    }
    // Content faces cancel weariness no luxury met.
    assert_eq!(faces(8, 8, -4), (0, 6, 2));
}

#[test]
fn happy_faces_lift_the_content_then_the_unhappy_for_two_each() {
    assert_eq!(faces(6, 0, 2), (2, 0, 4));
    assert_eq!(faces(6, 0, 3), (2, 1, 3));
    assert_eq!(faces(6, 0, 4), (3, 0, 3));
    assert_eq!(faces(6, 0, 10), (6, 0, 0));
    assert_eq!(faces(6, 0, 99), (6, 0, 0));
    assert_eq!(faces(6, 9, 1), (1, 5, 0));
}

/// The worked example of docs/civ3-rules-audit/economy.md, "Happiness order":
/// a Regent city of 12 with a Temple and a Cathedral, luxuries worth four
/// faces, two luxury commerce and one drafted citizen.
fn example_city() -> Simulation {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.game_rules.difficulty = Difficulty::Regent;
    game.players[HUMAN].government = Government::REPUBLIC;
    game.create_city(HUMAN, 20, 24);
    game.create_city(1, 40, 24);
    let city = &mut game.cities[0];
    city.size = 12;
    city.specialists = [0; 3];
    city.buildings = vec![Building::TEMPLE, Building::CATHEDRAL];
    city.draft_turns = 20;
    game
}

const LUXURY: i32 = 4 + 2;

fn feelings(game: &Simulation) -> (i32, i32) {
    let (happy, unhappy, _) = game.city_feelings(&game.cities[0], LUXURY);
    (happy, unhappy)
}

#[test]
fn the_worked_example_in_peace_with_police_and_at_war() {
    let mut game = example_city();
    game.set_scenario_diplomacy(HUMAN, 1, Pact::Peace, 0, [0, 0]);
    assert_eq!(feelings(&game), (5, 6));
    assert!(game.city_in_disorder(&game.cities[0], LUXURY));

    let mut policed = game.clone();
    policed.players[HUMAN].government = Government::MONARCHY;
    for _ in 0..3 {
        policed.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
    }
    assert_eq!(feelings(&policed), (5, 3));

    game.set_scenario_diplomacy(HUMAN, 1, Pact::War, 0, [0, 0]);
    game.diplomacy.weariness.points.insert((HUMAN, 1), 70);
    assert_eq!(feelings(&game), (0, 7));
}

/// ECO-51: luxuries make up for forced labor and the draft.
#[test]
fn luxuries_cancel_the_anger_over_rushing_and_the_draft() {
    let mut game = example_city();
    let city = &mut game.cities[0];
    city.draft_turns = 0;
    let calm = game.city_feelings(&game.cities[0], 0);
    game.cities[0].whip_turns = 41;
    game.cities[0].draft_turns = 1;
    assert_eq!(game.city_feelings(&game.cities[0], 4), calm);
}

/// One unhappy face for each citizen whose own nation we are fighting.
#[test]
fn enemy_citizens_cost_a_happy_face_each() {
    let mut game = example_city();
    game.cities[0].foreign_citizens = vec![(1, 3)];
    game.set_scenario_diplomacy(HUMAN, 1, Pact::Peace, 0, [0, 0]);
    assert_eq!(feelings(&game), (5, 6));
    game.set_scenario_diplomacy(HUMAN, 1, Pact::War, 0, [0, 0]);
    assert_eq!(feelings(&game), (2, 6));
}
