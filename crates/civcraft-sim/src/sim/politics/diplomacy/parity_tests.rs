use super::*;
use crate::sim::{Building, Terrain, UnitKind, trace};

fn peaceful_fixture() -> Simulation {
    let mut game = war_planning_game();
    game.inert_opponents();
    game
}

/// The Conquests information price replaces Freeciv's war multiplier.
#[test]
fn worldmap_price_in_war_counts_the_same_information_once() {
    let mut game = peaceful_fixture();
    game.sign_pact(HUMAN, 1, Pact::War);
    let give = Concessions::default().set_map(Some(TreatyMap::World));
    let actual = game
        .ai_treaty_clause_balance(1, HUMAN, &give, &Concessions::default(), Pact::War)
        .unwrap()
        .0;
    let price = game.map_price(1, HUMAN, TreatyMap::World);
    assert!(price > 0);
    assert_eq!(actual, -price);
    let both = give.set_map(Some(TreatyMap::Territory));
    assert_eq!(both.maps().count(), 2);
    assert_eq!(
        game.ai_treaty_clause_balance(1, HUMAN, &both, &Concessions::default(), Pact::War)
            .unwrap()
            .0,
        actual
    );
}

/// Mirrors Freeciv behavior.
#[test]
fn audit_reference_city_offer_can_reveal_an_unknown_owned_city() {
    let mut game = peaceful_fixture();
    game.create_city(HUMAN, 4, 20);
    let city = game
        .cities
        .iter()
        .find(|c| c.owner == HUMAN && c.x == 4)
        .unwrap()
        .clone();
    assert!(!city.has_building(Building::PALACE));
    game.tile_mut(city.x, city.y).known_by.set(1, false);
    assert!(
        game.treaty_trade_cities(HUMAN, 1).contains(&city.id),
        "Freeciv permits offering an unknown owned city and shares its city map"
    );
}

#[test]
fn audit_matching_first_contact_without_visual_preemption() {
    let mut game = peaceful_fixture();
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.ally_for_test(HUMAN, 1);
    game.sign_pact(1, 2, Pact::Peace);
    game.ally_for_test(1, 2);
    game.diplomacy.relations.remove(&(HUMAN, 2));
    game.make_diplomatic_contact(HUMAN, 2);
    assert_eq!(game.pact(HUMAN, 2), Pact::Peace);
}

/// A Military Alliance is a deal: once its term is over it can be cancelled,
/// and the two stay at peace.
#[test]
fn ending_an_alliance_deal_keeps_the_peace() {
    let mut game = peaceful_fixture();
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.ally_for_test(HUMAN, 1);
    let id = game.deals_between(HUMAN, 1).next().unwrap().id;
    assert!(
        !game.cancel_deal_for(game.player_slot(HUMAN).unwrap(), id),
        "not before its term is over"
    );
    game.turn += super::deals::DEAL_TURNS;
    assert!(game.cancel_deal_for(game.player_slot(HUMAN).unwrap(), id));
    assert!(!game.allied(HUMAN, 1));
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
}

#[test]
fn war_ends_with_a_peace_treaty_directly() {
    let mut game = peaceful_fixture();
    game.sign_pact(HUMAN, 1, Pact::War);
    assert_eq!(game.next_pact(HUMAN, 1), Some(Pact::Peace));
    game.sign_pact(HUMAN, 1, Pact::Peace);
    assert_eq!(
        game.next_pact(HUMAN, 1),
        None,
        "alliances are clauses, not a pact"
    );
    game.turn += 100;
    game.advance_diplomacy();
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace, "peace never runs out");
}

#[test]
fn technology_clauses_append_remove_and_execute_atomically() {
    let mut game = peaceful_fixture();
    game.players[HUMAN].known.clear();
    game.players[1].known = vec![Tech::ALPHABET, Tech::POTTERY];
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.ally_for_test(HUMAN, 1);
    let terms = Concessions::default()
        .add_technology(Tech::ALPHABET)
        .add_technology(Tech::POTTERY)
        .add_technology(Tech::ALPHABET);
    assert_eq!(
        terms.technologies().collect::<Vec<_>>(),
        [Tech::ALPHABET, Tech::POTTERY]
    );
    assert_eq!(
        terms
            .remove_technology(Tech::ALPHABET)
            .technologies()
            .collect::<Vec<_>>(),
        [Tech::POTTERY]
    );
    assert_eq!(
        terms
            .remove_technology(Tech::POTTERY)
            .technologies()
            .collect::<Vec<_>>(),
        [Tech::ALPHABET]
    );
    let mut offer = TreatyOffer::default();
    offer.terms[1] = terms.clone().add_technology(Tech::MONARCHY);
    let before = game.players[HUMAN].known.clone();
    assert!(!game.execute_offer(HUMAN, 1, &offer));
    assert_eq!(game.players[HUMAN].known, before);
    offer.terms[1] = terms;
    assert!(game.execute_offer(HUMAN, 1, &offer));
    assert!(game.has_tech(HUMAN, Tech::ALPHABET));
    assert!(game.has_tech(HUMAN, Tech::POTTERY));
    let json = serde_json::to_value(&offer).unwrap();
    assert_eq!(serde_json::from_value::<TreatyOffer>(json).unwrap(), offer);
}

#[test]
fn treaty_expiry_and_ai_diplomacy_run_at_separate_boundaries() {
    let mut game = war_planning_game();
    game.ai.memory.war_plans.insert(
        (1, HUMAN),
        WarPlan {
            countdown: 0,
            reason: WarReason::Behavior,
            objective: None,
            readiness_waited: 0,
        },
    );
    game.advance_diplomacy();
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    assert_eq!(game.ai_war_countdown(1, HUMAN), 0);
    game.trace = trace::Collector::enabled(["*".to_owned()].into(), 10000);
    let ending_turn = game.turn;
    game.simulate_turn();
    let events = game.trace.drain();
    let declaration = events
        .iter()
        .find(|event| event.payload["action"] == "war_declared")
        .unwrap();
    assert_eq!(declaration.turn, ending_turn + 1);
    assert_eq!(declaration.phase, trace::Phase::AiPlanning);
}

#[test]
fn each_ai_negotiates_before_the_next_ai_declares_war() {
    let mut game = peaceful_fixture();
    for owner in [HUMAN, 1, 2] {
        game.players[owner].known.push(Tech::NAVIGATION);
    }
    game.players[2].control = crate::sim::ControlMode::Ai;
    game.players[HUMAN].control = crate::sim::ControlMode::Ai;
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.ally_for_test(HUMAN, 1);
    game.sign_pact(HUMAN, 2, Pact::Peace);
    game.sign_pact(1, 2, Pact::Peace);
    for pair in [(HUMAN, 1), (HUMAN, 2), (1, 2)] {
        let relation = game.diplomacy.relations.get_mut(&pair).unwrap();
        relation.first_contact = Some(game.turn);
        relation.pact = Pact::Peace;
        game.set_scenario_attitude(pair.0, pair.1, -12);
        game.set_scenario_attitude(pair.1, pair.0, -12);
    }
    game.ai
        .memory
        .diplomatic_memory
        .entry((HUMAN, 2))
        .or_default()
        .spam = 0;
    game.make_diplomatic_contact(HUMAN, 2);
    game.make_diplomatic_contact(1, 2);
    game.ai.memory.war_plans.insert(
        (1, 2),
        WarPlan {
            countdown: 0,
            reason: WarReason::Behavior,
            objective: None,
            readiness_waited: 0,
        },
    );
    game.refresh_diplomatic_intelligence();
    game.trace = trace::Collector::enabled(["*".to_owned()].into(), 10000);
    game.run_begin_phase_diplomacy();
    let events = game.trace.drain();
    let agreement = events
        .iter()
        .find(|event| {
            event.payload["action"] == "offer_accepted"
                && event.payload["actor"] == HUMAN
                && event.payload["other"] == 2
        })
        .unwrap();
    let war = events
        .iter()
        .find(|event| {
            event.payload["action"] == "war_declared"
                && event.payload["actor"] == 1
                && event.payload["other"] == 2
        })
        .unwrap();
    assert!(agreement.sequence < war.sequence);
}

/// Civ III moves nobody when peace is signed (`0x50c230`); the nation may
/// ask them to leave later.
#[test]
fn peace_leaves_every_unit_where_it_stands() {
    let mut game = peaceful_fixture();
    game.tile_mut(12, 23).terrain = Terrain::Grassland;
    let warrior = game.spawn_unit(HUMAN, UnitKind::Warrior, 12, 23);
    game.sign_pact(HUMAN, 1, Pact::War);
    game.tile_mut(12, 23).owner = Some(1);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    let unit = game.unit_by_id(warrior).unwrap();
    assert_eq!((unit.x, unit.y), (12, 23));
}
