//! Diplomacy and civilizations as the seat knows them.

use super::super::SeatView;
use super::super::tests::{AGENT, RIVAL, fogged_world};
use crate::rules::native::CivTrait;
use crate::sim::{DealEndReason, DiplomaticNews, HUMAN, Pact, Simulation};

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
    sim.set_scenario_diplomacy(RIVAL, HUMAN, Pact::War, 0, [0, 0]);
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

/// The agent and Rome have met at peace, and so have Rome and seat 0.
fn at_peace() -> Simulation {
    let mut sim = world();
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
    sim.set_scenario_diplomacy(RIVAL, HUMAN, Pact::Peace, 0, [0, 0]);
    sim.set_scenario_diplomacy(AGENT, HUMAN, Pact::Peace, 0, [0, 0]);
    sim
}

#[test]
fn the_seat_is_told_who_declared_war_on_it() {
    let mut sim = at_peace();
    assert!(SeatView::new(&sim, AGENT).diplomatic_news().is_empty());
    assert!(sim.cancel_pact(RIVAL, AGENT));
    let news = SeatView::new(&sim, AGENT).diplomatic_news().to_vec();
    assert_eq!(
        news.first(),
        Some(&DiplomaticNews::WarDeclared {
            by: RIVAL,
            on: AGENT,
            forced: false,
        })
    );
    // A classic seat keeps no feed.
    assert!(sim.players[RIVAL].diplomatic_news.is_empty());
    // A war between others is not news to the seat.
    let before = news.len();
    assert!(sim.cancel_pact(RIVAL, HUMAN));
    assert_eq!(SeatView::new(&sim, AGENT).diplomatic_news().len(), before);
}

#[test]
fn a_declaration_forced_by_mutual_protection_is_marked() {
    let mut sim = at_peace();
    let turn = sim.turn;
    sim.add_deal(crate::sim::diplomacy::deals::Deal {
        parties: (HUMAN, AGENT),
        started: turn,
        protection: true,
        ..Default::default()
    });
    assert!(sim.cancel_pact(RIVAL, HUMAN));
    sim.invoke_mutual_protection(RIVAL, HUMAN);
    assert!(sim.at_war(AGENT, RIVAL));
    let news = SeatView::new(&sim, AGENT).diplomatic_news().to_vec();
    assert!(news.contains(&DiplomaticNews::WarDeclared {
        by: AGENT,
        on: RIVAL,
        forced: true,
    }));
    assert!(!news.iter().any(|item| matches!(
        item,
        DiplomaticNews::PactBroken { by } if *by == AGENT
    )));
}

#[test]
fn deals_ended_made_and_refused_are_told() {
    let mut sim = at_peace();
    let turn = sim.turn;
    let id = sim.add_deal(crate::sim::diplomacy::deals::Deal {
        parties: (AGENT, RIVAL),
        started: turn,
        passage: [true, false],
        ..Default::default()
    });
    sim.end_deal(id, crate::sim::diplomacy::deals::DealEnd::Cancelled, None);
    assert_eq!(
        SeatView::new(&sim, AGENT).diplomatic_news(),
        &[DiplomaticNews::DealEnded {
            with: RIVAL,
            deal: id,
            reason: DealEndReason::Cancelled,
            broken_by: None,
        }]
    );
    // A gift of gold from Rome.
    sim.players[RIVAL].gold = 100;
    let mut offer = crate::sim::TreatyOffer::default();
    offer.terms[usize::from(RIVAL > AGENT)].gold = 50;
    sim.tell_agents_of_deal(AGENT, RIVAL, &offer);
    let news = SeatView::new(&sim, AGENT).diplomatic_news().to_vec();
    assert!(news.contains(&DiplomaticNews::DealMade { with: RIVAL }));
    assert!(news.contains(&DiplomaticNews::GiftReceived { from: RIVAL }));
    // Rome turns down the agent's offer it was left.
    sim.diplomacy
        .relations
        .get_mut(&Simulation::relation_key(AGENT, RIVAL))
        .unwrap()
        .offer = Some(crate::sim::TreatyOffer::default());
    assert!(sim.apply_for(RIVAL, crate::sim::Command::DeclineOffer(AGENT)));
    assert_eq!(
        SeatView::new(&sim, AGENT).diplomatic_news().last(),
        Some(&DiplomaticNews::ProposalRefused { by: RIVAL })
    );
}

#[test]
fn the_trade_table_needs_a_meeting_and_lists_only_tradeable_advances() {
    use crate::rules::Tech;
    let mut sim = world();
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
    sim.players[RIVAL].gold = 321;
    let ours = Tech::BRONZE_WORKING;
    let theirs = Tech::ALPHABET;
    sim.players[AGENT].known.retain(|&tech| tech != theirs);
    sim.players[RIVAL].known.retain(|&tech| tech != ours);
    sim.players[AGENT].known.push(ours);
    sim.players[RIVAL].known.push(theirs);
    // Not met: nothing.
    sim.diplomacy
        .relations
        .remove(&Simulation::relation_key(AGENT, RIVAL));
    assert_eq!(SeatView::new(&sim, AGENT).trade_table(RIVAL), None);
    // Met, as the meeting screen allows a person, with or without an
    // embassy.
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
    assert!(SeatView::new(&sim, AGENT).trade_table(RIVAL).is_some());
    sim.grant_scenario_embassy(AGENT, RIVAL);
    let view = SeatView::new(&sim, AGENT);
    let table = view.trade_table(RIVAL).unwrap();
    assert_eq!(table.gold, 321);
    assert!(table.ours.contains(&ours) && !table.ours.contains(&theirs));
    assert!(table.theirs.contains(&theirs) && !table.theirs.contains(&ours));
    // Not for itself, nor for a nation it has not met.
    assert_eq!(view.trade_table(AGENT), None);
    assert_eq!(view.trade_table(HUMAN), None);
}

#[test]
fn a_rivals_attitude_is_the_bucket_a_person_sees() {
    use super::super::Attitude;
    let mut sim = world();
    // The agent loves Rome; Rome is furious with the agent.
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [-36, 24]);
    let attitude = |sim: &Simulation| SeatView::new(sim, AGENT).relations()[0].attitude;
    assert_eq!(attitude(&sim), Attitude::Furious);
    // Only Rome's side counts, in the screen's buckets.
    let step = sim.attitude_limit() / 10;
    for (score, bucket) in [
        (step, Attitude::Annoyed),
        (0, Attitude::Cautious),
        (-step, Attitude::Polite),
        (-step - 1, Attitude::Gracious),
    ] {
        sim.hold_scenario_attitude(RIVAL, AGENT, score);
        assert_eq!(attitude(&sim), bucket, "score {score}");
    }
}

#[test]
fn nobody_hears_of_a_war_planned_against_it() {
    let mut sim = at_peace();
    let told = sim.notifications.len();
    sim.plan_war_on(RIVAL, AGENT);
    assert!(sim.plans_war_on(RIVAL, AGENT));
    assert!(SeatView::new(&sim, AGENT).diplomatic_news().is_empty());
    assert_eq!(sim.notifications.len(), told);
}

#[test]
fn barbarians_met_are_not_a_rival() {
    use crate::sim::BARBARIANS;
    let mut sim = at_peace();
    sim.create_city(BARBARIANS, 28, 10);
    sim.set_scenario_diplomacy(AGENT, BARBARIANS, Pact::War, 0, [0, 0]);
    assert!(sim.has_contact(AGENT, BARBARIANS));
    let view = SeatView::new(&sim, AGENT);
    assert!(!view.rivals_met().contains(&BARBARIANS));
    assert!(
        view.relations()
            .iter()
            .all(|relation| relation.rival != BARBARIANS)
    );
    assert_eq!(view.rivals_met(), vec![HUMAN, RIVAL]);
}

#[test]
fn seat_supply_requires_revelation_and_connection() {
    use crate::sim::{Resource, Tech};
    let mut sim = world();
    let reveal = Resource::Iron.visibility_tech().unwrap();
    sim.players[AGENT].known.clear();
    sim.players[RIVAL].known.push(Tech::CHIVALRY);
    let tile = sim.tile_mut(21, 10);
    tile.owner = Some(AGENT);
    tile.resource = Some(Resource::Iron);
    tile.road = true;
    let view = SeatView::new(&sim, AGENT);
    assert!(!view.has_resource(Resource::Iron));
    assert!(!view.research_choices().contains(&Tech::CHIVALRY));
    assert!(!view.knows_advance(Tech::CHIVALRY));
    sim.players[AGENT].known.extend([reveal, Tech::CHIVALRY]);
    let view = SeatView::new(&sim, AGENT);
    assert!(view.knows_advance(Tech::CHIVALRY));
    assert!(view.has_resource(Resource::Iron));
    sim.tile_mut(21, 10).road = false;
    assert!(!SeatView::new(&sim, AGENT).has_resource(Resource::Iron));
}

#[test]
fn seat_supply_imports_require_contact_surplus_and_a_route() {
    use crate::sim::Resource;
    let mut sim = world();
    for x in 21..36 {
        sim.tile_mut(x, 10).road = true;
    }
    for x in [37, 38] {
        let tile = sim.tile_mut(x, 10);
        tile.owner = Some(RIVAL);
        tile.resource = Some(Resource::Wine);
        tile.road = true;
    }
    let imports = |sim: &Simulation| SeatView::new(sim, AGENT).resource_imports(RIVAL);
    assert!(imports(&sim).is_empty());
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
    assert_eq!(imports(&sim), [Resource::Wine]);
    sim.tile_mut(29, 10).road = false;
    assert!(imports(&sim).is_empty());
    sim.tile_mut(29, 10).road = true;
    sim.tile_mut(38, 10).resource = None;
    assert!(imports(&sim).is_empty());
}

#[test]
fn world_map_requires_a_meeting_and_navigation_on_either_side() {
    use crate::rules::Tech;
    for (ours, theirs) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut sim = world();
        for (id, knows) in [(AGENT, ours), (RIVAL, theirs)] {
            sim.players[id].known.retain(|&t| t != Tech::NAVIGATION);
            if knows {
                sim.players[id].known.push(Tech::NAVIGATION);
            }
        }
        assert!(!SeatView::new(&sim, AGENT).world_map_available(RIVAL));
        sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
        assert_eq!(
            SeatView::new(&sim, AGENT).world_map_available(RIVAL),
            ours || theirs
        );
        assert!(!SeatView::new(&sim, AGENT).world_map_available(AGENT));
    }
}

#[test]
fn a_new_embargo_invalidates_a_previously_available_map() {
    use crate::rules::Tech;
    use crate::sim::diplomacy::deals::Deal;
    let mut sim = world();
    sim.set_scenario_diplomacy(AGENT, RIVAL, Pact::Peace, 0, [0, 0]);
    sim.players[AGENT].known.push(Tech::NAVIGATION);
    assert!(SeatView::new(&sim, AGENT).world_map_available(RIVAL));
    sim.add_deal(Deal {
        parties: (HUMAN, AGENT),
        started: sim.turn,
        embargo: [Vec::new(), vec![RIVAL]],
        ..Default::default()
    });
    assert!(!SeatView::new(&sim, AGENT).world_map_available(RIVAL));
}
