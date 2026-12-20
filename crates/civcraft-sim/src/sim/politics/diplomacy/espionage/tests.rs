use super::*;
use crate::sim::{Terrain, UnitKind};

pub(super) fn espionage_game() -> Simulation {
    super::espionage_test_game()
}

fn set_embassy(game: &mut Simulation, owner: usize, opponent: usize) {
    let direction = usize::from(owner > opponent);
    game.diplomacy
        .relations
        .entry(Simulation::relation_key(owner, opponent))
        .or_default()
        .embassy[direction] = true;
}

#[test]
fn establishing_an_embassy_reports_the_capital_and_investigation_reports_city_assets() {
    let mut game = espionage_game();
    let gold = game.players[HUMAN].gold;

    assert!(game.perform_espionage(
        1,
        EspionageMission::EstablishEmbassy,
        None,
        EspionageRisk::Immediate,
    ));
    assert!(game.has_real_embassy(HUMAN, 1));
    assert!(game.players[HUMAN].gold < gold);
    assert!(
        game.events
            .iter()
            .any(|event| event.contains("Intelligence report"))
    );

    let city = game.cities.iter().find(|city| city.owner == 1).unwrap().id;
    assert!(game.perform_espionage(
        1,
        EspionageMission::InvestigateCity,
        Some(city),
        EspionageRisk::Immediate,
    ));
    assert!(
        game.events
            .iter()
            .any(|event| event.contains("Cost:") && event.contains("Intelligence report"))
    );
}

#[test]
fn a_planted_spy_can_steal_technology_and_discovery_removes_it_and_is_remembered() {
    let mut base = espionage_game();
    set_embassy(&mut base, HUMAN, 1);
    base.players[1].known.push(Tech::ALPHABET);
    base.players[1].known.push(Tech::POTTERY);
    base.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().spy[0] =
        Some(SpyAsset { veteran: false });

    let mut stolen_technology = false;
    for seed in 0..256 {
        let mut game = base.clone();
        game.set_random_seed(seed);
        if game.perform_espionage(
            1,
            EspionageMission::StealTechnology,
            None,
            EspionageRisk::Safely,
        ) && (game.has_tech(HUMAN, Tech::ALPHABET) || game.has_tech(HUMAN, Tech::POTTERY))
        {
            stolen_technology = true;
            break;
        }
    }
    assert!(
        stolen_technology,
        "a safe operation should eventually succeed"
    );

    let mut caught = false;
    for seed in 0..256 {
        let mut game = base.clone();
        game.set_random_seed(seed);
        game.perform_espionage(
            1,
            EspionageMission::StealTechnology,
            None,
            EspionageRisk::Immediate,
        );
        let relation = &game.diplomacy.relations[&(HUMAN, 1)];
        if relation.spy[0].is_none() {
            assert_eq!(game.diplomacy.record(1, HUMAN)[Deed::SpyCaught], 1);
            assert_eq!(game.diplomacy.record(HUMAN, 1)[Deed::SpyCaught], 0);
            caught = true;
            break;
        }
    }
    assert!(caught, "a discovered operation should lose its Spy");
}

#[test]
fn ai_can_establish_embassies_and_plant_spies_through_the_shared_mission_rules() {
    let mut base = espionage_game();
    let mut embassy_seed = None;
    for seed in 0..256 {
        let mut game = base.clone();
        game.set_random_seed(seed);
        game.run_ai_espionage(1);
        if game.has_real_embassy(1, HUMAN) {
            embassy_seed = Some(seed);
            break;
        }
    }
    assert!(
        embassy_seed.is_some(),
        "AI should eventually establish an embassy"
    );

    set_embassy(&mut base, 1, HUMAN);
    let mut planted = false;
    for seed in 0..256 {
        let mut game = base.clone();
        game.set_random_seed(seed);
        game.run_ai_espionage(1);
        if game.diplomacy.relations[&(HUMAN, 1)].spy[1].is_some() {
            planted = true;
            break;
        }
    }
    assert!(planted, "AI should eventually plant a Spy");

    let mut operation_succeeded = false;
    for seed in 0..256 {
        let mut game = base.clone();
        game.players[HUMAN].known.push(Tech::ALPHABET);
        game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().spy[1] =
            Some(SpyAsset { veteran: false });
        game.set_random_seed(seed);
        if game.perform_espionage_for(
            1,
            HUMAN,
            EspionageMission::StealTechnology,
            None,
            EspionageRisk::Safely,
        ) && game.has_tech(1, Tech::ALPHABET)
        {
            operation_succeeded = true;
            break;
        }
    }
    assert!(
        operation_succeeded,
        "AI Spy missions must resolve using the same outcomes"
    );
}

#[test]
fn failed_plant_lockout_decays_once_per_turn_and_embassies_reopen_after_peace() {
    let mut game = espionage_game();
    set_embassy(&mut game, HUMAN, 1);
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.failed_spy_plant_turn[0] = Some(game.turn);
    relation.pact = Pact::War;
    assert!(game.has_real_embassy(HUMAN, 1));
    assert!(game.at_war(HUMAN, 1));

    game.advance_diplomacy();
    assert_eq!(
        game.diplomacy.relations[&(HUMAN, 1)].failed_spy_plant_turn[0],
        Some(game.turn)
    );
    game.turn += 1;
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().pact = Pact::Peace;
    assert!(game.has_embassy(HUMAN, 1));

    let mut expired = false;
    for seed in 0..256 {
        let mut candidate = game.clone();
        candidate.turn =
            candidate.diplomacy.relations[&(HUMAN, 1)].failed_spy_plant_turn[0].unwrap() + 1;
        candidate.set_random_seed(seed);
        candidate.advance_diplomacy();
        if candidate.diplomacy.relations[&(HUMAN, 1)].failed_spy_plant_turn[0].is_none() {
            expired = true;
            break;
        }
    }
    assert!(
        expired,
        "the retry marker should have a one-third chance to clear each turn"
    );
}

#[test]
fn stolen_world_map_provides_the_rivals_last_seen_tile() {
    let mut game = espionage_game();
    set_embassy(&mut game, HUMAN, 1);
    let (x, y) = (28, 32);
    let scout = game.spawn_unit(1, UnitKind::Explorer, x, y);
    game.tile_mut(x, y).terrain = Terrain::Grassland;
    game.refresh_visibility();
    game.units.retain(|unit| unit.id != scout);
    game.tile_mut(x, y).terrain = Terrain::Ocean;
    game.refresh_visibility();
    assert!(!game.tile(x, y).known_by[HUMAN]);
    assert_eq!(
        game.remembered_tile(1, x, y).unwrap().terrain,
        Terrain::Grassland
    );
    let outcome = (1..=256)
        .find_map(|seed| {
            let mut candidate = game.clone();
            candidate.set_random_seed(seed);
            candidate.perform_espionage(
                1,
                EspionageMission::StealWorldMap,
                None,
                EspionageRisk::Safely,
            );
            candidate
                .events
                .iter()
                .any(|msg| msg.contains("stole") && msg.contains("world map"))
                .then_some(candidate)
        })
        .expect("at least one mission succeeded");
    assert!(outcome.tile(x, y).known_by[HUMAN]);
    assert_eq!(
        outcome.viewer_known_tile(x, y).map(|tile| tile.terrain),
        Some(Terrain::Grassland)
    );
}

/// The worked example of the second reading: each part of a price.
#[test]
fn prices_follow_the_target_the_distance_and_our_people_there() {
    use EspionageMission::*;
    let mut game = espionage_game();
    let index = game.cities.iter().position(|city| city.owner == 1).unwrap();
    game.cities[index].size = 8;
    game.cities[index].shields = 30;
    game.players[1].known = vec![Tech::WRITING, Tech::ESPIONAGE];
    let city = game.cities[index].clone();
    let home = game.cities.iter().find(|city| city.owner == HUMAN).unwrap();
    // A city of size 7 to 12 charges its distance twice.
    let far = 2 * i64::from(game.civ3_distance(home.x, home.y, city.x, city.y));
    let cost = |game: &Simulation, city: &City, mission, risk| {
        i64::from(game.espionage_cost(HUMAN, 1, city, mission, risk))
    };
    let now = EspionageRisk::Immediate;
    let tech = 10 * 2 * i64::from(game.map_tech_rate()) / 100;
    let map = i64::from(2 * game.map_wrap.width() + game.map_wrap.height()) / 2;
    for (mission, part) in [
        (EstablishEmbassy, 28),
        (InvestigateCity, 80),
        (StealTechnology, tech),
        (PlantSpy, 60),
        (StealWorldMap, map),
        (StealMilitaryPlans, 0),
        (SabotageProduction, 300),
        (ExposeEnemySpy, 80),
    ] {
        assert_eq!(cost(&game, &city, mission, now), part + far, "{mission:?}");
    }
    let safely = EspionageRisk::Safely;
    assert_eq!(
        cost(&game, &city, StealTechnology, safely),
        2 * (tech + far)
    );
    assert_eq!(cost(&game, &city, PlantSpy, safely), 2 * (60 + far));
    let mut ours = city.clone();
    ours.foreign_citizens = vec![(HUMAN, 4)];
    assert_eq!(cost(&game, &ours, PlantSpy, now), (60 + far) * 13 / 17);
    // Propaganda: 800, half as much again by gold, as much again by culture.
    game.players[HUMAN].gold = 100;
    game.players[1].gold = 300;
    for owner in [HUMAN, 1] {
        game.players[owner].history = 10_000;
    }
    assert_eq!(
        cost(&game, &city, InitiatePropaganda, now),
        800 + 1200 + 800 + far
    );
}

#[test]
fn a_mission_gets_past_by_agent_care_and_experience() {
    use EspionageRisk::*;
    let row =
        |spy, veteran| [Immediate, Carefully, Safely].map(|risk| risk.escape_chance(spy, veteran));
    assert_eq!(row(false, false), [40, 60, 70]);
    assert_eq!(row(true, false), [55, 75, 85]);
    assert_eq!(row(true, true), [65, 85, 95]);
}

/// Military plans never fail quietly, and one success in ten is traced.
#[test]
fn stolen_plans_work_or_are_caught_and_are_sometimes_traced() {
    let mut base = espionage_game();
    set_embassy(&mut base, HUMAN, 1);
    let (mut clean, mut traced, mut caught) = (0, 0, 0);
    for seed in 0..400 {
        let mut game = base.clone();
        game.set_random_seed(seed);
        game.perform_espionage(
            1,
            EspionageMission::StealMilitaryPlans,
            None,
            EspionageRisk::Carefully,
        );
        let stolen = game.diplomacy.relations[&(HUMAN, 1)].military_plans_until[0] > game.turn;
        let known = game.diplomacy.record(1, HUMAN)[Deed::SpyCaught] > 0;
        match (stolen, known) {
            (true, false) => clean += 1,
            (true, true) => traced += 1,
            (false, true) => caught += 1,
            (false, false) => panic!("a quiet failure"),
        }
    }
    assert!(clean > 0 && traced > 0 && caught > 0);
    assert!(traced < clean / 4, "{traced} of {clean}");
}

#[test]
fn the_price_quoted_is_the_price_paid() {
    for mission in [
        EspionageMission::EstablishEmbassy,
        EspionageMission::StealTechnology,
    ] {
        let mut game = espionage_game();
        if mission != EspionageMission::EstablishEmbassy {
            set_embassy(&mut game, HUMAN, 1);
        }
        let quote = game.espionage_quote(1, mission, None, EspionageRisk::Safely);
        let gold = game.players[HUMAN].gold;
        assert!(game.perform_espionage(1, mission, None, EspionageRisk::Safely));
        assert_eq!(gold - game.players[HUMAN].gold, quote);
    }
}

#[test]
fn the_panel_opens_with_writing_and_spy_missions_need_espionage_and_an_agency() {
    let mut game = espionage_game();
    set_embassy(&mut game, HUMAN, 1);
    assert!(game.espionage_available());
    assert!(game.espionage_unlocked(HUMAN));

    // Writing opens the panel; without the advance the spy missions stay shut.
    game.players[HUMAN]
        .known
        .retain(|&tech| tech != Tech::ESPIONAGE);
    assert!(game.espionage_available());
    assert!(!game.espionage_rivals_view().is_empty());
    assert!(!game.espionage_unlocked(HUMAN));
    assert!(!game.perform_espionage(
        1,
        EspionageMission::StealTechnology,
        None,
        EspionageRisk::Immediate,
    ));

    // The advance without the building is not enough either.
    game.players[HUMAN].known.push(Tech::ESPIONAGE);
    for city in game.cities.iter_mut().filter(|city| city.owner == HUMAN) {
        city.buildings
            .retain(|&building| building != Building::INTELLIGENCE_AGENCY);
    }
    assert!(!game.espionage_unlocked(HUMAN));
    assert!(!game.perform_espionage(
        1,
        EspionageMission::StealTechnology,
        None,
        EspionageRisk::Immediate,
    ));

    // Without Writing the panel is closed.
    game.players[HUMAN]
        .known
        .retain(|&tech| tech != Tech::WRITING);
    assert!(!game.espionage_available());
    assert!(game.espionage_rivals_view().is_empty());
}

/// The spy's government reads along its row, the target's down its column, and
/// disorder helps where celebration and each unit hinder.
#[test]
fn propaganda_weighs_culture_governments_mood_and_garrison() {
    let mut game = espionage_game();
    let index = game.cities.iter().position(|city| city.owner == 1).unwrap();
    let (x, y) = (game.cities[index].x, game.cities[index].y);
    game.units.retain(|unit| (unit.x, unit.y) != (x, y));
    game.cities[index].buildings.clear();
    game.players[HUMAN].government = Government::COMMUNISM;
    game.players[1].government = Government::DESPOTISM;
    for owner in [HUMAN, 1] {
        game.players[owner].history = 10_000;
    }
    let chance = |game: &Simulation| game.propaganda_chance(HUMAN, &game.cities[index], false);
    // Equal culture and Communism over Despotism are worth 20 each.
    assert_eq!(chance(&game), 40);
    game.cities[index].anarchy = 1;
    assert_eq!(chance(&game), 50);
    game.cities[index].anarchy = 0;
    (game.cities[index].size, game.cities[index].was_happy) = (12, true);
    assert_eq!(chance(&game), 30);
    game.spawn_unit(1, crate::sim::UnitKind::Warrior, x, y);
    game.spawn_unit(1, crate::sim::UnitKind::Worker, x, y);
    assert_eq!(chance(&game), 25);
}

#[test]
fn espionage_state_and_secrecy_survive_campaign_reload() {
    let mut game = espionage_game();
    let key = Simulation::relation_key(HUMAN, 1);
    let relation = game.diplomacy.relations.get_mut(&key).unwrap();
    relation.embassy = [true, false];
    relation.spy = [Some(SpyAsset { veteran: true }), None];
    relation.failed_spy_plant_turn = [None, Some(game.turn)];
    relation.military_plans_until = [game.turn + 2, 0];

    let path = crate::sim::save::tests::temporary_save("spy-assets");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let saved = &loaded.diplomacy.relations[&key];
    assert_eq!(saved.embassy, [true, false]);
    assert!(saved.spy[0].is_some_and(|spy| spy.veteran));
    assert!(saved.spy[1].is_none());
    assert_eq!(saved.failed_spy_plant_turn, [None, Some(game.turn)]);
    assert_eq!(saved.military_plans_until, [game.turn + 2, 0]);
    for (seat, other) in [(HUMAN, 1), (1, HUMAN)] {
        let view = saved.public_to(seat, other);
        assert_eq!(view.embassy, [seat == HUMAN, false]);
        assert!(view.spy.iter().all(Option::is_none));
        assert_eq!(view.failed_spy_plant_turn, [None; 2]);
        assert_eq!(view.military_plans_until, [0; 2]);
    }
}
