use super::*;
use crate::sim::{HUMAN, Terrain, UnitId, UnitKind};

const ATTACKER_AT: (i32, i32) = (10, 20);
const DEFENDER_AT: (i32, i32) = (11, 20);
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
fn a_fast_attacker_can_survive_with_one_hit_point_and_stays_put() {
    let (fled, _, fights) = retreats((UnitKind::Horseman, 1, 3), (UnitKind::Spearman, 1, 3));
    assert!(fled > 0, "no attacker ever retreated in {TRIALS} fights");
    for fight in fights {
        let attacker = fight.attacker.expect("the retreater lives");
        assert_eq!(attacker.hp, 1);
        assert_eq!((attacker.x, attacker.y), ATTACKER_AT);
        assert_eq!(fight.attacker_id, attacker.id);
        let defender = fight.defender.expect("a retreat is not a kill");
        assert_eq!((defender.x, defender.y), DEFENDER_AT);
        assert!(defender.hp > 1);
        assert_eq!((attacker.veteran, defender.veteran), (1, 1), "no promotion");
    }
}

#[test]
fn a_fast_defender_flees_and_the_attacker_takes_its_tile() {
    let (_, fled, fights) = retreats((UnitKind::Legionary, 1, 3), (UnitKind::Horseman, 1, 3));
    assert!(fled > 0, "no defender ever retreated in {TRIALS} fights");
    for fight in fights {
        let defender = fight.defender.expect("the retreater lives");
        // Directly away from the attacker, over open ground.
        assert_eq!((defender.x, defender.y), (12, 20));
        assert_eq!(defender.hp, 1);
        assert!(!defender.moved, "it can still heal this turn");
        let attacker = fight.attacker.expect("the attacker survives");
        assert_eq!((attacker.x, attacker.y), DEFENDER_AT, "it moves in");
        assert_eq!((attacker.veteran, defender.veteran), (1, 1), "no promotion");
    }
}

#[test]
fn a_fortified_defender_is_no_longer_fortified_once_it_has_fled() {
    let mut game = world();
    let attacker = game.spawn_unit(HUMAN, UnitKind::Legionary, ATTACKER_AT.0, ATTACKER_AT.1);
    let horse = game.spawn_unit(1, UnitKind::Horseman, DEFENDER_AT.0, DEFENDER_AT.1);
    let unit = game.units.iter_mut().find(|unit| unit.id == horse).unwrap();
    unit.state = crate::sim::UnitState::Fortified;
    let moves = unit.moves_left;
    let to = game.retreat_destination(game.unit_by_id(horse).unwrap(), ATTACKER_AT);
    let side = RetreatSide::Defender;
    game.apply_retreat(horse, Retreat { side, to });
    let unit = game.unit_by_id(horse).unwrap();
    assert_eq!((unit.x, unit.y), (12, 20));
    assert_ne!(unit.state, crate::sim::UnitState::Fortified);
    assert_eq!(unit.moves_left, moves);
    assert!(game.unit_by_id(attacker).is_some());
}

#[test]
fn a_unit_that_starts_the_battle_at_one_hit_point_never_retreats() {
    let (fled, _, _) = retreats((UnitKind::Horseman, 3, 1), (UnitKind::Spearman, 1, 3));
    assert_eq!(fled, 0);
}

#[test]
fn a_retreat_needs_an_opponent_with_two_hit_points() {
    let (fled, _, _) = retreats((UnitKind::Horseman, 3, 5), (UnitKind::Spearman, 1, 1));
    assert_eq!(fled, 0);
}

/// The defender tries the tile directly away, then one step clockwise, then
/// one counterclockwise, the first without an enemy next to it coming first.
#[test]
fn the_defender_flees_away_from_its_attacker_and_from_other_enemies() {
    let mut game = world();
    game.sign_pact(HUMAN, 1, crate::sim::Pact::War);
    let horse = game.make_unit(
        UnitId::new(900),
        1,
        UnitKind::Horseman,
        DEFENDER_AT.0,
        DEFENDER_AT.1,
    );
    let (away, clockwise, counterclockwise) = ((12, 20), (11, 21), (11, 19));
    let to = |game: &Simulation| game.retreat_destination(&horse, ATTACKER_AT);
    assert_eq!(to(&game), Some(away));
    // An enemy next to the first tile alone, in sight.
    for tile in &mut game.tiles {
        tile.known_by.fill(true);
    }
    let near = game.spawn_unit(HUMAN, UnitKind::Warrior, 13, 20);
    let scout = game.spawn_unit(1, UnitKind::Warrior, 14, 20);
    game.refresh_visibility();
    assert_eq!(to(&game), Some(clockwise));
    game.units
        .retain(|unit| unit.id != near && unit.id != scout);
    // Water, a village, a foreign unit: no way out.
    game.tile_mut(away.0, away.1).terrain = Terrain::Sea;
    assert_eq!(to(&game), Some(clockwise));
    game.tile_mut(clockwise.0, clockwise.1).hut = true;
    assert_eq!(to(&game), Some(counterclockwise));
    game.spawn_unit(2, UnitKind::Warrior, counterclockwise.0, counterclockwise.1);
    assert_eq!(to(&game), None);
}

#[test]
fn a_defender_with_nowhere_to_go_fights_on() {
    let mut game = world();
    for (x, y) in [(12, 20), (11, 21), (11, 19)] {
        game.tile_mut(x, y).terrain = Terrain::Sea;
    }
    for _ in 0..TRIALS {
        let result = duel(
            &mut game,
            (UnitKind::Legionary, 1, 3),
            (UnitKind::Horseman, 1, 3),
        );
        assert!(result.defender.is_none() || result.attacker.is_none());
    }
}

#[test]
fn the_same_seed_gives_the_same_retreats() {
    let run = || {
        let (a, d, _) = retreats((UnitKind::Horseman, 1, 3), (UnitKind::Spearman, 1, 3));
        (a, d)
    };
    assert_eq!(run(), run());
}
