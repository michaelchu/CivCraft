//! Seat 1 as an agent under `StubBrain`: politics asks its brain, never the
//! classic AI, and acts for it by command while another seat is on screen.

use super::*;
use crate::sim::{
    AgentId, Brain, BrainTable, Building, CaptureResponse, CityId, Command, ControlMode,
    DiplomaticNews, EspionageMission, EspionageRisk, Government, Production, StubBrain, VassalKind,
    VassalTerms,
};

const AGENT: usize = 1;
const CLASSIC: usize = 2;

/// The human on screen (0), an agent (1) and a classic seat (2), all in
/// contact and at peace.
fn game() -> Simulation {
    let mut game = war_planning_game();
    game.players[AGENT].control = ControlMode::Agent(AgentId(1));
    for (a, b) in [(HUMAN, AGENT), (HUMAN, CLASSIC), (AGENT, CLASSIC)] {
        game.set_scenario_diplomacy(a, b, Pact::Peace, 1, [-24, -24]);
        game.make_diplomatic_contact(a, b);
    }
    for owner in [HUMAN, AGENT, CLASSIC] {
        game.players[owner].gold = 500;
        game.players[owner].known.push(Tech::FEUDALISM);
    }
    game.events.clear();
    game
}

/// Seat `payer` gives `gold` to the other side of the pair `(a, b)`.
fn tribute(a: usize, b: usize, payer: usize, gold: i32) -> TreatyOffer {
    let mut offer = TreatyOffer::default();
    offer.terms[usize::from(payer != a.min(b))].gold = gold;
    offer
}

fn golds(game: &Simulation) -> Vec<i32> {
    game.players.iter().map(|player| player.gold).collect()
}

/// An agent brain that agrees to everything and otherwise does what the
/// stub does.
struct Agreeable;

impl Brain for Agreeable {
    fn plan_turn(&self, sim: &mut Simulation, owner: usize) -> bool {
        StubBrain.plan_turn(sim, owner)
    }
    fn after_workers(&self, sim: &mut Simulation, owner: usize) {
        StubBrain.after_workers(sim, owner);
    }
    fn choose_production(&self, sim: &mut Simulation, owner: usize, city: CityId) -> Production {
        StubBrain.choose_production(sim, owner, city)
    }
    fn choose_government(&self, sim: &mut Simulation, owner: usize) {
        sim.change_government(owner, Government::MONARCHY);
    }
    fn choose_research(&self, sim: &mut Simulation, owner: usize) -> Tech {
        StubBrain.choose_research(sim, owner)
    }
    fn choose_free_advance(&self, sim: &mut Simulation, owner: usize) {
        StubBrain.choose_free_advance(sim, owner);
    }
    fn consents(&self, _: &mut Simulation, _: usize, _: usize, _: &TreatyOffer) -> bool {
        true
    }
    fn capture_response(
        &self,
        sim: &mut Simulation,
        owner: usize,
        city: CityId,
    ) -> CaptureResponse {
        StubBrain.capture_response(sim, owner, city)
    }
    fn hold_election(&self, _: &mut Simulation, _: usize) -> bool {
        true
    }
    fn vote(&self, _: &mut Simulation, _: usize, candidates: &[usize]) -> Option<usize> {
        candidates.last().copied()
    }
}

fn with_agreeable_agents(game: &mut Simulation) {
    game.brains = Box::leak(Box::new(BrainTable {
        classic: game.brains.classic,
        agent: &Agreeable,
    }));
}

#[test]
fn an_offer_to_an_agent_is_declined_by_default() {
    let mut game = game();
    // The classic seat asks the agent for gold and an advance.
    game.players[AGENT].known.push(Tech::POTTERY);
    let mut offer = tribute(AGENT, CLASSIC, AGENT, 100);
    offer.terms[0] = offer.terms[0].clone().add_technology(Tech::POTTERY);
    // Valid terms the classic seat is glad of: a person in seat 1 could take them.
    let mut person = game.clone();
    person.players[AGENT].control = ControlMode::Human;
    assert!(person.execute_offer(AGENT, CLASSIC, &offer));
    assert!(person.has_tech(CLASSIC, Tech::POTTERY));

    let gold = golds(&game);
    game.send_ai_negotiated_offer(CLASSIC, AGENT, &offer, "test");
    assert_eq!(golds(&game), gold);
    assert!(!game.has_tech(CLASSIC, Tech::POTTERY));
    assert_eq!(game.pact(AGENT, CLASSIC), Pact::Peace);
    assert_eq!(game.diplomacy.relations[&(AGENT, CLASSIC)].offer, None);

    // So is the classic AI's own peace offer, with no compensation asked.
    game.sign_pact(AGENT, CLASSIC, Pact::War);
    let peace = TreatyOffer {
        pact: Some(Pact::Peace),
        ..TreatyOffer::default()
    };
    let mut agreeable = game.clone();
    game.send_ai_negotiated_offer(CLASSIC, AGENT, &peace, "test");
    assert!(game.at_war(AGENT, CLASSIC));
    assert_eq!(game.diplomacy.relations[&(AGENT, CLASSIC)].offer, None);
    with_agreeable_agents(&mut agreeable);
    agreeable.send_ai_negotiated_offer(CLASSIC, AGENT, &peace, "test");
    assert_eq!(agreeable.pact(AGENT, CLASSIC), Pact::Peace);
}

#[test]
fn classic_valuation_never_decides_for_an_agent() {
    let mut game = game();
    let gift = tribute(HUMAN, AGENT, HUMAN, 100);
    // The classic AI in seat 1 would take a gift.
    let mut classic = game.clone();
    classic.players[AGENT].control = ControlMode::Ai;
    assert!(classic.execute_offer(HUMAN, AGENT, &gift));
    // The agent's brain says no, so nothing moves.
    let gold = golds(&game);
    assert!(game.accepted_gifts(HUMAN, AGENT, &gift).is_some());
    assert!(!game.execute_offer(HUMAN, AGENT, &gift));
    assert_eq!(golds(&game), gold);
    // And the classic AI would refuse to pay, but an agent that agrees pays.
    let tribute = tribute(HUMAN, AGENT, AGENT, 100);
    assert!(!classic.execute_offer(HUMAN, AGENT, &tribute));
    with_agreeable_agents(&mut game);
    assert!(game.execute_offer(HUMAN, AGENT, &tribute));
    assert_eq!(game.players[AGENT].gold, gold[AGENT] - 100);
    assert_eq!(game.players[HUMAN].gold, gold[HUMAN] + 100);
}

#[test]
fn an_agent_may_refuse_a_demand() {
    let mut game = game();
    game.players[HUMAN].control = ControlMode::Ai;
    game.players[CLASSIC].control = ControlMode::Human;
    game.set_viewer(CLASSIC);
    let demand = tribute(AGENT, CLASSIC, AGENT, 100);
    assert!(!game.apply(Command::DemandTreaty(AGENT, demand.clone())));
    assert_eq!(game.players[CLASSIC].gold, 500);
    with_agreeable_agents(&mut game);
    assert!(game.apply(Command::DemandTreaty(AGENT, demand)));
    assert_eq!(game.players[CLASSIC].gold, 600);
}

#[test]
fn an_agent_can_propose_to_a_classic_seat() {
    let mut game = game();
    let offer = tribute(AGENT, CLASSIC, AGENT, 50);
    assert!(game.apply_for(AGENT, Command::ProposeTreaty(CLASSIC, offer)));
    assert_eq!(game.players[AGENT].gold, 450);
    assert_eq!(game.players[CLASSIC].gold, 550);
    // The agent's side of the pair comes second when it is the higher seat.
    game.tile_mut(24, 24).terrain = crate::sim::Terrain::Grassland;
    game.create_city(3, 24, 24);
    game.players[3].control = ControlMode::Agent(AgentId(3));
    game.players[AGENT].control = ControlMode::Ai;
    game.set_scenario_diplomacy(AGENT, 3, Pact::Peace, 1, [-24, -24]);
    game.make_diplomatic_contact(AGENT, 3);
    game.players[3].gold = 80;
    let offer = tribute(AGENT, 3, 3, 60);
    assert!(game.apply_for(3, Command::ProposeTreaty(AGENT, offer)));
    assert_eq!(game.players[3].gold, 20);
}

#[test]
fn another_seats_actions_post_no_events_to_the_viewer() {
    let mut game = game();
    let notices = game.notifications.len();
    let offer = tribute(AGENT, CLASSIC, AGENT, 50);
    assert!(game.apply_for(AGENT, Command::ProposeTreaty(CLASSIC, offer)));
    let unaffordable = tribute(AGENT, CLASSIC, AGENT, 5000);
    assert!(!game.apply_for(AGENT, Command::ProposeTreaty(CLASSIC, unaffordable)));
    let refused = tribute(AGENT, CLASSIC, CLASSIC, 50);
    assert!(!game.apply_for(AGENT, Command::ProposeTreaty(CLASSIC, refused)));
    game.players[AGENT].known.push(Tech::NATIONALISM);
    assert!(game.apply_for(AGENT, Command::Mobilize));
    assert!(game.events.is_empty(), "{:?}", game.events);
    assert_eq!(game.notifications.len(), notices);
    // The same proposal from the viewer is reported.
    let offer = tribute(HUMAN, CLASSIC, HUMAN, 50);
    assert!(game.apply(Command::ProposeTreaty(CLASSIC, offer)));
    assert!(!game.events.is_empty());
}

#[test]
fn commands_work_for_a_seat_off_screen() {
    let base = game();
    let run = |game: &mut Simulation, command| {
        let applied = game.apply_for(AGENT, command);
        assert_eq!(game.actor(), HUMAN);
        applied
    };

    let mut game = base.clone();
    game.players[AGENT].known.push(Tech::MONARCHY);
    assert!(run(&mut game, Command::Government(Government::MONARCHY)));
    assert_eq!(
        game.players[AGENT].revolution_target,
        Some(Government::MONARCHY)
    );
    assert_ne!(
        game.players[HUMAN].government,
        Government::during_revolution()
    );

    let mut game = base.clone();
    game.players[AGENT].known.push(Tech::MONARCHY);
    assert!(run(&mut game, Command::Revolution));
    assert_eq!(
        game.players[AGENT].government,
        Government::during_revolution()
    );

    let mut game = base.clone();
    game.players[AGENT].known.push(Tech::NATIONALISM);
    assert!(run(&mut game, Command::Mobilize));
    assert!(game.players[AGENT].mobilized && !game.players[HUMAN].mobilized);

    // An offer the classic seat left for the agent.
    let posted = tribute(AGENT, CLASSIC, AGENT, 40);
    let mut game = base.clone();
    game.post_treaty_offer((AGENT, CLASSIC), posted.clone());
    assert_eq!(game.treaty_offer(CLASSIC), None, "not the viewer's offer");
    assert!(run(
        &mut game,
        Command::AcceptOffer(CLASSIC, posted.clone())
    ));
    assert_eq!(game.players[AGENT].gold, 460);
    assert_eq!(game.diplomacy.relations[&(AGENT, CLASSIC)].offer, None);

    let mut game = base.clone();
    game.post_treaty_offer((AGENT, CLASSIC), posted);
    assert!(run(&mut game, Command::DeclineOffer(CLASSIC)));
    assert_eq!(game.diplomacy.relations[&(AGENT, CLASSIC)].offer, None);
    assert_eq!(golds(&game), golds(&base));

    let mut game = base.clone();
    assert!(run(&mut game, Command::CancelPact(CLASSIC)));
    assert!(game.at_war(AGENT, CLASSIC));
    assert!(!game.at_war(HUMAN, CLASSIC));

    let mut game = base.clone();
    let terms = VassalTerms {
        master: AGENT,
        kind: VassalKind::Voluntary,
    };
    let changes = game.plan_vassalage(AGENT, CLASSIC, terms).unwrap();
    game.establish_vassalage(AGENT, CLASSIC, terms, changes);
    assert!(run(&mut game, Command::ReleaseVassal(CLASSIC)));
    assert_eq!(game.vassal_master(CLASSIC), None);

    let mut game = base.clone();
    game.players[AGENT].known.push(Tech::WRITING);
    assert!(run(
        &mut game,
        Command::Espionage(
            CLASSIC,
            EspionageMission::EstablishEmbassy,
            None,
            EspionageRisk::Immediate,
        )
    ));
    assert!(game.has_embassy(AGENT, CLASSIC));
    assert!(!game.has_embassy(HUMAN, CLASSIC));
}

#[test]
fn a_vassal_offer_to_an_agent_waits_for_its_consent() {
    // A classic seat submitting to an agent master.
    let mut game = game();
    game.players[CLASSIC].control = ControlMode::Ai;
    game.sign_pact(AGENT, CLASSIC, Pact::War);
    let offer = TreatyOffer {
        vassalage: Some(VassalTerms {
            master: AGENT,
            kind: VassalKind::Capitulation,
        }),
        ..TreatyOffer::default()
    };
    assert!(
        game.plan_vassalage(AGENT, CLASSIC, offer.vassalage.unwrap())
            .is_ok()
    );
    assert!(!game.execute_offer(AGENT, CLASSIC, &offer));
    assert_eq!(game.vassal_master(CLASSIC), None);
    // An agent asked to submit is not judged by the classic valuation.
    let mut game = self::game();
    game.sign_pact(HUMAN, AGENT, Pact::War);
    let terms = VassalTerms {
        master: HUMAN,
        kind: VassalKind::Capitulation,
    };
    assert!(game.ai_accepts_vassalage(HUMAN, AGENT, terms));
    let offer = TreatyOffer {
        vassalage: Some(terms),
        ..TreatyOffer::default()
    };
    assert!(!game.apply(Command::ProposeTreaty(AGENT, offer.clone())));
    assert_eq!(game.vassal_master(AGENT), None);
    with_agreeable_agents(&mut game);
    assert!(game.apply(Command::ProposeTreaty(AGENT, offer)));
    assert_eq!(game.vassal_master(AGENT), Some(HUMAN));
}

#[test]
fn an_agent_chooses_its_government_when_anarchy_ends() {
    let mut game = game();
    game.players[AGENT].known.push(Tech::MONARCHY);
    assert!(game.begin_revolution(AGENT));
    game.turn = game.players[AGENT].revolution_turn.unwrap();
    // The stub keeps anarchy; the choice stays due.
    game.finish_revolutions();
    assert!(game.government_choice_due(AGENT));
    with_agreeable_agents(&mut game);
    game.finish_revolutions();
    assert_eq!(game.players[AGENT].government, Government::MONARCHY);
}

#[test]
fn an_agent_holding_the_united_nations_decides_on_elections() {
    use crate::rules::engine_rules::VictoryCondition;
    let mut game = game();
    assert!(game.victory_enabled(VictoryCondition::Diplomatic));
    let city = game.cities.iter().position(|c| c.owner == AGENT).unwrap();
    game.cities[city].buildings.push(Building::UNITED_NATIONS);
    game.players[HUMAN].control = ControlMode::Ai;
    let mut agreeable = game.clone();
    // The stub calls no election.
    game.advance_united_nations();
    assert_eq!(game.last_election(), None);
    // A brain that calls one votes through the brain, not the classic AI,
    // which would back itself.
    with_agreeable_agents(&mut agreeable);
    agreeable.advance_united_nations();
    let election = agreeable.last_election().expect("held").clone();
    let candidates = agreeable.election_candidates(AGENT);
    assert_eq!(candidates[0], AGENT);
    let agent_vote = election.votes.iter().find(|vote| vote.0 == AGENT).unwrap();
    assert_eq!(agent_vote.1, candidates.last().copied());
    assert_ne!(agent_vote.1, Some(AGENT));
}

#[test]
fn only_the_person_at_the_screen_answers_the_united_nations() {
    use crate::sim::politics::united_nations::ElectionQuestion;
    let mut game = game();
    let city = game.cities.iter().position(|c| c.owner == HUMAN).unwrap();
    game.cities[city].buildings.push(Building::UNITED_NATIONS);
    game.advance_united_nations();
    assert_eq!(game.election_question(), Some(&ElectionQuestion::Hold));
    assert!(!game.apply_for(AGENT, Command::HoldElection(true)));
    assert!(!game.apply_for(AGENT, Command::HoldElection(false)));
    assert_eq!(game.election_question(), Some(&ElectionQuestion::Hold));
    assert!(game.apply(Command::HoldElection(true)));
    let Some(ElectionQuestion::Ballot(candidates)) = game.election_question().cloned() else {
        panic!("a ballot waits for the person");
    };
    assert!(!game.apply_for(AGENT, Command::Vote(Some(AGENT))));
    assert!(!game.apply_for(AGENT, Command::Vote(None)));
    assert_eq!(game.last_election(), None);
    assert!(matches!(
        game.election_question(),
        Some(ElectionQuestion::Ballot(_))
    ));
    assert!(game.apply(Command::Vote(Some(candidates[0]))));
    assert_eq!(game.election_question(), None);
    let election = game.last_election().expect("held");
    assert!(election.votes.contains(&(HUMAN, Some(candidates[0]))));
}

/// The agent at war with the person, and its bare offer of peace.
fn agent_wants_peace() -> (Simulation, TreatyOffer) {
    let mut game = game();
    game.sign_pact(HUMAN, AGENT, Pact::War);
    let peace = TreatyOffer {
        pact: Some(Pact::Peace),
        ..TreatyOffer::default()
    };
    (game, peace)
}

#[test]
fn an_agents_offer_waits_for_the_person_to_accept() {
    let (mut game, mut peace) = agent_wants_peace();
    peace.terms[1].gold = 60;
    // `StubBrain` refuses every deal: the agent is not asked again.
    assert!(game.apply_for(AGENT, Command::ProposeTreaty(HUMAN, peace.clone())));
    assert!(game.at_war(HUMAN, AGENT), "the person has not answered");
    assert_eq!(game.treaty_offer(AGENT), Some(peace.clone()));
    assert!(game.apply(Command::AcceptOffer(AGENT, peace)));
    assert_eq!(game.pact(HUMAN, AGENT), Pact::Peace);
    assert_eq!(golds(&game)[..2], [560, 440]);
    assert_eq!(game.treaty_offer(AGENT), None);

    // A trade works the same way.
    let mut game = self::game();
    let sale = tribute(HUMAN, AGENT, AGENT, 50);
    assert!(game.apply_for(AGENT, Command::ProposeTreaty(HUMAN, sale.clone())));
    assert_eq!(golds(&game)[..2], [500, 500]);
    assert!(game.apply(Command::AcceptOffer(AGENT, sale)));
    assert_eq!(golds(&game)[..2], [550, 450]);
}

#[test]
fn an_agent_keeps_silent_after_an_approach_and_hears_of_a_refusal() {
    let (mut game, peace) = agent_wants_peace();
    let ask =
        |game: &mut Simulation| game.apply_for(AGENT, Command::ProposeTreaty(HUMAN, peace.clone()));
    game.players[AGENT].diplomatic_news.clear();
    assert!(ask(&mut game));
    assert!(!ask(&mut game), "one is waiting");
    assert!(game.apply(Command::RefuseAudience(AGENT)));
    assert!(game.at_war(HUMAN, AGENT));
    assert_eq!(
        game.players[AGENT].diplomatic_news,
        [DiplomaticNews::ProposalRefused { by: HUMAN }]
    );
    game.turn += super::demands::TALK_TURNS - 1;
    assert!(!ask(&mut game));
    game.turn += 1;
    assert!(ask(&mut game));
}

#[test]
fn an_agents_unanswered_offer_lapses_but_a_renewal_of_peace_stays() {
    let (mut game, peace) = agent_wants_peace();
    assert!(game.apply_for(AGENT, Command::ProposeTreaty(HUMAN, peace.clone())));
    game.advance_diplomatic_offers_for(AGENT);
    assert_eq!(game.treaty_offer(AGENT), None);

    let mut game = self::game();
    game.send_ai_negotiated_offer(AGENT, HUMAN, &peace, "renew_peace");
    game.advance_diplomatic_offers_for(AGENT);
    assert!(game.renewing_peace(AGENT));
}

#[test]
fn an_agent_cannot_offer_a_person_what_it_lacks() {
    let mut game = game();
    let offer = tribute(HUMAN, AGENT, AGENT, 501);
    for offer in [offer, TreatyOffer::default()] {
        assert!(!game.apply_for(AGENT, Command::ProposeTreaty(HUMAN, offer)));
        assert_eq!(game.treaty_offer(AGENT), None);
    }
}
