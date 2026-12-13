//! Sonata's campaign force (wave 7A of the design
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`: E5, E9), staged
//! on irrigated plains joined by roads, with Sonata in seat 1 and a passive
//! nation in seat 0 at war with it. Sonata holds four cities of five, each
//! with two Spearmen and a Worker, and a reserve of four more Spearmen in
//! its capital; it can build Archers and has no attacker. Seat 0's city of
//! three, six tiles from Sonata's capital, holds a fortified Spearman and
//! makes Coinage, watched by a Sonata Warrior beside it; a seat 0 Spearman
//! stands in Sonata's sight, so Sonata knows what seat 0 fields. A second seat 0 city, unknown to Sonata, keeps
//! seat 0 alive.
//!
//! Before wave 7A the reserve's Spearmen (attack 1) counted towards a
//! campaign's expected kills; since then only units stronger in attack than
//! in defence do, and a Spearman can only escort.
//!
//! - `sonata-strike-force`: passes when Sonata builds Archers for the
//!   campaign, launches it with real attackers (at most one escort among
//!   them), and takes the city, with no fault traced.
//!
//! The runner seats the agent, so this needs a binary that registers it.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::{Building, Tech},
    sim::{
        CityId, HUMAN, Pact, Production, Simulation, UnitKind, UnitState,
        fixtures::{CivPreset, TileSurface, UnitReadiness, WorldBuilder, capture_known_tiles},
    },
    world::{GeneratedMap, Terrain, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const AGENTS: &[(usize, &str)] = &[(SONATA, "sonata")];
const HOME: (i32, i32) = (10, 24);
/// Map steps from Sonata's capital to the target, and to Sonata's other
/// cities.
const TARGET_STEPS: i32 = 6;
const OUR_CITIES: [(i32, i32); 3] = [(-4, 0), (0, -4), (0, 4)];
/// Where seat 0's watched Spearman stands, in Sonata's sight.
const SEEN: (i32, i32) = (-2, -2);
const RESERVE_SPEARMEN: usize = 4;
const TARGET_DEFENDERS: usize = 1;
const STRIKE_TURNS: u32 = 60;

pub(super) const STRIKE_FORCE: Scenario = Scenario::new(
    "sonata-strike-force",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup,
    },
)
.turns(STRIKE_TURNS)
.agents(AGENTS);

fn setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(&[Tech::BRONZE_WORKING]),
            },
            CivPreset {
                id: "greece",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, -3000);
    // Irrigated plains with roads: two food and a shield on every tile.
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Plains),
        irrigation: Some(true),
        road: Some(true),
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
    for _ in 0..RESERVE_SPEARMEN {
        world.unit(SONATA, UnitKind::Spearman, HOME);
    }
    let target_at = offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS, 0);
    let target = world.city(HUMAN, target_at, 3);
    world.city_workers(target, 3);
    // Seat 0 is passive: Coinage keeps its garrison as it is.
    world.production_stock(target, Production::Building(Building::COINAGE), 0);
    for _ in 0..TARGET_DEFENDERS {
        let guard = world.unit(HUMAN, UnitKind::Spearman, target_at);
        world.unit_readiness(
            guard,
            UnitReadiness {
                moves_left: 0,
                fuel: 0,
                state: UnitState::Fortified,
            },
        );
    }
    world.unit(
        HUMAN,
        UnitKind::Spearman,
        offset_native_by_map(HOME.0, HOME.1, SEEN.0, SEEN.1),
    );
    // A Warrior beside the city watches it, so Sonata plans against the
    // defenders it sees rather than a guess from the city's size.
    let lookout_at = offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS - 1, 0);
    world.unit(SONATA, UnitKind::Warrior, lookout_at);
    let refuge = offset_native_by_map(HOME.0, HOME.1, 0, 14);
    let second = world.city(HUMAN, refuge, 2);
    world.city_workers(second, 2);
    world.production_stock(second, Production::Building(Building::COINAGE), 0);
    world.unit(HUMAN, UnitKind::Warrior, refuge);
    world.treasury(SONATA, 150);
    for dx in -8..=8 {
        for dy in -8..=8 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    world.diplomacy(HUMAN, SONATA, Pact::War, 1, [-5000, -5000]);
    world.finish();
    // Sonata remembers the target city from an earlier look.
    capture_known_tiles(&mut game, SONATA);
    let run = StrikeForce {
        target,
        archers: Vec::new(),
        launches: Vec::new(),
        captured_turn: None,
        final_owner: None,
        faults: Vec::new(),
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

/// The kinds a `campaign_launched` trace names (`kinds Archer:3,...`), by
/// count.
fn launched_kinds(detail: &str) -> Vec<(String, usize)> {
    let Some(list) = detail.split("kinds ").nth(1) else {
        return Vec::new();
    };
    list.split_whitespace()
        .next()
        .unwrap_or("")
        .split(',')
        .filter_map(|entry| {
            let (name, count) = entry.split_once(':')?;
            Some((name.replace('_', " "), count.parse().ok()?))
        })
        .collect()
}

/// A land unit stronger in attack than in defence, by the name a trace
/// gives it.
fn is_attacker_named(name: &str) -> bool {
    UnitKind::all()
        .find(|kind| kind.name() == name)
        .is_some_and(|kind| {
            let stats = kind.stats();
            kind.is_military() && !kind.is_naval() && stats.attack > stats.defense
        })
}

struct StrikeForce {
    target: CityId,
    /// Ids of every Archer of Sonata's seen (it starts with none).
    archers: Vec<u32>,
    /// Each launch: turn, attackers, other units.
    launches: Vec<(u32, usize, usize)>,
    captured_turn: Option<u32>,
    final_owner: Option<usize>,
    faults: Vec<String>,
}

impl ScenarioRun for StrikeForce {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        let turn = game.turn().max(0) as u32;
        for unit in game.units() {
            if unit.owner == SONATA
                && unit.kind == UnitKind::Archer
                && !self.archers.contains(&unit.id.get())
            {
                self.archers.push(unit.id.get());
            }
        }
        for detail in agent_traces(game, "campaign_launched") {
            let kinds = launched_kinds(&detail);
            let attackers = kinds
                .iter()
                .filter(|(name, _)| is_attacker_named(name))
                .map(|(_, count)| count)
                .sum();
            let others = kinds
                .iter()
                .filter(|(name, _)| !is_attacker_named(name))
                .map(|(_, count)| count)
                .sum();
            self.launches.push((turn, attackers, others));
        }
        for kind in ["fault_plan_expired", "fault_unassigned_unit"] {
            for detail in agent_traces(game, kind) {
                self.faults.push(format!("turn {turn} {kind}: {detail}"));
            }
        }
        self.final_owner = game.city_by_id(self.target).map(|city| city.owner);
        if self.captured_turn.is_none() && self.final_owner == Some(SONATA) {
            self.captured_turn = Some(turn);
        }
        json!({
            "turn": turn,
            "target_owner": self.final_owner,
            "archers_built": self.archers.len(),
            "launches": self.launches,
        })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        let before_capture: Vec<&(u32, usize, usize)> = self
            .launches
            .iter()
            .filter(|(turn, ..)| self.captured_turn.is_none_or(|taken| *turn <= taken))
            .collect();
        vec![
            Check {
                name: "sonata_strike_force_no_faults",
                passed: self.faults.is_empty(),
                detail: format!("{:?}", self.faults),
            },
            Check {
                name: "sonata_strike_force_builds_attackers",
                passed: !self.archers.is_empty(),
                detail: format!("{} Archers built", self.archers.len()),
            },
            Check {
                name: "sonata_strike_force_launches_real_attackers",
                passed: !before_capture.is_empty()
                    && before_capture
                        .iter()
                        .all(|&&(_, attackers, others)| attackers >= 2 && others <= 1),
                detail: format!("launches (turn, attackers, others): {:?}", self.launches),
            },
            Check {
                name: "sonata_strike_force_takes_the_city",
                passed: self.captured_turn.is_some(),
                detail: format!(
                    "city held by {:?} after {completed} turns, taken on turn {:?}",
                    self.final_owner, self.captured_turn
                ),
            },
        ]
    }
}
