use super::*;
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
    for player in &mut game.players {
        player.ai = false;
    }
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
        id: 0,
        parties: (HUMAN, 1),
        gold_per_turn: [0, 0],
        resources: [resources, Vec::new()],
        started: game.turn,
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
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(
        loaded.deals_between(HUMAN, 1).collect::<Vec<_>>(),
        game.deals_between(HUMAN, 1).collect::<Vec<_>>()
    );
    assert_eq!(loaded.deals_between(HUMAN, 1).count(), 1);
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
    game.deals.income.insert(1, 5);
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
    game.deals.income.insert(HUMAN, 5);
    let mut offer = paying(5);
    offer.terms[1] = Concessions::default().add_technology(Tech::ALPHABET);
    assert!(game.execute_offer(HUMAN, 1, &offer));
    assert!(game.has_tech(HUMAN, Tech::ALPHABET));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 1);
}

#[test]
fn cannot_promise_more_than_spare_income() {
    let mut game = trading_game(1);
    game.deals.income.insert(HUMAN, 5);
    assert!(game.execute_offer(HUMAN, 1, &paying(5)));
    assert_eq!(game.spare_income(HUMAN), 0);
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
    game.deals.income.insert(HUMAN, -999);
    game.end_turn();
    assert_ne!(game.deals.income[&HUMAN], -999);
}
