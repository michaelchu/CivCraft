//! Air bases, air superiority and raids, from the seat's knowledge only.

use super::super::SeatView;
use super::super::tests::{AGENT, HOME, RIVAL, fogged_world};
use crate::sim::{Base, Command, HUMAN, Pact, Simulation, UnitId, UnitKind};

/// The agent's city at [`HOME`] with a Fighter, a second city three tiles
/// east, an airfield six tiles east that a scout saw and left, and one
/// eight tiles east it never saw. `hidden` puts a rival Warrior on the seen
/// airfield after the scout left; `watched` keeps an agent Warrior beside
/// it, so a rival unit there is in sight.
fn air_world(hidden: bool, watched: bool) -> (Simulation, UnitId, (i32, i32), (i32, i32)) {
    let mut sim = fogged_world();
    sim.create_city(AGENT, HOME.0, HOME.1);
    let second = sim.east_by(HOME, 3);
    sim.create_city(AGENT, second.0, second.1);
    let fighter = sim.spawn_unit(AGENT, UnitKind::Fighter, HOME.0, HOME.1);
    let airfield = sim.east_by(HOME, 6);
    let unseen = sim.east_by(HOME, 9);
    sim.place_structure(Base::Airfield, AGENT, airfield);
    sim.place_structure(Base::Airfield, RIVAL, unseen);
    let beside = sim.east_by(HOME, 7);
    let scout = sim.spawn_unit(AGENT, UnitKind::Warrior, beside.0, beside.1);
    sim.refresh_visibility();
    if !watched {
        sim.units.retain(|unit| unit.id != scout);
    }
    if hidden || watched {
        sim.spawn_unit(RIVAL, UnitKind::Warrior, airfield.0, airfield.1);
    }
    sim.refresh_visibility();
    (sim, fighter, second, airfield)
}

#[test]
fn air_bases_come_from_the_seats_knowledge() {
    let (clear, fighter, second, airfield) = air_world(false, false);
    let (hidden, _, _, _) = air_world(true, false);
    let (watched, _, _, _) = air_world(false, true);
    let range = UnitKind::Fighter.air_stats().rebase_range;
    assert!(range >= 9, "a Fighter rebases at least nine tiles");
    let bases = SeatView::new(&clear, AGENT).air_bases(fighter);
    assert!(bases.contains(&second), "{bases:?}");
    assert!(bases.contains(&airfield), "{bases:?}");
    assert!(!bases.contains(&HOME), "not the base it stands on");
    assert!(
        !bases.contains(&clear.east_by(HOME, 9)),
        "another civilization's airfield is no base"
    );
    // A rival unit on the airfield closes it. The airfield itself shows it to
    // the seat, with or without a guard beside it.
    for game in [&hidden, &watched] {
        let seen = SeatView::new(game, AGENT).air_bases(fighter);
        assert!(
            !seen.contains(&airfield) && seen.contains(&second),
            "{seen:?}"
        );
    }
    // Another nation's aircraft is not the seat's to ask about.
    let mut other = clear.clone();
    other.create_city(RIVAL, 40, 4);
    let theirs = other.spawn_unit(RIVAL, UnitKind::Fighter, 40, 4);
    assert!(SeatView::new(&other, AGENT).air_bases(theirs).is_empty());
}

#[test]
fn air_superiority_is_read_for_own_aircraft_only() {
    let (mut sim, fighter, _, _) = air_world(false, false);
    sim.create_city(RIVAL, 40, 4);
    let theirs = sim.spawn_unit(RIVAL, UnitKind::Fighter, 40, 4);
    assert!(!SeatView::new(&sim, AGENT).on_air_superiority(fighter));
    assert!(sim.apply_for(AGENT, Command::AirSuperiority(fighter)));
    assert!(SeatView::new(&sim, AGENT).on_air_superiority(fighter));
    assert!(sim.apply_for(RIVAL, Command::AirSuperiority(theirs)));
    assert!(!SeatView::new(&sim, AGENT).on_air_superiority(theirs));
}

#[test]
fn raids_are_those_on_the_seat_only() {
    let mut sim = fogged_world();
    let ours = sim.create_city(AGENT, HOME.0, HOME.1);
    let theirs = sim.create_city(HUMAN, 40, 4);
    sim.sign_pact(AGENT, RIVAL, Pact::War);
    sim.turn = 12;
    sim.record_air_threat_contact(AGENT, RIVAL, Some(ours));
    sim.turn = 15;
    sim.record_air_threat_contact(HUMAN, RIVAL, Some(theirs));
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(view.air_raids(), vec![(RIVAL, 12)]);
    assert_eq!(view.city_bombed_turn(ours), Some(12));
    assert_eq!(view.city_bombed_turn(theirs), None, "another nation's city");
}
