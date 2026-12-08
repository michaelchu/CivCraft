//! Diplomacy state used only by screenshot review.

use super::super::TreatyMap;
use super::{HUMAN, PLAYER_COUNT, Pact, Simulation, Tech, TreatyOffer};
use crate::sim::diplomacy::Concessions;

/// Controlled war-ending scenario for the diplomacy interaction gallery.
pub(crate) fn ui_review_compensation_negotiation(sim: &mut Simulation, other: usize) {
    sim.players[HUMAN].gold = 250;
    let relation = sim
        .diplomacy
        .relations
        .get_mut(&Simulation::relation_key(HUMAN, other))
        .expect("the diplomacy fixture establishes contact");
    relation.pact = Pact::Ceasefire;
    relation.until = sim.turn + 4;
    relation.trust[usize::from(other > HUMAN)] = 1000;
}

/// Worst-case concessions for the isolated, opt-in screenshot gallery.
pub(crate) fn ui_review_offer(sim: &mut Simulation) -> TreatyOffer {
    let city = sim.cities_owned_by(1).next().unwrap().id;
    let terms = Concessions::default()
        .set_gold(12345)
        .set_technology(Some(Tech::AMPHIBIOUS_WARFARE))
        .set_map(Some(TreatyMap::World))
        .set_city(Some(city));
    let offer = TreatyOffer {
        vassalage: None,
        pact: Some(Pact::Alliance),
        terms: [terms.clone(), terms],
    };
    sim.diplomacy
        .relations
        .get_mut(&Simulation::relation_key(HUMAN, 1))
        .unwrap()
        .offer = Some(offer.clone());
    offer
}

pub(crate) fn ui_review_contacts(sim: &mut Simulation) {
    for other in 1..PLAYER_COUNT {
        sim.make_diplomatic_contact(HUMAN, other);
        // Established peace lets the gallery exercise city purchase controls.
        let relation = sim
            .diplomacy
            .relations
            .get_mut(&Simulation::relation_key(HUMAN, other))
            .unwrap();
        relation.pact = Pact::Peace;
        relation.until = 0;
    }
}
