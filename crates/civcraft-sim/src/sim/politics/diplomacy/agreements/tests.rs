use super::*;
use crate::sim::diplomacy::war_planning_game;

/// Each reason to fight on lengthens the odds of peace.
#[test]
fn peace_takes_longer_the_more_there_is_to_fight_for() {
    let none = WarWill::default();
    assert_eq!(none.odds(), 1);
    let odds = |change: fn(&mut WarWill)| {
        let mut will = WarWill {
            aggression: 2,
            ..none
        };
        change(&mut will);
        will.odds()
    };
    assert_eq!(odds(|_| ()), 1);
    assert_eq!(odds(|w| w.alliances = 1), 5);
    assert_eq!(odds(|w| w.small = 2), 3);
    assert_eq!(odds(|w| w.single_war = 2), 3);
    assert_eq!(odds(|w| w.strong = 1), 2);
    assert_eq!(odds(|w| w.even_damage = true), 2);
    assert_eq!(odds(|w| w.fresh = 2), 5);
    assert_eq!(odds(|w| w.marching = 1), 3);
    assert_eq!(odds(|w| w.same_continent = true), 3);
    assert_eq!(odds(|w| w.aggression = -4), 1);
}

#[test]
fn the_side_that_gains_more_pays_the_difference() {
    assert_eq!(payment(100, 100, 0), Some(0));
    assert_eq!(payment(90, 100, 500), None);
    assert_eq!(payment(130, 100, 50), Some(30));
    // Up to twice its gold; it then pays all it has.
    assert_eq!(payment(200, 100, 50), Some(50));
    assert_eq!(payment(201, 100, 50), None);
}

fn two_computers(pact: Pact) -> Simulation {
    let mut game = war_planning_game();
    for player in &mut game.players {
        player.control = crate::sim::ControlMode::Ai;
    }
    game.make_diplomatic_contact(1, 2);
    game.sign_pact(1, 2, pact);
    game
}

#[test]
fn computers_make_peace_only_after_the_cooldown() {
    let mut game = two_computers(Pact::Peace);
    assert!(game.cancel_pact(1, 2));
    for _ in 0..200 {
        game.settle_with_computers(1);
    }
    assert!(game.at_war(1, 2));
    game.turn += 8;
    for _ in 0..500 {
        game.settle_with_computers(1);
    }
    assert!(!game.at_war(1, 2));
}

#[test]
fn computers_exchange_passage_unless_furious_or_betrayed() {
    let signed = |prepare: fn(&mut Simulation)| {
        let mut game = two_computers(Pact::Peace);
        game.grant_scenario_embassy(1, 2);
        for owner in [1, 2] {
            game.players[owner].known.push(crate::sim::Tech::MAP_MAKING);
        }
        prepare(&mut game);
        for _ in 0..100 {
            game.settle_with_computers(1);
        }
        game.diplomacy.passage_granted(1, 2) && game.diplomacy.passage_granted(2, 1)
    };
    assert!(signed(|_| ()));
    assert!(!signed(|game| game.hold_scenario_attitude(
        1,
        2,
        game.attitude_limit()
    )));
    assert!(!signed(|game| game.diplomacy.remember(
        1,
        2,
        Deed::StruckFromInside
    )));
}

#[test]
fn computers_record_joint_embargoes_on_both_sides() {
    let mut game = two_computers(Pact::Peace);
    game.grant_scenario_embassy(1, 2);
    game.make_diplomatic_contact(1, 0);
    game.make_diplomatic_contact(2, 0);
    game.sign_pact(1, 0, Pact::War);
    game.sign_pact(2, 0, Pact::Peace);
    for owner in [1, 2] {
        game.players[owner]
            .known
            .push(crate::sim::Tech::NATIONALISM);
        game.players[owner].gold = 500;
    }
    for _ in 0..500 {
        game.settle_agreements(1, 2);
        if game
            .deals_between(1, 2)
            .any(|deal| deal.embargo_targets().any(|target| target == 0))
        {
            break;
        }
    }
    let deal = game
        .deals_between(1, 2)
        .find(|deal| deal.embargo_targets().any(|target| target == 0))
        .expect("computers should sign an embargo against their enemy");
    assert!(deal.embargo[0].contains(&0));
    assert!(deal.embargo[1].contains(&0));
}
