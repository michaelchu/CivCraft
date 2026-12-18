//! Regression tests for the behavior of the parent module.

use super::record::Deed;
use super::*;
use crate::sim::{Building, Command, Government, Terrain, UnitKind, offset_native_by_map};

mod helpers;

#[test]
fn peace_does_not_rewrite_citizen_nationalities() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.cities.clear();
    game.create_city(HUMAN, 10, 24);
    game.cities[0].size = 3;
    game.cities[0].foreign_citizens = vec![(1, 2), (2, 1)];
    game.create_city(1, 20, 24);
    game.cities[1].size = 2;
    game.cities[1].foreign_citizens = vec![(HUMAN, 1), (2, 1)];
    game.create_city(3, 30, 24);
    game.cities[2].foreign_citizens = vec![(1, 1)];

    game.sign_pact(HUMAN, 1, Pact::War);
    assert_eq!(game.cities[0].foreign_citizens, [(1, 2), (2, 1)]);
    game.sign_pact(HUMAN, 1, Pact::Peace);

    assert_eq!(game.cities[0].foreign_citizens, [(1, 2), (2, 1)]);
    assert_eq!(game.cities[1].foreign_citizens, [(HUMAN, 1), (2, 1)]);
    assert_eq!(game.cities[2].foreign_citizens, [(1, 1)]);
}

#[test]
fn advisor_danger_follows_bilateral_relations_and_ignores_defunct_alliances() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    // Germany does not take to others for living in Despotism as it does.
    game.players[1].civilization_id = Some("germany".into());
    game.create_city(1, 10, 24);
    game.spawn_unit(HUMAN, UnitKind::Settler, 2, 2);
    let nearby = offset_native_by_map(10, 24, 1, 0);
    let threat = game.spawn_unit(HUMAN, UnitKind::Warrior, nearby.0, nearby.1);
    let assessed = |sim: &Simulation| {
        sim.city_threat_arrivals(&sim.cities[0])
            .any(|(unit, _, _)| unit.id == threat)
    };
    game.sign_pact(1, HUMAN, Pact::Peace);
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().pact = Pact::Peace;
    game.set_scenario_attitude(1, HUMAN, 4);
    assert!(game.advisor_player_dangerous(1, HUMAN));
    assert!(assessed(&game));
    game.set_scenario_attitude(1, HUMAN, -8);
    assert!(!game.advisor_player_dangerous(1, HUMAN));
    assert!(!assessed(&game));
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().pact = Pact::War;
    assert!(game.advisor_player_dangerous(1, HUMAN));
    assert!(assessed(&game));
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().pact = Pact::Peace;
    assert!(!game.advisor_player_dangerous(1, HUMAN));
    game.ai.memory.war_plans.insert((1, HUMAN));
    assert!(game.advisor_player_dangerous(1, HUMAN));
    assert!(assessed(&game));
    game.ai.memory.war_plans.clear();
    game.spawn_unit(2, UnitKind::Settler, 24, 40);
    game.make_diplomatic_contact(1, 2);
    game.diplomacy.relations.get_mut(&(1, 2)).unwrap().pact = Pact::War;
    game.sign_pact(HUMAN, 2, Pact::Peace);
    game.ally_for_test(HUMAN, 2);
    assert!(
        game.advisor_player_dangerous(1, HUMAN),
        "a live alliance targets us"
    );
    game.units.retain(|unit| unit.owner != 2);
    game.cities.retain(|city| city.owner != 2);
    assert!(!game.player_alive(2));
    assert!(!game.advisor_player_dangerous(1, HUMAN));
    assert!(!assessed(&game));
    assert!(!game.advisor_player_dangerous(1, 1));
}

#[test]
fn defense_building_baseline_respects_native_peace_love_and_war_danger() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    // Germany does not take to others for living in Despotism as it does.
    game.players[1].civilization_id = Some("germany".into());
    game.create_city(1, 10, 24);
    game.cities[0].buildings.clear();
    game.create_city(HUMAN, 22, 40);
    game.sign_pact(1, HUMAN, Pact::Peace);
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.pact = Pact::Peace;
    game.spawn_unit(HUMAN, UnitKind::Warrior, 11, 24);
    game.set_scenario_attitude(1, HUMAN, 4);
    assert_eq!(
        game.defensive_building_effect_want(&game.cities[0], Building::CITY_WALLS),
        100.0 / 3.0
    );
    game.set_scenario_attitude(1, HUMAN, -8);
    assert_eq!(
        game.defensive_building_effect_want(&game.cities[0], Building::CITY_WALLS),
        0.0
    );
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().pact = Pact::War;
    assert_eq!(
        game.defensive_building_effect_want(&game.cities[0], Building::CITY_WALLS),
        100.0 / 3.0
    );
}

#[test]
fn treaty_concessions_round_trip_multiple_cities_and_maps() {
    let clauses = Concessions::default()
        .set_city(Some(CityId::new(17)))
        .set_city(Some(CityId::new(29)))
        .set_city(Some(CityId::new(17)))
        .set_map(Some(TreatyMap::World))
        .set_map(Some(TreatyMap::Territory));

    assert_eq!(clauses.cities(), [CityId::new(17), CityId::new(29)]);
    assert_eq!(
        clauses.maps().collect::<Vec<_>>(),
        [TreatyMap::World, TreatyMap::Territory]
    );
    assert!(clauses.valid_access());
    assert_eq!(
        bincode::deserialize::<Concessions>(&bincode::serialize(&clauses).unwrap()).unwrap(),
        clauses
    );

    let removed = clauses
        .remove_city(CityId::new(17))
        .remove_map(TreatyMap::Territory);
    assert_eq!(removed.cities(), [CityId::new(29)]);
    assert_eq!(removed.maps().collect::<Vec<_>>(), [TreatyMap::World]);
    assert!(removed.set_city(None).cities().is_empty());
    for access in [1u64, 4u64, 1 << 35, u64::MAX] {
        assert!(
            !Concessions {
                access,
                ..Concessions::default()
            }
            .valid_access()
        );
    }
}

#[test]
fn accepted_treaty_technology_uses_the_ruleset_transfer_path() {
    let mut game = war_planning_game();
    game.players[HUMAN].gold = 20_000;
    game.players[HUMAN].known.clear();
    game.players[1].known = vec![Tech::ALPHABET];
    let offer = TreatyOffer {
        terms: [
            Concessions {
                gold: 20_000,
                ..Default::default()
            },
            Concessions {
                technology: Some(Tech::ALPHABET),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut expected = game.clone();
    expected.rand_below(100);

    assert!(game.execute_offer(HUMAN, 1, &offer));

    assert!(game.has_tech(HUMAN, Tech::ALPHABET));
    assert_eq!(game.random_snapshot(), expected.random_snapshot());
    assert_eq!(game.players[HUMAN].gold, 0);
}

#[test]
fn an_existing_offer_can_be_accepted_after_physical_contact_expires() {
    let mut game = war_planning_game();
    let mut offer = TreatyOffer::default();
    offer.terms[0].gold = 11;
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.offer = Some(offer.clone());
    relation.first_contact = None;
    assert!(!game.can_negotiate(1));
    assert!(game.accept_offer(1, offer));
    assert_eq!(game.players[HUMAN].gold, 39);
}

#[test]
fn friendly_ui_fixture_offers_peace_and_clears_it_once_accepted() {
    let mut game = war_planning_game();
    // Isolate pact cadence from independent economic proposals.
    game.players[HUMAN].known = game.players[1].known.clone();
    game.sign_pact(HUMAN, 1, Pact::War);
    game.diplomacy_test_friendship();
    game.diplomacy_test_tick(12);
    assert_eq!(game.pact_offer(1), Some(Pact::Peace));
    let offered = game.treaty_offer(1).unwrap();
    assert!(game.apply(Command::AcceptOffer(1, offered)));
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    assert_eq!(game.pact_offer(1), None, "the accepted offer is cleared");
}

#[test]
fn human_controlled_slot_zero_still_receives_pending_offers() {
    let mut game = war_planning_game();
    assert!(!game.is_classic(HUMAN));
    game.sign_pact(HUMAN, 1, Pact::War);
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.first_contact = Some(game.turn);
    game.set_scenario_attitude(HUMAN, 1, -8);
    game.set_scenario_attitude(1, HUMAN, -8);
    game.players[HUMAN].gold = 5000;
    game.offer_peace(1, HUMAN);
    assert_eq!(game.pact(HUMAN, 1), Pact::War);
    assert_eq!(game.treaty_offer(1).unwrap().pact, Some(Pact::Peace));
}

#[test]
fn treaty_map_and_city_clause_fixtures_use_negotiated_terms() {
    let fresh = || Simulation::new(crate::test_support::seeded_map());
    fresh().treaty_map_test();
    fresh().city_clause_test();
    fresh().city_clause_bundle_test();
}

#[test]
fn allied_exchange_keeps_its_price_and_accepts_policy_terms() {
    let mut game = war_planning_game();
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.ally_for_test(HUMAN, 1);
    game.players[1].gold = 300;
    game.diplomacy_test_technologies(true);
    game.players[HUMAN].gold = 500;
    game.diplomacy_test_allied_exchange();
    let currency = Tech::all().find(|tech| tech.name() == "Currency").unwrap();
    let offer = game
        .treaty_offer(1)
        .expect("proactive economic offer between allies");
    assert_eq!(offer.pact, None);
    assert!(
        offer
            .terms
            .iter()
            .any(|terms| terms.technologies().next().is_some())
    );
    let quoted = game.tech_sell_price(HUMAN, 1, currency).unwrap();
    game.players[1].rates = [0, 100, 0];
    for city in game.cities.iter_mut().filter(|city| city.owner == 1) {
        city.size = 6;
        city.specialists = [6, 0, 0];
    }
    assert_eq!(game.tech_sell_price(HUMAN, 1, currency), Some(quoted));
    let human_gold = game.players[HUMAN].gold;
    let gold_delta = offer.terms[1].gold - offer.terms[0].gold;
    let received: Vec<_> = offer.terms[1].technologies().collect();
    let given: Vec<_> = offer.terms[0].technologies().collect();
    assert!(game.accept_offer(1, offer));
    assert_eq!(game.players[HUMAN].gold, human_gold + gold_delta);
    assert!(received.into_iter().all(|tech| game.has_tech(HUMAN, tech)));
    assert!(given.into_iter().all(|tech| game.has_tech(1, tech)));
}

#[test]
fn allied_trade_baseline_counts_contacted_knowers() {
    let mut game = war_planning_game();
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.ally_for_test(HUMAN, 1);
    let currency = Tech::all().find(|tech| tech.name() == "Currency").unwrap();
    game.players[HUMAN].known = game.research_path(HUMAN, currency);
    game.players[1].known = game.research_path(1, currency);
    game.players[1].known.retain(|&tech| tech != currency);
    game.players[1].known.push(Tech::WARRIOR_CODE);
    let before = game.diplomacy_test_allied_trade_baseline().unwrap();
    // Under Conquests, tech cost leakage depends on diplomatic contact rather
    // than embassies: a third contacted civ knowing Currency lowers its cost.
    game.grant_scenario_embassy(HUMAN, 1);
    game.grant_scenario_embassy(1, HUMAN);
    assert_eq!(game.diplomacy_test_allied_trade_baseline().unwrap(), before);
    game.make_diplomatic_contact(1, 2);
    game.players[2].known.push(currency);
    let after = game.diplomacy_test_allied_trade_baseline().unwrap();
    assert!(after < before);
    let expected = game.advance_value(1, currency) - game.advance_value(HUMAN, Tech::WARRIOR_CODE);
    assert_eq!(after, expected);
}

#[test]
fn a_person_pays_what_it_wants_peace_for_more_than_the_computer() {
    let mut game = war_planning_game();
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.pact = Pact::War;
    // The computer won battles: the person wants peace more.
    game.diplomacy
        .remember_many(HUMAN, 1, super::record::Deed::Damage, 20);
    // A treasury change during negotiations must not recalculate power.
    game.record_turn_score();
    let gap = game.peace_value(HUMAN, 1) - game.peace_value(1, HUMAN);
    assert!(gap > 0);
    game.players[HUMAN].gold = gap as i32;
    let mut offer = TreatyOffer {
        pact: Some(Pact::Peace),
        ..TreatyOffer::default()
    };
    assert!(!game.apply(Command::ProposeTreaty(1, offer.clone())));
    let said = game.events().last().unwrap().clone();
    assert!(
        said.contains(&format!("requires at least {gap}")),
        "{said:?}"
    );
    assert_eq!(game.pact(HUMAN, 1), Pact::War);
    offer.terms[HUMAN].gold = gap as i32;
    assert!(game.apply(Command::ProposeTreaty(1, offer)));
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    assert_eq!(game.players[HUMAN].gold, 0);
}

#[test]
fn treaty_city_listing_excludes_capitals_hidden_cities_and_other_owners() {
    let mut game = war_planning_game();
    for (x, y) in [(14, 24), (16, 24), (18, 24)] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.create_city(1, x, y);
    }
    let city_id = game.cities.last().unwrap().id;
    let target = game.city_by_id(city_id).unwrap();
    game.tile_mut(target.x, target.y).known_by.set(HUMAN, true);
    let hidden_ids: Vec<_> = game
        .cities
        .iter()
        .filter(|city| city.owner == 1 && city.id != city_id)
        .map(|city| city.id)
        .collect();
    for hidden_id in hidden_ids {
        let hidden = game.city_by_id(hidden_id).unwrap();
        game.tile_mut(hidden.x, hidden.y).known_by.set(HUMAN, false);
    }
    assert_eq!(game.treaty_trade_cities(1, HUMAN), [city_id]);
    assert!(game.treaty_trade_cities(1, 1).is_empty());
}

#[test]
fn computer_negotiators_use_strategic_bids_and_only_cede_cities_for_peace() {
    let mut game = war_planning_game();
    game.sign_pact(1, 2, Pact::Peace);
    game.players[2].known = vec![Tech::POTTERY];
    game.players[1].known.clear();
    game.players[1].researching = Tech::POTTERY;
    game.players[1].research = game.target_cost(1, Tech::POTTERY) / 2;
    let empty = Concessions::default();
    let tech = empty.add_technology(Tech::POTTERY);
    assert_eq!(
        game.ai_treaty_clause_balance(1, 2, &empty, &tech, Pact::Peace),
        Some((
            game.diplomatic_technology_value(1, 2, Tech::POTTERY, false)
                .unwrap(),
            true
        ))
    );
    game.tile_mut(15, 24).terrain = Terrain::Grassland;
    let id = game.create_city(1, 15, 24);
    let city = empty.set_city(Some(id));
    let payment = empty.set_gold(500);
    assert!(
        game.ai_treaty_clause_balance(1, 2, &city, &payment, Pact::Peace)
            .is_none()
    );
    game.sign_pact(1, 2, Pact::War);
    assert!(
        game.ai_treaty_clause_balance(1, 2, &city, &empty, Pact::Peace)
            .is_some()
    );
    assert!(
        game.ai_treaty_clause_balance(1, 2, &city, &payment, Pact::Peace)
            .is_none()
    );
}

#[test]
fn cities_can_be_given_for_peace_but_not_exchanged_for_other_goods() {
    let mut game = war_planning_game();
    for (x, y) in [(14, 24), (16, 24), (18, 24)] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.create_city(1, x, y);
    }
    let city_ids: Vec<_> = game
        .cities
        .iter()
        .filter(|city| city.owner == 1 && !city.has_building(Building::PALACE))
        .map(|city| city.id)
        .collect();
    assert_eq!(city_ids.len(), 3);

    let one_city = Concessions::default().set_city(Some(city_ids[0]));
    let two_cities = one_city.set_city(Some(city_ids[1]));
    let empty = Concessions::default();

    assert!(
        game.ai_treaty_clause_balance(1, HUMAN, &one_city, &empty, Pact::War)
            .is_none()
    );
    assert!(
        game.ai_treaty_clause_balance(1, HUMAN, &one_city, &empty, Pact::Peace)
            .is_none()
    );
    game.tile_mut(26, 24).terrain = Terrain::Grassland;
    game.create_city(HUMAN, 26, 24);
    let gift = empty.set_city(Some(game.cities.last().unwrap().id));
    let cash = empty.set_gold(50);
    assert!(
        game.ai_treaty_clause_balance(1, HUMAN, &empty, &gift, Pact::Peace)
            .is_some()
    );
    assert!(
        game.ai_treaty_clause_balance(1, HUMAN, &cash, &gift, Pact::Peace)
            .is_none()
    );
    game.sign_pact(HUMAN, 1, Pact::War);
    assert!(
        game.ai_treaty_clause_balance(1, HUMAN, &two_cities, &empty, Pact::Peace)
            .is_some()
    );
    assert!(
        game.ai_treaty_clause_balance(1, HUMAN, &one_city, &cash, Pact::Peace)
            .is_none()
    );
    assert!(
        game.ai_treaty_clause_balance(1, HUMAN, &empty, &one_city, Pact::Peace)
            .is_none()
    );
}

#[test]
fn multiple_city_clauses_transfer_when_the_recipient_accepts() {
    let mut game = war_planning_game();
    game.players[1].control = crate::sim::ControlMode::Inert;
    for (x, y) in [(14, 24), (16, 24)] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.create_city(1, x, y);
    }
    let city_ids: Vec<_> = game
        .cities
        .iter()
        .filter(|city| city.owner == 1 && !city.has_building(Building::PALACE))
        .map(|city| city.id)
        .collect();
    assert_eq!(city_ids.len(), 2);
    for &id in &city_ids {
        let (x, y) = {
            let city = game.city_by_id(id).unwrap();
            (city.x, city.y)
        };
        game.tile_mut(x, y).known_by.set(HUMAN, true);
    }

    let mut offer = TreatyOffer::default();
    offer.terms[1] = Concessions::default()
        .set_city(Some(city_ids[0]))
        .set_city(Some(city_ids[1]));
    assert!(game.execute_offer(HUMAN, 1, &offer));
    assert!(
        city_ids
            .iter()
            .all(|&id| game.city_by_id(id).unwrap().owner == HUMAN)
    );
}

#[test]
fn balanced_trades_do_not_count_as_all_beneficial_gifts() {
    let mut game = war_planning_game();
    game.players[1].gold = 1000;
    game.players[HUMAN].gold = 1000;
    game.set_scenario_attitude(1, HUMAN, 0);
    let mut terms = TreatyOffer::default();
    terms.terms[0].gold = 110 * game.asking_percent(1, HUMAN) as i32 / 100;
    terms.terms[1].gold = 110;
    assert!(game.execute_offer(HUMAN, 1, &terms));
    let record = game.diplomacy.record(1, HUMAN);
    assert_eq!((record[Deed::Gifts], record[Deed::Traded]), (0, 1));
}

#[test]
fn treaty_giver_policies_and_alliance_jump_match_source() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_treaty_policy_test();
}

#[test]
fn an_available_advance_does_not_make_an_unpaid_demand_acceptable() {
    let mut game = war_planning_game();
    game.sign_pact(HUMAN, 2, Pact::Peace);
    game.ally_for_test(HUMAN, 2);
    game.diplomacy.relations.entry((1, 2)).or_default().pact = Pact::War;
    game.players[1].known = vec![Tech::POTTERY];
    game.players[HUMAN].known.clear();
    game.players[2].known.clear();
    let mut gift = TreatyOffer::default();
    gift.terms[1].technology = Some(Tech::POTTERY);
    assert!(game.tech_sell_price(1, HUMAN, Tech::POTTERY).is_some());
    assert!(!game.execute_offer(HUMAN, 1, &gift));
    assert!(!game.has_tech(HUMAN, Tech::POTTERY));
}

#[test]
fn technology_price_depends_on_buyer_knowledge_even_when_an_ally_is_at_war() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.players[1].known = vec![Tech::POTTERY];
    game.players[HUMAN].known.clear();
    game.players[2].known.clear();
    assert_eq!(
        game.tech_sell_price(1, HUMAN, Tech::POTTERY),
        Some(game.advance_value(HUMAN, Tech::POTTERY))
    );
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.set_scenario_military_alliance(HUMAN, 1, 3);
    assert_eq!(
        game.tech_sell_price(1, HUMAN, Tech::POTTERY),
        Some(game.advance_value(HUMAN, Tech::POTTERY))
    );
    game.sign_pact(HUMAN, 2, Pact::Peace);
    game.set_scenario_military_alliance(HUMAN, 2, 3);
    let other = game.diplomacy.relations.entry((1, 2)).or_default();
    other.pact = Pact::Peace;
    other.first_contact = Some(1);
    game.set_scenario_attitude(1, 2, -8);
    assert_eq!(
        game.tech_sell_price(1, HUMAN, Tech::POTTERY),
        Some(game.advance_value(HUMAN, Tech::POTTERY))
    );
    game.sign_pact(1, 2, Pact::War);
    assert_eq!(
        game.tech_sell_price(1, HUMAN, Tech::POTTERY),
        Some(game.advance_value(HUMAN, Tech::POTTERY))
    );
}

#[test]
fn stale_bundle_applies_no_gold_technology_pact_or_vision() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 10);
    game.create_city(1, 20, 20);
    game.diplomacy_test_technologies(true);
    game.players[HUMAN].gold = 500;
    let key = Simulation::relation_key(HUMAN, 1);
    let relation = game.diplomacy.relations.entry(key).or_default();
    relation.pact = Pact::Peace;
    game.set_scenario_attitude(HUMAN, 1, -12);
    game.set_scenario_attitude(1, HUMAN, -12);
    let offer = game.build_offer(HUMAN, 1, None);
    assert!(offer.terms[0].gold > 0 && offer.terms[1].technology.is_some());
    game.diplomacy.relations.get_mut(&key).unwrap().offer = Some(offer.clone());
    game.players[HUMAN].gold = offer.terms[0].gold - 1;
    let balances = [game.players[HUMAN].gold, game.players[1].gold];
    assert!(!game.apply(Command::AcceptOffer(1, offer.clone())));
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    assert_eq!([game.players[HUMAN].gold, game.players[1].gold], balances);
    assert!(!game.has_tech(HUMAN, offer.terms[1].technology.unwrap()));
    assert_eq!(game.diplomacy.vision_recipients(1), vec![1]);
}

/// Civ III alliances share nothing on the map: allies keep out of each
/// other's cities and stacks as any nation at peace does.
#[test]
fn a_military_alliance_grants_no_access() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 10);
    game.create_city(1, 20, 20);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.ally_for_test(HUMAN, 1);
    assert!(game.allied(HUMAN, 1));
    assert!(!game.diplomacy.military_access(HUMAN, 1));
    assert!(game.diplomacy.vision_recipients(HUMAN) == vec![HUMAN]);
}

#[test]
fn cancelling_peace_is_war() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 10);
    game.create_city(1, 20, 20);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    assert!(game.cancel_pact(HUMAN, 1));
    assert_eq!(game.pact(HUMAN, 1), Pact::War);
}

/// Civ III has no Senate: a Democracy may break a treaty unprovoked.
#[test]
fn a_democracy_may_break_a_treaty_unprovoked() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.create_city(HUMAN, 10, 10);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.players[HUMAN].government = Government::DEMOCRACY;
    assert!(game.apply(Command::CancelPact(1)));
    assert!(game.at_war(HUMAN, 1));
}

#[test]
fn mutual_pacts_are_written_on_both_sides_of_the_table() {
    let offer = TreatyOffer::default();
    let protection = offer.with_mutual_protection();
    assert!(protection.terms.iter().all(Concessions::protection));
    assert_eq!(offer, TreatyOffer::default(), "the original is untouched");

    let alliance = protection.with_mutual_alliance(2);
    assert!(alliance.terms.iter().all(|side| side.alliances() == [2]));
    assert!(alliance.terms.iter().all(Concessions::protection));
    // Adding the same alliance again changes nothing.
    assert_eq!(alliance.with_mutual_alliance(2), alliance);
}

#[test]
fn removing_mutual_pacts_clears_both_sides_and_round_trips() {
    let mut base = TreatyOffer::default();
    base.terms[0] = base.terms[0].set_gold(7);
    base.terms[1] = base.terms[1].add_alliance(5);

    let protection = base.with_mutual_protection();
    assert_eq!(protection.without_mutual_protection(), base);
    assert!(
        !protection
            .without_mutual_protection()
            .terms
            .iter()
            .any(Concessions::protection)
    );

    let alliance = base.with_mutual_alliance(2);
    assert_eq!(alliance.without_mutual_alliance(2), base);
}

#[test]
fn removing_a_mutual_alliance_only_touches_that_target_and_other_terms() {
    let both = TreatyOffer::default()
        .with_mutual_protection()
        .with_mutual_alliance(2)
        .with_mutual_alliance(3);
    let without_two = both.without_mutual_alliance(2);
    assert!(without_two.terms.iter().all(|side| side.alliances() == [3]));
    assert!(without_two.terms.iter().all(Concessions::protection));

    let without_pact = both.without_mutual_protection();
    assert!(
        without_pact
            .terms
            .iter()
            .all(|side| side.alliances() == [2, 3])
    );
    assert!(!without_pact.terms.iter().any(Concessions::protection));
    // Removing what is not there changes nothing.
    assert_eq!(both.without_mutual_alliance(9), both);
    assert_eq!(
        TreatyOffer::default().without_mutual_protection(),
        TreatyOffer::default()
    );
}

#[test]
fn each_advance_uses_the_recipients_trade_value_in_both_directions() {
    let mut game = war_planning_game();
    let tech = Tech::POTTERY;
    let advance = Concessions::default().add_technology(tech);
    let empty = Concessions::default();
    for (giver, buyer) in [(HUMAN, 1), (1, HUMAN)] {
        game.players[giver].known = vec![tech];
        game.players[buyer].known.clear();
        game.players[buyer].researching = tech;
        game.players[buyer].research = game.target_cost(buyer, tech) / 2;
        let price = i64::from(game.advance_value(buyer, tech));
        let (give, receive, expected) = if giver == HUMAN {
            (&empty, &advance, price)
        } else {
            (
                &advance,
                &empty,
                -price * game.asking_percent(1, HUMAN) / 100,
            )
        };
        assert_eq!(
            game.ai_treaty_clause_balance(1, HUMAN, give, receive, Pact::Peace)
                .unwrap()
                .0,
            expected
        );
    }
}
