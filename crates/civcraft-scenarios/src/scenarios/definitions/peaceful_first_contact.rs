//! Peaceful contact, a gift, explicit war and barbarian hostility.
use super::{Checks, Scenario};
use crate::scenarios::{Control, ScenarioKind};
use crate::sim::drive::Drive;
use crate::{
    sim::{
        BARBARIANS, HUMAN, MoveResult, Pact, Simulation, TreatyOffer, UnitKind,
        fixtures::WorldBuilder,
    },
    world::topology::offset_native_by_map,
};
pub(super) const SCENARIO: Scenario = Scenario::new(
    "peaceful-first-contact",
    1,
    ScenarioKind::Actions {
        control: Control::Human,
        execute,
    },
);
fn execute(sim: &mut Simulation, checks: &mut Checks) {
    let mut world = WorldBuilder::new(sim);
    world.clear_campaign_entities();
    world.ai_control(1, true);
    for (owner, x, y) in [(HUMAN, 8, 20), (1, 12, 24)] {
        world.founding_city(owner, (x, y));
    }
    let origin = offset_native_by_map(12, 24, -1, 0);
    world.grassland(origin);
    let actor = world.unit(HUMAN, UnitKind::Warrior, origin);
    world.unit(1, UnitKind::Spearman, (12, 24));
    sim.refresh_diplomatic_contact_at(HUMAN, origin.0, origin.1);
    let peaceful = sim.contacted_pact(HUMAN, 1) == Some(Pact::Peace);
    let relation = sim
        .observe_diplomacy()
        .into_iter()
        .find(|pair| pair.players == [HUMAN, 1])
        .expect("physical contact creates a relationship");
    let before = relation.attitude[1];
    let direction = sim
        .direction_for_unit_offset(actor, 1, 0)
        .expect("the defender is adjacent to the attacker");
    let attack_blocked = sim.try_move_unit(actor, direction) == MoveResult::Blocked;

    WorldBuilder::new(sim).treasury(HUMAN, 100);
    let mut offer = TreatyOffer::default();
    offer.terms[0].gold = 100;
    let gift_pleases = sim.propose_treaty(1, offer)
        && sim
            .observe_diplomacy()
            .into_iter()
            .find(|pair| pair.players == [HUMAN, 1])
            .unwrap()
            .attitude[1]
            < before
        && sim.pact(HUMAN, 1) == Pact::Peace;
    let declared = sim.cancel_pact(HUMAN, 1)
        && sim.at_war(HUMAN, 1)
        && sim.try_move_unit(actor, direction) == MoveResult::Fought;
    sim.make_diplomatic_contact(1, HUMAN);
    let war_preserved = sim.at_war(HUMAN, 1);

    WorldBuilder::new(sim).grassland((28, 24));
    WorldBuilder::new(sim).unit(BARBARIANS, UnitKind::Warrior, (28, 24));
    sim.make_diplomatic_contact(HUMAN, BARBARIANS);
    let barbarians_hostile = sim.contacted_pact(HUMAN, BARBARIANS) == Some(Pact::War);
    checks.extend([
        (
            "peaceful_contact",
            peaceful,
            "Physical first contact starts at Peace".into(),
        ),
        (
            "attack_requires_war",
            attack_blocked && declared,
            "Attacks require an explicit declaration".into(),
        ),
        (
            "gift_pleases",
            gift_pleases,
            "A gift of gold improves the attitude and keeps the peace".into(),
        ),
        (
            "contact_preserves_war",
            war_preserved,
            "Refreshing contact does not end an established war".into(),
        ),
        (
            "barbarians_hostile",
            barbarians_hostile,
            "Barbarians remain hostile on contact".into(),
        ),
    ]);
}
