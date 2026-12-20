//! Sonata's siege units (design `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`,
//! E5 and E18), staged on open grassland with Sonata in seat 1 and a
//! passive nation in seat 0 at war with it. The passive nation's city of
//! five, six tiles away on Hills behind City Walls, holds one fortified
//! veteran Spearman, watched by a Sonata Warrior beside it. Sonata's city holds a
//! garrison of Spearmen and a reserve of six Archers and a spare Spearman.
//! Against a fortified veteran Spearman on Hills behind Walls an Archer
//! wins about one fight in thirteen, below `ASSAULT_FLOOR_ODDS`, so the
//! Archers alone are no campaign; with the Walls down the odds are far
//! better, and wave 6A's walk, carrying each loser's damage to the next
//! attacker, then takes the city. (A regular Spearman is no longer enough:
//! under the present combat rules an Archer beats it more than one time in
//! six, and the control launched.) The Walls of a town take every shot of
//! a land gun until they fall, and Sonata fires one volley before it
//! attacks, so the reserve holds six Catapults to bring them down in it.
//! (Before wave 6A the city had no Walls: the old walk counted nothing for
//! an attacker below `SIEGE_MIN_ODDS`. Five Archers take an unwalled city
//! nearly every time, so the Walls keep the control a control; a sixth
//! Archer brings the walk with the Catapults over the launch margin.) The runner
//! seats the agent, so these need a binary that registers it.
//!
//! - `sonata-siege`: the reserve also holds six Catapults. Passes when
//!   Sonata launches a campaign with them, bombards the city and takes it.
//! - `sonata-siege-control`: the same without the Catapults. Passes when
//!   Sonata launches no campaign and the city stays with its owner, so the
//!   siege units are what made the difference.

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
/// Steps from Sonata's city to the target.
const TARGET_STEPS: i32 = 6;
const SIEGE_TURNS: u32 = 24;
const ARCHERS: usize = 6;
/// The target's size: big enough that shots on its citizens leave a city
/// to take (taking a city of one destroys it, and Sonata stops firing at a
/// city below size 3).
const TARGET_SIZE: i32 = 5;
const CATAPULTS: usize = 6;
/// The guard's rank: a veteran's fourth hit point.
const VETERAN: usize = 2;

pub(super) const SIEGE: Scenario = Scenario::new(
    "sonata-siege",
    2,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_siege,
    },
)
.turns(SIEGE_TURNS)
.agents(AGENTS);

pub(super) const CONTROL: Scenario = Scenario::new(
    "sonata-siege-control",
    2,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_control,
    },
)
.turns(SIEGE_TURNS)
.agents(AGENTS);

fn setup_siege(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, true)
}

fn setup_control(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, false)
}

fn staged(map: GeneratedMap, catapults: bool) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::MASONRY]),
            },
            CivPreset {
                id: "rome",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, -3000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Grassland),
        ..Default::default()
    });
    let target_at = offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS, 0);
    world.terrain(target_at, Terrain::Hills);
    let home = world.city(SONATA, HOME, 4);
    world.city_workers(home, 4);
    world.production_stock(home, Production::Building(Building::BARRACKS), 0);
    for _ in 0..3 {
        world.unit(SONATA, UnitKind::Spearman, HOME);
    }
    world.unit(SONATA, UnitKind::Spearman, HOME);
    for _ in 0..ARCHERS {
        world.unit(SONATA, UnitKind::Archer, HOME);
    }
    if catapults {
        for _ in 0..CATAPULTS {
            world.unit(SONATA, UnitKind::Catapult, HOME);
        }
    }
    let target = world.city(HUMAN, target_at, TARGET_SIZE);
    world.city_workers(target, TARGET_SIZE as usize);
    world.city_improvement(target, Building::CITY_WALLS);
    world.production_stock(target, Production::Building(Building::COINAGE), 0);
    let guard = world.unit(HUMAN, UnitKind::Spearman, target_at);
    world.unit_experience_rank(guard, VETERAN);
    world.unit_readiness(
        guard,
        UnitReadiness {
            moves_left: 0,
            fuel: 0,
            state: UnitState::Fortified,
        },
    );
    // A second city, unknown to Sonata, keeps the passive nation alive
    // once the target falls.
    let refuge = offset_native_by_map(HOME.0, HOME.1, 0, 14);
    let second = world.city(HUMAN, refuge, 2);
    world.city_workers(second, 2);
    world.production_stock(second, Production::Building(Building::COINAGE), 0);
    world.unit(HUMAN, UnitKind::Warrior, refuge);
    // A Warrior beside the city watches it, so Sonata plans against the
    // one defender it sees rather than a guess from the city's size.
    let lookout_at = offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS - 1, 0);
    world.unit(SONATA, UnitKind::Warrior, lookout_at);
    world.treasury(SONATA, 300);
    for dx in -8..=8 {
        for dy in -8..=8 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    world.diplomacy(HUMAN, SONATA, Pact::War, 1, [20, 20]);
    world.finish();
    // Sonata remembers the target city from an earlier look.
    capture_known_tiles(&mut game, SONATA);
    let run = Siege {
        catapults,
        target,
        launched: None,
        siege_units: None,
        bombarded: Vec::new(),
        ended: Vec::new(),
        captured_turn: None,
        faults: Vec::new(),
        final_owner: None,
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

/// The number after `word ` in a trace detail.
fn number_after(detail: &str, word: &str) -> Option<u32> {
    let rest = detail.split(&format!("{word} ")).nth(1)?;
    rest.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

struct Siege {
    catapults: bool,
    target: CityId,
    /// The game turn the first campaign was launched.
    launched: Option<u32>,
    /// Siege units the first campaign committed (its trace's `bombard`).
    siege_units: Option<u32>,
    /// Turns with the shots the campaign fired at the target.
    bombarded: Vec<(u32, u32)>,
    ended: Vec<(u32, &'static str, String)>,
    captured_turn: Option<u32>,
    faults: Vec<String>,
    final_owner: Option<usize>,
}

impl ScenarioRun for Siege {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        let turn = game.turn().max(0) as u32;
        for detail in agent_traces(game, "campaign_launched") {
            if self.launched.is_none() {
                self.launched = Some(turn);
                self.siege_units = number_after(&detail, "bombard");
            }
        }
        for detail in agent_traces(game, "campaign_bombarded") {
            if let Some(shots) = number_after(&detail, "shots") {
                self.bombarded.push((turn, shots));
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
        let city = game.city_by_id(self.target);
        self.final_owner = city.map(|city| city.owner);
        if self.captured_turn.is_none() && self.final_owner == Some(SONATA) {
            self.captured_turn = Some(turn);
        }
        let defenders: Vec<Value> = city
            .map(|city| {
                game.units()
                    .iter()
                    .filter(|unit| (unit.x, unit.y) == (city.x, city.y) && unit.owner != SONATA)
                    .map(|unit| json!({ "id": unit.id, "hp": unit.hp }))
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "turn": turn,
            "target_owner": self.final_owner,
            "defenders": defenders,
            "launched": self.launched,
            "bombarded": self.bombarded,
        })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        let mut checks = vec![Check {
            name: "sonata_siege_no_faults",
            passed: self.faults.is_empty(),
            detail: format!("{:?}", self.faults),
        }];
        if self.catapults {
            checks.push(Check {
                name: "sonata_siege_launches_with_its_catapults",
                passed: self.launched.is_some()
                    && self
                        .siege_units
                        .is_some_and(|units| units as usize == CATAPULTS),
                detail: format!(
                    "launched on turn {:?} with {:?} siege units",
                    self.launched, self.siege_units
                ),
            });
            let first_shot = self.bombarded.first().map(|&(turn, _)| turn);
            checks.push(Check {
                name: "sonata_siege_bombards_before_taking_the_city",
                passed: first_shot.is_some_and(|shot| self.captured_turn.is_none_or(|t| shot <= t)),
                detail: format!(
                    "shots by turn {:?}; taken on turn {:?}",
                    self.bombarded, self.captured_turn
                ),
            });
            let end = self.ended.first();
            checks.push(Check {
                name: "sonata_siege_takes_the_city",
                passed: self.captured_turn.is_some()
                    && end.is_some_and(|end| end.1 == "campaign_captured"),
                detail: format!(
                    "city held by {:?} after {completed} turns, taken on turn {:?}; ends {:?}",
                    self.final_owner, self.captured_turn, self.ended
                ),
            });
        } else {
            checks.push(Check {
                name: "sonata_siege_control_does_not_launch",
                passed: self.launched.is_none() && self.final_owner == Some(HUMAN),
                detail: format!(
                    "launched on turn {:?}; city held by {:?} after {completed} turns",
                    self.launched, self.final_owner
                ),
            });
        }
        checks
    }
}
