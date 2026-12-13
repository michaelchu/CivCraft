//! Sonata's peacetime strike force (wave 4A of the design
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`: E5, E9, E13),
//! staged on irrigated plains with Sonata in seat 1 and a passive nation in
//! seat 0, met and at peace. Sonata holds four cities, each with two
//! Spearmen and a Worker, and no attacker; it can build Swordsmen. Seat 0's
//! city of three, six tiles from Sonata's capital, is known to Sonata from
//! an earlier look, has two Wheat in its cross and holds one Warrior (it
//! makes Coinage, so no more); a second seat 0 Warrior stands in
//! Sonata's sight, so Sonata knows what seat 0 fields. A second seat 0 city,
//! unknown to Sonata, keeps seat 0 alive.
//!
//! - `sonata-buildup`: passes when Sonata plans a strike force against the
//!   known city, builds attackers for it while at peace, declares war on its
//!   own (E13, with the force's opportunity), launches a campaign with the
//!   force and takes the city, with no fault traced.
//!
//! Sonata is Greek (Scientific and Commercial): no militaristic temperament
//! adds to its desire, so the force's opportunity alone carries it to war.
//! The runner seats the agent, so this needs a binary that registers it.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::{Building, Tech},
    sim::{
        CityId, HUMAN, Pact, Production, Simulation, UnitKind,
        fixtures::{CivPreset, TileSurface, WorldBuilder, capture_known_tiles},
    },
    world::{GeneratedMap, Resource, Terrain, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const AGENTS: &[(usize, &str)] = &[(SONATA, "sonata")];
const HOME: (i32, i32) = (10, 24);
/// Map steps from Sonata's capital to the target, and to Sonata's other
/// cities.
const TARGET_STEPS: i32 = 6;
const OUR_CITIES: [(i32, i32); 3] = [(-4, 0), (0, -4), (0, 4)];
/// Where seat 0's second Warrior stands, in Sonata's sight.
const SEEN: (i32, i32) = (-2, -2);
const BUILDUP_TURNS: u32 = 40;

pub(super) const BUILDUP: Scenario = Scenario::new(
    "sonata-buildup",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_buildup,
    },
)
.turns(BUILDUP_TURNS)
.agents(AGENTS);

fn setup_buildup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(&[Tech::BRONZE_WORKING]),
            },
            CivPreset {
                id: "greece",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE, Tech::IRON_WORKING]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, -3000);
    // Irrigated plains: two food and a shield on every tile, so the cities
    // neither starve nor lack production.
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Plains),
        irrigation: Some(true),
        ..Default::default()
    });
    let mut ours = vec![HOME];
    ours.extend(
        OUR_CITIES
            .iter()
            .map(|&(dx, dy)| offset_native_by_map(HOME.0, HOME.1, dx, dy)),
    );
    for &at in &ours {
        let city = world.city(SONATA, at, 5);
        world.city_workers(city, 5);
        // Coinage: Sonata chooses every city's build on its first turn.
        world.production_stock(city, Production::Building(Building::COINAGE), 0);
        for _ in 0..2 {
            world.unit(SONATA, UnitKind::Spearman, at);
        }
        world.unit(SONATA, UnitKind::Worker, at);
    }
    let target_at = offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS, 0);
    // Two bonus resources in its cross make it worth a war (E4).
    for (dx, dy) in [(1, 0), (0, 1)] {
        world.tile_surface(
            offset_native_by_map(target_at.0, target_at.1, dx, dy),
            TileSurface {
                resource: Some(Some(Resource::Wheat)),
                ..Default::default()
            },
        );
    }
    let target = world.city(HUMAN, target_at, 3);
    world.city_workers(target, 3);
    // Seat 0 is passive: Coinage keeps its garrison at the one Warrior.
    world.production_stock(target, Production::Building(Building::COINAGE), 0);
    world.unit(HUMAN, UnitKind::Warrior, target_at);
    // Seen by Sonata, away from the road to the target: what seat 0
    // fields.
    world.unit(
        HUMAN,
        UnitKind::Warrior,
        offset_native_by_map(HOME.0, HOME.1, SEEN.0, SEEN.1),
    );
    let refuge = offset_native_by_map(HOME.0, HOME.1, 0, 14);
    let second = world.city(HUMAN, refuge, 2);
    world.city_workers(second, 2);
    world.production_stock(second, Production::Building(Building::COINAGE), 0);
    world.unit(HUMAN, UnitKind::Warrior, refuge);
    world.treasury(SONATA, 100);
    for dx in -8..=8 {
        for dy in -8..=8 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    world.diplomacy(HUMAN, SONATA, Pact::Peace, 0, [0, 0]);
    world.finish();
    // Sonata remembers the target city from an earlier look.
    capture_known_tiles(&mut game, SONATA);
    let run = Buildup {
        target,
        planned: None,
        built: Vec::new(),
        declared: None,
        launched: None,
        captured: None,
        ended: Vec::new(),
        faults: Vec::new(),
        pact_at_war_before_declaration: false,
    };
    (game, Box::new(run))
}

/// Sonata's own traces of `kind` this turn, by detail.
fn agent_traces(game: &Simulation, kind: &str) -> Vec<String> {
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

/// A land unit stronger in attack than in defence.
fn is_attacker(kind: UnitKind) -> bool {
    let stats = kind.stats();
    kind.is_military() && !kind.is_naval() && stats.attack > stats.defense
}

struct Buildup {
    target: CityId,
    /// The first strike plan with attackers wanted: turn and detail.
    planned: Option<(u32, String)>,
    /// Sonata's attackers seen, with the turn each was first seen.
    built: Vec<(u32, u32)>,
    declared: Option<(u32, String)>,
    launched: Option<(u32, String)>,
    captured: Option<u32>,
    ended: Vec<(u32, &'static str, String)>,
    faults: Vec<String>,
    /// War before Sonata declared it (seat 0 is passive, so never).
    pact_at_war_before_declaration: bool,
}

impl ScenarioRun for Buildup {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        let turn = game.turn().max(0) as u32;
        for detail in agent_traces(game, "strike_plan") {
            if self.planned.is_none() && !detail.contains("wanted 0") && detail != "none" {
                self.planned = Some((turn, detail));
            }
        }
        for detail in agent_traces(game, "war_declared") {
            if self.declared.is_none() {
                self.declared = Some((turn, detail));
            }
        }
        if self.declared.is_none() && game.pact(HUMAN, SONATA) == Pact::War {
            self.pact_at_war_before_declaration = true;
        }
        for detail in agent_traces(game, "campaign_launched") {
            if self.launched.is_none() {
                self.launched = Some((turn, detail));
            }
        }
        for kind in [
            "campaign_captured",
            "campaign_aborted",
            "campaign_expired",
            "campaign_ended",
            "campaign_dissolved",
        ] {
            for detail in agent_traces(game, kind) {
                self.ended.push((turn, kind, detail));
            }
        }
        for kind in ["fault_plan_expired", "fault_unassigned_unit"] {
            for detail in agent_traces(game, kind) {
                self.faults.push(format!("turn {turn} {kind}: {detail}"));
            }
        }
        for unit in game.units() {
            if unit.owner == SONATA
                && is_attacker(unit.kind)
                && !self.built.iter().any(|&(id, _)| id == unit.id.get())
            {
                self.built.push((unit.id.get(), turn));
            }
        }
        let owner = game.city_by_id(self.target).map(|city| city.owner);
        if self.captured.is_none() && owner == Some(SONATA) {
            self.captured = Some(turn);
        }
        json!({
            "turn": turn,
            "pact": game.pact(HUMAN, SONATA).name(),
            "attackers_built": self.built.len(),
            "target_owner": owner,
        })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        let built_before_war = self
            .built
            .iter()
            .filter(|&&(_, turn)| self.declared.as_ref().is_none_or(|(war, _)| turn <= *war))
            .count();
        vec![
            Check {
                name: "sonata_buildup_plans_a_strike_force",
                passed: self.planned.is_some(),
                detail: format!("first plan {:?}", self.planned),
            },
            Check {
                name: "sonata_buildup_builds_attackers_in_peace",
                passed: built_before_war > 0,
                detail: format!(
                    "{built_before_war} attackers before the war; (unit, turn first seen) {:?}",
                    self.built
                ),
            },
            Check {
                name: "sonata_buildup_declares_war",
                passed: self.declared.is_some() && !self.pact_at_war_before_declaration,
                detail: format!("declared {:?}", self.declared),
            },
            Check {
                name: "sonata_buildup_launches_a_campaign",
                passed: self.launched.is_some(),
                detail: format!("launched {:?}", self.launched),
            },
            Check {
                name: "sonata_buildup_takes_the_city",
                passed: self.captured.is_some(),
                detail: format!(
                    "taken on turn {:?} of {completed}; ends {:?}",
                    self.captured, self.ended
                ),
            },
            Check {
                name: "sonata_buildup_no_faults",
                passed: self.faults.is_empty(),
                detail: format!("{:?}", self.faults),
            },
        ]
    }
}
