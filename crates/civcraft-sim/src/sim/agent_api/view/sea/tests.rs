//! Cargo and sea safety, from the seat's own state only.

use super::super::SeatView;
use super::super::tests::{AGENT, HOME, RIVAL, fogged_world};
use crate::rules::Tech;
use crate::sim::{Terrain, UnitKind};

#[test]
fn cargo_is_read_for_the_seats_own_ships_only() {
    let mut sim = fogged_world();
    let coast = sim.east_by(HOME, 1);
    sim.tile_mut(coast.0, coast.1).terrain = Terrain::Coast;
    let shore = sim.east_by(HOME, 2);
    sim.tile_mut(shore.0, shore.1).terrain = Terrain::Coast;
    sim.create_city(AGENT, HOME.0, HOME.1);
    let ship = sim.spawn_unit(AGENT, UnitKind::Galleon, HOME.0, HOME.1);
    let soldier = sim.spawn_unit(AGENT, UnitKind::Spearman, HOME.0, HOME.1);
    assert!(sim.board_specific_ship(soldier, ship));
    // A rival ship in sight, carrying a rival soldier.
    let theirs = sim.spawn_unit(RIVAL, UnitKind::Galleon, shore.0, shore.1);
    let passenger = sim.spawn_unit(RIVAL, UnitKind::Spearman, shore.0, shore.1);
    sim.units
        .iter_mut()
        .find(|unit| unit.id == passenger)
        .unwrap()
        .transport = Some(theirs);
    sim.refresh_visibility();
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(view.cargo(ship), vec![soldier]);
    assert_eq!(view.transport_of(soldier), Some(ship));
    assert_eq!(view.transport_of(ship), None);
    assert!(view.cargo(theirs).is_empty(), "a rival's cargo is hidden");
    assert_eq!(view.transport_of(passenger), None);
    assert!(
        view.seen_units().iter().all(|unit| unit.id != passenger),
        "carried units are not seen"
    );
}

#[test]
fn sea_safety_follows_the_seats_own_advances() {
    let mut sim = fogged_world();
    let galley = UnitKind::Galley;
    let early = SeatView::new(&sim, AGENT).sea_safety(galley);
    assert!(!early.sea && !early.ocean, "{early:?}");
    assert!(early.allows(Terrain::Coast) && early.allows(Terrain::Lake));
    // A rival's Astronomy changes nothing for the seat.
    sim.players[RIVAL].known.push(Tech::ASTRONOMY);
    assert_eq!(SeatView::new(&sim, AGENT).sea_safety(galley), early);
    sim.players[AGENT].known.push(Tech::ASTRONOMY);
    let later = SeatView::new(&sim, AGENT).sea_safety(galley);
    assert!(later.sea, "{later:?}");
    // A Galleon never sinks.
    let galleon = SeatView::new(&sim, AGENT).sea_safety(UnitKind::Galleon);
    assert!(galleon.sea && galleon.ocean);
}

#[test]
fn only_a_seats_own_watch_is_reported() {
    let mut sim = fogged_world();
    let ours = sim.spawn_unit(AGENT, UnitKind::Warrior, HOME.0, HOME.1);
    let rival = sim.east_by(HOME, 1);
    let theirs = sim.spawn_unit(RIVAL, UnitKind::Warrior, rival.0, rival.1);
    assert!(!SeatView::new(&sim, AGENT).is_sentry(ours));
    for unit in &mut sim.units {
        unit.state = crate::sim::UnitState::Sentry;
    }
    sim.refresh_visibility();
    let view = SeatView::new(&sim, AGENT);
    assert!(view.is_sentry(ours));
    assert!(!view.is_sentry(theirs));
    assert!(!view.is_sentry(crate::sim::UnitId::new(u32::MAX)));
}

#[test]
fn hidden_coasts_do_not_close_an_agents_diagonal() {
    let mut sim = fogged_world();
    let to = sim.east_by(HOME, 1);
    let kind = UnitKind::Galley;
    for (x, y) in [HOME, to] {
        sim.tile_mut(x, y).terrain = Terrain::Coast;
    }
    assert!(!SeatView::new(&sim, AGENT).sea_corner_blocked(kind, HOME, to));
    sim.spawn_unit(AGENT, kind, HOME.0, HOME.1);
    sim.refresh_visibility();
    assert!(SeatView::new(&sim, AGENT).sea_corner_blocked(kind, HOME, to));
    let flank = sim.map_wrap.eight_way_neighbor(HOME.0, HOME.1, 1).unwrap();
    sim.tile_mut(flank.0, flank.1).terrain = Terrain::Coast;
    sim.refresh_visibility();
    assert!(!SeatView::new(&sim, AGENT).sea_corner_blocked(kind, HOME, to));
}

#[test]
fn a_boarding_preview_keeps_soldiers_out_of_an_unintended_army() {
    let mut sim = fogged_world();
    let coast = sim.east_by(HOME, 1);
    sim.tile_mut(coast.0, coast.1).terrain = Terrain::Coast;
    sim.create_city(AGENT, HOME.0, HOME.1);
    let army = sim.spawn_unit(AGENT, UnitKind::Army, HOME.0, HOME.1);
    let galley = sim.spawn_unit(AGENT, UnitKind::Galley, HOME.0, HOME.1);
    let guard = sim.spawn_unit(AGENT, UnitKind::Spearman, HOME.0, HOME.1);
    let civilian = sim.spawn_unit(AGENT, UnitKind::Settler, HOME.0, HOME.1);
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(view.boarding_target(guard), Some(army));
    assert_eq!(view.boarding_target(civilian), Some(galley));
    assert!(SeatView::new(&sim, RIVAL).boarding_target(guard).is_none());
    assert!(sim.board_specific_ship(civilian, galley));
    assert!(
        SeatView::new(&sim, AGENT)
            .boarding_target(civilian)
            .is_none()
    );
}

#[test]
fn boarding_preview_accounts_for_each_prior_passenger_without_moving_them() {
    let mut sim = fogged_world();
    let coast = sim.east_by(HOME, 1);
    sim.tile_mut(coast.0, coast.1).terrain = Terrain::Coast;
    sim.create_city(AGENT, HOME.0, HOME.1);
    let first = sim.spawn_unit(AGENT, UnitKind::Galley, HOME.0, HOME.1);
    let reserved = sim.spawn_unit(AGENT, UnitKind::Galley, HOME.0, HOME.1);
    let last = sim.spawn_unit(AGENT, UnitKind::Galley, HOME.0, HOME.1);
    let troops = [0; 3].map(|_| sim.spawn_unit(AGENT, UnitKind::Spearman, HOME.0, HOME.1));
    let view = SeatView::new(&sim, AGENT);
    let held = [(first, 1), (first, 1)];
    assert_eq!(
        view.boarding_target_after(troops[1], &held[..1]),
        Some(first)
    );
    assert_eq!(view.boarding_target_after(troops[2], &held), Some(reserved));
    assert_eq!(
        view.boarding_target_after(troops[2], &[(first, 2), (reserved, usize::MAX)]),
        Some(last)
    );
    assert_eq!(
        SeatView::new(&sim, RIVAL).boarding_target_after(troops[2], &held),
        None
    );
    assert!(view.cargo(first).is_empty());
    for &id in &troops[..2] {
        assert!(sim.board_specific_ship(id, first));
    }
    assert_eq!(
        SeatView::new(&sim, AGENT).boarding_target(troops[2]),
        Some(reserved)
    );
}
