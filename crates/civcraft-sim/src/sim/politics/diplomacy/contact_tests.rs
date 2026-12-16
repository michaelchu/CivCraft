//! Regression tests for diplomacy behavior, including edge cases and interactions with the simulation.

use super::*;
use crate::rules::engine_rules::ActionId;
use crate::sim::{
    Building, Command, Government, Production, Terrain, UnitKind, offset_native_by_map,
};

#[test]
fn selected_no_diplomacy_effect_blocks_barbarian_meetings_and_contact_timers() {
    let mut game = war_planning_game();
    game.create_city(BARBARIANS, 28, 24);

    assert_eq!(game.player_effect(BARBARIANS, EffectKind::NoDiplomacy), 1);
    assert_eq!(game.player_effect(HUMAN, EffectKind::NoDiplomacy), 0);
    game.make_diplomatic_contact(HUMAN, BARBARIANS);

    assert_eq!(
        game.diplomacy.relations[&(HUMAN, BARBARIANS)].first_contact,
        Some(game.turn)
    );
    assert!(!game.diplomatic_meeting_possible(HUMAN, BARBARIANS));
    assert!(game.at_war(HUMAN, BARBARIANS));
    assert!(game.pact_refusal(HUMAN, BARBARIANS, Pact::Peace).is_some());
}

#[test]
fn diplomatic_contact_is_permanent_after_first_meeting() {
    let mut game = war_planning_game();
    let first = game.diplomacy.relations[&(HUMAN, 1)].first_contact;
    assert!(first.is_some());
    assert!(game.has_contact(HUMAN, 1));
    assert!(game.diplomatic_meeting_possible(HUMAN, 1));
    assert!(game.can_negotiate(1));
    game.diplomacy_test_tick(100);
    assert!(game.has_contact(HUMAN, 1));
    assert!(game.diplomatic_meeting_possible(HUMAN, 1));
    assert!(game.can_negotiate(1));
    assert_eq!(game.diplomacy.relations[&(HUMAN, 1)].first_contact, first);
}

#[test]
fn ordinary_combat_and_city_conquest_do_not_fabricate_incidents() {
    let mut game = war_planning_game();
    let city = game.cities.iter_mut().find(|city| city.owner == 1).unwrap();
    city.size = 3;
    city.buildings
        .retain(|&building| building != Building::PALACE);
    let target = (city.x, city.y);
    let city_id = city.id;
    let origin = offset_native_by_map(target.0, target.1, -1, 0);
    let neighbor = offset_native_by_map(target.0, target.1, 1, 0);
    game.tile_mut(origin.0, origin.1).terrain = Terrain::Grassland;
    game.tile_mut(neighbor.0, neighbor.1).terrain = Terrain::Grassland;
    let defender = game.spawn_unit(1, UnitKind::Warrior, target.0, target.1);
    game.units
        .iter_mut()
        .find(|unit| unit.id == defender)
        .unwrap()
        .hp = 1;
    game.spawn_unit(2, UnitKind::Warrior, neighbor.0, neighbor.1);
    let actor = game.spawn_unit(HUMAN, UnitKind::Swordsman, origin.0, origin.1);
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.pact = Pact::War;
    relation.trust[1] = 0;
    relation.cause_until[1] = 0;
    assert!(!game.diplomacy.relations.contains_key(&(HUMAN, 2)));
    game.set_random_seed(1);
    let attacker = game.unit_by_id(actor).unwrap().clone();
    let defender_id = game
        .best_defender_id(&attacker, target.0, target.1)
        .unwrap();
    let defender = game.unit_by_id(defender_id).unwrap();
    assert!(
        game.action_available_for_unit_against_unit(&attacker, ActionId::Attack, defender)
            .unwrap()
    );
    assert!(game.physical_attack_stack_allowed(&attacker, target.0, target.1));
    assert!(game.apply(Command::move_by_offset(&game, actor, 1, 0)));
    assert_eq!(
        game.cities
            .iter()
            .find(|city| city.id == city_id)
            .unwrap()
            .owner,
        HUMAN
    );
    assert_eq!(game.diplomacy.relations[&(HUMAN, 1)].trust[1], 0);
    assert_eq!(game.diplomacy.relations[&(HUMAN, 1)].cause_until[1], 0);
    // Actual occupation still makes contact with a neighboring third party.
    assert!(game.has_contact(HUMAN, 2));
}

#[test]
fn a_lost_attack_does_not_refresh_contact_without_actual_movement() {
    let mut game = war_planning_game();
    let city = game.cities.iter().find(|city| city.owner == 1).unwrap();
    let target = (city.x, city.y);
    let origin = offset_native_by_map(target.0, target.1, -1, 0);
    game.tile_mut(origin.0, origin.1).terrain = Terrain::Grassland;
    game.spawn_unit(1, UnitKind::Spearman, target.0, target.1);
    let actor = game.spawn_unit(HUMAN, UnitKind::Warrior, origin.0, origin.1);
    game.units
        .iter_mut()
        .find(|unit| unit.id == actor)
        .unwrap()
        .hp = 1;
    let relation = game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap();
    relation.pact = Pact::War;
    relation.trust[1] = 0;
    relation.cause_until[1] = 0;
    relation.first_contact = None;
    game.set_random_seed(1);
    assert!(game.apply(Command::move_by_offset(&game, actor, 1, 0)));
    assert!(game.units.iter().all(|unit| unit.id != actor));
    assert!(!game.has_contact(HUMAN, 1));
    assert_eq!(game.diplomacy.relations[&(HUMAN, 1)].trust[1], 0);
    assert_eq!(game.diplomacy.relations[&(HUMAN, 1)].cause_until[1], 0);
}

#[test]
fn nuclear_actions_apply_selected_success_casus_belli_after_the_blast() {
    for intercepted in [true, false] {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (missile, _, city_id) = game.nuclear_fixture(intercepted);
        let city = game.city_by_id(city_id).unwrap();
        let target = (city.x, city.y);
        let relation = game.diplomacy.relations.entry((HUMAN, 1)).or_default();
        relation.trust[1] = 0;
        relation.cause_until[1] = 0;
        assert!(game.apply(Command::NuclearStrike(missile, target.0, target.1)));
        let relation = &game.diplomacy.relations[&(HUMAN, 1)];
        if intercepted {
            assert_eq!(relation.trust[1], 0);
            assert_eq!(relation.cause_until[1], 0);
            assert_eq!(
                game.cities
                    .iter()
                    .find(|city| city.id == city_id)
                    .unwrap()
                    .size,
                4
            );
        } else {
            // C2C3 grants a casus belli for successful nuclear actions; it
            // does not define a trust penalty or a caught-action consequence.
            assert_eq!(relation.trust[1], 0);
            assert_eq!(relation.cause_until[1], game.turn + 2);
            assert_eq!(
                game.cities
                    .iter()
                    .find(|city| city.id == city_id)
                    .unwrap()
                    .size,
                2
            );
        }
        assert!(game.units.iter().all(|unit| unit.id != missile));
    }
}

#[test]
fn first_contact_skips_the_first_decrement_and_common_allies_start_at_peace() {
    let mut game = war_planning_game();
    game.sign_pact(HUMAN, 2, Pact::Peace);
    game.ally_for_test(HUMAN, 2);
    game.sign_pact(1, 2, Pact::Peace);
    game.ally_for_test(1, 2);
    game.diplomacy.relations.remove(&(HUMAN, 1));
    game.make_diplomatic_contact(HUMAN, 1);
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    assert!(game.has_contact(HUMAN, 1));
    assert!(game.diplomatic_meeting_possible(HUMAN, 1));
}

#[test]
fn observer_incidents_and_offer_cadence_work_together() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.ai_observer_incident_cadence_test();
}

#[test]
fn incident_categories_and_scope_use_native_integer_love() {
    let mut game = war_planning_game();
    for (incident, badness) in [
        (DiplomaticIncident::Snooping, 2),
        (DiplomaticIncident::Theft, 5),
        (DiplomaticIncident::UnitWeakening, 3),
        (DiplomaticIncident::UnitLoss, 5),
        (DiplomaticIncident::CityLoss, 10),
        (DiplomaticIncident::BuildingLoss, 5),
        (DiplomaticIncident::PopulationLoss, 5),
        (DiplomaticIncident::TerrainLoss, 4),
        (DiplomaticIncident::ExtraLoss, 2),
        (DiplomaticIncident::Misc, 1),
    ] {
        game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().trust[1] = 0;
        game.record_diplomatic_incident(HUMAN, Some(1), incident, false);
        assert_eq!(
            game.diplomacy.relations[&(HUMAN, 1)].trust[1],
            -(badness * 1000 / 35) * 10
        );
    }
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().trust[1] = 0;
    game.record_diplomatic_incident(HUMAN, Some(1), DiplomaticIncident::Theft, true);
    assert_eq!(game.diplomacy.relations[&(HUMAN, 1)].trust[1], -2850);
    assert_eq!(game.diplomacy.relations[&(HUMAN, 2)].trust[1], -100);
    game.diplomacy.relations.get_mut(&(HUMAN, 1)).unwrap().trust[1] = 0;
    game.record_diplomatic_incident(HUMAN, Some(1), DiplomaticIncident::Nuclear, false);
    assert_eq!(game.diplomacy.relations[&(HUMAN, 1)].trust[1], -3000);
}

#[test]
fn first_contact_randomizes_each_ai_once_without_changing_human_attitude() {
    let mut game = war_planning_game();
    game.diplomacy.relations.remove(&(1, 2));
    game.make_diplomatic_contact(1, 2);
    let relation = &game.diplomacy.relations[&(1, 2)];
    assert_eq!(relation.first_contact, Some(game.turn));
    assert_eq!(relation.pact, Pact::Peace);
    assert!(
        relation
            .trust
            .iter()
            .all(|&trust| (-20..=20).contains(&trust) && trust % 10 == 0)
    );
    let before = relation.trust;
    let rng = game.random_snapshot();
    game.make_diplomatic_contact(2, 1);
    assert_eq!(game.diplomacy.relations[&(1, 2)].trust, before);
    assert_eq!(game.random_snapshot(), rng);
}

#[test]
fn first_contact_starts_at_peace_without_granting_trust_or_access() {
    let mut game = war_planning_game();
    game.events.clear();
    game.diplomacy.relations.remove(&(HUMAN, 2));

    game.make_diplomatic_contact(HUMAN, 2);

    assert_eq!(game.pact(HUMAN, 2), Pact::Peace);
    assert!(!game.at_war(HUMAN, 2));
    let relation = &game.diplomacy.relations[&(HUMAN, 2)];
    assert_eq!(relation.trust[0], 0);
    assert!((-20..=20).contains(&relation.trust[1]));
    assert_eq!(relation.embassy, [false; 2]);
    assert!(!game.allied(HUMAN, 2));
    assert_eq!(game.events.len(), 1);
    assert!(game.events[0].contains("You have made contact with the"));
    assert!(game.events[0].contains(&game.players[2].name));
    assert!(game.events[0].contains(&game.players[2].leader_name()));

    game.make_diplomatic_contact(2, HUMAN);
    assert_eq!(game.events.len(), 1);

    // Peaceful contact does not prevent a later explicit declaration, and
    // refreshing contact must not silently end that war.
    assert!(game.cancel_pact(HUMAN, 2));
    assert!(game.at_war(HUMAN, 2));
    game.make_diplomatic_contact(2, HUMAN);
    assert!(game.at_war(HUMAN, 2));
}

#[test]
fn a_capital_attack_does_not_guarantee_free_peace_after_twelve_turns() {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.tile_mut(8, 24).terrain = Terrain::Grassland;
    game.create_city(HUMAN, 8, 24);
    let (id, direction) = game.civil_war_test().unwrap();
    assert!(game.negotiate(1, Pact::Peace));
    game.players[HUMAN].government = Government::DESPOTISM;
    assert!(game.cancel_pact(HUMAN, 1));
    assert!(game.apply(Command::MoveByDirection(id, direction)));
    game.end_turn();
    assert!(game.negotiate(1, Pact::Peace));
    game.diplomacy_test_technologies(false);
    // Exercise an established rival ready for another war. Native
    // dai_war_desire deliberately removes its expansion-era appetite
    // when every surviving city builds Settlers (as quiet cities now do).
    // A capital incident alone must not override that source policy.
    let garrisons: Vec<_> = game
        .cities
        .iter_mut()
        .filter(|city| city.owner == 1)
        .map(|city| {
            city.production = Production::Unit(UnitKind::Warrior);
            (city.x, city.y)
        })
        .collect();
    for (x, y) in garrisons {
        game.spawn_unit(1, UnitKind::Warrior, x, y);
    }
    assert!(game.ai_war_desire(1, HUMAN) > 0);
    game.diplomacy_test_tick(12);
    let key = (HUMAN, 1);
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
    assert_eq!(game.pact_offer(1), None);
    assert!(game.diplomacy.relations[&key].trust[1] < 1250);
    assert!(game.ai_war_desire(1, HUMAN) > 0);
}

/// Player 1 and HUMAN have never met; player 1 has a city at `(10, 20)` and the
/// HUMAN one far away. Returns the game and a grassland tile two steps east.
fn unmet_neighbors() -> (Simulation, (i32, i32)) {
    let mut game = Simulation::new(crate::test_support::seeded_map());
    game.units.clear();
    game.cities.clear();
    game.diplomacy.relations.clear();
    let home = (10, 20);
    let near = game.map_wrap.offset(home.0, home.1, 2, 0).unwrap();
    for (x, y) in [home, near, (40, 40)] {
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(x, y).base = None;
        game.tile_mut(x, y).hut = false;
    }
    game.create_city(1, home.0, home.1);
    game.create_city(HUMAN, 40, 40);
    game.diplomacy.relations.clear();
    game.refresh_visibility();
    assert!(!game.has_met(HUMAN, 1));
    (game, near)
}

impl Simulation {
    fn has_met(&self, a: usize, b: usize) -> bool {
        self.diplomacy
            .relations
            .get(&Self::relation_key(a, b))
            .is_some_and(|relation| relation.first_contact.is_some())
    }
}

#[test]
fn seeing_a_unit_two_tiles_away_makes_first_contact_at_peace() {
    let (mut game, near) = unmet_neighbors();
    game.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
    game.refresh_visibility();
    assert!(game.has_met(HUMAN, 1));
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
}

/// `0x56768e`: no unit of theirs is in sight, but one of ours is beside their
/// land. A city in sight, in no one's territory, is not enough.
#[test]
fn a_unit_beside_foreign_land_makes_contact_and_a_city_in_sight_does_not() {
    let (mut game, _) = unmet_neighbors();
    let border = game.map_wrap.offset(10, 20, 4, 0).unwrap();
    for index in 0..game.tiles.len() {
        game.tiles[index].terrain = Terrain::Grassland;
        game.tiles[index].owner = None;
    }
    game.tile_mut(10, 20).terrain = Terrain::Hills;
    let hill = game.map_wrap.offset(10, 20, 2, 0).unwrap();
    game.spawn_unit(HUMAN, UnitKind::Warrior, hill.0, hill.1);
    game.refresh_visibility();
    assert!(game.viewer_sees_at(10, 20));
    assert!(!game.has_met(HUMAN, 1));
    let beside = game.map_wrap.offset(10, 20, 5, 0).unwrap();
    game.tile_mut(border.0, border.1).owner = Some(1);
    game.spawn_unit(HUMAN, UnitKind::Warrior, beside.0, beside.1);
    game.refresh_visibility();
    assert!(game.has_met(HUMAN, 1));
    assert_eq!(game.pact(HUMAN, 1), Pact::Peace);
}

#[test]
fn a_unit_hiding_its_nationality_makes_no_contact() {
    let (mut game, near) = unmet_neighbors();
    for tile in &mut game.tiles {
        tile.owner = None;
    }
    let (x, y) = game.map_wrap.offset(near.0, near.1, 1, 0).unwrap();
    for at in [near, (x, y)] {
        game.tile_mut(at.0, at.1).terrain = Terrain::Coast;
    }
    game.spawn_unit(HUMAN, UnitKind::Privateer, near.0, near.1);
    game.spawn_unit(1, UnitKind::Privateer, x, y);
    game.refresh_visibility();
    assert!(!game.has_met(HUMAN, 1));
}

#[test]
fn a_unit_out_of_sight_makes_no_contact() {
    let (mut game, _) = unmet_neighbors();
    let far = game.map_wrap.offset(10, 20, 8, 0).unwrap();
    game.tile_mut(far.0, far.1).terrain = Terrain::Grassland;
    game.spawn_unit(HUMAN, UnitKind::Warrior, far.0, far.1);
    game.refresh_visibility();
    assert!(!game.has_met(HUMAN, 1));
}

#[test]
fn ranged_units_cannot_strike_a_nation_they_could_not_have_met() {
    // Before contact on sight, a sighted but unmet nation counted as at war,
    // so Artillery, Bombers and the Bombard command could hit it unmet.
    let (mut game, near) = unmet_neighbors();
    game.spawn_unit(1, UnitKind::Artillery, 10, 20);
    let bomber = game.spawn_unit(1, UnitKind::Bomber, 10, 20);
    let target = game.spawn_unit(HUMAN, UnitKind::Warrior, near.0, near.1);
    game.refresh_visibility();
    let hp = game.unit_by_id(target).unwrap().hp;
    game.random.native = None;
    game.random.legacy = 0;
    game.run_ai_player(1);
    let plane = game.unit_by_id(bomber).unwrap().clone();
    game.run_ai_strike_aircraft(&plane);
    assert_eq!(game.unit_by_id(target).map(|unit| unit.hp), Some(hp));
    assert!(!game.at_war(1, HUMAN));

    let (mut game, near) = unmet_neighbors();
    let target = game.spawn_unit(1, UnitKind::Warrior, near.0, near.1);
    let (gx, gy) = game.map_wrap.offset(near.0, near.1, 2, 0).unwrap();
    game.tile_mut(gx, gy).terrain = Terrain::Grassland;
    let gunner = game.spawn_unit(HUMAN, UnitKind::Artillery, gx, gy);
    game.refresh_visibility();
    assert!(!game.apply(Command::Bombard(gunner, near.0, near.1)));
    assert_eq!(
        game.unit_by_id(target).map(|unit| unit.hp),
        Some(UnitKind::Warrior.stats().hp)
    );
}
