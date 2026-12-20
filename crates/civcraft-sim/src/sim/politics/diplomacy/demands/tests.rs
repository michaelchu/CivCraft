use super::*;
use crate::sim::diplomacy::war_planning_game;
use crate::sim::{Command, ControlMode, HUMAN};

fn game() -> Simulation {
    let mut game = war_planning_game();
    for player in &mut game.players {
        player.control = ControlMode::Ai;
    }
    game.players[HUMAN].control = ControlMode::Human;
    game.make_diplomatic_contact(HUMAN, 1);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    game.players[HUMAN].gold = 500;
    game.players[1].gold = 1000;
    game
}

#[test]
fn fear_grows_with_a_stronger_neighbor_and_halves_without_one() {
    // Seventh place before the first: 7 / 2 a turn up to ten a city.
    assert_eq!(next_budget(0, false, 3, [7, 1]), 3);
    assert_eq!(next_budget(29, false, 3, [7, 1]), 32);
    assert_eq!(next_budget(32, false, 3, [7, 1]), 32);
    assert_eq!(next_budget(32, true, 3, [7, 1]), 16);
}

fn ask_gold(gold: i32) -> TreatyOffer {
    let mut offer = TreatyOffer::default();
    offer.terms[1].gold = gold;
    offer
}

#[test]
fn a_computer_gives_in_within_its_budget_unless_furious() {
    let mut game = game();
    let worth = |gold: i64| gold * game.asking_percent(1, HUMAN) / 100;
    let budget = (worth(50) + 1) as i32;
    game.diplomacy.dealings.budgets.insert((1, HUMAN), budget);
    let mut furious = game.clone();
    furious.hold_scenario_attitude(1, HUMAN, furious.attitude_limit());
    assert!(!furious.apply(Command::DemandTreaty(1, ask_gold(10))));

    assert!(game.apply(Command::DemandTreaty(1, ask_gold(50))));
    assert_eq!(game.players[1].gold, 950);
    assert_eq!(game.diplomacy.dealings.budgets[&(1, HUMAN)], 1);
    assert!(!game.apply(Command::DemandTreaty(1, ask_gold(50))));
    let held = |holder, other, deed| game.diplomacy.record(holder, other)[deed];
    assert_eq!(held(1, HUMAN, Deed::Demanded), 2);
    assert_eq!(held(HUMAN, 1, Deed::GaveIn), 1);
    assert_eq!(held(HUMAN, 1, Deed::RefusedDemand), 1);
    assert_eq!(held(1, HUMAN, Deed::Gifts), 0);
}

/// The game once computer 1 has asked the person for something.
fn threatened() -> Simulation {
    let mut game = game();
    game.hold_scenario_attitude(1, HUMAN, 1);
    for _ in 0..2000 {
        game.approach_people(1);
    }
    assert!(game.diplomacy.demanding(1, HUMAN));
    game
}

#[test]
fn a_computer_asks_once_in_32_turns() {
    let mut game = threatened();
    let offer = game.treaty_offer(1).unwrap();
    assert_eq!(offer.terms[1], Concessions::default());
    assert_eq!(offer.terms[0].gold, 100);
    let asked = |game: &Simulation| game.diplomacy.record(HUMAN, 1)[Deed::Demanded];
    assert_eq!(asked(&game), 1);
    let before = game.diplomacy.record(1, HUMAN)[Deed::GaveIn];
    assert!(game.apply(Command::AcceptOffer(1, offer)));
    assert_eq!(game.players[HUMAN].gold, 400);
    assert_eq!(game.diplomacy.record(1, HUMAN)[Deed::GaveIn], before + 1);
    assert_eq!(game.diplomacy.record(1, HUMAN)[Deed::Gifts], 0);
    for _ in 0..2000 {
        game.approach_people(1);
    }
    assert_eq!(asked(&game), 1);
    game.turn += TALK_TURNS;
    for _ in 0..2000 {
        game.approach_people(1);
    }
    assert_eq!(asked(&game), 2);
}

#[test]
fn a_gracious_or_hurt_computer_seldom_threatens() {
    let dares = |prepare: fn(&mut Simulation)| {
        let mut game = game();
        prepare(&mut game);
        (0..1000).filter(|_| game.dares_to_demand(1, HUMAN)).count()
    };
    let cross = dares(|game| game.hold_scenario_attitude(1, HUMAN, 1));
    let fond = dares(|game| game.hold_scenario_attitude(1, HUMAN, -10));
    assert!(cross > 4 * fond.max(1), "{cross} against {fond}");
    let hurt = dares(|game| game.diplomacy.remember(1, HUMAN, Deed::Damage));
    assert_eq!(hurt, 0);
}

#[test]
fn turning_a_demand_down_may_mean_war() {
    for refusal in [Command::DeclineOffer, Command::RefuseAudience] {
        let mut game = threatened();
        let mut furious = game.clone();
        let refused = |game: &Simulation| game.diplomacy.record(1, HUMAN)[Deed::RefusedDemand];
        let before = refused(&game);
        assert!(game.apply(refusal(1)));
        assert_eq!(refused(&game), before + 1);
        // A furious nation always answers with war (`0x442940`).
        furious.hold_scenario_attitude(1, HUMAN, furious.attitude_limit());
        assert!(furious.apply(refusal(1)));
        assert!(furious.at_war(HUMAN, 1));
    }
}

#[test]
fn an_ordinary_offer_is_declined_without_offence() {
    let mut game = game();
    game.hold_scenario_attitude(1, HUMAN, game.attitude_limit());
    game.post_treaty_offer((HUMAN, 1), ask_gold(5));
    let before = game.diplomacy.record(1, HUMAN);
    assert!(game.apply(Command::DeclineOffer(1)));
    assert_eq!(game.diplomacy.record(1, HUMAN), before);
    assert!(!game.at_war(HUMAN, 1));
}

#[test]
fn a_caught_spy_or_a_nuclear_strike_provokes_the_furious_only() {
    let mut game = game();
    game.hold_scenario_attitude(1, HUMAN, -game.attitude_limit());
    game.provoke(1, HUMAN);
    assert!(!game.at_war(HUMAN, 1));
    game.hold_scenario_attitude(1, HUMAN, game.attitude_limit());
    game.provoke(1, HUMAN);
    assert!(game.at_war(HUMAN, 1));
}

#[test]
fn nuclear_weapons_are_for_the_hated_and_for_those_who_used_them() {
    let mut game = game();
    game.hold_scenario_attitude(1, HUMAN, 0);
    assert!(!game.would_nuke(1, HUMAN));
    for deed in [Deed::NukedUs, Deed::NukedOthers] {
        let mut struck = game.clone();
        struck.diplomacy.remember(1, HUMAN, deed);
        assert!(struck.would_nuke(1, HUMAN));
    }
    game.hold_scenario_attitude(1, HUMAN, game.attitude_limit());
    assert!(game.would_nuke(1, HUMAN));
}

#[test]
fn a_save_keeps_threats_and_cooldowns() {
    let mut game = threatened();
    game.refresh_demand_budgets(1);
    game.diplomacy.cool_down_from_peace(1, 2, game.turn);
    let path = std::env::temp_dir().join(format!("civcraft-dealings-{}.sav", std::process::id()));
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert!(loaded.diplomacy.demanding(1, HUMAN));
    assert!(loaded.diplomacy.war_cooldown(1, 2, game.turn));
    let (kept, held) = (&loaded.diplomacy.dealings, &game.diplomacy.dealings);
    assert_eq!((&kept.talked, &kept.budgets), (&held.talked, &held.budgets));
}
