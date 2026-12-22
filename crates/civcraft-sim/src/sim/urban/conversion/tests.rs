use super::*;
use crate::sim::{Command, Government, HUMAN, Pact, Terrain, UnitKind};

/// The worked examples: 1,000 national culture against 2,000, and capitals 12
/// and 6 tiles away.
fn example(citizens: i32, resisters: i32, garrison: i32) -> Pull {
    Pull {
        citizens,
        resisters,
        tiles: 6,
        garrison,
        our_culture: 1_000,
        their_culture: 2_000,
        capitals: Some((6, 12)),
        ..Pull::default()
    }
}

#[test]
fn the_worked_examples_come_out() {
    let leading = |pull: Pull| Pull {
        leads_city: true,
        ..pull
    };
    assert_eq!(example(5, 0, 4).chance(), (13, 1_000));
    assert_eq!(leading(example(5, 0, 4)).chance(), (31, 1_000));
    assert_eq!(leading(example(5, 4, 4)).chance(), (35, 1_000));
    assert_eq!(example(5, 4, 4).chance(), (15, 1_000));
    let capital_lost = Pull {
        lost_capital: true,
        ..leading(example(5, 4, 4))
    };
    assert_eq!(capital_lost.chance(), (48, 1_000));
    // A size 1 city of the owner's citizen, and of the rival's.
    assert_eq!(example(0, 0, 4).chance(), (3, 1_000));
    assert_eq!(example(1, 0, 4).chance(), (5, 1_000));
    // The units that make it impossible.
    for (pull, units) in [
        (example(5, 0, 0), 17),
        (leading(example(5, 0, 0)), 35),
        (leading(example(5, 4, 0)), 39),
        (example(0, 0, 0), 7),
    ] {
        assert!(
            Pull {
                garrison: units - 1,
                ..pull
            }
            .chance()
            .0 > 0
        );
        let enough = Pull {
            garrison: units,
            ..pull
        };
        assert_eq!(enough.chance().0, 0);
    }
    let most = Pull {
        tiles: 20,
        disorder: true,
        leads_city: true,
        their_culture: 10_000,
        capitals: Some((3, 30)),
        ..Pull::default()
    };
    assert_eq!(most.chance(), (160, 500));
    let most_after_a_capital = Pull {
        lost_capital: true,
        ..most
    };
    assert_eq!(most_after_a_capital.chance(), (223, 500));
}

/// Every combination of `GRID`, folded into one number. The audit's own script
/// (`audit5/culture-a/flip.py`) folds the same grid to the same value.
#[test]
fn the_chance_matches_the_audit_script_over_a_grid() {
    let mut hash: u64 = 0;
    let mut count = 0;
    for drawn in [(0, 0), (1, 0), (3, 2), (5, 4), (12, 0)] {
        for tiles in [0, 2, 3, 6, 11, 20] {
            for flags in 0..16 {
                for culture in [
                    (0, 0),
                    (1_000, 2_000),
                    (999, 4_000),
                    (999, 4_001),
                    (5_000, 700),
                    (10_000, 9_999),
                ] {
                    for garrison in [0, 1, 4, 20] {
                        for capitals in [
                            None,
                            Some((6, 12)),
                            Some((7, 3)),
                            Some((1, 40)),
                            Some((90, 11)),
                        ] {
                            let on = |bit: i32| flags & bit != 0;
                            let (pull, range) = Pull {
                                citizens: drawn.0,
                                resisters: drawn.1,
                                tiles,
                                disorder: on(1),
                                leads_city: on(2),
                                celebrating: on(4),
                                lost_capital: on(8),
                                our_culture: culture.0,
                                their_culture: culture.1,
                                garrison,
                                capitals,
                            }
                            .chance();
                            let range = if pull == 0 { 0 } else { range };
                            hash = hash
                                .wrapping_mul(1_000_003)
                                .wrapping_add(pull as u64 * 10_000 + range as u64);
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!((count, hash), (57_600, 16_198_595_096_926_746_504));
}

/// Our city between nation 1's capital and our own, with five of nation 1's
/// citizens, all on grassland and at peace.
fn border_city() -> Simulation {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    game.units.clear();
    game.cities.clear();
    game.create_city(HUMAN, 30, 24);
    game.create_city(1, 10, 24);
    game.create_city(HUMAN, 16, 24);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    let city = &mut game.cities[2];
    city.size = 8;
    city.foreign_citizens = vec![(1, 5)];
    city.history = 300;
    city.conversion_immunity = 0;
    game.players[1].history = 50_000;
    game
}

/// Rolls until the city moves or an offer waits.
fn until_settled(game: &mut Simulation) {
    let id = game.cities[2].id;
    for _ in 0..5_000 {
        let index = game.city_index_by_id(id).unwrap();
        if game.city_converts(index) || !game.conversions.offers.is_empty() {
            return;
        }
    }
    panic!("the city never converted");
}

#[test]
fn a_city_goes_over_with_its_people_and_without_its_garrison() {
    let mut game = border_city();
    let city = &mut game.cities[2];
    city.buildings = vec![Building::PYRAMIDS, Building::LIBRARY, Building::CITY_WALLS];
    (city.shields, city.food, city.anarchy) = (40, 12, 1);
    city.former_culture = vec![(1, 120)];
    game.players[1].history += 120;
    game.players[1].gold = 10;
    game.players[HUMAN].gold = 500;
    let id = city_id(&game);
    let inside = game.spawn_unit(HUMAN, UnitKind::Warrior, 16, 24);
    let outside = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
    for unit in &mut game.units {
        unit.home_city = Some(id);
    }
    until_settled(&mut game);

    let city = game.city_by_id(id).unwrap();
    assert_eq!((city.owner, city.size), (1, 8));
    assert_eq!((city.shields, city.food, city.anarchy), (0, 0, 0));
    assert_eq!(city.buildings, [Building::CITY_WALLS, Building::PYRAMIDS]);
    assert_eq!((city.history, city.culture_of(HUMAN)), (120, 300));
    assert_eq!(city.foreign_citizens, [(HUMAN, 3)]);
    assert_eq!((city.resisting(), city.conversion_immunity), (0, 10));
    assert_eq!((game.players[1].gold, game.players[HUMAN].gold), (10, 500));
    assert!(game.unit_by_id(inside).is_none());
    let outside = game.unit_by_id(outside).unwrap();
    assert_eq!((outside.owner, outside.home_city), (HUMAN, None));
    let defenders: Vec<_> = game
        .units
        .iter()
        .filter(|unit| (unit.x, unit.y) == (16, 24))
        .collect();
    assert_eq!(defenders.len(), 1);
    assert_eq!(defenders[0].owner, 1);
    assert!(defenders[0].kind.stats().defense > 0);
    assert!(
        game.script_tags_since(0)
            .contains(&"THEY_CONVERT_CITY_WITH_WONDER")
    );
}

fn city_id(game: &Simulation) -> CityId {
    game.cities[2].id
}

#[test]
fn capitals_immune_cities_and_the_option_off_never_convert() {
    let never = |game: &Simulation| {
        let mut game = game.clone();
        (0..3_000).all(|_| !game.city_converts(2))
    };
    let game = border_city();
    assert!(!never(&game));
    let mut capital = game.clone();
    capital.cities[2].buildings.push(Building::PALACE);
    assert!(never(&capital));
    let mut off = game.clone();
    off.game_rules.cultural_conversions = false;
    assert!(never(&off));
    let mut immune = game.clone();
    immune.cities[2].conversion_immunity = 10;
    for left in (0..10).rev() {
        assert!(!immune.city_converts(2));
        assert_eq!(immune.cities[2].conversion_immunity, left);
    }
    let mut held = game;
    for _ in 0..80 {
        held.spawn_unit(HUMAN, UnitKind::Warrior, 16, 24);
    }
    assert!(never(&held), "a garrison can make it impossible");
}

#[test]
fn immunity_spreads_to_other_nations_cities_nearby() {
    let mut game = border_city();
    for city in &mut game.cities {
        city.conversion_immunity = 0;
    }
    game.create_city(1, 18, 24);
    let immunity: Vec<_> = game
        .cities
        .iter()
        .map(|city| city.conversion_immunity)
        .collect();
    // Our city two tiles away, but neither our distant capital nor the
    // founder's own.
    assert_eq!(immunity, [0, 0, 10, 10]);
    game.settle_allegiance(3, CONQUEST_IMMUNITY);
    assert_eq!(game.cities[2].conversion_immunity, 10, "never lowered");
}

#[test]
fn a_computer_player_takes_a_city_it_has_a_use_for() {
    let mut game = border_city();
    game.cities[2].foreign_citizens.clear();
    game.cities[2].buildings.clear();
    let takes = |game: &Simulation| game.takes_converted_city(&game.cities[2], 1);
    assert!(takes(&game), "it has few cities");
    for x in 0..36 {
        for y in [2, 8, 40, 44] {
            let mut city = game.cities[1].clone();
            (city.id, city.x, city.y) = (CityId::new(1_000 + (x * 48 + y) as u32), x, y);
            city.buildings.clear();
            game.cities.push(city);
        }
    }
    assert!(!takes(&game), "it has more than enough");
    let mut war = game.clone();
    war.sign_pact(HUMAN, 1, Pact::War);
    assert!(takes(&war));
    let mut kin = game.clone();
    kin.cities[2].foreign_citizens = vec![(1, 1)];
    assert!(takes(&kin));
    game.cities[2].buildings = vec![Building::PYRAMIDS];
    assert!(takes(&game));
}

/// Nation 1's city, which wants to join the person at the screen.
fn offered() -> Simulation {
    let mut game = border_city();
    game.cities[0].owner = 1;
    game.cities[2].owner = 1;
    game.cities[1].owner = HUMAN;
    game.cities[2].foreign_citizens = vec![(HUMAN, 5)];
    game.players[1].history = 0;
    game.players[HUMAN].history = 50_000;
    until_settled(&mut game);
    game
}

#[test]
fn the_person_at_the_screen_is_asked_first() {
    let mut game = offered();
    let id = city_id(&game);
    assert_eq!(game.cities[2].owner, 1, "it waits for the answer");
    let offer = ConversionOffer {
        city_id: id,
        from: 1,
        to: HUMAN,
    };
    assert_eq!(game.conversion_offer(), Some(offer));

    let mut refused = game.clone();
    assert!(refused.apply(Command::AnswerConversion(false)));
    assert_eq!(refused.cities[2].owner, 1);
    let declined = |holder, other| {
        let record = refused.diplomacy.record(holder, other);
        record[crate::sim::diplomacy::record::Deed::DeclinedCity]
    };
    assert_eq!((declined(1, HUMAN), declined(HUMAN, 1)), (1, 0));
    assert_eq!(refused.conversion_offer(), None);
    assert_eq!(refused.cities[2].conversion_immunity, 0);
    assert!(!refused.apply(Command::AnswerConversion(true)));

    assert!(game.apply(Command::AnswerConversion(true)));
    assert_eq!(game.city_by_id(id).unwrap().owner, HUMAN);
    assert_eq!(game.conversion_offer(), None);
}

#[test]
fn an_offer_lapses_when_the_city_changes_hands() {
    let mut game = offered();
    game.transfer_traded_city(2, 2);
    assert_eq!(game.conversion_offer(), None);
    game.transfer_traded_city(2, 1);
    assert_eq!(game.conversion_offer(), None);
}

#[test]
fn fascist_transfers_resettle_once_for_trade_propaganda_and_conversion() {
    use crate::sim::lifecycle::TransferReason;
    for (size, left) in [(1, 1), (6, 5), (7, 5), (12, 10), (13, 10)] {
        for reason in [
            TransferReason::Trade,
            TransferReason::Propaganda,
            TransferReason::Conversion,
        ] {
            let mut game = border_city();
            game.players[1].government = Government::FASCISM;
            game.cities[2].size = size;
            game.cities[2].foreign_citizens = vec![(1, size)];
            match reason {
                TransferReason::Trade => game.transfer_traded_city(2, 1),
                TransferReason::Conversion => game.convert_city(2, 1),
                _ => game.transfer_city_because(2, 1, reason),
            }
            assert_eq!(game.cities[2].owner, 1);
            assert_eq!(game.cities[2].size, left, "{reason:?} from {size}");
        }
    }
}

#[test]
fn only_the_receiving_government_can_force_resettlement() {
    let mut game = border_city();
    game.players[HUMAN].government = Government::FASCISM;
    game.players[1].government = Government::REPUBLIC;
    game.cities[2].size = 13;
    game.transfer_traded_city(2, 1);
    assert_eq!(game.cities[2].size, 13);
}

#[test]
fn a_captured_capital_weakens_its_nation_until_its_cities_had_their_turn() {
    let mut game = border_city();
    game.sign_pact(HUMAN, 1, Pact::War);
    game.cities[0].size = 5;
    let invader = game.spawn_unit(1, UnitKind::Warrior, 30, 24);
    game.capture_city_if_needed(invader, 30, 24);
    assert!(game.conversions.lost_capitals.contains_key(&HUMAN));
    let drawn = game.conversion_pressure(&game.cities[2])[1];
    let weakened = game.conversion_chance(&game.cities[2], 1, drawn).0;
    game.conversions.cities_had_their_turn(HUMAN);
    let recovered = game.conversion_chance(&game.cities[2], 1, drawn).0;
    assert_eq!(weakened, (7 * recovered - 1) / 5);
}

#[test]
fn offers_immunity_former_culture_and_citizens_survive_a_save() {
    let mut game = offered();
    game.game_rules.cultural_conversions = false;
    game.cities[2].former_culture = vec![(HUMAN, 7)];
    game.cities[0].conversion_immunity = 4;
    game.conversions.capital_lost(1, game.cities[0].id);
    for city in &mut game.cities {
        city.record_citizen_ages(city.size, game.turn);
    }
    game.reconcile_city_workers();
    let path = std::env::temp_dir().join(format!("civcraft-convert-{}", std::process::id()));
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(!loaded.game_rules.cultural_conversions);
    assert_eq!(loaded.conversions, game.conversions);
    for (loaded, city) in loaded.cities.iter().zip(&game.cities) {
        assert_eq!(loaded.former_culture, city.former_culture);
        assert_eq!(loaded.conversion_immunity, city.conversion_immunity);
        assert_eq!(loaded.citizen_ages, city.citizen_ages);
    }
}

#[test]
fn fascist_conquest_adds_resettlement_after_the_capture_loss() {
    let mut game = border_city();
    game.sign_pact(HUMAN, 1, Pact::War);
    game.players[1].government = Government::FASCISM;
    game.cities[0].size = 8;
    let invader = game.spawn_unit(1, UnitKind::Warrior, 30, 24);
    game.capture_city_if_needed(invader, 30, 24);
    assert_eq!(game.cities[0].owner, 1);
    assert_eq!(game.cities[0].size, 5);
}

#[test]
fn local_pressure_preserves_first_cohorts_and_counts_only_surviving_resisters() {
    let mut game = border_city();
    game.cities[2].foreign_citizens = vec![(1, 3), (1, 7)];
    game.cities[2].resisters = vec![(1, 5), (1, 1)];
    let city = &game.cities[2];
    let drawn = game.conversion_pressure(city)[1];
    assert_eq!((drawn.citizens, drawn.resisters), (3, 3));
    let tiles = game
        .map_city_radius(city)
        .filter(|&(_, _, x, y)| (x, y) != (city.x, city.y) && game.tile(x, y).owner == Some(1))
        .count();
    assert_eq!(drawn.tiles, tiles as i32);
}

#[test]
fn conversion_reuses_city_history_but_reads_national_history_live() {
    let mut game = border_city();
    let city = &game.cities[2];
    let drawn = game.conversion_pressure(city)[1];
    let initial = game.conversion_chance(city, 1, drawn);
    assert!(initial.0 > 0);
    game.players[1].history = 0;
    assert_eq!(game.conversion_chance(city, 1, drawn).0, 0);
    game.cities[1].history = 50_000;
    assert_eq!(game.conversion_chance(&game.cities[2], 1, drawn), initial);
}
