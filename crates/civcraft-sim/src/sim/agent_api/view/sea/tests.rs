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
