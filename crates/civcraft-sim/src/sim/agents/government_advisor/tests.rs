use super::*;
use crate::rules::game_rules::Difficulty;
use crate::sim::{AgentId, Building, ControlMode, Pact, Tech, Terrain, UnitKind};

const NATION: usize = 1;

/// Four towns under Despotism, and nations 2 and 3 met in peace.
fn nation() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    for index in 0..4 {
        game.create_city(NATION, 6 + 8 * index, 20);
    }
    for other in [2, 3] {
        game.create_city(other, 6 + 8 * other as i32, 40);
        game.set_scenario_diplomacy(NATION, other, Pact::Peace, 0, [0, 0]);
    }
    let player = &mut game.players[NATION];
    player.control = ControlMode::Ai;
    player.civilization_id = None;
    player.government = Government::DESPOTISM;
    player.known.clear();
    game
}

fn war(game: &mut Simulation, enemy: usize, points: i32) {
    game.set_scenario_diplomacy(NATION, enemy, Pact::War, 0, [0, 0]);
    let all = &mut game.diplomacy.weariness.points;
    all.insert((NATION, enemy), points);
}

#[test]
fn the_worked_example_scores_68_and_76_as_the_favorite() {
    let mut game = nation();
    for city in game.cities.iter_mut().filter(|city| city.owner == NATION) {
        city.buildings = vec![Building::TEMPLE, Building::LIBRARY];
    }
    for _ in 0..6 {
        game.spawn_unit(NATION, UnitKind::Warrior, 6, 20);
    }
    war(&mut game, 2, 61);
    let republic = Government::REPUBLIC;
    let units = game.national_unit_gold_upkeep_for_government(NATION, republic);
    assert_eq!(units.total(), 4);
    assert_eq!(game.national_building_upkeep(NATION), 8);
    assert_eq!(game.government_score(NATION, republic), Some(68));
    game.players[NATION].civilization_id = Some("rome".into());
    assert_eq!(game.government_score(NATION, republic), Some(76));
    game.players[NATION].civilization_id = Some("egypt".into());
    assert_eq!(game.government_score(NATION, republic), Some(59));
}

#[test]
fn favorite_and_shunned_lean_the_same_way_on_either_side_of_zero() {
    assert_eq!((lean(68, true), lean(68, false)), (76, 59));
    assert_eq!((lean(-68, true), lean(-68, false)), (-59, -76));
}

#[test]
fn democracy_is_barred_at_an_average_of_ninety() {
    let mut game = nation();
    war(&mut game, 2, 179);
    assert!(
        game.government_score(NATION, Government::DEMOCRACY)
            .is_some()
    );
    war(&mut game, 2, 180);
    assert_eq!(game.government_score(NATION, Government::DEMOCRACY), None);
    assert!(
        game.government_score(NATION, Government::REPUBLIC)
            .is_some()
    );
}

#[test]
fn war_weariness_costs_each_city_by_points_and_level() {
    let mut game = nation();
    let score = |game: &Simulation, government| game.government_score(NATION, government).unwrap();
    let peace = [Government::REPUBLIC, Government::DEMOCRACY].map(|g| score(&game, g));
    for (points, loss) in [(30, 0), (31, 2), (60, 2), (61, 4), (120, 4), (121, 8)] {
        war(&mut game, 2, points);
        assert_eq!(
            score(&game, Government::REPUBLIC),
            peace[0] - 4 * loss,
            "{points}"
        );
        assert_eq!(
            score(&game, Government::DEMOCRACY),
            peace[1] - 8 * loss,
            "{points}"
        );
        assert_eq!(war_weight(points) * 2, loss);
    }
}

#[test]
fn review_odds_follow_peace_war_golden_age_religion_and_weariness() {
    let odds = |golden_age, religious, plans_war, weariness, wars: &[i32]| {
        Review {
            golden_age,
            religious,
            plans_war,
            weariness,
            wars,
        }
        .odds()
    };
    assert_eq!(odds(false, false, false, 0, &[]), 32);
    assert_eq!(odds(true, false, false, 0, &[]), 64);
    assert_eq!(odds(false, true, false, 0, &[]), 16);
    assert_eq!(odds(false, false, true, 0, &[]), 64);
    assert_eq!(odds(false, false, false, 0, &[500]), 128);
    assert_eq!(odds(false, false, false, 0, &[0, 0]), 192);
    for (points, low, high) in [
        (30, 64, 64),
        (31, 64, 32),
        (60, 64, 32),
        (61, 32, 16),
        (120, 32, 16),
        (121, 16, 8),
    ] {
        assert_eq!(odds(false, false, false, 1, &[points]), low, "{points}");
        assert_eq!(odds(false, false, false, 2, &[points]), high, "{points}");
    }
    assert_eq!(odds(false, true, false, 2, &[121, 121]), 1);
}

#[test]
fn the_choice_is_made_again_when_the_anarchy_ends() {
    let mut game = nation();
    game.players[NATION].known.push(Tech::MONARCHY);
    assert_eq!(game.best_government(NATION), Government::MONARCHY);
    game.reconsider_ai_government(NATION);
    let player = &mut game.players[NATION];
    assert_eq!(player.government, Government::ANARCHY);
    assert_eq!(player.revolution_target, None);
    player.known.push(Tech::THE_REPUBLIC);
    let ends = player.revolution_turn.unwrap();
    game.finish_revolutions();
    assert_eq!(game.players[NATION].government, Government::ANARCHY);
    game.turn = ends;
    game.finish_revolutions();
    assert_eq!(game.players[NATION].government, Government::REPUBLIC);
}

#[test]
fn a_revolution_delays_the_next_review_unless_religious() {
    let mut game = nation();
    game.players[NATION].known.push(Tech::MONARCHY);
    let mut religious = game.clone();
    let start = game.turn;
    game.reconsider_ai_government(NATION);
    let anarchy = game.players[NATION].revolution_turn.unwrap() - start;
    let resumes = start + 16 + anarchy + 1;
    let cache = &game.ai.memory.government_cache;
    assert_eq!(cache[&NATION].next_evaluation, resumes);

    religious.players[NATION].civilization_id = Some("india".into());
    religious.reconsider_ai_government(NATION);
    assert_eq!(religious.players[NATION].government, Government::ANARCHY);
    assert!(religious.ai.memory.government_cache.is_empty());

    // Two long wars make a Democracy review every turn, and bar it.
    game.players[NATION].government = Government::DEMOCRACY;
    game.players[NATION].revolution_turn = None;
    war(&mut game, 2, 121);
    war(&mut game, 3, 121);
    assert_eq!(game.government_review_odds(NATION), 1);
    game.turn = resumes - 1;
    game.review_ai_government(NATION);
    assert_eq!(game.players[NATION].government, Government::DEMOCRACY);
    game.turn = resumes;
    game.review_ai_government(NATION);
    assert_eq!(game.players[NATION].government, Government::ANARCHY);
}

#[test]
fn a_sid_computer_takes_its_choice_at_once() {
    let mut game = nation();
    game.game_rules.difficulty = Difficulty::Sid;
    game.players[NATION].known.push(Tech::MONARCHY);
    game.reconsider_ai_government(NATION);
    assert_eq!(game.players[NATION].government, Government::MONARCHY);
    let cache = &game.ai.memory.government_cache;
    assert_eq!(cache[&NATION].next_evaluation, game.turn + 17);
}

#[test]
fn an_advance_that_opens_a_government_is_acted_on_at_once() {
    let learn = |game: &mut Simulation, tech| {
        game.discover(NATION, tech);
        game.players[NATION].government
    };
    let mut game = nation();
    // No government needs Alphabet, even with a better one within reach.
    game.players[NATION].known.push(Tech::THE_REPUBLIC);
    assert_eq!(learn(&mut game, Tech::ALPHABET), Government::DESPOTISM);

    let mut game = nation();
    let mut delayed = game.clone();
    let mut person = game.clone();
    let mut agent = game.clone();
    assert_eq!(learn(&mut game, Tech::MONARCHY), Government::ANARCHY);
    let ends = game.players[NATION].revolution_turn;
    let resumes = game.ai.memory.government_cache[&NATION].next_evaluation;
    game.turn += 1;
    assert_eq!(learn(&mut game, Tech::THE_REPUBLIC), Government::ANARCHY);
    assert_eq!(game.players[NATION].revolution_turn, ends);

    delayed.ai.memory.government_cache = game.ai.memory.government_cache.clone();
    delayed.turn = resumes - 1;
    assert_eq!(learn(&mut delayed, Tech::MONARCHY), Government::DESPOTISM);
    delayed.turn = resumes;
    assert_eq!(learn(&mut delayed, Tech::THE_REPUBLIC), Government::ANARCHY);

    person.players[NATION].control = ControlMode::Human;
    assert_eq!(learn(&mut person, Tech::MONARCHY), Government::DESPOTISM);
    agent.players[NATION].control = ControlMode::Agent(AgentId(1));
    assert_eq!(learn(&mut agent, Tech::MONARCHY), Government::DESPOTISM);
    assert!(agent.ai.memory.government_cache.is_empty());
}

#[test]
fn ordinary_turns_take_a_nation_at_peace_to_the_better_government_once() {
    let mut game = nation();
    // The person needs a city, or the game is lost and the turns stop.
    game.create_city(0, 46, 40);
    let player = &mut game.players[NATION];
    // Religious: it reviews often and its anarchy is short.
    player.civilization_id = Some("india".into());
    player.government = Government::MONARCHY;
    player.known = vec![Tech::MONARCHY, Tech::THE_REPUBLIC];
    assert_eq!(game.best_government(NATION), Government::REPUBLIC);

    let mut governments = vec![Government::MONARCHY];
    let mut turns_as_republic = 0;
    for _ in 0..200 {
        game.simulate_turn();
        assert_eq!(game.game_over(), None);
        let government = game.players[NATION].government;
        if governments.last() != Some(&government) {
            governments.push(government);
        }
        turns_as_republic += i32::from(government == Government::REPUBLIC);
        if turns_as_republic == 20 {
            break;
        }
    }
    assert_eq!(turns_as_republic, 20, "{governments:?}");
    assert_eq!(
        governments,
        [
            Government::MONARCHY,
            Government::ANARCHY,
            Government::REPUBLIC
        ]
    );
}
