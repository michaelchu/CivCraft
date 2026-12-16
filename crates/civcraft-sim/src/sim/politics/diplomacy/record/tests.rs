use super::*;
use crate::sim::diplomacy::deals::Deal;
use crate::sim::diplomacy::war_planning_game;
use crate::sim::{Command, HUMAN, Pact, Terrain, TreatyOffer, UnitKind};

fn held(game: &Simulation, holder: usize, other: usize, deed: Deed) -> i32 {
    game.diplomacy.record(holder, other)[deed]
}

/// A war planning game on open land that nobody owns, where all know all.
fn open_game() -> Simulation {
    let mut game = war_planning_game();
    for tile in &mut game.tiles {
        tile.terrain = Terrain::Grassland;
        tile.owner = None;
    }
    game.make_diplomatic_contact(HUMAN, 2);
    game.make_diplomatic_contact(1, 2);
    game.diplomacy.records.clear();
    game
}

/// The turns until one number is gone, over many pairs of a number of 1.
fn average_life(deed: Deed) -> f64 {
    let mut game = war_planning_game();
    let mut turns = 0;
    let tries = 60;
    for _ in 0..tries {
        game.diplomacy.remember(1, HUMAN, deed);
        while held(&game, 1, HUMAN, deed) > 0 {
            game.fade_records(1);
            turns += 1;
        }
    }
    f64::from(turns) / f64::from(tries)
}

#[test]
fn each_number_fades_at_its_own_pace() {
    for (deed, odds) in [
        (Deed::DeclaredWar, 128.0),
        (Deed::BrokeDeal, 256.0),
        (Deed::DesertedUs, 512.0),
        (Deed::StruckFromInside, 512.0),
        (Deed::SpyCaught, 32.0),
        (Deed::Attacked, 4.0),
        (Deed::Demanded, 64.0),
        (Deed::GaveIn, 32.0),
        (Deed::RefusedDemand, 32.0),
        (Deed::Traded, 16.0),
        (Deed::NukedUs, 1024.0),
        (Deed::NukedOthers, 256.0),
        (Deed::Damage, 2.0),
        (Deed::DeclinedCity, 1024.0),
        (Deed::RazedCity, 1024.0),
        (Deed::KilledCitizens, 128.0),
        (Deed::OrderedOut, 32.0),
    ] {
        let life = average_life(deed) / odds;
        assert!((0.6..1.5).contains(&life), "{deed:?}: {life} of {odds}");
    }
}

/// Gifts lose 10 a turn down to the last 10 or less, which stay; a turn's
/// damage lasts that turn. A person's record fades too, the dead's does not.
#[test]
fn gifts_damage_people_and_the_dead_fade_by_their_own_rules() {
    let mut game = war_planning_game();
    game.diplomacy.remember_many(1, HUMAN, Deed::Gifts, 25);
    game.diplomacy
        .remember_many(1, HUMAN, Deed::DamageThisTurn, 9);
    for left in [15, 5, 5] {
        game.fade_records(1);
        assert_eq!(held(&game, 1, HUMAN, Deed::Gifts), left);
        assert_eq!(held(&game, 1, HUMAN, Deed::DamageThisTurn), 0);
    }
    game.diplomacy.remember_many(HUMAN, 1, Deed::Gifts, 25);
    game.diplomacy.remember_many(HUMAN, 2, Deed::Gifts, 25);
    game.cities.retain(|city| city.owner != 2);
    game.end_turn();
    assert_eq!(held(&game, HUMAN, 1, Deed::Gifts), 15);
    assert_eq!(held(&game, HUMAN, 2, Deed::Gifts), 25);
}

#[test]
fn only_the_victim_remembers_a_declaration_and_a_blow_from_inside() {
    let mut game = open_game();
    game.add_deal(Deal {
        parties: (HUMAN, 1),
        gold_per_turn: [5, 0],
        passage: [false, true],
        started: game.turn,
        ..Default::default()
    });
    let city = game.cities_owned_by(1).next().unwrap();
    let inside = (city.x + 1, city.y);
    game.tile_mut(inside.0, inside.1).owner = Some(1);
    game.spawn_unit(HUMAN, UnitKind::Warrior, inside.0, inside.1);
    game.refresh_visibility();
    assert!(game.cancel_pact(HUMAN, 1));
    for deed in [Deed::DeclaredWar, Deed::StruckFromInside, Deed::BrokeDeal] {
        assert_eq!(held(&game, 1, HUMAN, deed), 1, "{deed:?}");
        assert_eq!(held(&game, HUMAN, 1, deed), 0, "{deed:?}");
        assert_eq!(held(&game, 2, HUMAN, deed), 0, "{deed:?}");
    }
    // Without leave to be there it is only a declaration.
    let mut game = open_game();
    game.tile_mut(inside.0, inside.1).owner = Some(1);
    game.spawn_unit(HUMAN, UnitKind::Warrior, inside.0, inside.1);
    game.refresh_visibility();
    assert!(game.cancel_pact(HUMAN, 1));
    assert_eq!(held(&game, 1, HUMAN, Deed::DeclaredWar), 1);
    assert_eq!(held(&game, 1, HUMAN, Deed::StruckFromInside), 0);
}

#[test]
fn an_attack_on_open_land_counts_for_its_victim_and_the_borders_beside_it() {
    let mut game = open_game();
    let at = (40, 20);
    let (x, y) = game
        .map_wrap
        .eight_way_neighbors(at.0, at.1)
        .next()
        .unwrap();
    game.tile_mut(x, y).owner = Some(2);
    game.remember_attack(HUMAN, Some(1), at);
    assert_eq!(held(&game, 1, HUMAN, Deed::Attacked), 1);
    assert_eq!(held(&game, 2, HUMAN, Deed::Attacked), 1);
    // On owned land only the victim counts it.
    game.tile_mut(at.0, at.1).owner = Some(1);
    game.remember_attack(HUMAN, Some(1), at);
    assert_eq!(held(&game, 1, HUMAN, Deed::Attacked), 2);
    assert_eq!(held(&game, 2, HUMAN, Deed::Attacked), 1);
    // Barbarians hold nothing.
    game.remember_attack(HUMAN, Some(BARBARIANS), at);
    assert_eq!(game.diplomacy.records.len(), 2);
}

#[test]
fn a_fight_and_a_pillage_are_attacks() {
    let mut game = open_game();
    game.sign_pact(HUMAN, 1, Pact::War);
    game.diplomacy.records.clear();
    let at = (40, 20);
    let attacker = game.spawn_unit(HUMAN, UnitKind::Swordsman, at.0 - 1, at.1);
    let defender = game.spawn_unit(1, UnitKind::Warrior, at.0, at.1);
    game.resolve_combat(attacker, defender, at.0, at.1, None);
    assert_eq!(held(&game, 1, HUMAN, Deed::Attacked), 1);
    assert_eq!(held(&game, HUMAN, 1, Deed::Attacked), 0);

    let tile = game.tile_mut(30, 20);
    (tile.owner, tile.road) = (Some(1), true);
    game.finish_pillage(HUMAN, 30, 20, crate::sim::PillageTarget::Road);
    assert_eq!(held(&game, 1, HUMAN, Deed::Attacked), 2);
}

#[test]
fn war_damage_is_held_by_the_sufferer_and_peace_halves_it() {
    let mut game = open_game();
    game.diplomacy.record_war_damage(HUMAN, 1, 9);
    assert!(game.diplomacy.records.is_empty(), "no war, no damage");
    game.sign_pact(HUMAN, 1, Pact::War);
    game.diplomacy.record_war_damage(HUMAN, 1, 9);
    game.diplomacy.record_war_damage(1, HUMAN, 2);
    assert_eq!(held(&game, 1, HUMAN, Deed::Damage), 9);
    assert_eq!(held(&game, 1, HUMAN, Deed::DamageThisTurn), 9);
    assert_eq!(game.diplomacy.excess_damage(1, HUMAN), 7);
    assert_eq!(game.diplomacy.excess_damage(HUMAN, 1), 0);
    game.sign_pact(HUMAN, 1, Pact::Peace);
    assert_eq!(held(&game, 1, HUMAN, Deed::Damage), 4);
    assert_eq!(held(&game, 1, HUMAN, Deed::DamageThisTurn), 0);
}

/// The one asked holds the demand; the one who asked holds the answer.
#[test]
fn a_demand_is_held_by_the_asked_and_its_answer_by_the_asker() {
    for (deed, other) in [
        (Deed::GaveIn, Deed::RefusedDemand),
        (Deed::RefusedDemand, Deed::GaveIn),
    ] {
        let mut game = open_game();
        game.players[1].gold = 20;
        let budget = if deed == Deed::GaveIn { 20 } else { 0 };
        let budgets = &mut game.diplomacy.dealings.budgets;
        budgets.insert((1, HUMAN), budget);
        let mut offer = TreatyOffer::default();
        offer.terms[1].gold = 10;
        assert_eq!(game.demand_treaty(1, offer), deed == Deed::GaveIn);
        assert_eq!(held(&game, 1, HUMAN, Deed::Demanded), 1);
        assert_eq!(held(&game, HUMAN, 1, deed), 1);
        assert_eq!(held(&game, HUMAN, 1, other), 0);
        assert_eq!(held(&game, HUMAN, 1, Deed::Demanded), 0);
    }
}

/// A computer holds what it was given; an exchange counts for both.
#[test]
fn gifts_and_trades_are_held_by_those_they_reached() {
    let mut game = open_game();
    game.players[HUMAN].gold = 100;
    let mut offer = TreatyOffer::default();
    offer.terms[0].gold = 40;
    assert!(game.execute_offer(HUMAN, 1, &offer));
    assert_eq!(held(&game, 1, HUMAN, Deed::Gifts), 40);
    assert_eq!(held(&game, 1, HUMAN, Deed::Traded), 0);
    assert_eq!(held(&game, HUMAN, 1, Deed::Gifts), 0);
    game.players[1].gold = 100;
    offer.terms[1].gold = 30;
    assert!(game.execute_offer(HUMAN, 1, &offer));
    assert_eq!(held(&game, 1, HUMAN, Deed::Gifts), 40);
    assert_eq!(held(&game, 1, HUMAN, Deed::Traded), 1);
    assert_eq!(held(&game, HUMAN, 1, Deed::Traded), 1);
}

#[test]
fn foreign_units_used_up_count_for_their_nation() {
    let mut game = open_game();
    let captive = game.spawn_unit(HUMAN, UnitKind::Worker, 40, 20);
    let own = game.spawn_unit(HUMAN, UnitKind::Worker, 40, 20);
    game.units
        .iter_mut()
        .find(|unit| unit.id == captive)
        .unwrap()
        .nationality = 1;
    for unit_id in [captive, own] {
        assert!(game.apply(Command::Disband {
            unit_id,
            city_id: None,
        }));
    }
    assert_eq!(held(&game, 1, HUMAN, Deed::KilledCitizens), 1);
    assert_eq!(game.diplomacy.records.len(), 1);
}

#[test]
fn barbarians_and_a_nation_itself_hold_nothing() {
    let mut game = open_game();
    for (holder, other) in [(BARBARIANS, 1), (1, BARBARIANS), (1, 1)] {
        game.diplomacy.remember(holder, other, Deed::Attacked);
    }
    assert!(game.diplomacy.records.is_empty());
}

#[test]
fn records_survive_a_save_and_broken_ones_are_refused() {
    let mut game = war_planning_game();
    game.diplomacy.remember(1, HUMAN, Deed::BrokeDeal);
    let path = crate::sim::save::tests::temporary_save("records");
    game.save_campaign(&path).unwrap();
    let loaded = Simulation::load_campaign(&path).unwrap();
    assert_eq!(loaded.diplomacy.records, game.diplomacy.records);
    let record = game.diplomacy.records.get_mut(&(1, HUMAN)).unwrap();
    record[Deed::BrokeDeal] = -1;
    game.save_campaign(&path).unwrap();
    assert!(Simulation::load_campaign(&path).is_err());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn turning_away_an_audience_drops_the_offer() {
    let mut game = war_planning_game();
    let key = Simulation::relation_key(HUMAN, 1);
    game.diplomacy.relations.get_mut(&key).unwrap().offer = Some(TreatyOffer::default());
    assert!(game.apply(Command::RefuseAudience(1)));
    assert!(game.diplomacy.relations[&key].offer.is_none());
    assert!(game.diplomacy.records.is_empty());
    // With nothing on the table there is no audience to refuse.
    assert!(!game.apply(Command::RefuseAudience(1)));
}

#[test]
fn asking_for_talks_with_a_leader_out_of_touch_is_refused_in_civ_iii_words() {
    let mut game = war_planning_game();
    game.diplomacy.relations.clear();
    game.players[1].civilization_id = Some("rome".into());
    assert!(!game.can_negotiate(1), "out of touch");
    let last = game.notifications.last().map_or(0, |notice| notice.id);
    assert!(game.apply(crate::sim::Command::RequestTalks(1)));
    assert_eq!(game.script_tags_since(last), ["NODIPLOMACY"]);
    let notice = game.notifications.last().unwrap();
    assert_eq!(notice.text, "The Romans refused to acknowledge our envoy!");
    assert_eq!(
        notice.script.as_ref().unwrap().values,
        [("$CIVNOUN0".to_owned(), "Romans".to_owned())]
    );
}

#[test]
fn a_leader_we_can_talk_to_is_never_refused_and_barbarians_are_not_asked() {
    let mut game = war_planning_game();
    game.make_diplomatic_contact(HUMAN, 1);
    assert!(game.can_negotiate(1));
    let last = game.notifications.last().map_or(0, |notice| notice.id);
    assert!(!game.apply(crate::sim::Command::RequestTalks(1)));
    assert!(!game.apply(crate::sim::Command::RequestTalks(crate::sim::BARBARIANS)));
    assert!(!game.apply(crate::sim::Command::RequestTalks(HUMAN)));
    assert!(game.script_tags_since(last).is_empty());
}
