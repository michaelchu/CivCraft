use super::*;
use crate::sim::HUMAN;
use crate::sim::diplomacy::war_planning_game;
use crate::sim::diplomacy::{Concessions, TreatyOffer};

/// `0x43a000`: 0 aggression on level 4 asks 8% more, another 8% of the score
/// for a friend and 16% for an enemy.
#[test]
fn attitude_aggression_and_difficulty_set_the_price() {
    assert_eq!(price_percent(0, 4, 0, 100), 108);
    assert_eq!(price_percent(0, 4, -100, 100), 100);
    assert_eq!(price_percent(0, 4, 50, 100), 116);
    assert_eq!(price_percent(2, 4, 100, 100), 148);
    assert_eq!(price_percent(-2, 4, 100, 100), 100);
}

#[test]
fn pacts_and_passage_have_their_worth() {
    // Eight nations, the strongest partner, no pact and no war.
    assert_eq!(pact_value(8, 1, 0, 0), 180);
    assert_eq!(pact_value(8, 1, 1, 2), 1800);
    // (9 - 1) / 4 + 4 * 6 / 10 + 1 = 5.
    assert_eq!(passage_value(8, 1, 6, 10), 100);
}

const FOE: Foe = Foe {
    grudge: 4,
    distance: Some(16),
    restraint: Restraint {
        resource_trade: false,
        shared_enemies: 0,
        overseas: false,
        protected: false,
        our_pact: false,
        common_causes: 0,
        hurt: 0,
    },
};

fn held(change: impl Fn(&mut Restraint)) -> Foe {
    let mut foe = FOE;
    change(&mut foe.restraint);
    foe
}

/// Partner second of eight, an annoying target 16 tiles away:
/// 2 * 7 + 1 + 4 + 4 = 23.
#[test]
fn an_alliance_is_worth_half_to_a_nation_at_peace_and_less_for_each_tie() {
    let value = |foe: Foe, at_war| foe.alliance_value(8, 2, at_war);
    assert_eq!(value(FOE, true), 460);
    assert_eq!(value(held(|r| r.hurt = 3), true), 520);
    assert_eq!(value(FOE, false), 220);
    assert_eq!(value(held(|r| r.resource_trade = true), false), 100);
    assert_eq!(value(held(|r| r.shared_enemies = 2), false), 40);
    assert_eq!(value(held(|r| r.overseas = true), false), 100);
    assert_eq!(value(held(|r| r.protected = true), false), 100);
    assert_eq!(value(held(|r| r.our_pact = true), false), 100);
    assert_eq!(value(held(|r| r.common_causes = 2), false), 60);
    assert_eq!(value(held(|r| r.hurt = 1), false), 100);
}

/// 2 * 7 + 4 + 4 = 22 before the target's garrison.
#[test]
fn the_wish_for_war_counts_weakness_and_ties() {
    let value = |foe: Foe, units, anarchy| foe.war_value(8, 2, units, anarchy, false);
    // Double before trade discounts, so 22 * 2 * 3 / 4 yields 33.
    assert_eq!(
        held(|r| r.resource_trade = true).war_value(8, 2, 3, false, true),
        33
    );
    assert_eq!(value(FOE, 3, false), 22);
    assert_eq!(value(FOE, 2, false), 23);
    assert_eq!(value(FOE, 1, false), 24);
    assert_eq!(value(FOE, 0, true), 27);
    assert_eq!(value(held(|r| r.resource_trade = true), 3, false), 16);
    assert_eq!(value(held(|r| r.shared_enemies = 2), 3, false), 9);
    assert_eq!(value(held(|r| r.overseas = true), 3, false), 11);
    assert_eq!(value(held(|r| r.hurt = 1), 3, false), 11);
    let far = Foe {
        distance: None,
        ..FOE
    };
    assert_eq!(value(far, 3, false), 18);
}

#[test]
fn a_worse_word_adds_to_the_wish_for_war() {
    let words = [
        Attitude::Gracious,
        Attitude::Polite,
        Attitude::Cautious,
        Attitude::Annoyed,
        Attitude::Furious,
    ];
    assert_eq!(words.map(grudge), [0, 1, 2, 4, 8]);
}

/// Four nations that have met and are at peace; the first is a person.
fn peaceful() -> Simulation {
    let mut game = war_planning_game();
    game.players[HUMAN].control = crate::sim::ControlMode::Human;
    for a in 0..3 {
        for b in a + 1..3 {
            game.make_diplomatic_contact(a, b);
            game.sign_pact(a, b, Pact::Peace);
        }
    }
    game
}

#[test]
fn only_a_human_strictly_above_twice_the_runner_up_is_doubled() {
    let mut game = peaceful();
    for (owner, power) in [(HUMAN, 20000), (1, 5000), (2, 10000)] {
        let divisor = game.cities_owned_by(owner).count() as i32 + 1;
        game.players[owner].gold = 0;
        game.players[owner].gold = (power - game.nation_power(owner)) * divisor;
        assert_eq!(game.nation_power(owner), power);
    }
    let ordinary = game.war_value(1, HUMAN);
    assert!(ordinary > 0);
    game.players[HUMAN].gold += game.cities_owned_by(HUMAN).count() as i32 + 1;
    assert_eq!(game.war_value(1, HUMAN), 2 * ordinary);
    game.players[HUMAN].control = game.players[1].control;
    assert_eq!(game.war_value(1, HUMAN), ordinary);
}

#[test]
fn a_nation_hears_of_wrongs_from_those_it_is_not_at_war_with() {
    let mut game = peaceful();
    game.diplomacy.remember_many(2, HUMAN, Deed::BrokeDeal, 2);
    let heard = game.bad_name(1, HUMAN, Deed::BrokeDeal);
    assert_eq!(
        heard,
        Some(BadName {
            victim: 2,
            count: 2
        })
    );
    // Its own memory wins a tie, not against a higher count.
    game.diplomacy.remember(1, HUMAN, Deed::BrokeDeal);
    assert_eq!(game.bad_name(1, HUMAN, Deed::BrokeDeal), heard);
    game.diplomacy.remember(1, HUMAN, Deed::BrokeDeal);
    assert_eq!(
        game.bad_name(1, HUMAN, Deed::BrokeDeal),
        Some(BadName {
            victim: 1,
            count: 2
        })
    );
    // Being deserted itself weighs four times as much.
    game.diplomacy.remember(1, HUMAN, Deed::DesertedUs);
    game.diplomacy.remember_many(2, HUMAN, Deed::DesertedUs, 4);
    let deserted = |game: &Simulation| game.bad_name(1, HUMAN, Deed::DesertedUs).unwrap();
    assert_eq!(deserted(&game).victim, 1);
    game.diplomacy.remember(2, HUMAN, Deed::DesertedUs);
    assert_eq!(deserted(&game).victim, 2);
    // What an enemy says does not count.
    game.sign_pact(1, 2, Pact::War);
    assert_eq!(deserted(&game).victim, 1);
}

#[test]
fn a_bad_name_makes_paying_over_time_dearer_and_its_victim_refuses() {
    let mut game = peaceful();
    let plain = 100 * game.asking_percent(1, HUMAN) / 100;
    assert_eq!(game.full_price(1, HUMAN, 100, true), Some(plain));
    game.diplomacy.remember(2, HUMAN, Deed::BrokeDeal);
    let plain = 100 * game.asking_percent(1, HUMAN) / 100;
    assert_eq!(game.full_price(1, HUMAN, 100, true), Some(5 * plain));
    assert_eq!(game.full_price(1, HUMAN, 100, false), Some(plain));
    assert_eq!(game.full_price(2, HUMAN, 100, true), None);
}

#[test]
fn a_person_with_a_bad_name_pays_more_for_treaties() {
    let mut game = peaceful();
    let pact = |game: &Simulation, seller| game.protection_value(HUMAN, seller);
    let passage = |game: &Simulation, seller| game.right_of_passage_value(HUMAN, seller);
    let (pact_1, passage_1) = (pact(&game, 1), passage(&game, 1));
    let (pact_2, passage_2) = (pact(&game, 2), passage(&game, 2));
    game.diplomacy.remember(2, HUMAN, Deed::DesertedUs);
    game.diplomacy.remember(2, HUMAN, Deed::StruckFromInside);
    assert_eq!(pact(&game, 1), 5 * pact_1);
    assert_eq!(pact(&game, 2), 5 * 16 * pact_2);
    assert_eq!(passage(&game, 1), 5 * passage_1);
    assert_eq!(passage(&game, 2), 5 * 256 * passage_2);
    // A computer pays the plain price whatever its name.
    let computer = game.protection_value(1, 2);
    game.diplomacy.remember(2, 1, Deed::DesertedUs);
    assert_eq!(game.protection_value(1, 2), computer);
}

#[test]
fn passage_is_worth_nothing_to_partners_and_comrades() {
    let mut game = peaceful();
    assert!(game.right_of_passage_value(1, 2) > 0);
    game.sign_pact(HUMAN, 1, Pact::War);
    game.sign_pact(HUMAN, 2, Pact::War);
    assert_eq!(game.right_of_passage_value(1, 2), 0);
}

#[test]
fn an_embargo_is_worth_nothing_during_a_war_with_its_target() {
    let mut game = peaceful();
    game.sign_pact(HUMAN, 1, Pact::War);
    assert_eq!(game.embargo_value(1, 2, HUMAN), 0);
    assert_eq!(game.embargo_value(2, 1, HUMAN), 0);
}

#[test]
fn a_war_waits_out_its_cooldown() {
    let mut game = peaceful();
    game.turn = 100;
    assert!(game.may_attack(1, 2));
    assert!(game.cancel_pact(1, 2));
    let until = |game: &Simulation| (100..).find(|&turn| !game.diplomacy.war_cooldown(1, 2, turn));
    // One declaration: 8 turns. Three: 16.
    assert_eq!(until(&game), Some(108));
    game.diplomacy.remember_many(2, 1, Deed::DeclaredWar, 2);
    game.diplomacy.cool_down_from_war(1, 2, 100);
    assert_eq!(until(&game), Some(116));
    game.sign_pact(1, 2, Pact::Peace);
    assert_eq!(until(&game), Some(108));
    assert!(!game.may_attack(1, 2));
}

/// A person in first place may always be attacked; a partner seldom.
#[test]
fn ties_hold_a_nation_back_but_not_from_the_strongest_person() {
    let mut game = peaceful();
    let pact = Concessions::default().set_protection(true);
    let offer = TreatyOffer {
        terms: [pact.clone(), pact],
        ..TreatyOffer::default()
    };
    game.start_deal(1, 2, &offer);
    game.start_deal(HUMAN, 1, &offer);
    let allowed =
        |game: &mut Simulation, target| (0..300).filter(|_| game.may_attack(1, target)).count();
    assert!((60..140).contains(&allowed(&mut game, 2)));
    for (x, y) in [(4, 10), (6, 10), (8, 10)] {
        game.create_city(HUMAN, x, y);
    }
    for _ in 0..20 {
        game.spawn_unit(HUMAN, crate::sim::UnitKind::ModernArmor, 4, 10);
    }
    assert_eq!(game.power_place(HUMAN), 1);
    assert_eq!(allowed(&mut game, HUMAN), 300);
}

#[test]
fn weighted_witness_ties_keep_the_earlier_seat() {
    let mut game = peaceful();
    for deed in [Deed::DesertedUs, Deed::StruckFromInside] {
        game.diplomacy.remember_many(1, HUMAN, deed, 4);
        game.diplomacy.remember(2, HUMAN, deed);
        assert_eq!(game.bad_name(2, HUMAN, deed).unwrap().victim, 1);
    }
}
