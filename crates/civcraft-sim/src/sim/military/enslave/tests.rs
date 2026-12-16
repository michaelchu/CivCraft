use super::*;
use crate::sim::{HUMAN, Pact, Terrain};

/// Fights the same battle `trials` times and returns how many wins of
/// `winner` there were and how many of them made a slave, checking each.
fn slaves(winner: UnitKind, loser: UnitKind, result: UnitKind, attacking: bool) -> (i32, i32) {
    let naval = winner.is_naval();
    let mut game = Simulation::flat_world(if naval {
        Terrain::Sea
    } else {
        Terrain::Grassland
    });
    game.sign_pact(HUMAN, 1, Pact::War);
    let at = (10, 20);
    let next = game.map_wrap.eight_way_neighbor(at.0, at.1, 2).unwrap();
    let (mut wins, mut made) = (0, 0);
    for _ in 0..300 {
        game.units.clear();
        let ours = game.spawn_unit(HUMAN, winner, at.0, at.1);
        let theirs = game.spawn_unit(1, loser, next.0, next.1);
        game.units.iter_mut().find(|u| u.id == theirs).unwrap().hp = 1;
        if attacking {
            game.resolve_combat(ours, theirs, next.0, next.1, None);
        } else {
            game.resolve_combat(theirs, ours, at.0, at.1, None);
        }
        if game.unit_by_id(ours).is_none() || game.unit_by_id(theirs).is_some() {
            continue;
        }
        wins += 1;
        if let Some(slave) = game.units.iter().find(|unit| unit.id != ours) {
            made += 1;
            assert_eq!((slave.owner, slave.kind), (HUMAN, result));
            assert_eq!(slave.nationality, 1);
            // Where the winner fought from, even if it then advanced.
            assert_eq!((slave.x, slave.y), at);
        }
    }
    (wins, made)
}

#[test]
fn one_win_in_three_enslaves_attacking_or_defending() {
    for (winner, loser, result) in [
        (
            UnitKind::JavelinThrower,
            UnitKind::Warrior,
            UnitKind::Worker,
        ),
        (UnitKind::Privateer, UnitKind::Galley, UnitKind::Privateer),
        (UnitKind::ManOWar, UnitKind::Galley, UnitKind::ManOWar),
    ] {
        for attacking in [true, false] {
            let (wins, made) = slaves(winner, loser, result, attacking);
            let rate = f64::from(made) / f64::from(wins);
            assert!(
                wins > 100 && (0.22..0.45).contains(&rate),
                "{winner:?} attacking {attacking}: {made} of {wins}"
            );
        }
    }
    let (_, made) = slaves(
        UnitKind::Swordsman,
        UnitKind::Warrior,
        UnitKind::Worker,
        true,
    );
    assert_eq!(made, 0);
}

#[test]
fn the_owner_is_told_in_civ_iii_words() {
    let mut game = Simulation::flat_world(Terrain::Grassland);
    let winner = game.spawn_unit(HUMAN, UnitKind::JavelinThrower, 10, 20);
    let loser = game.make_unit(UnitId::new(900), 1, UnitKind::Warrior, 12, 20);
    while game.units.len() < 2 {
        game.enslave_after_combat(winner, &loser);
    }
    let notice = game.notifications.last().unwrap();
    assert_eq!(
        notice.text,
        "Your Javelin Thrower enslaved the enemy, creating a new Worker!"
    );
    assert_eq!(notice.script.as_ref().unwrap().tag, "NORM_ENSLAVE");
}
