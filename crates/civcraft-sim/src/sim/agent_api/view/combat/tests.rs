//! Combat and bombard forecasts use the game's numbers and nothing the seat
//! cannot see.

use super::super::SeatView;
use super::super::tests::{AGENT, HOME, RIVAL, fogged_world};
use super::expected_capped_hits;
use crate::sim::{Building, Simulation, UnitId, UnitKind};

#[test]
fn capped_hits_follow_the_binomial() {
    assert!((expected_capped_hits(3, 0.5, 10) - 1.5).abs() < 1e-12);
    // One shot, capped at nothing: no damage.
    assert_eq!(expected_capped_hits(1, 0.5, 0), 0.0);
    // Two shots at p = 1/2, at most one hit counts: 1 - 1/4.
    assert!((expected_capped_hits(2, 0.5, 1) - 0.75).abs() < 1e-12);
    assert!((expected_capped_hits(2, 1.0, 5) - 2.0).abs() < 1e-12);
}

struct Front {
    sim: Simulation,
    archer: UnitId,
    catapult: UnitId,
    /// The rival's spearman in its city beside the agent's units.
    guard: UnitId,
    /// A rival warrior in the open beside the agent's units.
    scout: UnitId,
    /// A rival warrior two tiles beyond the agent's sight.
    hidden: UnitId,
}

/// The agent's archer and catapult at [`HOME`]; the rival's city one tile
/// east, size 1 with Walls and a spearman, and two warriors. `buildings` adds
/// buildings to the rival city.
fn front(buildings: &[Building]) -> Front {
    let mut sim = fogged_world();
    let city_at = sim.east_by(HOME, 1);
    let city = sim.create_city(RIVAL, city_at.0, city_at.1);
    let index = sim.cities.iter().position(|c| c.id == city).unwrap();
    sim.cities[index].buildings.push(Building::CITY_WALLS);
    sim.cities[index].buildings.extend_from_slice(buildings);
    sim.create_city(AGENT, 40, 4);
    let archer = sim.spawn_unit(AGENT, UnitKind::Archer, HOME.0, HOME.1);
    let catapult = sim.spawn_unit(AGENT, UnitKind::Catapult, HOME.0, HOME.1);
    let guard = sim.spawn_unit(RIVAL, UnitKind::Spearman, city_at.0, city_at.1);
    let open = sim.map_wrap.eight_way_neighbor(HOME.0, HOME.1, 0).unwrap();
    let scout = sim.spawn_unit(RIVAL, UnitKind::Warrior, open.0, open.1);
    let far = sim.east_by(HOME, 6);
    let hidden = sim.spawn_unit(RIVAL, UnitKind::Warrior, far.0, far.1);
    sim.refresh_visibility();
    Front {
        sim,
        archer,
        catapult,
        guard,
        scout,
        hidden,
    }
}

#[test]
fn combat_odds_use_the_games_powers() {
    let front = front(&[]);
    let sim = &front.sim;
    let view = SeatView::new(sim, AGENT);
    let odds = view.combat_odds(front.archer, front.guard).unwrap();
    let archer = sim.unit_by_id(front.archer).unwrap();
    let guard = sim.unit_by_id(front.guard).unwrap();
    assert_eq!(
        odds.attack,
        sim.attack_power_against(archer, guard.x, guard.y)
    );
    assert_eq!(
        odds.defense,
        sim.defense_power_against(guard, guard.x, guard.y, UnitKind::Archer)
    );
    assert_eq!((odds.attacker_hp, odds.defender_hp), (archer.hp, guard.hp));
    assert!(odds.attacker_wins > 0.0 && odds.attacker_wins < 1.0);
    // The other way round: the seen spearman attacking the archer.
    let back = view.combat_odds(front.guard, front.archer).unwrap();
    assert_eq!(
        back.defense,
        sim.defense_power_against(archer, archer.x, archer.y, UnitKind::Spearman)
    );
    // Units out of sight, and two of one side, are not forecast.
    assert_eq!(view.combat_odds(front.archer, front.hidden), None);
    assert_eq!(view.combat_odds(front.hidden, front.archer), None);
    assert_eq!(view.combat_odds(front.archer, front.catapult), None);
}

#[test]
fn hidden_city_buildings_do_not_change_the_forecast() {
    let plain = front(&[]);
    let fortified = front(&[Building::CIVIL_DEFENSE, Building::COASTAL_DEFENSE]);
    let (a, b) = (
        SeatView::new(&plain.sim, AGENT),
        SeatView::new(&fortified.sim, AGENT),
    );
    assert_eq!(
        a.combat_odds(plain.archer, plain.guard),
        b.combat_odds(fortified.archer, fortified.guard)
    );
    assert_eq!(
        a.bombard_odds(plain.catapult, plain.guard),
        b.bombard_odds(fortified.catapult, fortified.guard)
    );
    // The real defence does count Civil Defense, so the view left it out.
    // In a town the Walls everyone sees hide it, so look at a bigger city.
    let mut sim = fortified.sim.clone();
    let guard = sim.unit_by_id(fortified.guard).unwrap().clone();
    let city = sim
        .cities
        .iter_mut()
        .find(|city| (city.x, city.y) == (guard.x, guard.y));
    city.unwrap().size = 7;
    let real = sim.defense_power_against(&guard, guard.x, guard.y, UnitKind::Archer);
    assert!(
        real > SeatView::new(&sim, AGENT)
            .combat_odds(fortified.archer, fortified.guard)
            .unwrap()
            .defense
    );
}

#[test]
fn walls_the_seat_can_see_do_count() {
    let mut walled = front(&[]);
    let city = walled
        .sim
        .cities
        .iter()
        .position(|c| c.owner == RIVAL)
        .unwrap();
    let with_walls = SeatView::new(&walled.sim, AGENT)
        .combat_odds(walled.archer, walled.guard)
        .unwrap();
    walled.sim.cities[city]
        .buildings
        .retain(|&building| building != Building::CITY_WALLS);
    let without = SeatView::new(&walled.sim, AGENT)
        .combat_odds(walled.archer, walled.guard)
        .unwrap();
    assert!(with_walls.defense > without.defense);
}

#[test]
fn bombard_odds_follow_the_shot_rule() {
    let front = front(&[]);
    let sim = &front.sim;
    let view = SeatView::new(sim, AGENT);
    let catapult = sim.unit_by_id(front.catapult).unwrap();
    let scout = sim.unit_by_id(front.scout).unwrap();
    let odds = view.bombard_odds(front.catapult, front.scout).unwrap();
    assert_eq!(
        odds.attack,
        sim.bombard_attack_power(catapult, scout.x, scout.y)
    );
    assert_eq!(
        odds.defense,
        sim.defense_power_against(scout, scout.x, scout.y, UnitKind::Catapult)
    );
    assert_eq!(odds.shots, sim.bombard_shots(catapult));
    assert_eq!(odds.target_chance, 1.0);
    let cap = if odds.lethal { scout.hp } else { scout.hp - 1 };
    let expected = expected_capped_hits(odds.shots, odds.hit_chance, cap);
    assert!((odds.expected_hp_removed - expected).abs() < 1e-12);
    assert!(odds.expected_hp_removed > 0.0);
    // Walls stand in front of a town's garrison against land bombard.
    let walled = view.bombard_odds(front.catapult, front.guard).unwrap();
    assert_eq!(walled.target_chance, 0.0);
    assert_eq!(walled.expected_hp_removed, 0.0);
    // Not for a unit that cannot bombard, nor a target out of sight.
    assert_eq!(view.bombard_odds(front.archer, front.scout), None);
    assert_eq!(view.bombard_odds(front.catapult, front.hidden), None);
}

#[test]
fn an_unwalled_city_shares_its_bombard_shots() {
    let mut front = front(&[]);
    let city = front
        .sim
        .cities
        .iter()
        .position(|c| c.owner == RIVAL)
        .unwrap();
    front.sim.cities[city]
        .buildings
        .retain(|&building| building != Building::CITY_WALLS);
    let at = (front.sim.cities[city].x, front.sim.cities[city].y);
    front.sim.spawn_unit(RIVAL, UnitKind::Warrior, at.0, at.1);
    front.sim.refresh_visibility();
    let odds = SeatView::new(&front.sim, AGENT)
        .bombard_odds(front.catapult, front.guard)
        .unwrap();
    assert!((odds.target_chance - 0.25).abs() < 1e-12);
}

/// What an agent reads of a unit kind's bombard and capture rules is the
/// Civilopedia's: the kind's own rule, the same for every seat and game.
#[test]
fn a_kinds_bombard_figures_are_its_rule() {
    let sim = fogged_world();
    for kind in UnitKind::all() {
        let stats = kind.stats();
        assert_eq!(
            kind.can_bombard(),
            sim.has_bombard_capability(kind),
            "{kind:?}"
        );
        assert_eq!(stats.can_take_city, kind.can_occupy_city(), "{kind:?}");
        if kind.can_bombard() {
            assert_eq!(stats.bombard, kind.bombard_strength(), "{kind:?}");
            assert_eq!(stats.rate_of_fire, kind.bombard_rate(), "{kind:?}");
            assert_eq!(
                stats.bombard_range,
                Simulation::fixed_wing_bombard_range(kind),
                "{kind:?}"
            );
            assert!(stats.bombard > 0 && stats.rate_of_fire > 0 && stats.bombard_range > 0);
        } else {
            assert_eq!(
                (stats.bombard, stats.bombard_range, stats.rate_of_fire),
                (0, 0, 0),
                "{kind:?}"
            );
        }
    }
    // conquests.biq PRTO: Catapult bombard 4, range 1, one shot; it cannot
    // take a city. Artillery bombard 12, range 2, two shots.
    let catapult = UnitKind::Catapult.stats();
    assert_eq!(
        (
            catapult.bombard,
            catapult.bombard_range,
            catapult.rate_of_fire
        ),
        (4, 1, 1)
    );
    assert!(UnitKind::Catapult.can_bombard() && !catapult.can_take_city);
    let artillery = UnitKind::Artillery.stats();
    assert_eq!(
        (
            artillery.bombard,
            artillery.bombard_range,
            artillery.rate_of_fire
        ),
        (12, 2, 2)
    );
    // An Archer's defensive bombard has no range: it does not bombard.
    assert!(!UnitKind::Archer.can_bombard());
    assert!(UnitKind::Swordsman.stats().can_take_city);
    // The advance that unlocks a kind, and whether any civilization builds it.
    assert_eq!(
        UnitKind::Catapult.required_tech(),
        crate::rules::Tech::from_name("Mathematics")
    );
    assert_eq!(UnitKind::Warrior.required_tech(), None);
    assert!(UnitKind::Swordsman.is_common() && UnitKind::Catapult.is_common());
    assert!(!UnitKind::Leader.is_common());
    assert!(!UnitKind::Immortals.is_common());
}
