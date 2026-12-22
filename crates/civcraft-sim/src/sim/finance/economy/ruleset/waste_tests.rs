//! What each city loses to corruption and waste. The formula's own tests are
//! in `civcraft_rules::rules::native::waste`.

use super::*;
use crate::rules::game_rules::Difficulty;
use crate::sim::Pact;
use crate::sim::{CityId, ControlMode, offset_native_by_map};

const OWNER: usize = 1;

/// Player 1, a person playing Japan at Regent, with its capital and then one
/// city per step along a map diagonal, where each step is one distance.
fn nation(steps: &[i32]) -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.use_output_neutral_civilization(OWNER);
    game.players[OWNER].control = ControlMode::Human;
    game.create_city(OWNER, 10, 24);
    for &step in steps {
        let (x, y) = offset_native_by_map(10, 24, step, 0);
        game.create_city(OWNER, x, y);
    }
    game
}

fn base_optimal(game: &Simulation) -> i32 {
    Civ3WorldSize::closest_to_area(game.tiles.len()).optimal_cities
}

/// The expected inputs for an unlinked Monarchy city with nothing special.
fn monarchy(game: &Simulation, distance: i32, closer_cities: i32) -> CityWaste {
    let base_optimal = base_optimal(game);
    CityWaste {
        class: CorruptionClass::Problematic,
        base_optimal,
        optimal: OptimalCities {
            base: base_optimal,
            class: CorruptionClass::Problematic,
            small_wonders: 0,
            commercial: false,
            computer: false,
            difficulty: Difficulty::Regent,
        }
        .count(),
        reference_distance: (2 * game.map_wrap.width() + game.map_wrap.height()) / 4,
        distance,
        linked: false,
        closer_cities,
        cities: game.cities.len() as i32,
        reducers: 0,
        capital: false,
        small_wonder: false,
        celebrating: false,
    }
}

fn losses(game: &Simulation, city: usize, government: Government) -> CityLosses {
    game.city_losses(&game.cities[city], government)
}

#[test]
fn a_city_is_ranked_and_measured_from_the_capital() {
    let game = nation(&[6, 3, -3, 9]);
    for (city, distance, closer) in [(1, 6, 3), (2, 3, 1), (3, 3, 2), (4, 9, 4)] {
        let expected = monarchy(&game, distance, closer).loss();
        assert_eq!(
            losses(&game, city, Government::MONARCHY),
            CityLosses {
                shields: expected,
                trade: expected,
            },
            "city {city}: the older of two equally distant cities ranks first"
        );
    }
}

/// Due east the original's distance is half again the step count.
#[test]
fn distance_adds_half_the_shorter_diagonal_span() {
    let mut game = nation(&[]);
    game.create_city(OWNER, 18, 24);
    let (a, b) = (&game.cities[0], &game.cities[1]);
    assert_eq!(game.map_distance(a.x, a.y, b.x, b.y), 8);
    assert_eq!(
        losses(&game, 1, Government::MONARCHY).trade,
        monarchy(&game, 12, 1).loss()
    );
}

#[test]
fn roads_harbors_and_airports_link_a_city_to_the_capital() {
    let mut game = nation(&[8]);
    let linked = CityWaste {
        linked: true,
        ..monarchy(&game, 8, 1)
    }
    .loss();
    let unlinked = monarchy(&game, 8, 1).loss();
    assert_ne!(linked, unlinked);
    let trade = |game: &Simulation| losses(game, 1, Government::MONARCHY).trade;
    assert_eq!(trade(&game), unlinked);

    for step in 1..8 {
        let (x, y) = offset_native_by_map(10, 24, step, 0);
        assert_eq!(trade(&game), unlinked, "{step} short");
        game.tile_mut(x, y).road = true;
    }
    assert_eq!(trade(&game), linked, "by road");
    let (x, y) = offset_native_by_map(10, 24, 4, 0);
    game.tile_mut(x, y).owner = Some(0);
    game.set_scenario_diplomacy(OWNER, 0, Pact::Peace, 1, [0; 2]);
    assert_eq!(trade(&game), linked, "a peaceful nation's road");
    game.set_scenario_diplomacy(OWNER, 0, Pact::War, 1, [0; 2]);
    assert_eq!(trade(&game), unlinked, "an enemy holds the road");
    game.tile_mut(x, y).owner = None;
    game.tile_mut(x, y).road = false;

    for city in &mut game.cities {
        city.buildings.push(Building::AIRPORT);
    }
    assert_eq!(trade(&game), linked, "by air");
    for city in &mut game.cities {
        city.buildings.retain(|&b| b != Building::AIRPORT);
        city.buildings.push(Building::HARBOR);
    }
    assert_eq!(trade(&game), unlinked, "no water between the Harbors");
    for step in 1..8 {
        let (x, y) = offset_native_by_map(10, 24, step, 0);
        game.tile_mut(x, y).terrain = Terrain::Coast;
        game.tile_mut(x, y).known_by.set(OWNER, true);
    }
    assert_eq!(trade(&game), linked, "by sea");
}

/// The network is remembered while advisors run, and forgotten when a building
/// changes it.
#[test]
fn an_advisor_pass_sees_a_link_made_during_it() {
    let mut game = nation(&[8]);
    game.begin_ai_advisor_cache();
    let before = losses(&game, 1, Government::MONARCHY);
    for index in 0..2 {
        let id = game.cities[index].id;
        game.finish_building(id, OWNER, Building::AIRPORT, 0);
    }
    let after = losses(&game, 1, Government::MONARCHY);
    game.end_ai_advisor_cache();
    assert_ne!(before, after);
    assert_eq!(after, losses(&game, 1, Government::MONARCHY));
}

#[test]
fn a_forbidden_palace_is_a_nearer_centre_but_not_a_new_capital() {
    let mut game = nation(&[3, 12, 15]);
    game.cities[2].buildings.push(Building::FORBIDDEN_PALACE);
    let optimal = OptimalCities {
        base: base_optimal(&game),
        class: CorruptionClass::Problematic,
        small_wonders: 1,
        commercial: false,
        computer: false,
        difficulty: Difficulty::Regent,
    }
    .count();
    // Three steps from the Forbidden Palace, still ranked from the capital.
    assert_eq!(
        losses(&game, 3, Government::MONARCHY).trade,
        CityWaste {
            optimal,
            ..monarchy(&game, 3, 3)
        }
        .loss()
    );
    let own = losses(&game, 2, Government::MONARCHY).trade;
    assert_eq!(
        own,
        CityWaste {
            optimal,
            small_wonder: true,
            ..monarchy(&game, 0, 2)
        }
        .loss()
    );
    assert!(matches!(own, OutputLoss::Share { cap_tenths: 2, .. }));

    // A Secret Police HQ does the same, under Communism only.
    let without = losses(&game, 1, Government::MONARCHY);
    let communal = losses(&game, 1, Government::COMMUNISM);
    game.cities[3].buildings.push(Building::SECRET_POLICE_HQ);
    assert_eq!(losses(&game, 1, Government::MONARCHY), without);
    assert_ne!(losses(&game, 1, Government::COMMUNISM), communal);
}

/// Computer players use Regent's percentage with a bonus for the game's
/// difficulty; people use the game's own.
#[test]
fn computer_players_have_their_own_optimal_cities() {
    let mut game = nation(&[8]);
    let optimal = |game: &Simulation| match losses(game, 1, Government::DESPOTISM).trade {
        OutputLoss::Share { optimal, .. } => optimal as i32,
        other => panic!("{other:?}"),
    };
    let base = base_optimal(&game);
    for (difficulty, person, computer) in [
        (Difficulty::Chieftain, base, base * 90 / 100),
        (Difficulty::Regent, base * 90 / 100, base * 90 / 100),
        (
            Difficulty::Emperor,
            base * 80 / 100,
            (base + base / 4) * 90 / 100,
        ),
        (
            Difficulty::Sid,
            base * 50 / 100,
            (base + base / 2) * 90 / 100,
        ),
    ] {
        game.game_rules.difficulty = difficulty;
        game.players[OWNER].control = ControlMode::Human;
        assert_eq!(optimal(&game), person, "{difficulty:?}");
        game.players[OWNER].control = ControlMode::Ai;
        assert_eq!(optimal(&game), computer, "{difficulty:?}");
    }
}

#[test]
fn a_nation_without_a_capital_loses_nothing_even_in_anarchy() {
    let mut game = nation(&[8]);
    let all = |loss| CityLosses {
        shields: loss,
        trade: loss,
    };
    for city in 0..2 {
        assert_eq!(
            losses(&game, city, Government::ANARCHY),
            all(OutputLoss::Everything)
        );
    }
    game.cities[0].buildings.clear();
    for government in [Government::DESPOTISM, Government::ANARCHY] {
        assert_eq!(losses(&game, 1, government), all(OutputLoss::Nothing));
    }
}

#[test]
fn celebration_spares_shields_only() {
    let mut game = nation(&[8]);
    let calm = losses(&game, 1, Government::MONARCHY);
    let id = game.cities[1].id;
    game.city_records.set_rapture(id, 1);
    let party = losses(&game, 1, Government::MONARCHY);
    assert_eq!(party.trade, calm.trade);
    assert_eq!(
        party.shields,
        CityWaste {
            celebrating: true,
            ..monarchy(&game, 8, 1)
        }
        .loss()
    );
}

/// A site is judged as the city it would become: last of its distance, and
/// one more city for Communism.
#[test]
fn a_prospective_city_counts_itself() {
    let game = nation(&[8, 20]);
    let (x, y) = offset_native_by_map(10, 24, 0, 8);
    let site = City::new(CityId::VIRTUAL_MAX, OWNER, x, y, String::new(), game.turn);
    let mut founded = game.clone();
    founded.create_city(OWNER, x, y);
    for government in [Government::MONARCHY, Government::COMMUNISM] {
        assert_eq!(
            game.city_losses(&site, government),
            losses(&founded, 3, government)
        );
    }
    assert_eq!(
        game.city_losses(&site, Government::MONARCHY).trade,
        monarchy(&founded, 8, 2).loss()
    );
}

/// Waste comes off the base shields, so the factory multiplies what is left.
/// Corruption comes off the trade before a building can.
#[test]
fn waste_comes_before_the_factory() {
    let mut game = nation(&[16]);
    game.cities[1].size = 6;
    game.cities[1].production = crate::sim::Production::Unit(crate::sim::UnitKind::Warrior);
    game.cities[1].buildings.push(Building::FACTORY);
    let city = &game.cities[1];
    let loss = losses(&game, 1, Government::MONARCHY).shields;
    let mut order_matters = false;
    for gross in 1..40 {
        let expected = (gross - loss.of(gross, 0)) * 150 / 100;
        assert_eq!(
            game.finalize_city_outputs(city, (gross, gross, gross), Government::MONARCHY, None),
            (gross, expected, gross - loss.of(gross, 0))
        );
        let boosted = gross * 150 / 100;
        order_matters |= expected != boosted - loss.of(boosted, 0);
    }
    assert!(order_matters);
}

#[test]
fn warmed_ranks_follow_transfers_and_hypothetical_moves() {
    let mut game = nation(&[6, 3, -3, 9]);
    let government = Government::MONARCHY;
    assert_eq!(
        losses(&game, 1, government).trade,
        monarchy(&game, 6, 3).loss()
    );
    game.cities[2].owner = crate::sim::HUMAN;
    let mut expected = monarchy(&game, 6, 2);
    expected.cities -= 1;
    assert_eq!(losses(&game, 1, government).trade, expected.loss());
    let mut preview = game.cities[1].clone();
    (preview.x, preview.y) = offset_native_by_map(10, 24, 15, 0);
    let mut moved = game.clone();
    moved.cities[1] = preview.clone();
    assert_eq!(
        game.city_losses(&preview, government),
        losses(&moved, 1, government)
    );
    preview.buildings.push(Building::PALACE);
    moved.cities[0].buildings.retain(|&b| b != Building::PALACE);
    moved.cities[1] = preview.clone();
    assert_eq!(
        game.city_losses(&preview, government),
        losses(&moved, 1, government)
    );
    assert_eq!(losses(&game, 1, government).trade, expected.loss());
}
