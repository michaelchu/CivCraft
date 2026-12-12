use super::*;
use crate::sim::{City, CityId, HUMAN, Terrain, UnitId};

const ATTACKER_AT: (i32, i32) = (10, 20);
const DEFENDER_AT: (i32, i32) = (12, 20);
const TRIALS: u32 = 400;

fn world() -> Simulation {
    Simulation::flat_world(Terrain::Grassland)
}

/// Fights one battle on a clean map and returns the surviving state.
struct Duel {
    attacker: Option<Unit>,
    defender: Option<Unit>,
    attacker_id: UnitId,
}

fn duel(
    game: &mut Simulation,
    attacker: (UnitKind, usize, i32),
    defender: (UnitKind, usize, i32),
) -> Duel {
    game.units.clear();
    let attacker_id = game.spawn_unit(HUMAN, attacker.0, ATTACKER_AT.0, ATTACKER_AT.1);
    let defender_id = game.spawn_unit(1, defender.0, DEFENDER_AT.0, DEFENDER_AT.1);
    for (id, (_, rank, hp)) in [(attacker_id, attacker), (defender_id, defender)] {
        let unit = game.units.iter_mut().find(|unit| unit.id == id).unwrap();
        unit.set_experience_rank(rank);
        unit.hp = hp;
    }
    game.resolve_combat(attacker_id, defender_id, DEFENDER_AT.0, DEFENDER_AT.1, None);
    Duel {
        attacker: game.unit_by_id(attacker_id).cloned(),
        defender: game.unit_by_id(defender_id).cloned(),
        attacker_id,
    }
}

/// Counts fights where the loser survived, by side.
fn retreats(
    attacker: (UnitKind, usize, i32),
    defender: (UnitKind, usize, i32),
) -> (u32, u32, Vec<Duel>) {
    let mut game = world();
    let (mut attacker_fled, mut defender_fled) = (0, 0);
    let mut fled = Vec::new();
    for _ in 0..TRIALS {
        let result = duel(&mut game, attacker, defender);
        match (&result.attacker, &result.defender) {
            (Some(a), Some(_)) if a.hp == 1 => {
                attacker_fled += 1;
                fled.push(result);
            }
            (Some(_), Some(d)) if d.hp == 1 => {
                defender_fled += 1;
                fled.push(result);
            }
            _ => {}
        }
    }
    (attacker_fled, defender_fled, fled)
}

#[test]
fn the_chance_is_a_over_d_plus_fifty() {
    // Against a Regular opponent (50) the formula gives the loaded table.
    for (bonus, expected) in [(34, 34), (50, 50), (58, 58), (66, 66)] {
        assert_eq!(retreat_chance_percent(bonus, 50), expected);
    }
    assert_eq!(retreat_chance_percent(66, 34), 78);
    assert_eq!(retreat_chance_percent(34, 66), 29);
    assert_eq!(retreat_chance_percent(0, 50), 0);
    assert_eq!(retreat_chance_percent(100, 0), 100);
}

#[test]
fn only_fast_land_units_with_an_attack_are_fast() {
    for kind in [UnitKind::Horseman, UnitKind::Knight, UnitKind::WarElephant] {
        assert!(kind.is_fast(), "{kind:?}");
    }
    for kind in [
        UnitKind::Warrior,
        UnitKind::Spearman,
        UnitKind::Army,
        UnitKind::Leader,
        UnitKind::Galleon,
        UnitKind::Fighter,
        UnitKind::Settler,
    ] {
        assert!(!kind.is_fast(), "{kind:?}");
    }
}

#[test]
fn a_fast_attacker_can_survive_with_one_hit_point_and_stays_put() {
    // A Regular Horseman with 1 HP against a healthy Spearman loses most
    // rounds; some fights end in a retreat instead of its death.
    let (fled, _, fights) = retreats((UnitKind::Horseman, 1, 1), (UnitKind::Spearman, 1, 3));
    assert!(fled > 0, "no attacker ever retreated in {TRIALS} fights");
    for fight in fights {
        let attacker = fight.attacker.expect("the retreater lives");
        assert_eq!(attacker.hp, 1);
        assert_eq!((attacker.x, attacker.y), ATTACKER_AT);
        let defender = fight.defender.expect("a retreat is not a kill");
        assert_eq!((defender.x, defender.y), DEFENDER_AT);
        assert_eq!(fight.attacker_id, attacker.id);
    }
}

#[test]
fn a_fast_defender_flees_to_a_free_tile_and_the_attacker_does_not_follow() {
    let (_, fled, fights) = retreats((UnitKind::Legionary, 1, 3), (UnitKind::Horseman, 1, 1));
    assert!(fled > 0, "no defender ever retreated in {TRIALS} fights");
    for fight in fights {
        let defender = fight.defender.expect("the retreater lives");
        assert_eq!(defender.hp, 1);
        assert_ne!((defender.x, defender.y), DEFENDER_AT);
        let attacker = fight.attacker.expect("the attacker survives");
        assert_eq!((attacker.x, attacker.y), ATTACKER_AT, "no advance");
        assert_ne!((defender.x, defender.y), (attacker.x, attacker.y));
        let (dx, dy) = (defender.x - DEFENDER_AT.0, defender.y - DEFENDER_AT.1);
        assert!(
            crate::sim::EIGHT_WAY_DIRS.contains(&(dx, dy)),
            "one tile away"
        );
        let (ax, ay) = (defender.x - attacker.x, defender.y - attacker.y);
        assert!(
            !crate::sim::EIGHT_WAY_DIRS.contains(&(ax, ay)),
            "it flees out of the attacker's reach"
        );
    }
}

#[test]
fn a_unit_that_starts_the_battle_at_one_hit_point_may_still_retreat() {
    let (fled, _, _) = retreats((UnitKind::Horseman, 3, 1), (UnitKind::Spearman, 1, 3));
    assert!(fled > 0);
}

#[test]
fn fast_units_never_retreat_from_each_other() {
    let (attacker, defender, _) = retreats((UnitKind::Horseman, 3, 2), (UnitKind::Horseman, 3, 2));
    assert_eq!((attacker, defender), (0, 0));
}

#[test]
fn slow_units_and_ships_never_retreat() {
    let (a, d, _) = retreats((UnitKind::Spearman, 3, 1), (UnitKind::Spearman, 1, 3));
    assert_eq!((a, d), (0, 0));
    let (a, d, _) = retreats((UnitKind::Legionary, 1, 3), (UnitKind::Spearman, 3, 1));
    assert_eq!((a, d), (0, 0));
}

#[test]
fn a_retreat_needs_an_opponent_with_two_hit_points() {
    let (a, _, _) = retreats((UnitKind::Horseman, 3, 1), (UnitKind::Spearman, 1, 1));
    assert_eq!(a, 0);
}

#[test]
fn a_defender_with_no_free_tile_cannot_retreat() {
    let mut game = world();
    // Foreign units fill every tile around the defender.
    let blocked = |game: &mut Simulation| {
        for (dx, dy) in crate::sim::EIGHT_WAY_DIRS {
            let (x, y) = game
                .map_wrap
                .eight_way_offset(DEFENDER_AT.0, DEFENDER_AT.1, dx, dy)
                .unwrap();
            if (x, y) != ATTACKER_AT {
                game.spawn_unit(2, UnitKind::Spearman, x, y);
            }
        }
    };
    for _ in 0..TRIALS {
        game.units.clear();
        let attacker = game.spawn_unit(HUMAN, UnitKind::Legionary, ATTACKER_AT.0, ATTACKER_AT.1);
        let defender = game.spawn_unit(1, UnitKind::Horseman, DEFENDER_AT.0, DEFENDER_AT.1);
        game.units.iter_mut().find(|u| u.id == defender).unwrap().hp = 1;
        blocked(&mut game);
        game.resolve_combat(attacker, defender, DEFENDER_AT.0, DEFENDER_AT.1, None);
        assert!(
            game.unit_by_id(defender).is_none() || game.unit_by_id(attacker).is_none(),
            "the defender had nowhere to go, so a fight ends in a death"
        );
    }
}

#[test]
fn a_city_defender_does_not_retreat() {
    let mut game = world();
    game.cities.push(City::new(
        CityId::new(1),
        1,
        DEFENDER_AT.0,
        DEFENDER_AT.1,
        "Holdfast".to_owned(),
        0,
    ));
    for _ in 0..TRIALS {
        let result = duel(
            &mut game,
            (UnitKind::Legionary, 1, 3),
            (UnitKind::Horseman, 1, 1),
        );
        assert!(
            result.defender.is_none() || result.attacker.is_none(),
            "a city defender fights to the end"
        );
    }
}

#[test]
fn a_retreat_gives_no_promotion_or_leader_roll() {
    let (_, _, fights) = retreats((UnitKind::Legionary, 1, 3), (UnitKind::Horseman, 1, 1));
    for fight in fights {
        let attacker = fight.attacker.unwrap();
        assert_eq!(attacker.veteran, 1, "the attacker was not promoted");
        assert_eq!(fight.defender.unwrap().veteran, 1);
    }
    let mut game = world();
    for _ in 0..TRIALS {
        duel(
            &mut game,
            (UnitKind::Legionary, 1, 3),
            (UnitKind::Horseman, 1, 1),
        );
        assert!(
            game.units.iter().all(|unit| unit.kind != UnitKind::Leader),
            "only a kill rolls for a Leader"
        );
    }
}

#[test]
fn retreat_odds_follow_the_ranks() {
    // Attacker Horseman at 1 HP, its opponent a Spearman. Higher rank
    // retreats more often (rates measured only among fights that reach the
    // lethal round, so compare ranks rather than absolute figures).
    let rate = |rank| {
        let (fled, _, _) = retreats((UnitKind::Horseman, rank, 1), (UnitKind::Spearman, 1, 3));
        fled
    };
    assert!(rate(3) > rate(0), "Elite must retreat more than Conscript");
}

#[test]
fn the_same_seed_gives_the_same_retreats() {
    let run = || {
        let (a, d, _) = retreats((UnitKind::Horseman, 1, 1), (UnitKind::Spearman, 1, 3));
        (a, d)
    };
    assert_eq!(run(), run());
}
