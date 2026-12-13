//! Diplomacy and civilizations as the seat knows them.

use super::super::SeatView;
use super::super::tests::{AGENT, RIVAL, fogged_world};
use crate::rules::native::CivTrait;
use crate::sim::{HUMAN, Pact, Simulation};

/// Seat 1 (the agent), seat 2 (Rome) and seat 0, each with a city far
/// apart, nobody met.
fn world() -> Simulation {
    let mut sim = fogged_world();
    for (owner, x) in [(HUMAN, 4), (AGENT, 20), (RIVAL, 36)] {
        sim.create_city(owner, x, 10);
    }
    sim.diplomacy.relations.clear();
    sim.players[RIVAL].civilization_id = Some("rome".to_owned());
    sim
}

#[test]
fn nothing_is_known_of_nations_not_met() {
    let sim = world();
    let view = SeatView::new(&sim, AGENT);
    assert!(view.rivals_met().is_empty());
    assert!(view.relations().is_empty());
    assert!(view.deals().is_empty());
    assert_eq!(view.civilization(RIVAL), None);
    assert_eq!(view.pact_between(AGENT, RIVAL), None);
    assert_eq!(view.pact_between(RIVAL, HUMAN), None);
    // Its own civilization it knows.
    assert_eq!(view.civilization(AGENT).unwrap().owner, AGENT);
}

#[test]
fn a_met_rival_shows_its_pact_civilization_and_traits() {
    let mut sim = world();
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
    sim.grant_scenario_embassy(AGENT, RIVAL);
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(view.rivals_met(), vec![RIVAL]);
    let relation = &view.relations()[0];
    assert_eq!(relation.rival, RIVAL);
    assert_eq!(relation.pact, Pact::Peace);
    assert!(relation.our_embassy && !relation.their_embassy && !relation.allied);
    assert_eq!(view.pact_between(AGENT, RIVAL), Some(Pact::Peace));
    let rome = view.civilization(RIVAL).unwrap();
    assert_eq!(rome.civilization_id.as_deref(), Some("rome"));
    assert_eq!(
        rome.traits,
        vec![CivTrait::Commercial, CivTrait::Militaristic]
    );
}

#[test]
fn rivals_dealings_are_known_only_between_nations_met() {
    let mut sim = world();
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
    sim.set_scenario_diplomacy(RIVAL, HUMAN, Pact::Peace, 0, [0, 0]);
    let quiet = sim.clone();
    // Rome and seat 0 fall out and make a deal the agent cannot see.
    sim.set_scenario_diplomacy(RIVAL, HUMAN, Pact::War, 0, [-50, -50]);
    sim.set_scenario_diplomacy(AGENT, HUMAN, Pact::Peace, 0, [0, 0]);
    sim.diplomacy
        .relations
        .remove(&Simulation::relation_key(AGENT, HUMAN));
    let (a, b) = (SeatView::new(&sim, AGENT), SeatView::new(&quiet, AGENT));
    assert_eq!(a.pact_between(RIVAL, HUMAN), None);
    assert_eq!(a.rivals_met(), b.rivals_met());
    assert_eq!(a.relations(), b.relations());
    assert_eq!(a.deals(), b.deals());
    assert_eq!(a.civilization(HUMAN), None);
    // Once the agent meets seat 0 it hears of that war.
    sim.set_scenario_diplomacy(AGENT, HUMAN, Pact::Peace, 0, [0, 0]);
    let view = SeatView::new(&sim, AGENT);
    assert_eq!(view.pact_between(RIVAL, HUMAN), Some(Pact::War));
    assert_eq!(view.rivals_met(), vec![HUMAN, RIVAL]);
}

#[test]
fn deals_show_the_seats_own_and_no_others() {
    let mut sim = world();
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
    sim.set_scenario_diplomacy(AGENT, HUMAN, Pact::War, 0, [0, 0]);
    sim.set_scenario_diplomacy(RIVAL, HUMAN, Pact::War, 0, [0, 0]);
    sim.set_scenario_military_alliance(AGENT, RIVAL, HUMAN);
    let view = SeatView::new(&sim, AGENT);
    let deals = view.deals();
    assert_eq!(deals.len(), 1);
    assert_eq!(deals[0].with, RIVAL);
    assert_eq!(deals[0].alliance_against, vec![HUMAN]);
    assert!(
        view.relations()
            .iter()
            .any(|r| r.rival == RIVAL && r.allied)
    );
    // The same deal seen from seat 0, which is not party to it: nothing.
    assert!(SeatView::new(&sim, HUMAN).deals().is_empty());
}
