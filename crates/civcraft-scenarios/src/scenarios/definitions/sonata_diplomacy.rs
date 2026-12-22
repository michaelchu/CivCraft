//! Sonata's diplomacy (design `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`,
//! E11–E14), staged on open grassland with Sonata in seat 1. The runner
//! seats the agent, so these need a binary that registers it.
//!
//! - `sonata-peace`: Sonata is at war with a far stronger classic AI whose
//!   army it can see. E13's desire falls below `PEACE_AT` as it is losing,
//!   so it asks for peace on its review, pays the price once it is refused
//!   for nothing, and the war ends within two turns, with its city still
//!   its own.
//! - `sonata-grudge`: Sonata and a passive nation in seat 0 start at war
//!   with no declaration made. Before Sonata's first turn seat 0 offers
//!   peace and 50 gold, which Sonata takes (its attitude is 0). Seat 0 then
//!   declares war; once Sonata has heard of it (its attitude falls by 40,
//!   E12), the same offer is refused every turn while Sonata is not losing,
//!   and the war goes on. The same offer, the same armies: only the grudge
//!   differs.
//! - `sonata-deal`: seat 0 offers Sonata four deals before its first turn
//!   (E11): gold for 8% more gold (refused: below `DEAL_MARGIN`), gold for
//!   12% more (accepted), an advance for one gold (refused) and one gold
//!   for an advance Sonata lacks (accepted).
//! - `sonata-provoked`: seat 0 keeps soldiers inside Sonata's borders
//!   without Right of Passage. Each costs attitude every turn (E12), and
//!   once Sonata's feeling for seat 0 is bad enough it declares war (E13)
//!   by its own code path, but not on its first turn. Sonata is the
//!   stronger, knows seat 0's city and has the attackers to take it: it
//!   declares only on a rival whose city it can take.
//! - `sonata-trade`: Sonata and a classic AI neighbour in seat 0 have met
//!   in peace, each knowing advances the other lacks, with no embassy. At
//!   its first review Sonata proposes a deal priced for the classic AI's own
//!   valuation (E11, wave 4B), and the classic AI accepts it within
//!   `TRADE_WITHIN` turns: an advance changes hands as Sonata's trace says.
//! - `sonata-sue-for-peace` (wave 8A): seat 0 (passive, scripted) declares
//!   war on a Sonata stronger than its army in sight, which fights on out
//!   of its grudge. Seat 0 then razes two of Sonata's outlying towns where
//!   Sonata cannot see who did it. Sonata counts them against the rival at
//!   war (E13's `losing_r`) and offers seat 0 peace with gold at once. The
//!   offer waits for seat 0, a person, whose acceptance ends the war.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::Tech,
    sim::{
        CityId, Command, Concessions, HUMAN, Pact, Simulation, TreatyOffer, UnitKind,
        drive::Drive,
        fixtures::{CivPreset, TileSurface, WorldBuilder, capture_known_tiles},
        lifecycle::CityRemoval,
    },
    world::{GeneratedMap, Terrain, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const AGENTS: &[(usize, &str)] = &[(SONATA, "sonata")];
const HOME: (i32, i32) = (10, 24);
const START_TURN: i32 = 20;
/// Seat 0's city: far enough that neither side is the other's neighbour.
const FAR: (i32, i32) = (14, 0);

pub(super) const PEACE: Scenario = Scenario::new(
    "sonata-peace",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: setup_peace,
    },
)
.turns(PEACE_TURNS)
.agents(AGENTS);

pub(super) const GRUDGE: Scenario = Scenario::new(
    "sonata-grudge",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_grudge,
    },
)
.turns(GRUDGE_TURNS)
.agents(AGENTS);

pub(super) const DEAL: Scenario = Scenario::new(
    "sonata-deal",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_deal,
    },
)
.turns(1)
.agents(AGENTS);

pub(super) const TRADE: Scenario = Scenario::new(
    "sonata-trade",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: setup_trade,
    },
)
.turns(TRADE_TURNS)
.agents(AGENTS);

pub(super) const SUE_FOR_PEACE: Scenario = Scenario::new(
    "sonata-sue-for-peace",
    2,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_sue,
    },
)
.turns(SUE_TURNS)
.agents(AGENTS);

pub(super) const PROVOKED: Scenario = Scenario::new(
    "sonata-provoked",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_provoked,
    },
)
.turns(PROVOKED_TURNS)
.agents(AGENTS);

/// Two nations on a grassland map: seat 0 (Egypt, Industrious and
/// Religious) with `their_techs`, Sonata (Greece, Commercial and Seafaring:
/// neither is militaristic) with `our_techs`, each with one city.
fn staged(
    map: GeneratedMap,
    their_techs: &'static [Tech],
    our_techs: &'static [Tech],
) -> (Simulation, CityId, CityId) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(their_techs),
            },
            CivPreset {
                id: "greece",
                technologies: Some(our_techs),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(START_TURN, -3000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Grassland),
        ..Default::default()
    });
    let ours = world.city(SONATA, HOME, 3);
    world.city_workers(ours, 3);
    let far = offset_native_by_map(HOME.0, HOME.1, FAR.0, FAR.1);
    let theirs = world.city(HUMAN, far, 3);
    world.city_workers(theirs, 3);
    world.unit(HUMAN, UnitKind::Spearman, far);
    world.treasury(SONATA, 100);
    world.treasury(HUMAN, 1000);
    (game, ours, theirs)
}

fn pact(game: &Simulation) -> &'static str {
    game.pact(HUMAN, SONATA).name()
}

/// A peace offer from seat 0 with 50 of its gold.
fn peace_with_gold() -> TreatyOffer {
    let mut offer = TreatyOffer {
        pact: Some(Pact::Peace),
        ..TreatyOffer::default()
    };
    offer.terms[0] = Concessions::default().set_gold(50);
    offer
}

// --- sonata-peace ---

const PEACE_TURNS: u32 = 3;
/// Turns within which the war must end.
const PEACE_WITHIN: u32 = 2;

fn setup_peace(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, ours, theirs) = staged(
        map,
        &[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE],
        &[Tech::BRONZE_WORKING],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.unit(SONATA, UnitKind::Warrior, HOME);
    // A strong army two tiles away, in sight of the city.
    for _ in 0..5 {
        world.unit(
            HUMAN,
            UnitKind::Archer,
            offset_native_by_map(HOME.0, HOME.1, -2, 0),
        );
    }
    for dx in -3..=3 {
        for dy in -3..=3 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    // The war is old enough to talk, and the classic AI, the stronger, asks a
    // price for peace.
    world.treasury(SONATA, 400);
    world.diplomacy(HUMAN, SONATA, Pact::War, 0, [0, 0]);
    world.open_to_talks(HUMAN, SONATA);
    world.finish();
    (
        game,
        Box::new(PeaceRun {
            ours,
            theirs,
            pacts: Vec::new(),
            held: true,
        }),
    )
}

struct PeaceRun {
    ours: CityId,
    theirs: CityId,
    /// The pact after each turn.
    pacts: Vec<&'static str>,
    held: bool,
}

impl ScenarioRun for PeaceRun {
    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        self.pacts.push(pact(game));
        self.held &= game
            .city_by_id(self.ours)
            .is_some_and(|city| city.owner == SONATA);
        let theirs = game.city_by_id(self.theirs).map(|city| city.owner);
        json!({ "pact": pact(game), "city_held": self.held, "their_city_owner": theirs })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let ended = self
            .pacts
            .iter()
            .take(PEACE_WITHIN as usize)
            .any(|&pact| pact == "Peace");
        vec![
            Check {
                name: "sonata_peace_war_ends_while_losing",
                passed: ended,
                detail: format!("pact after each turn: {:?}", self.pacts),
            },
            Check {
                name: "sonata_peace_city_held",
                passed: self.held,
                detail: format!("Sonata's city still its own: {}", self.held),
            },
        ]
    }
}

// --- sonata-grudge ---

const GRUDGE_TURNS: u32 = 8;
/// The turn after which seat 0 declares war.
const DECLARE_AFTER: u32 = 2;

fn setup_grudge(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, ours, _) = staged(map, &[Tech::BRONZE_WORKING], &[Tech::BRONZE_WORKING]);
    let mut world = WorldBuilder::new(&mut game);
    // Sonata is the stronger: it is not losing.
    for kind in [
        UnitKind::Spearman,
        UnitKind::Spearman,
        UnitKind::Spearman,
        UnitKind::Archer,
        UnitKind::Archer,
    ] {
        world.unit(SONATA, kind, HOME);
    }
    world.diplomacy(HUMAN, SONATA, Pact::War, 0, [0, 0]);
    world.finish();
    (
        game,
        Box::new(GrudgeRun {
            ours,
            before: None,
            declared: None,
            after: Vec::new(),
            pacts: Vec::new(),
        }),
    )
}

struct GrudgeRun {
    ours: CityId,
    /// Whether the offer made before the declaration was taken.
    before: Option<bool>,
    /// Whether seat 0's declaration went through.
    declared: Option<bool>,
    /// The turn and answer of each offer after the declaration.
    after: Vec<(u32, bool)>,
    pacts: Vec<&'static str>,
}

impl ScenarioRun for GrudgeRun {
    fn before_turn(&mut self, game: &mut Simulation, completed: u32) {
        if completed == 0 {
            self.before = Some(game.propose_treaty(SONATA, peace_with_gold()));
        } else if completed == DECLARE_AFTER {
            self.declared =
                Some(game.pact(HUMAN, SONATA) == Pact::Peace && game.cancel_pact(HUMAN, SONATA));
        } else if completed > DECLARE_AFTER {
            // Sonata has taken a turn since the declaration.
            let accepted = game.propose_treaty(SONATA, peace_with_gold());
            self.after.push((completed, accepted));
        }
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        self.pacts.push(pact(game));
        let held = game
            .city_by_id(self.ours)
            .is_some_and(|city| city.owner == SONATA);
        json!({ "pact": pact(game), "city_held": held, "offers_after": self.after })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        let refused = !self.after.is_empty() && self.after.iter().all(|&(_, accepted)| !accepted);
        vec![
            Check {
                name: "sonata_grudge_takes_peace_before_any_grudge",
                passed: self.before == Some(true),
                detail: format!(
                    "peace and 50 gold before the declaration: {:?}",
                    self.before
                ),
            },
            Check {
                name: "sonata_grudge_declaration_made",
                passed: self.declared == Some(true),
                detail: format!(
                    "seat 0 declared war after turn {DECLARE_AFTER}: {:?}",
                    self.declared
                ),
            },
            Check {
                name: "sonata_grudge_refuses_the_same_peace_after_the_declaration",
                passed: refused,
                detail: format!(
                    "offers after the declaration (turn, accepted): {:?}",
                    self.after
                ),
            },
            Check {
                name: "sonata_grudge_war_goes_on",
                passed: completed > DECLARE_AFTER && self.pacts.last() == Some(&"War"),
                detail: format!("pact after each turn: {:?}", self.pacts),
            },
        ]
    }
}

// --- sonata-deal ---

fn setup_deal(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, _, _) = staged(map, &[Tech::ALPHABET], &[Tech::BRONZE_WORKING]);
    let mut world = WorldBuilder::new(&mut game);
    world.unit(SONATA, UnitKind::Warrior, HOME);
    world.diplomacy(HUMAN, SONATA, Pact::Peace, 0, [0, 0]);
    world.embassy(HUMAN, SONATA);
    world.embassy(SONATA, HUMAN);
    world.finish();
    (
        game,
        Box::new(DealRun {
            answers: Vec::new(),
        }),
    )
}

/// An offer in which seat 0 gives `theirs` and Sonata gives `ours`.
fn deal(theirs: Concessions, ours: Concessions) -> TreatyOffer {
    TreatyOffer {
        terms: [theirs, ours],
        ..TreatyOffer::default()
    }
}

struct DealRun {
    /// Each offer's name, whether Sonata should take it, and its answer.
    answers: Vec<(&'static str, bool, bool)>,
}

impl ScenarioRun for DealRun {
    fn before_turn(&mut self, game: &mut Simulation, completed: u32) {
        if completed != 0 {
            return;
        }
        let gold = |amount| Concessions::default().set_gold(amount);
        let tech = |tech| Concessions::default().add_technology(tech);
        let offers = [
            ("gold_8_percent_more", false, deal(gold(54), gold(50))),
            ("gold_12_percent_more", true, deal(gold(56), gold(50))),
            (
                "advance_for_one_gold",
                false,
                deal(gold(1), tech(Tech::BRONZE_WORKING)),
            ),
            (
                "one_gold_for_an_advance",
                true,
                deal(tech(Tech::ALPHABET), gold(1)),
            ),
        ];
        for (name, wanted, offer) in offers {
            let accepted = game.propose_treaty(SONATA, offer);
            self.answers.push((name, wanted, accepted));
        }
        // The deals happened as answered.
        let knows = game.has_tech(SONATA, Tech::ALPHABET);
        self.answers.push(("alphabet_received", true, knows));
        let kept = !game.has_tech(HUMAN, Tech::BRONZE_WORKING);
        self.answers.push(("bronze_working_kept", true, kept));
    }

    fn observe_turn(&mut self, _game: &Simulation, _completed: u32) -> Value {
        json!({ "answers": self.answers })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let right = !self.answers.is_empty()
            && self
                .answers
                .iter()
                .all(|&(_, wanted, accepted)| wanted == accepted);
        vec![Check {
            name: "sonata_deal_takes_the_good_and_refuses_the_lopsided",
            passed: right,
            detail: format!("(offer, should accept, accepted): {:?}", self.answers),
        }]
    }
}

// --- sonata-provoked ---

const PROVOKED_TURNS: u32 = 24;
const TRESPASSERS: usize = 5;

fn setup_provoked(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, ours, _) = staged(map, &[Tech::BRONZE_WORKING], &[Tech::BRONZE_WORKING]);
    let mut world = WorldBuilder::new(&mut game);
    // Stronger than the trespassers, with enough attackers to spare for the
    // rival's city: Sonata declares only on a rival whose city it can take.
    for kind in [
        UnitKind::Spearman,
        UnitKind::Spearman,
        UnitKind::Archer,
        UnitKind::Archer,
        UnitKind::Archer,
        UnitKind::Archer,
        UnitKind::Archer,
        UnitKind::Archer,
    ] {
        world.unit(SONATA, kind, HOME);
    }
    // The way there and the city's surroundings are explored, and Sonata
    // remembers the city from an earlier look.
    for dx in 0..=FAR.0 + 2 {
        for dy in -2..=2 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    // Soldiers inside Sonata's borders, next to its city, in sight (seat 0
    // is passive: they stay).
    let camp = offset_native_by_map(HOME.0, HOME.1, 1, 0);
    for _ in 0..TRESPASSERS {
        world.unit(HUMAN, UnitKind::Warrior, camp);
    }
    world.diplomacy(HUMAN, SONATA, Pact::Peace, 0, [0, 0]);
    world.finish();
    capture_known_tiles(&mut game, SONATA);
    (
        game,
        Box::new(ProvokedRun {
            ours,
            camp,
            pacts: Vec::new(),
            inside: Vec::new(),
        }),
    )
}

struct ProvokedRun {
    ours: CityId,
    camp: (i32, i32),
    pacts: Vec<&'static str>,
    /// Whether the camp lay inside Sonata's borders after each turn.
    inside: Vec<bool>,
}

impl ScenarioRun for ProvokedRun {
    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        self.pacts.push(pact(game));
        let inside = game.tile(self.camp.0, self.camp.1).owner == Some(SONATA);
        self.inside.push(inside);
        let held = game
            .city_by_id(self.ours)
            .is_some_and(|city| city.owner == SONATA);
        json!({ "pact": pact(game), "camp_inside_borders": inside, "city_held": held })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let first_war = self.pacts.iter().position(|&pact| pact == "War");
        vec![
            Check {
                name: "sonata_provoked_camp_is_inside_its_borders",
                passed: self.inside.first() == Some(&true),
                detail: format!("camp inside after each turn: {:?}", self.inside),
            },
            Check {
                name: "sonata_provoked_declares_war_once_soured",
                passed: first_war.is_some_and(|turn| turn > 0),
                detail: format!("pact after each turn: {:?}", self.pacts),
            },
        ]
    }
}

// --- sonata-trade ---

const TRADE_TURNS: u32 = 3;
/// Turns within which a proposal of Sonata's must be accepted.
const TRADE_WITHIN: usize = 2;
/// Advances only seat 0 knows, and only Sonata knows; none is military.
const THEIRS: &[Tech] = &[Tech::MASONRY, Tech::CEREMONIAL_BURIAL, Tech::POTTERY];
const OURS: &[Tech] = &[Tech::ALPHABET, Tech::CEREMONIAL_BURIAL, Tech::WRITING];

fn setup_trade(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, _, _) = staged(map, THEIRS, OURS);
    let mut world = WorldBuilder::new(&mut game);
    world.unit(SONATA, UnitKind::Warrior, HOME);
    world.treasury(SONATA, 300);
    // Met long ago, in peace, with neutral feelings and no embassy.
    world.diplomacy(HUMAN, SONATA, Pact::Peace, 0, [0, 0]);
    world.finish();
    (
        game,
        Box::new(TradeRun {
            proposed: Vec::new(),
            accepted: Vec::new(),
            exchanged: Vec::new(),
        }),
    )
}

/// Sonata's own traces of `kind` this turn, by detail.
fn traces(game: &Simulation, kind: &str) -> Vec<String> {
    game.trace()
        .pending_events()
        .iter()
        .filter(|event| {
            event.kind == "agent.trace"
                && event.payload["seat"] == SONATA
                && event.payload["kind"] == kind
        })
        .map(|event| event.payload["detail"].as_str().unwrap_or("").to_owned())
        .collect()
}

struct TradeRun {
    /// Sonata's proposals and acceptances with their turn (0-based).
    proposed: Vec<(usize, String)>,
    accepted: Vec<(usize, String)>,
    /// Whether an advance had changed hands after each turn.
    exchanged: Vec<bool>,
}

impl ScenarioRun for TradeRun {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn observe_turn(&mut self, game: &Simulation, completed: u32) -> Value {
        let turn = completed.saturating_sub(1) as usize;
        for detail in traces(game, "deal_proposed") {
            self.proposed.push((turn, detail));
        }
        for detail in traces(game, "deal_accepted") {
            self.accepted.push((turn, detail));
        }
        let learned = |seat: usize, from: &[Tech], to: &[Tech]| {
            from.iter()
                .any(|tech| !to.contains(tech) && game.has_tech(seat, *tech))
        };
        let gained = learned(SONATA, THEIRS, OURS) || learned(HUMAN, OURS, THEIRS);
        self.exchanged.push(gained);
        json!({
            "pact": pact(game),
            "proposed": self.proposed,
            "accepted": self.accepted,
            "advance_exchanged": gained,
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let accepted_in_time = self.accepted.iter().any(|&(turn, _)| turn < TRADE_WITHIN);
        let exchanged = self
            .exchanged
            .iter()
            .take(TRADE_WITHIN)
            .any(|&gained| gained);
        vec![
            Check {
                name: "sonata_trade_proposes_to_the_classic_ai",
                passed: !self.proposed.is_empty(),
                detail: format!("(turn, proposal): {:?}", self.proposed),
            },
            Check {
                name: "sonata_trade_classic_ai_accepts",
                passed: accepted_in_time && exchanged,
                detail: format!(
                    "(turn, accepted): {:?}; advance exchanged after each turn: {:?}",
                    self.accepted, self.exchanged
                ),
            },
        ]
    }
}

// --- sonata-sue-for-peace (wave 8A) ---

const SUE_TURNS: u32 = 8;
/// The turn after which seat 0 declares war, and the turn after which it
/// razes Sonata's two towns.
const SUE_DECLARE_AFTER: u32 = 0;
const SUE_RAZE_AFTER: u32 = 3;
/// Turns after the razing within which Sonata must ask for peace.
const SUE_WITHIN: u32 = 2;

fn setup_sue(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, ours, _) = staged(map, &[Tech::BRONZE_WORKING], &[Tech::BRONZE_WORKING]);
    let mut world = WorldBuilder::new(&mut game);
    // The stronger army in sight, so the war's ratio says Sonata is winning.
    for kind in [
        UnitKind::Spearman,
        UnitKind::Spearman,
        UnitKind::Archer,
        UnitKind::Archer,
    ] {
        world.unit(SONATA, kind, HOME);
    }
    // Two size-1 towns, each with a Warrior.
    let mut towns = Vec::new();
    for dy in [-5, 5] {
        let position = offset_native_by_map(HOME.0, HOME.1, 0, dy);
        let town = world.city(SONATA, position, 1);
        world.city_workers(town, 1);
        world.unit(SONATA, UnitKind::Warrior, position);
        towns.push(town);
    }
    world.treasury(SONATA, 200);
    world.diplomacy(HUMAN, SONATA, Pact::Peace, 0, [0, 0]);
    world.finish();
    (
        game,
        Box::new(SueRun {
            ours,
            towns,
            declared: None,
            razed: false,
            proposals: Vec::new(),
            pacts: Vec::new(),
            accepted: None,
        }),
    )
}

struct SueRun {
    ours: CityId,
    towns: Vec<CityId>,
    declared: Option<bool>,
    razed: bool,
    /// Sonata's peace proposals: turn (0-based) and trace detail.
    proposals: Vec<(u32, String)>,
    pacts: Vec<&'static str>,
    /// Whether seat 0 could take the offer that waited for it.
    accepted: Option<bool>,
}

impl ScenarioRun for SueRun {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn before_turn(&mut self, game: &mut Simulation, completed: u32) {
        if completed == SUE_DECLARE_AFTER {
            self.declared = Some(game.cancel_pact(HUMAN, SONATA));
        } else if completed == SUE_RAZE_AFTER {
            for &town in &self.towns {
                if game.city_by_id(town).is_some() {
                    game.remove_city_because(town, CityRemoval::Conquest, Some(HUMAN));
                    self.razed = true;
                }
            }
        } else if let Some(offer) = game.treaty_offer(SONATA) {
            self.accepted = Some(game.apply(Command::AcceptOffer(SONATA, offer)));
        }
    }

    fn observe_turn(&mut self, game: &Simulation, completed: u32) -> Value {
        let turn = completed.saturating_sub(1);
        for detail in traces(game, "peace_proposed") {
            self.proposals.push((turn, detail));
        }
        self.pacts.push(pact(game));
        let held = game
            .city_by_id(self.ours)
            .is_some_and(|city| city.owner == SONATA);
        json!({ "pact": pact(game), "city_held": held, "peace_proposed": self.proposals })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let early = self
            .proposals
            .iter()
            .filter(|(turn, _)| *turn < SUE_RAZE_AFTER)
            .count();
        let sued = self
            .proposals
            .iter()
            .any(|(turn, _)| *turn >= SUE_RAZE_AFTER && *turn < SUE_RAZE_AFTER + SUE_WITHIN);
        let tribute = self
            .proposals
            .iter()
            .any(|(_, detail)| detail.contains("tribute") && !detail.ends_with("tribute 0"));
        vec![
            Check {
                name: "sonata_sue_war_declared_and_towns_razed",
                passed: self.declared == Some(true) && self.razed,
                detail: format!("declared {:?}, razed {}", self.declared, self.razed),
            },
            Check {
                name: "sonata_sue_fights_on_while_winning",
                passed: early == 0,
                detail: format!("peace proposals before the razing: {early}"),
            },
            Check {
                name: "sonata_sue_asks_for_peace_once_losing",
                passed: sued,
                detail: format!("(turn, proposal): {:?}", self.proposals),
            },
            Check {
                name: "sonata_sue_offers_gold_when_losing",
                passed: tribute,
                detail: format!("(turn, proposal): {:?}", self.proposals),
            },
            Check {
                name: "sonata_sue_acceptance_ends_the_war",
                passed: self.accepted == Some(true) && self.pacts.last() == Some(&"Peace"),
                detail: format!("accepted {:?}, pacts {:?}", self.accepted, self.pacts),
            },
        ]
    }
}
