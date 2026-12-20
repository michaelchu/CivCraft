use super::super::{Tech, TreatyMap};
use super::*;
use crate::sim::HUMAN;
use crate::sim::diplomacy::deals::Deal;
use crate::sim::diplomacy::record::Deed;
use crate::sim::diplomacy::war_planning_game;
use crate::sim::{Terrain, UnitKind};

/// Players 0, 1 and 2 with cities; 0 and 1 at peace and 1 friendly to 0.
fn game() -> Simulation {
    let mut game = war_planning_game();
    for player in &mut game.players {
        player.control = crate::sim::ControlMode::Ai;
    }
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    game.players[HUMAN].gold = 1_000;
    game.players[1].gold = 1_000;
    game.set_scenario_attitude(HUMAN, 1, -20);
    game.set_scenario_attitude(1, HUMAN, -20);
    // Start with the agreement advances unless testing a specific prerequisite.
    game.grant_scenario_embassy(HUMAN, 1);
    for player in &mut game.players {
        player.known.extend([
            Tech::WRITING,
            Tech::MAP_MAKING,
            Tech::NATIONALISM,
            Tech::PRINTING_PRESS,
        ]);
    }
    game
}

fn introduce(game: &mut Simulation, a: usize, b: usize, pact: Pact) {
    game.make_diplomatic_contact(a, b);
    let relation = game
        .diplomacy
        .relations
        .get_mut(&Simulation::relation_key(a, b))
        .unwrap();
    relation.pact = pact;
    game.set_scenario_attitude(a, b, -20);
    game.set_scenario_attitude(b, a, -20);
}

fn offer(give_human: Concessions, give_ai: Concessions) -> TreatyOffer {
    TreatyOffer {
        terms: [give_human, give_ai],
        ..Default::default()
    }
}

fn run(game: &mut Simulation, deal_offer: &TreatyOffer) -> bool {
    game.execute_offer(HUMAN, 1, deal_offer)
}

#[test]
fn right_of_passage_lets_an_army_rest_in_foreign_land_until_the_deal_ends() {
    let mut game = game();
    let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 11, 23);
    game.tile_mut(11, 24).terrain = Terrain::Grassland;
    game.tile_mut(11, 24).owner = Some(1);
    assert!(game.roads_closed_to(HUMAN, 1));
    let heals = |game: &Simulation| {
        let mut hurt = game.unit_by_id(id).unwrap().clone();
        hurt.hp = 1;
        game.unit_hitpoint_gain_at(&hurt, 11, 24)
    };
    assert_eq!(heals(&game), 0);

    let table = offer(
        Concessions::default().set_gold(100),
        Concessions::default().set_passage(true),
    );
    assert!(run(&mut game, &table));
    assert!(game.diplomacy.passage_granted(1, HUMAN));
    assert!(
        !game.diplomacy.passage_granted(HUMAN, 1),
        "passage is one way"
    );
    assert!(!game.roads_closed_to(HUMAN, 1));
    assert_eq!(heals(&game), 1, "it rests there as on its own land");

    // It cannot be cancelled early; afterwards the army may be asked to leave.
    let deal = game.deals_between(HUMAN, 1).next().unwrap().id;
    assert!(!game.cancel_deal_for(game.player_slot(HUMAN).unwrap(), deal));
    game.unit_by_id(id);
    game.units.iter_mut().find(|u| u.id == id).unwrap().x = 11;
    game.units.iter_mut().find(|u| u.id == id).unwrap().y = 24;
    game.turn += super::super::deals::DEAL_TURNS;
    assert!(game.cancel_deal_for(game.player_slot(HUMAN).unwrap(), deal));
    assert!(!game.diplomacy.passage_granted(1, HUMAN));
    let unit = game.unit_by_id(id).unwrap();
    assert_eq!((unit.x, unit.y), (11, 24), "nobody moves it at once");
}

#[test]
fn right_of_passage_needs_peace_and_cannot_be_given_twice() {
    let mut game = game();
    let table = offer(
        Concessions::default().set_gold(100),
        Concessions::default().set_passage(true),
    );
    game.sign_pact(HUMAN, 1, Pact::War);
    assert!(!run(&mut game, &table));
    game.sign_pact(HUMAN, 1, Pact::Peace);
    assert!(run(&mut game, &table));
    assert!(!run(&mut game, &table), "already granted");
}

#[test]
fn an_ai_never_lets_a_planned_target_in() {
    let mut game = game();
    game.set_scenario_attitude(HUMAN, 1, 20);
    game.set_scenario_attitude(1, HUMAN, 20);
    let table = offer(
        Concessions::default().set_gold(500),
        Concessions::default().set_passage(true),
    );
    assert!(!run(&mut game, &table) || game.diplomacy.passage_granted(1, HUMAN));
}

#[test]
fn mutual_protection_binds_both_sides_or_neither() {
    let mut game = game();
    strengthen(&mut game);
    let one_sided = offer(
        Concessions::default(),
        Concessions::default().set_protection(true),
    );
    assert!(!run(&mut game, &one_sided));
    let both = offer(
        Concessions::default().set_protection(true),
        Concessions::default().set_protection(true),
    );
    assert!(run(&mut game, &both));
    assert!(game.diplomacy.protection_between(HUMAN, 1));
    assert!(!run(&mut game, &both), "one pact at a time");
}

fn protected_game(allied_with_aggressor: bool) -> Simulation {
    let mut game = game();
    introduce(&mut game, HUMAN, 2, Pact::Peace);
    introduce(&mut game, 1, 2, Pact::Peace);
    if allied_with_aggressor {
        game.ally_for_test(1, 2);
    }
    // Player 1 and the human protect each other; 2 will be the aggressor.
    let turn = game.turn;
    game.add_deal(Deal {
        parties: (HUMAN, 1),
        started: turn,
        protection: true,
        ..Default::default()
    });
    game
}

/// Player 2 declares war on the human and attacks it at `at`.
fn strike(game: &mut Simulation, at: (i32, i32)) {
    assert!(game.cancel_pact(2, HUMAN));
    game.remember_attack(2, Some(HUMAN), at);
}

/// Conquests brings the partners in when their partner is attacked on its own
/// land, or an enemy army stands there (`0x5c402e`, `0x50aa39`).
#[test]
fn a_protector_stays_out_until_its_partners_land_is_attacked() {
    let mut game = protected_game(false);
    game.tile_mut(24, 40).owner = None;
    strike(&mut game, (24, 40));
    game.call_for_protection(HUMAN);
    assert!(!game.at_war(2, 1));
    game.tile_mut(9, 20).terrain = Terrain::Grassland;
    game.tile_mut(9, 20).owner = Some(HUMAN);
    game.spawn_unit(2, UnitKind::Warrior, 9, 20);
    game.call_for_protection(HUMAN);
    assert!(game.at_war(2, 1));
}

#[test]
fn an_attacked_nation_calls_its_protector_into_the_war() {
    let mut game = protected_game(false);
    strike(&mut game, (8, 20));
    assert!(game.at_war(2, HUMAN));
    assert!(game.at_war(2, 1), "the protector declares war");
}

#[test]
fn a_protector_allied_to_the_aggressor_stays_out() {
    let mut game = protected_game(true);
    strike(&mut game, (8, 20));
    assert!(game.at_war(2, HUMAN));
    assert!(!game.at_war(2, 1));
}

#[test]
fn no_pact_no_obligation() {
    let mut game = protected_game(false);
    game.diplomacy.deals.deals.clear();
    strike(&mut game, (8, 20));
    assert!(!game.at_war(2, 1));
}

#[test]
fn a_protector_war_does_not_set_off_a_chain() {
    let mut game = protected_game(false);
    // Player 2's own protector is player 3's stand-in: the human's ally 1.
    strike(&mut game, (8, 20));
    let wars = (0..3).filter(|&a| game.at_war(2, a)).count();
    assert_eq!(wars, 2);
}

#[test]
fn a_paid_embargo_blocks_trade_for_both_signatories() {
    let mut game = game();
    introduce(&mut game, 1, 2, Pact::Peace);
    introduce(&mut game, HUMAN, 2, Pact::Peace);
    let table = offer(
        Concessions::default().set_gold(300),
        Concessions::default().add_embargo(2),
    );
    assert!(run(&mut game, &table));
    assert!(game.diplomacy.embargoed(1, 2));
    assert!(game.diplomacy.embargoed(2, 1));
    assert!(game.diplomacy.embargoed(HUMAN, 2));
    assert!(!game.diplomacy.embargoes_target(2, HUMAN));
    assert!(!game.treaty_embargo_targets(HUMAN, 1).contains(&2));

    // Nothing but a treaty of friendship passes between them now.
    let gift = TreatyOffer {
        terms: [Concessions::default().set_gold(10), Concessions::default()],
        ..Default::default()
    };
    assert!(!game.execute_offer(1, 2, &gift));
    assert!(!game.execute_offer(HUMAN, 2, &gift));
}

#[test]
fn cancelling_one_embargo_keeps_another_partners_agreement() {
    let mut game = game();
    introduce(&mut game, HUMAN, 2, Pact::Peace);
    introduce(&mut game, 1, 2, Pact::Peace);
    // A previous partner already binds us against 2.
    game.add_deal(Deal {
        parties: (HUMAN, 3),
        started: game.turn,
        embargo: [Vec::new(), vec![2]],
        ..Default::default()
    });
    let terms = Concessions::default().add_embargo(2);
    assert!(run(&mut game, &offer(terms.clone(), terms)));
    let deal = game.deals_between(HUMAN, 1).next().unwrap();
    assert_eq!(deal.embargo_targets().collect::<Vec<_>>(), [2]);
    let id = deal.id;
    game.turn += crate::sim::diplomacy::deals::DEAL_TURNS;
    let human = game.player_slot(HUMAN).unwrap();
    assert!(game.cancel_deal_for(human, id));
    assert!(game.diplomacy.embargoed(HUMAN, 2));
    assert!(!game.diplomacy.embargoed(1, 2));
    let other = game.deals_between(HUMAN, 3).next().unwrap().id;
    assert!(game.cancel_deal_for(human, other));
    assert!(!game.diplomacy.embargoed(HUMAN, 2));
}

#[test]
fn an_embargo_needs_a_third_nation_the_embargoer_knows() {
    let mut game = game();
    let table = offer(
        Concessions::default().set_gold(300),
        Concessions::default().add_embargo(2),
    );
    assert!(!run(&mut game, &table), "player 1 has never met player 2");
    introduce(&mut game, 1, 2, Pact::Peace);
    game.ally_for_test(1, 2);
    assert!(!run(&mut game, &table), "not against an ally");
    let against_self = offer(
        Concessions::default(),
        Concessions::default().add_embargo(1),
    );
    assert!(!run(&mut game, &against_self));
}

#[test]
fn an_ai_embargoes_an_enemy_for_nothing() {
    let mut game = game();
    introduce(&mut game, 1, 2, Pact::War);
    game.diplomacy
        .relations
        .get_mut(&(1, 2))
        .unwrap()
        .first_contact = Some(1);
    let table = offer(
        Concessions::default(),
        Concessions::default().add_embargo(2),
    );
    assert!(run(&mut game, &table));
}

#[test]
fn war_between_the_partners_ends_passage_protection_and_embargo() {
    let mut game = game();
    introduce(&mut game, 1, 2, Pact::Peace);
    let both = Concessions::default()
        .set_protection(true)
        .set_passage(true);
    let mut table = offer(both.clone(), both.add_embargo(2));
    table.terms[0].gold = 300;
    assert!(run(&mut game, &table));
    assert!(game.deals_between(HUMAN, 1).count() == 1);
    assert!(game.cancel_pact(HUMAN, 1));
    assert_eq!(game.deals_between(HUMAN, 1).count(), 0);
    assert!(!game.diplomacy.embargoed(1, 2));
}

#[test]
fn contact_clause_introduces_a_nation_the_receiver_has_not_met() {
    let mut game = game();
    introduce(&mut game, 1, 2, Pact::Peace);
    assert!(game.contacted_pact(HUMAN, 2).is_none());
    assert_eq!(game.treaty_trade_contacts(1, HUMAN), vec![2]);
    let table = offer(
        Concessions::default().set_gold(100),
        Concessions::default().add_contact(2),
    );
    assert!(run(&mut game, &table));
    assert!(game.contacted_pact(HUMAN, 2).is_some());
    assert!(game.treaty_trade_contacts(1, HUMAN).is_empty());
    assert!(!run(&mut game, &table), "they have already met");
}

#[test]
fn workers_change_hands_but_soldiers_and_cargo_do_not() {
    let mut game = game();
    let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 8, 21);
    let soldier = game.spawn_unit(HUMAN, UnitKind::Warrior, 8, 22);
    assert_eq!(game.treaty_trade_workers(HUMAN, 1), vec![worker]);
    let bad = offer(
        Concessions::default().add_worker(soldier),
        Concessions::default(),
    );
    assert!(!run(&mut game, &bad));
    let stranger = offer(
        Concessions::default(),
        Concessions::default().add_worker(worker),
    );
    assert!(!run(&mut game, &stranger), "not theirs to give");

    let gift = offer(
        Concessions::default().add_worker(worker),
        Concessions::default(),
    );
    assert!(run(&mut game, &gift));
    let moved = game.unit_by_id(worker).unwrap();
    assert_eq!(moved.owner, 1);
    assert!(moved.home_city.is_none());
    assert_eq!(game.unit_by_id(soldier).unwrap().owner, HUMAN);

    game.units
        .iter_mut()
        .find(|u| u.id == worker)
        .unwrap()
        .transport = Some(soldier);
    assert!(
        game.treaty_trade_workers(1, HUMAN).is_empty(),
        "loaded workers stay put"
    );
}

#[test]
fn the_ai_prices_a_worker_it_gives_away() {
    let mut game = game();
    let worker = game.spawn_unit(1, UnitKind::Worker, 12, 25);
    let ask = offer(
        Concessions::default(),
        Concessions::default().add_worker(worker),
    );
    assert!(!run(&mut game, &ask), "free workers are refused");
    let pay = offer(
        Concessions::default().set_gold(500),
        Concessions::default().add_worker(worker),
    );
    assert!(run(&mut game, &pay));
    assert_eq!(game.unit_by_id(worker).unwrap().owner, HUMAN);
}

#[test]
fn a_territory_map_carries_only_the_givers_borders() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.observed_map = Default::default();
    for tile in &mut game.tiles {
        tile.known_by.fill(false);
    }
    for index in 0..game.tiles.len() {
        game.set_viewer_seen(index, false);
    }
    game.tile_mut(10, 24).terrain = Terrain::Grassland;
    game.create_city(1, 10, 24);
    game.refresh_visibility();
    let (inside, outside) = ((11, 24), (9, 24));
    game.tile_mut(inside.0, inside.1).owner = Some(1);
    game.tile_mut(outside.0, outside.1).owner = None;
    assert!(game.tile(inside.0, inside.1).known_by[1]);
    assert!(game.tile(outside.0, outside.1).known_by[1]);
    assert!(!game.tile(inside.0, inside.1).known_by[HUMAN]);

    game.transfer_treaty_map(1, HUMAN, TreatyMap::Territory);
    assert!(game.tile(inside.0, inside.1).known_by[HUMAN]);
    assert!(!game.tile(outside.0, outside.1).known_by[HUMAN]);
    assert_eq!(TreatyMap::ALL.len(), 2);
}

#[test]
fn territory_maps_survive_the_offer_round_trip() {
    let table = offer(
        Concessions::default().set_map(Some(TreatyMap::Territory)),
        Concessions::default()
            .add_embargo(2)
            .add_contact(3)
            .add_worker(UnitId::new(7))
            .set_passage(true),
    );
    let text = serde_json::to_string(&table).unwrap();
    let back: TreatyOffer = serde_json::from_str(&text).unwrap();
    assert_eq!(back, table);
    assert!(table.bundled());
    assert_eq!(
        back.terms[0].maps().collect::<Vec<_>>(),
        [TreatyMap::Territory]
    );
}

#[test]
fn protection_deals_survive_a_save() {
    let mut game = protected_game(false);
    game.add_deal(Deal {
        parties: (HUMAN, 1),
        started: game.turn,
        passage: [true, false],
        embargo: [vec![2], Vec::new()],
        ..Default::default()
    });
    let path = std::env::temp_dir().join(format!("civcraft-clauses-{}.sav", std::process::id()));
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(
        loaded.deals_between(HUMAN, 1).collect::<Vec<_>>(),
        game.deals_between(HUMAN, 1).collect::<Vec<_>>()
    );
    assert!(loaded.diplomacy.embargoes_target(1, 2));
    assert!(loaded.diplomacy.protection_between(HUMAN, 1));
    assert!(loaded.diplomacy.passage_granted(HUMAN, 1));
}

/// Gives the person more power than nation 1, so its pacts are worth more.
fn strengthen(game: &mut Simulation) {
    for _ in 0..10 {
        game.spawn_unit(HUMAN, UnitKind::ModernArmor, 8, 20);
    }
    assert!(game.power_place(HUMAN) < game.power_place(1));
}

/// What `owner` has put on the table for the human, if anything.
fn proposed(game: &mut Simulation) -> Option<TreatyOffer> {
    game.advance_clause_negotiation(1, HUMAN);
    game.diplomacy.relations[&(HUMAN, 1)].offer.clone()
}

#[test]
fn a_computer_player_proposes_pacts_and_does_not_nag() {
    let mut game = game();
    strengthen(&mut game);
    let first = proposed(&mut game).expect("people are asked");
    assert!(
        first.terms.iter().all(Concessions::protection),
        "protection first"
    );
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().offer = None;
    assert_eq!(proposed(&mut game), None, "not again at once");

    let mut game = self::game();
    game.diplomacy.remember(1, HUMAN, Deed::DesertedUs);
    let next = proposed(&mut game).expect("passage remains");
    assert!(next.terms.iter().all(Concessions::passage));
}

#[test]
fn a_computer_player_at_war_asks_for_an_embargo_on_its_enemy() {
    let mut game = game();
    // Without Writing there is no alliance to ask for first.
    for player in &mut game.players {
        player.known.retain(|&tech| tech != Tech::WRITING);
    }
    introduce(&mut game, 1, 2, Pact::War);
    introduce(&mut game, HUMAN, 2, Pact::Peace);
    let offer = proposed(&mut game).expect("an embargo is asked for");
    assert_eq!(offer.terms[0].embargoes(), [2]);
}

#[test]
fn a_planned_war_blocks_proposing_protection_or_passage() {
    let mut game = game();
    game.set_scenario_attitude(HUMAN, 1, 20);
    game.set_scenario_attitude(1, HUMAN, 20);
    // Attitude affects prices. The hard veto is an actual war plan.
    assert!(proposed(&mut game.clone()).is_some());
    game.ai.memory.war_plans.insert((1, HUMAN));
    assert_eq!(proposed(&mut game), None);
}

/// Players 0 and 1 at peace with player 2, all three able to write.
fn alliance_game() -> Simulation {
    let mut game = game();
    introduce(&mut game, 1, 2, Pact::Peace);
    introduce(&mut game, HUMAN, 2, Pact::Peace);
    for owner in [HUMAN, 1] {
        game.players[owner].known.push(Tech::WRITING);
    }
    game
}

fn against(target: usize) -> TreatyOffer {
    let terms = Concessions::default().add_alliance(target);
    offer(terms.clone(), terms)
}

#[test]
fn a_military_alliance_takes_both_partners_to_war_with_its_target() {
    let mut game = alliance_game();
    game.sign_pact(HUMAN, 2, Pact::War);
    let mut deal = against(2);
    deal.terms[0].gold = 600;
    assert!(run(&mut game, &deal));
    assert!(game.at_war(HUMAN, 2) && game.at_war(1, 2));
    assert!(game.diplomacy.allied_against(HUMAN, 1, 2));
    assert!(!run(&mut game, &against(2)), "already signed");
}

#[test]
fn a_military_alliance_binds_both_sides_and_needs_writing() {
    let mut game = alliance_game();
    game.sign_pact(HUMAN, 2, Pact::War);
    game.sign_pact(1, 2, Pact::War);
    let mut one_sided = against(2);
    one_sided.terms[0] = Concessions::default();
    assert!(!run(&mut game, &one_sided));
    game.players[HUMAN].known.clear();
    game.players[1].known.clear();
    assert!(!run(&mut game, &against(2)));
    game.players[HUMAN].known.push(Tech::WRITING);
    assert!(
        run(&mut game, &against(2)),
        "an ally already fighting is glad"
    );
}

#[test]
fn a_separate_peace_breaks_the_alliance_and_is_remembered() {
    let mut game = alliance_game();
    game.sign_pact(HUMAN, 2, Pact::War);
    game.sign_pact(1, 2, Pact::War);
    assert!(run(&mut game, &against(2)));

    game.sign_pact(HUMAN, 2, Pact::Peace);

    assert!(!game.diplomacy.allied_against(HUMAN, 1, 2));
    let record = game.diplomacy.record(1, HUMAN);
    assert_eq!((record[Deed::DesertedUs], record[Deed::BrokeDeal]), (1, 1));
    assert_eq!(game.diplomacy.record(2, HUMAN)[Deed::BrokeDeal], 0);
}

#[test]
fn a_computer_player_at_war_recruits_an_ally() {
    let mut game = alliance_game();
    game.sign_pact(1, 2, Pact::War);
    game.set_scenario_attitude(HUMAN, 2, 20);
    game.set_scenario_attitude(2, HUMAN, 20);
    game.players[1].gold = 5_000;
    game.advance_clause_negotiation(1, HUMAN);
    let offer = game.diplomacy.relations[&(HUMAN, 1)]
        .offer
        .clone()
        .expect("asked");
    assert!(offer.terms.iter().all(|terms| terms.alliances() == [2]));
}

/// `game()` without the embassy between the human and player 1.
fn game_without_embassy() -> Simulation {
    let mut game = game();
    game.diplomacy
        .relations
        .get_mut(&(HUMAN, 1))
        .unwrap()
        .embassy = [false; 2];
    game
}

fn passage_for_gold() -> TreatyOffer {
    offer(
        Concessions::default().set_gold(100),
        Concessions::default().set_passage(true),
    )
}

// Civ III Conquests Civilopedia, GCON_Agreements: agreements are negotiated
// once either civilization has an embassy in the other's capital.
#[test]
fn agreements_need_an_embassy_in_either_capital() {
    let mut game = game_without_embassy();
    strengthen(&mut game);
    assert!(!run(&mut game, &passage_for_gold()));
    let both = Concessions::default().set_protection(true);
    assert!(!run(&mut game, &offer(both.clone(), both.clone())));
    introduce(&mut game, 1, 2, Pact::Peace);
    let embargo = offer(
        Concessions::default().set_gold(300),
        Concessions::default().add_embargo(2),
    );
    assert!(!run(&mut game, &embargo));

    // Their embassy in our capital is enough.
    game.grant_scenario_embassy(1, HUMAN);
    assert!(run(&mut game, &passage_for_gold()));
    assert!(run(&mut game, &offer(both.clone(), both)));
    assert!(run(&mut game, &embargo));
}

#[test]
fn a_military_alliance_needs_an_embassy() {
    let mut game = alliance_game();
    game.diplomacy
        .relations
        .get_mut(&(HUMAN, 1))
        .unwrap()
        .embassy = [false; 2];
    game.sign_pact(HUMAN, 2, Pact::War);
    game.sign_pact(1, 2, Pact::War);
    assert!(!run(&mut game, &against(2)));
    game.grant_scenario_embassy(HUMAN, 1);
    assert!(run(&mut game, &against(2)));
}

// GCON_Agreements: Communications are traded through embassies too.
#[test]
fn an_introduction_needs_an_embassy() {
    let mut game = game_without_embassy();
    introduce(&mut game, 1, 2, Pact::Peace);
    assert!(game.treaty_trade_contacts(1, HUMAN).is_empty());
    let table = offer(
        Concessions::default().set_gold(100),
        Concessions::default().add_contact(2),
    );
    assert!(!run(&mut game, &table));
    game.grant_scenario_embassy(HUMAN, 1);
    assert_eq!(game.treaty_trade_contacts(1, HUMAN), vec![2]);
}

#[test]
fn right_of_passage_requires_map_making_on_either_side() {
    let mut game = game();
    for player in &mut game.players {
        player.known.retain(|&tech| tech != Tech::MAP_MAKING);
    }
    assert!(!run(&mut game, &passage_for_gold()));
    game.players[HUMAN].known.push(Tech::MAP_MAKING);
    assert!(run(&mut game, &passage_for_gold()));
}

#[test]
fn military_alliance_requires_an_existing_war() {
    let game = alliance_game();
    assert!(!game.relational_terms_valid(HUMAN, 1, &against(2).terms[0], Pact::Peace));
}

#[test]
fn communications_require_printing_press_and_cost_more_for_an_advanced_contact() {
    let mut game = game();
    introduce(&mut game, 1, 2, Pact::Peace);
    for player in &mut game.players {
        player.known.clear();
    }
    assert!(game.treaty_trade_contacts(1, HUMAN).is_empty());
    game.players[HUMAN].known.push(Tech::PRINTING_PRESS);
    game.players[2]
        .known
        .extend([Tech::WRITING, Tech::MAP_MAKING, Tech::NATIONALISM]);
    assert_eq!(game.treaty_trade_contacts(1, HUMAN), vec![2]);
    // One city, two more advances and one intermediary.
    assert_eq!(game.contact_worth(HUMAN, 2), 100);
}

#[test]
fn either_side_can_unlock_world_map_trades_without_an_embassy() {
    let mut game = game_without_embassy();
    let terms = Concessions::default().set_map(Some(TreatyMap::World));
    assert!(!game.one_off_relational_terms_valid(1, HUMAN, &terms));
    assert!(!game.diplomacy_meeting_view(1, None).unwrap().sides[1].can_trade_world_map);
    game.players[HUMAN].known.push(Tech::NAVIGATION);
    assert!(game.one_off_relational_terms_valid(1, HUMAN, &terms));
    assert!(game.diplomacy_meeting_view(1, None).unwrap().sides[1].can_trade_world_map);
}

// GCON_Embassies: Nationalism allows Mutual Protection Pacts and Trade
// Embargoes.
#[test]
fn protection_and_embargoes_need_nationalism() {
    let mut game = game();
    strengthen(&mut game);
    introduce(&mut game, 1, 2, Pact::Peace);
    for player in &mut game.players {
        player.known.retain(|&tech| tech != Tech::NATIONALISM);
    }
    let both = Concessions::default().set_protection(true);
    let protection = offer(both.clone(), both);
    let embargo = offer(
        Concessions::default().set_gold(300),
        Concessions::default().add_embargo(2),
    );
    assert!(!run(&mut game, &protection));
    assert!(!run(&mut game, &embargo));

    game.players[1].known.push(Tech::NATIONALISM);
    assert!(run(&mut game, &embargo));
    assert!(run(&mut game, &protection));
}

#[test]
fn the_table_offers_only_the_agreements_the_civs_can_make() {
    let mut game = game_without_embassy();
    let view = game.diplomacy_meeting_view(1, None).unwrap();
    assert!(!view.can_protect);
    assert!(view.sides.iter().all(|side| !side.can_grant_passage));
    game.grant_scenario_embassy(HUMAN, 1);
    let view = game.diplomacy_meeting_view(1, None).unwrap();
    assert!(view.can_protect);
    assert!(view.sides.iter().all(|side| side.can_grant_passage));
}

#[test]
fn city_price_sums_both_nationalities_deposits_and_great_wonders() {
    let mut game = game();
    let mut city = game.cities_owned_by(HUMAN).next().unwrap().clone();
    city.size = 3;
    city.foreign_citizens = vec![(1, 1)];
    city.buildings.clear();
    for (_, _, x, y) in game.map_city_radius(&city) {
        game.tile_mut(x, y).resource = None;
    }
    game.tile_mut(city.x, city.y).resource = Some(crate::sim::Resource::Iron);
    assert_eq!(game.city_clause_value(&city, 1), 860);
    city.buildings.push(crate::sim::Building::PYRAMIDS);
    assert_eq!(game.city_clause_value(&city, 1), 1660);
}

#[test]
fn workers_are_priced_by_nationality_seller_and_income() {
    use crate::sim::TradeShare;
    let mut game = game();
    let human = game.spawn_unit(HUMAN, UnitKind::Worker, 8, 21);
    let ai = game.spawn_unit(1, UnitKind::Worker, 12, 25);
    assert_eq!(game.worker_worth(human, 1), 25);
    assert_eq!(game.worker_worth(ai, HUMAN), 100);
    game.players[HUMAN].rates[TradeShare::Tax] = 100;
    game.players[HUMAN].rates[TradeShare::Science] = 0;
    game.players[HUMAN].researching = Tech::WRITING;
    game.players[HUMAN].known.retain(|&t| t != Tech::WRITING);
    game.diplomacy.record_turn_income(HUMAN, -1);
    for _ in 0..20 {
        game.spawn_unit(HUMAN, UnitKind::Warrior, 8, 21);
    }
    assert_eq!(game.worker_worth(human, 1), 21);
    game.diplomacy.record_turn_income(HUMAN, 0);
    assert_eq!(game.worker_worth(human, 1), 25);
}
