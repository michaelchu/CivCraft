use super::super::{VassalKind, VassalTerms};
use super::*;
use crate::sim::HUMAN;
use crate::sim::Terrain;
use crate::sim::client_views::{Attitude, DealItem};
use crate::sim::commands::Command;
use crate::sim::diplomacy::record::Deed;
use crate::sim::diplomacy::war_planning_game;

/// Players 0 and 1 at peace, capitals (with Palace) joined by road; player 0
/// owns `copies` connected Wine tiles west of its capital.
fn trading_game(copies: i32) -> Simulation {
    let mut game = war_planning_game();
    for tile in &mut game.tiles {
        tile.resource = None;
        tile.road = false;
        tile.railroad = false;
    }
    game.inert_opponents();
    for (x, y) in route_between_capitals(&game) {
        road(&mut game, x, y, None);
    }
    for step in 1..=copies {
        road(&mut game, 8 - step, 20, Some(HUMAN));
        game.tile_mut(8 - step, 20).resource = Some(Resource::Wine);
    }
    game
}

/// Neighbouring tiles from player 0's capital to player 1's, ends excluded.
fn route_between_capitals(game: &Simulation) -> Vec<(i32, i32)> {
    let (mut at, to) = ((8, 20), (12, 24));
    let mut route = Vec::new();
    loop {
        at = game
            .map_wrap
            .eight_way_neighbors(at.0, at.1)
            .min_by_key(|&(x, y)| game.map_wrap.step_distance(x, y, to.0, to.1))
            .unwrap();
        if at == to {
            return route;
        }
        route.push(at);
    }
}

fn road(game: &mut Simulation, x: i32, y: i32, owner: Option<usize>) {
    let tile = game.tile_mut(x, y);
    tile.terrain = Terrain::Grassland;
    tile.road = true;
    tile.owner = owner;
}

#[test]
fn copies_counts_each_connected_tile() {
    let game = trading_game(3);
    assert_eq!(game.resource_copies(HUMAN, Resource::Wine), 3);
    assert_eq!(game.resource_copies(1, Resource::Wine), 0);
}

#[test]
fn unroaded_tile_is_not_a_copy() {
    let mut game = trading_game(3);
    game.tile_mut(5, 20).road = false;
    assert_eq!(game.resource_copies(HUMAN, Resource::Wine), 2);
}

#[test]
fn capitals_need_a_network() {
    let mut game = trading_game(1);
    assert!(game.capitals_connected(HUMAN, 1));
    for (x, y) in route_between_capitals(&game) {
        game.tile_mut(x, y).road = false;
    }
    assert!(!game.capitals_connected(HUMAN, 1));
}

/// Player 0 sends `resources` to player 1, running since this turn.
fn exporting(game: &mut Simulation, resources: Vec<Resource>) {
    game.add_deal(Deal {
        id: crate::sim::DealId::default(),
        parties: (HUMAN, 1),
        gold_per_turn: [0, 0],
        resources: [resources, Vec::new()],
        started: game.turn,
        ..Default::default()
    });
}

#[test]
fn spare_keeps_one_and_counts_exports() {
    let mut game = trading_game(3);
    assert_eq!(game.spare_copies(HUMAN, Resource::Wine), 2);
    exporting(&mut game, vec![Resource::Wine]);
    assert_eq!(game.spare_copies(HUMAN, Resource::Wine), 1);
}

#[test]
fn import_reaches_cities_on_the_capital_network() {
    let mut game = trading_game(2);
    game.tile_mut(30, 30).terrain = Terrain::Grassland;
    game.create_city(1, 30, 30);
    exporting(&mut game, vec![Resource::Wine]);
    let capital = game.capital_of(1).unwrap();
    assert!(game.connected_resources(capital).contains(&Resource::Wine));
    assert!(game.resource_connected_to_city(capital, Resource::Wine));
    let remote = game.cities.iter().find(|city| city.x == 30).unwrap();
    assert!(!game.connected_resources(remote).contains(&Resource::Wine));
    assert!(!game.resource_connected_to_city(remote, Resource::Wine));
}

#[test]
fn imports_cannot_be_resold() {
    let mut game = trading_game(2);
    exporting(&mut game, vec![Resource::Wine]);
    assert_eq!(game.spare_copies(1, Resource::Wine), 0);
}

#[test]
fn deals_survive_a_save() {
    let mut game = trading_game(2);
    exporting(&mut game, vec![Resource::Wine]);
    let path = std::env::temp_dir().join(format!("civcraft-deals-{}.sav", std::process::id()));
    game.save_campaign(&path).unwrap();
    let mut loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(
        loaded.deals_between(HUMAN, 1).collect::<Vec<_>>(),
        game.deals_between(HUMAN, 1).collect::<Vec<_>>()
    );
    assert_eq!(loaded.deals_between(HUMAN, 1).count(), 1);
    let id = game.deals_between(HUMAN, 1).next().unwrap().id;
    game.turn += DEAL_TURNS;
    loaded.turn += DEAL_TURNS;
    assert!(game.apply(Command::CancelDeal(id.get())));
    assert!(loaded.apply(Command::cancel_deal(id)));
    assert_eq!(loaded.deals_between(HUMAN, 1).count(), 0);
}

/// Offer in which player 0 pays `gold_per_turn` and player 1 sends nothing.
fn paying(gold_per_turn: i32) -> TreatyOffer {
    let mut offer = TreatyOffer::default();
    offer.terms[0] = Concessions::default().set_gold_per_turn(gold_per_turn);
    offer
}

/// Offer in which player 0 sends Wine.
fn selling_wine() -> TreatyOffer {
    let mut offer = TreatyOffer::default();
    offer.terms[0] = Concessions::default().add_resource(Resource::Wine);
    offer
}

#[test]
fn accepted_offer_records_one_deal() {
    let mut game = trading_game(2);
    game.diplomacy.deals.income.insert(1, 5);
    let gold = [game.players[0].gold, game.players[1].gold];
    let mut offer = selling_wine();
    offer.terms[1] = Concessions::default().set_gold_per_turn(5);
    assert!(game.execute_offer(HUMAN, 1, &offer));
    let deals: Vec<_> = game.deals_between(HUMAN, 1).collect();
    assert_eq!(deals.len(), 1);
    assert_eq!(deals[0].started, game.turn);
    assert_eq!(deals[0].gold_per_turn, [0, 5]);
    assert_eq!(deals[0].resources[0], [Resource::Wine]);
    assert_eq!([game.players[0].gold, game.players[1].gold], gold);
}

#[test]
fn mixed_offer_moves_one_off_items_at_once() {
    let mut game = trading_game(1);
    game.players[HUMAN].known.clear();
    game.players[1].known = vec![Tech::ALPHABET];
    game.diplomacy.deals.income.insert(HUMAN, 5);
    let mut offer = paying(5);
    offer.terms[1] = Concessions::default().add_technology(Tech::ALPHABET);
    assert!(game.execute_offer(HUMAN, 1, &offer));
    assert!(game.has_tech(HUMAN, Tech::ALPHABET));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 1);
}

#[test]
fn cannot_promise_more_than_spare_income() {
    let mut game = trading_game(1);
    game.diplomacy.deals.income.insert(HUMAN, 5);
    assert!(game.execute_offer(HUMAN, 1, &paying(5)));
    assert_eq!(game.diplomacy.spare_income(HUMAN), 0);
    assert!(!game.execute_offer(HUMAN, 1, &paying(1)));
}

#[test]
fn cannot_sell_the_last_copy() {
    let mut game = trading_game(2);
    assert!(game.execute_offer(HUMAN, 1, &selling_wine()));
    assert!(!game.execute_offer(HUMAN, 1, &selling_wine()));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 1);
}

#[test]
fn stale_offer_changes_nothing() {
    let mut game = trading_game(1);
    game.players[HUMAN].gold = 100;
    let mut offer = selling_wine();
    offer.terms[0] = offer.terms[0].set_gold(50);
    let gold = [game.players[0].gold, game.players[1].gold];
    assert!(!game.execute_offer(HUMAN, 1, &offer));
    assert_eq!([game.players[0].gold, game.players[1].gold], gold);
}

#[test]
fn no_per_turn_deals_at_war() {
    let mut game = trading_game(2);
    game.sign_pact(HUMAN, 1, Pact::War);
    assert!(!game.execute_offer(HUMAN, 1, &selling_wine()));
}

#[test]
fn processing_a_turn_records_income() {
    let mut game = trading_game(1);
    game.diplomacy.deals.income.insert(HUMAN, -999);
    game.end_turn();
    assert_ne!(game.diplomacy.deals.income[&HUMAN], -999);
}

/// Player 0 pays player 1 five gold a turn.
fn paying_five(game: &mut Simulation) {
    game.add_deal(Deal {
        id: crate::sim::DealId::default(),
        parties: (HUMAN, 1),
        gold_per_turn: [5, 0],
        resources: Default::default(),
        started: game.turn,
        ..Default::default()
    });
}

fn breaches(game: &Simulation, observer: usize, other: usize) -> i32 {
    game.diplomacy.record(observer, other)[Deed::BrokeDeal]
}

#[test]
fn received_gold_per_turn_counts_as_income() {
    let mut game = trading_game(1);
    paying_five(&mut game);
    assert_eq!(game.diplomacy.spare_income(1), 5);
}

#[test]
fn payer_pays_at_the_start_of_their_turn() {
    let mut game = trading_game(1);
    paying_five(&mut game);
    game.players[HUMAN].gold = 12;
    game.players[1].gold = 0;
    game.advance_deals_for(1);
    assert_eq!(game.players[1].gold, 0);
    game.advance_deals_for(HUMAN);
    assert_eq!([game.players[HUMAN].gold, game.players[1].gold], [7, 5]);
}

#[test]
fn unpaid_deal_ends() {
    let mut game = trading_game(1);
    paying_five(&mut game);
    game.players[HUMAN].gold = 4;
    game.players[1].gold = 0;
    game.advance_deals_for(HUMAN);
    assert_eq!([game.players[HUMAN].gold, game.players[1].gold], [4, 0]);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    assert!(game.events.iter().any(|event| event.contains("deal")));
}

#[test]
fn lost_resource_ends_the_newest_deal_and_blames_the_exporter() {
    let mut game = trading_game(3);
    exporting(&mut game, vec![Resource::Wine]);
    exporting(&mut game, vec![Resource::Wine]);
    let oldest = game.deals_between(HUMAN, 1).next().unwrap().id;
    game.tile_mut(5, 20).road = false;
    game.advance_deals_for(1);
    let left: Vec<_> = game.deals_between(HUMAN, 1).map(|deal| deal.id).collect();
    assert_eq!(left, [oldest]);
    game.tile_mut(6, 20).road = false;
    game.advance_deals_for(1);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    let capital = game.capital_of(1).unwrap();
    assert!(!game.connected_resources(capital).contains(&Resource::Wine));
    assert_eq!(breaches(&game, 1, HUMAN), 2);
    assert_eq!(breaches(&game, HUMAN, 1), 0);
}

#[test]
fn a_broken_exchange_blames_the_first_missing_good_once() {
    for (goods, seller) in [
        ([Resource::Wine, Resource::Iron], 1),
        ([Resource::Horses, Resource::Iron], HUMAN),
        ([Resource::Gems, Resource::Wine], 1),
    ] {
        let mut game = trading_game(2);
        exporting(&mut game, vec![Resource::Wine]);
        game.diplomacy.deals.deals[0].resources = goods.map(|r| vec![r]);
        for (x, y) in route_between_capitals(&game) {
            game.tile_mut(x, y).road = false;
        }
        game.advance_deals_for(HUMAN);
        let recipient = 1 - seller;
        assert_eq!(breaches(&game, recipient, seller), 1);
        assert_eq!(breaches(&game, seller, recipient), 0);
    }
}

#[test]
fn broken_connection_ends_resource_deals_only() {
    let mut game = trading_game(2);
    paying_five(&mut game);
    exporting(&mut game, vec![Resource::Wine]);
    for (x, y) in route_between_capitals(&game) {
        game.tile_mut(x, y).road = false;
    }
    game.players[HUMAN].gold = 20;
    game.advance_deals_for(HUMAN);
    let left: Vec<_> = game.deals_between(HUMAN, 1).collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].gold_per_turn, [5, 0]);
}

#[test]
fn new_capital_is_used() {
    let mut game = trading_game(2);
    exporting(&mut game, vec![Resource::Wine]);
    game.tile_mut(30, 30).terrain = Terrain::Grassland;
    game.create_city(HUMAN, 30, 30);
    for city in &mut game.cities {
        if (city.x, city.y) == (8, 20) {
            city.buildings.retain(|&b| b != Building::PALACE);
        } else if city.x == 30 {
            city.buildings.push(Building::PALACE);
        }
    }
    game.advance_deals_for(HUMAN);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
}

#[test]
fn eliminated_civilization_leaves_no_deals() {
    let mut game = trading_game(1);
    paying_five(&mut game);
    game.cities.retain(|city| city.owner != 1);
    game.units.retain(|unit| unit.owner != 1);
    game.players[HUMAN].gold = 20;
    game.advance_deals_for(HUMAN);
    assert_eq!(game.players[HUMAN].gold, 20);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
}

/// A running deal. Player 2 knows player 0, but is no party to it.
fn witnessed_deal() -> Simulation {
    let mut game = trading_game(1);
    game.make_diplomatic_contact(2, HUMAN);
    paying_five(&mut game);
    game
}

#[test]
fn declaring_war_early_breaks_the_deal() {
    let mut game = witnessed_deal();
    assert!(game.cancel_pact(HUMAN, 1));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    assert_eq!(breaches(&game, 1, HUMAN), 1);
    assert_eq!(breaches(&game, 2, HUMAN), 0);
    assert_eq!(breaches(&game, HUMAN, 1), 0);
}

#[test]
fn war_after_the_term_is_not_a_breach() {
    let mut game = witnessed_deal();
    game.turn += DEAL_TURNS;
    assert!(game.cancel_pact(HUMAN, 1));
    assert_eq!(breaches(&game, 1, HUMAN), 0);
}

#[test]
fn war_nobody_chose_is_not_blamed() {
    let mut game = witnessed_deal();
    game.set_pact_state(HUMAN, 1, Pact::War);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    assert!(!game.promise_distrusted(1, HUMAN));
}

#[test]
fn unpaid_deal_is_a_breach() {
    let mut game = witnessed_deal();
    game.players[HUMAN].gold = 0;
    game.advance_deals_for(HUMAN);
    assert_eq!(breaches(&game, 1, HUMAN), 1);
}

#[test]
fn cancel_only_after_the_term() {
    let mut game = witnessed_deal();
    let id = game.deals_between(HUMAN, 1).next().unwrap().id;
    game.turn += DEAL_TURNS - 1;
    assert!(!game.apply(Command::cancel_deal(id)));
    game.turn += 1;
    assert!(!game.cancel_deal_for(game.player_slot(2).unwrap(), id));
    assert!(game.apply(Command::cancel_deal(id)));
    assert!(!game.apply(Command::CancelDeal(id.get())));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    assert!(!game.promise_distrusted(1, HUMAN));
}

fn gold_each_turn(amount: i32) -> Concessions {
    Concessions::default().set_gold_per_turn(amount)
}

fn balance(game: &Simulation, give: &Concessions, receive: &Concessions) -> Option<i64> {
    game.ai_treaty_clause_balance(1, HUMAN, give, receive, Pact::Peace)
        .map(|(value, _)| value)
}

#[test]
fn gold_per_turn_has_the_same_discount_in_both_directions() {
    let mut game = trading_game(1);
    game.diplomacy.deals.income.insert(HUMAN, 10);
    game.diplomacy.deals.income.insert(1, 10);
    let none = Concessions::default();
    assert_eq!(balance(&game, &none, &gold_each_turn(4)), Some(72));
    assert_eq!(balance(&game, &gold_each_turn(4), &none), Some(-72));
}

#[test]
fn incoming_gold_is_capped_for_valuation_but_the_full_promise_must_be_legal() {
    let mut game = trading_game(1);
    game.diplomacy.deals.income.insert(HUMAN, 3);
    game.players[HUMAN].gold = 10;
    let mut offer = TreatyOffer::default();
    offer.terms[0] = gold_each_turn(5).set_gold(2);
    assert_eq!(balance(&game, &offer.terms[1], &offer.terms[0]), Some(56));
    assert!(!game.execute_offer(HUMAN, 1, &offer));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    offer.terms[0] = offer.terms[0].set_gold_per_turn(3);
    assert!(game.execute_offer(HUMAN, 1, &offer));
}

#[test]
fn ai_income_reserve_caps_credit_and_vetoes_unaffordable_outgoing_payments() {
    let mut game = trading_game(1);
    for owner in [HUMAN, 1] {
        game.diplomacy.deals.income.insert(owner, 10);
        game.players[owner].control = crate::sim::ControlMode::Ai;
    }
    let none = Concessions::default();
    assert_eq!(game.trade_income(1), 8);
    assert_eq!(balance(&game, &none, &gold_each_turn(10)), Some(144));
    assert_eq!(balance(&game, &gold_each_turn(9), &none), None);
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    assert_eq!(balance(&game, &none, &gold_each_turn(10)), Some(180));
}

#[test]
fn luxury_value_counts_marginal_market_faces_and_scarcity() {
    assert_eq!(luxury_price(5, 2, 3, 0), 80);
    assert_eq!(luxury_price(4, 2, 3, 3), 100);
    assert_eq!(luxury_price(0, 0, 1, 5), 0);
    let mut game = trading_game(2);
    let expected = 20;
    assert_eq!(game.resource_value(1, Resource::Wine), expected);
    let wine = Concessions::default().add_resource(Resource::Wine);
    game.diplomacy.deals.income.insert(1, 1000);
    let pay = i32::try_from((expected + 17) / 18).unwrap();
    assert_eq!(
        balance(&game, &gold_each_turn(pay), &wine),
        Some(expected - i64::from(pay) * 18)
    );
}

#[test]
fn luxury_already_held_is_worth_nothing() {
    let game = trading_game(2);
    assert_eq!(game.resource_value(HUMAN, Resource::Wine), 0);
}

#[test]
fn strategic_value_follows_the_units_it_unlocks() {
    let mut game = trading_game(1);
    game.players[1].known.clear();
    let before = game.resource_value(1, Resource::Iron);
    game.players[1].known = Tech::all().collect();
    let after = game.resource_value(1, Resource::Iron);
    assert!(after > before);
    assert_eq!(after % 20, 0);
    assert_eq!(strategic_price(2, 3, 0), 80);
    assert_eq!(strategic_price(3, 3, 3), 240);
}

#[test]
fn bonus_resources_cannot_be_traded() {
    let mut game = trading_game(1);
    for x in [6, 5] {
        road(&mut game, x, 20, Some(HUMAN));
        game.tile_mut(x, 20).resource = Some(Resource::Wheat);
    }
    let wheat = Concessions::default().add_resource(Resource::Wheat);
    assert!(!game.per_turn_terms_valid(HUMAN, 1, &wheat, Pact::Peace));
}

#[test]
fn distrusted_side_can_give_a_stream_but_cannot_buy_immediate_goods_on_credit() {
    let mut game = witnessed_deal();
    game.diplomacy.deals.income.insert(HUMAN, 20);
    game.players[HUMAN].gold = 0;
    game.advance_deals_for(HUMAN);
    assert!(game.promise_distrusted(1, HUMAN));
    let none = Concessions::default();
    assert_eq!(balance(&game, &none, &gold_each_turn(4)), Some(72));
    assert_eq!(balance(&game, &none.set_gold(1), &gold_each_turn(4)), None);
    assert_eq!(balance(&game, &none, &none.set_gold(30)), Some(30));
}

fn market(copies: i32) -> Simulation {
    let mut game = trading_game(copies);
    game.players[HUMAN].control = crate::sim::ControlMode::Ai;
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.players[1].gold = 500;
    game.set_scenario_diplomacy(HUMAN, 1, Pact::Peace, 1, [-24; 2]);
    game.diplomacy.deals.income.insert(HUMAN, 10);
    game.diplomacy.deals.income.insert(1, 10);
    // Equal knowledge leaves no technology business to come first.
    game.players[1].known = game.players[HUMAN].known.clone();
    game
}

#[test]
fn ai_sells_a_spare_luxury_for_gold_per_turn() {
    let mut game = market(2);
    game.advance_proactive_trades_for(HUMAN);
    let deal = game.deals_between(HUMAN, 1).next().unwrap();
    assert_eq!(deal.resources, [vec![Resource::Wine], Vec::new()]);
    assert_eq!(deal.gold_per_turn[0], 0);
    assert!(deal.gold_per_turn[1] > 0);
}

#[test]
fn ai_swaps_spare_luxuries() {
    let mut game = market(2);
    for x in [13, 14] {
        road(&mut game, x, 24, Some(1));
        let tile = game.tile_mut(x, 24);
        tile.terrain = Terrain::Forest;
        tile.resource = Some(Resource::Silk);
    }
    game.advance_proactive_trades_for(HUMAN);
    let deal = game.deals_between(HUMAN, 1).next().unwrap();
    assert_eq!(deal.resources, [vec![Resource::Wine], vec![Resource::Silk]]);
    assert_eq!(deal.gold_per_turn, [0, 0]);
}

#[test]
fn ai_offers_the_human_per_turn_terms_to_accept() {
    let mut game = market(2);
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    // Nothing else to offer first.
    game.players[1].known = game.players[HUMAN].known.clone();
    game.advance_proactive_trades_for(1);
    let offer = game.treaty_offer(1).expect("an offer waits for the human");
    assert!(offer.terms.iter().any(Concessions::has_per_turn));
    assert!(game.deals_between(HUMAN, 1).next().is_none());
    assert!(game.apply(Command::AcceptOffer(1, offer)));
    assert!(game.deals_between(HUMAN, 1).next().is_some());
}

#[test]
fn meeting_lists_spare_resources_only_between_connected_capitals() {
    let mut game = trading_game(2);
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.set_scenario_diplomacy(HUMAN, 1, Pact::Peace, 1, [-24; 2]);
    let view = game.diplomacy_meeting_view(1, None).unwrap();
    assert_eq!(view.sides[0].luxuries, [Resource::Wine]);
    assert!(view.sides[0].strategics.is_empty());
    assert!(view.sides[1].luxuries.is_empty());
    assert_eq!(view.attitude, Attitude::Gracious);
    assert_eq!(view.others, [1]);

    for (x, y) in route_between_capitals(&game) {
        game.tile_mut(x, y).road = false;
    }
    game.ai.advisor_cache.memos().clear_connected_resources();
    let view = game.diplomacy_meeting_view(1, None).unwrap();
    assert!(view.sides[0].luxuries.is_empty());
}

#[test]
fn meeting_lists_running_deals_with_turns_left() {
    let mut game = trading_game(2);
    game.set_scenario_diplomacy(HUMAN, 1, Pact::Peace, 1, [0; 2]);
    game.diplomacy.deals.income.insert(1, 5);
    let mut offer = selling_wine();
    offer.terms[1] = Concessions::default().set_gold_per_turn(5);
    assert!(game.execute_offer(HUMAN, 1, &offer));
    let view = game.diplomacy_meeting_view(1, None).unwrap();
    assert_eq!(view.deals[0].ours, [DealItem::Resource(Resource::Wine)]);
    assert_eq!(view.deals[0].theirs, [DealItem::GoldPerTurn(5)]);
    assert_eq!(view.deals[0].turns_left, DEAL_TURNS);
    game.turn += DEAL_TURNS + 3;
    let view = game.diplomacy_meeting_view(1, None).unwrap();
    assert_eq!(view.deals[0].turns_left, 0);
}

/// We want their spare Wine and have cash and income to offer.
fn asking_for_wine() -> (Simulation, TreatyOffer) {
    let mut game = trading_game(0);
    for x in 13..=14 {
        road(&mut game, x, 24, Some(1));
        game.tile_mut(x, 24).resource = Some(Resource::Wine);
    }
    game.players[HUMAN].known = game.players[1].known.clone();
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.players[HUMAN].gold = 40;
    game.players[1].gold = 500;
    game.diplomacy.deals.income.insert(HUMAN, 20);
    let mut wanted = TreatyOffer::default();
    wanted.terms[1] = wanted.terms[1].add_resource(Resource::Wine);
    (game, wanted)
}

#[test]
fn price_is_enough_to_be_accepted() {
    let (mut game, wanted) = asking_for_wine();
    assert_eq!(game.deal_verdict(1, &wanted), DealVerdict::Strong);
    let price = game.asking_price(1, &wanted).unwrap();
    assert_eq!(game.deal_verdict(1, &price), DealVerdict::Acceptable);
    assert!(game.execute_offer(HUMAN, 1, &price));
}

#[test]
fn only_the_exact_current_counteroffer_can_be_accepted() {
    let (mut game, wanted) = asking_for_wine();
    let quoted = game.asking_price(1, &wanted).unwrap();
    let mut fake = quoted.clone();
    fake.terms[0] = Concessions::default();
    let accept = |price| Command::AcceptCounter(1, Box::new([wanted.clone(), price]));
    assert!(!game.apply(accept(fake)));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    assert!(game.apply(accept(quoted.clone())));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 1);
    assert!(!game.apply(accept(quoted)));
}

#[test]
fn quote_keeps_the_lower_seat_first_even_when_the_viewer_is_second() {
    let mut game = trading_game(2);
    game.players[HUMAN].control = crate::sim::ControlMode::Ai;
    game.players[1].control = crate::sim::ControlMode::Human;
    game.players[1].gold = 1000;
    game.players[1].known = game.players[HUMAN].known.clone();
    assert!(game.set_viewer(1));
    let mut wanted = TreatyOffer::default();
    wanted.terms[0] = wanted.terms[0].add_resource(Resource::Wine);
    let quoted = game.asking_price(HUMAN, &wanted).unwrap();
    assert_eq!(quoted.terms[0], wanted.terms[0]);
    let price = quoted.terms[1].gold;
    assert!(price > 0);
    assert!(game.apply(Command::AcceptCounter(HUMAN, Box::new([wanted, quoted]))));
    assert_eq!(game.players[1].gold, 1000 - price);
}

#[test]
fn a_quote_cannot_outlive_the_resource_sale() {
    let (mut game, wanted) = asking_for_wine();
    let quoted = game.asking_price(1, &wanted).unwrap();
    game.tile_mut(14, 24).resource = None;
    assert!(!game.apply(Command::AcceptCounter(1, Box::new([wanted, quoted]))));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
}

#[test]
fn price_asks_for_no_more_than_we_have() {
    let (game, wanted) = asking_for_wine();
    let price = game.asking_price(1, &wanted).unwrap();
    assert!(price.terms[0].gold <= 40);
    assert!(price.terms[0].gold_per_turn <= 20);
    assert_eq!(price.terms[1], wanted.terms[1]);
}

#[test]
fn price_adds_a_tenth_and_rounds_large_cash_requests_up() {
    let (mut game, wanted) = asking_for_wine();
    game.players[HUMAN].gold = 1000;
    let price = game.asking_price(1, &wanted).unwrap();
    let cost = game.resource_value(HUMAN, Resource::Wine) * game.asking_percent(1, HUMAN) / 100;
    let target = cost + cost / 10;
    let rounded = if target > 25 {
        (target + 9) / 10 * 10
    } else {
        target
    };
    assert_eq!(i64::from(price.terms[0].gold), rounded);
    assert_eq!(price.terms[0].gold_per_turn, 0);
}

#[test]
fn counter_does_not_exchange_cash_for_gold_per_turn() {
    let (mut game, _) = asking_for_wine();
    game.players[HUMAN].gold = 1000;
    let mut wanted = TreatyOffer::default();
    wanted.terms[1].gold = 100;
    assert_eq!(game.asking_price(1, &wanted), None);
}

#[test]
fn offering_wine_can_draw_a_counter_from_the_buyer() {
    let mut game = trading_game(2);
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.players[1].gold = 500;
    game.players[1].known = game.players[HUMAN].known.clone();
    let mut wanted = TreatyOffer::default();
    wanted.terms[0] = wanted.terms[0].add_resource(Resource::Wine);
    let price = game.asking_price(1, &wanted).unwrap();
    assert!(price.terms[1].gold > 0);
    assert_eq!(price.terms[0], wanted.terms[0]);
    assert_eq!(game.players[1].gold, 500);
}

#[test]
fn refused_pact_has_no_price() {
    let (game, _) = asking_for_wine();
    assert!(game.pact_refusal(1, HUMAN, Pact::Peace).is_some());
    let wanted = TreatyOffer {
        pact: Some(Pact::Peace),
        ..TreatyOffer::default()
    };
    assert_eq!(game.asking_price(1, &wanted), None);
    assert_eq!(game.deal_verdict(1, &wanted), DealVerdict::Never);
}

#[test]
fn asking_changes_nothing() {
    let (game, wanted) = asking_for_wine();
    let before = game.encode_campaign().unwrap();
    game.asking_price(1, &wanted);
    game.deal_verdict(1, &wanted);
    assert_eq!(game.encode_campaign().unwrap(), before);
}

#[test]
fn a_resource_keeps_its_value_against_an_immediate_payment() {
    let mut game = trading_game(2);
    game.players[1].gold = 500;
    let lump = Concessions::default().set_gold(30);
    let wine = Concessions::default().add_resource(Resource::Wine);
    assert_eq!(balance(&game, &lump, &wine), Some(-10));
}

#[test]
fn ai_ends_a_deal_once_its_term_is_over() {
    let mut game = witnessed_deal();
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.turn += DEAL_TURNS - 1;
    game.advance_deals_for(1);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 1);
    game.turn += 1;
    game.advance_deals_for(1);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    assert!(!game.promise_distrusted(2, HUMAN));
}

#[test]
fn war_on_a_vassal_breaks_deals_with_its_master() {
    let mut game = witnessed_deal();
    game.players[2].control = crate::sim::ControlMode::Ai;
    game.players[1].known.push(Tech::FEUDALISM);
    for _ in 0..6 {
        game.spawn_unit(1, UnitKind::ModernArmor, 12, 23);
    }
    game.sign_pact(1, 2, Pact::War);
    let terms = VassalTerms {
        master: 1,
        kind: VassalKind::Capitulation,
    };
    let changes = game.plan_vassalage(1, 2, terms).unwrap();
    game.establish_vassalage(1, 2, terms, changes);
    game.sign_pact(HUMAN, 2, Pact::Peace);
    paying_five_if_ended(&mut game);
    assert!(game.cancel_pact(HUMAN, 2));
    assert!(game.at_war(HUMAN, 1));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    assert!(game.promise_distrusted(1, HUMAN));
}

fn paying_five_if_ended(game: &mut Simulation) {
    if game.deals_between(HUMAN, 1).next().is_none() {
        paying_five(game);
    }
}

#[test]
fn a_demand_cannot_take_what_they_lack() {
    let mut game = trading_game(1);
    let mut offer = TreatyOffer::default();
    offer.terms[1] = Concessions::default().set_gold(game.players[1].gold + 1);
    assert!(!game.demand_treaty(1, offer));
}

#[test]
fn one_sided_expiry_checks_actual_lists_at_equality_only() {
    let mut game = trading_game(0);
    game.players[1].control = crate::sim::ControlMode::Human;
    let due = game.add_deal(Deal {
        parties: (HUMAN, 1),
        started: game.turn - DEAL_TURNS,
        // A unilateral embargo binds both, but still leaves one list empty.
        embargo: [vec![2], vec![]],
        ..Default::default()
    });
    let missed = game.add_deal(Deal {
        parties: (HUMAN, 1),
        started: game.turn - DEAL_TURNS - 1,
        gold_per_turn: [0, 1],
        ..Default::default()
    });
    game.advance_deals_for(HUMAN);
    let remaining: Vec<_> = game.deals_between(HUMAN, 1).map(|d| d.id).collect();
    assert!(!remaining.contains(&due));
    assert_eq!(remaining, [missed]);
}

#[test]
fn computer_partners_keep_unequal_gold_but_end_the_whole_alliance_bundle() {
    let mut game = market(0);
    let started = game.turn - DEAL_TURNS;
    let terms = Deal {
        parties: (HUMAN, 1),
        started,
        gold_per_turn: [1, 9],
        ..Default::default()
    };
    let kept = game.add_deal(terms.clone());
    game.add_deal(Deal {
        alliance: vec![2],
        ..terms
    });
    for _ in 0..2 {
        let before = game.players[1].gold;
        game.advance_deals_for(1);
        assert_eq!(game.players[1].gold, before - 9);
        let remaining: Vec<_> = game
            .deals_between(HUMAN, 1)
            .map(|d| (d.id, d.started))
            .collect();
        assert_eq!(remaining, [(kept, started)]);
        game.turn += 1;
    }
}

#[test]
fn computer_importer_reconsiders_when_it_gains_a_domestic_supply() {
    let mut game = market(2);
    game.add_deal(Deal {
        parties: (HUMAN, 1),
        started: game.turn - DEAL_TURNS,
        resources: [vec![Resource::Wine], vec![]],
        gold_per_turn: [0, 1],
        ..Default::default()
    });
    game.players[HUMAN].gold = 100;
    game.advance_deals_for(HUMAN);
    game.advance_deals_for(1);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 1);
    road(&mut game, 13, 24, Some(1));
    game.tile_mut(13, 24).resource = Some(Resource::Wine);
    assert_eq!(game.resource_copies(1, Resource::Wine), 1);
    game.turn += 1;
    game.advance_deals_for(1);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
}

#[test]
fn protection_and_embargo_depend_on_the_reviewing_computers_wars() {
    let mut game = market(0);
    let bundle = Deal {
        parties: (HUMAN, 1),
        started: game.turn - DEAL_TURNS,
        protection: true,
        embargo: [vec![2], vec![]],
        ..Default::default()
    };
    game.set_scenario_diplomacy(1, 2, Pact::War, 1, [0; 2]);
    game.add_deal(bundle.clone());
    game.advance_deals_for(1);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 1);
    game.advance_deals_for(HUMAN);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    game.set_scenario_diplomacy(1, 2, Pact::Peace, 1, [0; 2]);
    game.add_deal(Deal {
        protection: false,
        gold_per_turn: [0, 1],
        ..bundle
    });
    game.advance_deals_for(1);
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
}

#[test]
fn human_terms_are_repriced_without_duplicate_commitments_and_only_one_rejection_per_pass() {
    let mut game = market(0);
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    game.players[HUMAN].gold = 100;
    let started = game.turn - DEAL_TURNS;
    let mut add = |payments| {
        game.add_deal(Deal {
            parties: (HUMAN, 1),
            started,
            gold_per_turn: payments,
            ..Default::default()
        })
    };
    let acceptable = add([6, 1]);
    let first = add([1, 3]);
    let second = add([1, 3]);
    let remaining = |game: &Simulation| {
        game.deals_between(HUMAN, 1)
            .map(|d| (d.id, d.started))
            .collect::<Vec<_>>()
    };
    game.advance_deals_for(HUMAN);
    assert_eq!(
        remaining(&game),
        [(acceptable, started), (first, started), (second, started)]
    );
    game.advance_deals_for(1);
    assert_eq!(remaining(&game), [(acceptable, started), (second, started)]);
    game.turn += 1;
    game.advance_deals_for(1);
    assert_eq!(remaining(&game), [(acceptable, started)]);
}

#[test]
fn exporting_the_last_copy_leaves_only_incoming_trade_usable() {
    let mut game = market(1);
    let export = Deal {
        parties: (HUMAN, 1),
        started: game.turn - DEAL_TURNS,
        resources: [vec![Resource::Wine], vec![]],
        gold_per_turn: [0, 1],
        ..Default::default()
    };
    let import = Deal {
        parties: (HUMAN, 2),
        started: game.turn - DEAL_TURNS,
        resources: [vec![], vec![Resource::Wine]],
        gold_per_turn: [1, 0],
        ..Default::default()
    };
    // Inject the last-copy export directly. New offers still reserve one,
    // and the normal lapse pass checks for resource loss before expiry.
    game.add_deal(export.clone());
    assert!(!game.retained_domestic(HUMAN, Resource::Wine, 1));
    assert!(game.retained_domestic(HUMAN, Resource::Wine, 2));
    assert!(game.ai_ends_expired_deal(HUMAN, 1, &export));
    game.add_deal(import.clone());
    assert!(!game.ai_ends_expired_deal(HUMAN, 1, &export));
    assert!(!game.ai_ends_expired_deal(HUMAN, 2, &import));
    assert_eq!(game.spare_copies(HUMAN, Resource::Wine), 0);
}

#[test]
fn failed_supply_in_a_peace_bundle_makes_the_exporter_declare_war() {
    for disconnected in [false, true] {
        let mut game = trading_game(2);
        let mut terms = selling_wine();
        terms.pact = Some(Pact::Peace);
        game.start_deal(HUMAN, 1, &terms);
        if disconnected {
            for (x, y) in route_between_capitals(&game) {
                game.tile_mut(x, y).road = false;
            }
        } else {
            game.tile_mut(6, 20).road = false;
        }
        game.advance_deals_for(1);
        assert!(game.at_war(HUMAN, 1));
        assert_eq!(
            game.diplomacy.relations[&(HUMAN, 1)].war_aggressor,
            Some(HUMAN)
        );
        assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    }
}

#[test]
fn loss_of_a_resource_after_peace_renewal_opens_does_not_declare_war() {
    let mut game = trading_game(2);
    game.players[1].control = crate::sim::ControlMode::Ai;
    let mut terms = selling_wine();
    terms.pact = Some(Pact::Peace);
    game.start_deal(HUMAN, 1, &terms);
    game.turn += DEAL_TURNS;
    game.advance_deals_for(1);
    assert!(game.renewing_peace(1));
    game.tile_mut(6, 20).road = false;
    game.advance_deals_for(HUMAN);
    assert!(game.renewing_peace(1));
    assert!(!game.at_war(HUMAN, 1));
}

#[test]
fn advisor_bands_keep_equal_thresholds_in_the_lower_band() {
    use DealVerdict::*;
    assert_eq!(DealVerdict::from_price(80, 80), Acceptable);
    assert_eq!(DealVerdict::from_price(71, 80), Insufficient);
    assert_eq!(DealVerdict::from_price(70, 80), Neutral);
    assert_eq!(DealVerdict::from_price(41, 80), Neutral);
    assert_eq!(DealVerdict::from_price(40, 80), Strong);
}

#[test]
fn reputation_requires_an_incoming_promise_and_an_immediate_outlay() {
    let mut game = trading_game(2);
    game.players[1].control = crate::sim::ControlMode::Ai;
    game.diplomacy.deals.income.insert(1, 12);
    game.diplomacy.remember(1, HUMAN, Deed::BrokeDeal);
    let goods = Concessions::default().add_resource(Resource::Wine);
    let stream = gold_each_turn(5);
    // The outgoing stream is larger. Even one gold now creates exposure.
    assert!(balance(&game, &stream, &goods).is_some());
    assert_eq!(balance(&game, &stream.set_gold(1), &goods), None);
    assert!(
        balance(
            &game,
            &stream.set_gold(1),
            &Concessions::default().set_gold(50)
        )
        .is_some()
    );
}

#[test]
fn direct_breach_refuses_even_a_generous_stream_and_hearsay_requires_a_strong_rejection() {
    let (mut game, _) = asking_for_wine();
    game.make_diplomatic_contact(1, 2);
    game.sign_pact(1, 2, Pact::Peace);
    game.diplomacy.remember(2, HUMAN, Deed::BrokeDeal);
    let mut offer = TreatyOffer::default();
    offer.terms[0] = gold_each_turn(1);
    offer.terms[1] = Concessions::default().set_gold(100);
    assert_eq!(game.deal_verdict(1, &offer), DealVerdict::BrokenDeal(2));
    offer.terms[1] = offer.terms[1].set_gold(5);
    assert_eq!(game.deal_verdict(1, &offer), DealVerdict::Neutral);
    offer.terms[0] = gold_each_turn(20);
    assert_eq!(game.deal_verdict(1, &offer), DealVerdict::Acceptable);
    game.diplomacy.remember(1, HUMAN, Deed::BrokeDeal);
    assert_eq!(game.deal_verdict(1, &offer), DealVerdict::BrokenDeal(1));
    offer.terms[1] = Concessions::default();
    assert_eq!(game.deal_verdict(1, &offer), DealVerdict::Acceptable);
}

#[test]
fn military_then_passage_then_credit_in_the_strong_rejection_band() {
    let (mut game, _) = asking_for_wine();
    game.make_diplomatic_contact(1, 2);
    game.sign_pact(1, 2, Pact::Peace);
    game.diplomacy.remember(2, HUMAN, Deed::BrokeDeal);
    game.diplomacy.remember(1, HUMAN, Deed::StruckFromInside);
    game.diplomacy.remember(2, HUMAN, Deed::DesertedUs);
    let none = Concessions::default();
    let passage = none.set_passage(true);
    let refuse = |terms| game.strong_refusal(1, HUMAN, &terms, true);
    assert_eq!(
        refuse([none.clone(), none.clone()]),
        DealVerdict::BrokenDeal(2)
    );
    assert_eq!(
        refuse([passage.clone(), none.clone()]),
        DealVerdict::PassageViolation(1)
    );
    assert_eq!(
        refuse([passage.clone(), none.add_alliance(2)]),
        DealVerdict::MilitaryRetract(2)
    );
    assert_eq!(
        refuse([none.set_protection(true), passage]),
        DealVerdict::MilitaryRetract(2)
    );
}
