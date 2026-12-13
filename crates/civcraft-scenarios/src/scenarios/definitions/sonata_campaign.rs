//! Sonata's land campaigns (design `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`,
//! E2, E4–E6 and E18), each staged on open grassland with Sonata in seat 1
//! and a passive nation in seat 0 at war with it. Sonata's city holds a
//! full garrison of Spearmen and a reserve of three Swordsmen; the passive
//! nation's city, six tiles away, is known to Sonata from an earlier look
//! (remembered, not in sight). The runner seats the agent, so these need a
//! binary that registers it.
//!
//! - `sonata-campaign`: the city holds one Warrior. Passes when Sonata
//!   launches a campaign against it, marches and takes it.
//! - `sonata-withdraw`: once the campaign is under way, five Spearmen join
//!   the city's garrison. Passes when the campaign aborts for its odds
//!   without taking the city and the force walks back to Sonata's cities.
//! - `sonata-expiry`: once the campaign is under way, the eight tiles
//!   around the target turn to ocean, so the force cannot reach it. Passes
//!   when the campaign ends on its expiry turn (never later) and no other
//!   outcome ends it first.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::Tech,
    sim::{
        CityId, HUMAN, Pact, Production, Simulation, UnitId, UnitKind,
        fixtures::{CivPreset, TileSurface, WorldBuilder, capture_known_tiles},
    },
    world::{GeneratedMap, Terrain, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const AGENTS: &[(usize, &str)] = &[(SONATA, "sonata")];
const HOME: (i32, i32) = (10, 24);
/// Steps from Sonata's city to the target.
const TARGET_STEPS: i32 = 6;
const CAMPAIGN_TURNS: u32 = 16;
const WITHDRAW_TURNS: u32 = 20;
const EXPIRY_TURNS: u32 = 28;
/// Turns after the abort by which the force must be home.
const HOME_WITHIN: u32 = 9;
/// Spearmen that join the target's garrison in `sonata-withdraw`.
const REINFORCEMENTS: usize = 5;

pub(super) const CAMPAIGN: Scenario = Scenario::new(
    "sonata-campaign",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_campaign,
    },
)
.turns(CAMPAIGN_TURNS)
.agents(AGENTS);

pub(super) const WITHDRAW: Scenario = Scenario::new(
    "sonata-withdraw",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_withdraw,
    },
)
.turns(WITHDRAW_TURNS)
.agents(AGENTS);

pub(super) const EXPIRY: Scenario = Scenario::new(
    "sonata-expiry",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_expiry,
    },
)
.turns(EXPIRY_TURNS)
.agents(AGENTS);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Twist {
    None,
    Reinforce,
    Moat,
}

fn target_tile() -> (i32, i32) {
    offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS, 0)
}

fn setup_campaign(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, Twist::None)
}

fn setup_withdraw(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, Twist::Reinforce)
}

fn setup_expiry(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, Twist::Moat)
}

fn staged(map: GeneratedMap, twist: Twist) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(&[Tech::BRONZE_WORKING]),
            },
            CivPreset {
                id: "rome",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE, Tech::IRON_WORKING]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, -3000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Grassland),
        ..Default::default()
    });
    let home = world.city(SONATA, HOME, 4);
    world.city_workers(home, 4);
    world.production_stock(
        home,
        Production::Building(crate::rules::Building::BARRACKS),
        0,
    );
    for _ in 0..3 {
        world.unit(SONATA, UnitKind::Spearman, HOME);
    }
    let force: Vec<UnitId> = (0..3)
        .map(|_| world.unit(SONATA, UnitKind::Swordsman, HOME))
        .collect();
    let target_at = target_tile();
    let target = world.city(HUMAN, target_at, 2);
    world.city_workers(target, 2);
    world.unit(HUMAN, UnitKind::Warrior, target_at);
    // A second city, unknown to Sonata, keeps the passive nation alive
    // once the target falls.
    let refuge = offset_native_by_map(HOME.0, HOME.1, 0, 14);
    let second = world.city(HUMAN, refuge, 2);
    world.city_workers(second, 2);
    world.unit(HUMAN, UnitKind::Warrior, refuge);
    world.treasury(SONATA, 100);
    for dx in -8..=8 {
        for dy in -8..=8 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    world.diplomacy(HUMAN, SONATA, Pact::War, 1, [-5000, -5000]);
    world.finish();
    // Sonata remembers the target city from an earlier look.
    capture_known_tiles(&mut game, SONATA);
    let run = Campaign {
        twist,
        target,
        target_at,
        force,
        launched: None,
        expiry: None,
        twisted: false,
        phases: Vec::new(),
        ended: Vec::new(),
        captured_turn: None,
        home_turn: None,
        faults: Vec::new(),
        final_owner: None,
        lost: 0,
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

struct Campaign {
    twist: Twist,
    target: CityId,
    target_at: (i32, i32),
    force: Vec<UnitId>,
    /// The game turn the first campaign was launched, and its expiry.
    launched: Option<u32>,
    expiry: Option<u32>,
    twisted: bool,
    /// Phase changes and ends seen, with their game turns.
    phases: Vec<(u32, String)>,
    ended: Vec<(u32, &'static str, String)>,
    captured_turn: Option<u32>,
    /// The first turn after an end with every surviving force unit in one of
    /// Sonata's cities.
    home_turn: Option<u32>,
    faults: Vec<String>,
    final_owner: Option<usize>,
    lost: usize,
}

impl Campaign {
    fn first_end(&self) -> Option<&(u32, &'static str, String)> {
        self.ended.first()
    }
}

impl ScenarioRun for Campaign {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn before_turn(&mut self, game: &mut Simulation, _completed: u32) {
        if self.launched.is_none() || self.twisted {
            return;
        }
        self.twisted = true;
        let mut world = WorldBuilder::new(game);
        match self.twist {
            Twist::None => {}
            Twist::Reinforce => {
                for _ in 0..REINFORCEMENTS {
                    world.unit(HUMAN, UnitKind::Spearman, self.target_at);
                }
            }
            Twist::Moat => {
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        if (dx, dy) != (0, 0) {
                            world.terrain(
                                offset_native_by_map(self.target_at.0, self.target_at.1, dx, dy),
                                Terrain::Ocean,
                            );
                        }
                    }
                }
            }
        }
        world.finish();
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        let turn = game.turn().max(0) as u32;
        for detail in agent_traces(game, "campaign_launched") {
            if self.launched.is_none() {
                self.launched = Some(turn);
                self.expiry = number_after(&detail, "expiry");
            }
        }
        for detail in agent_traces(game, "campaign_phase") {
            self.phases.push((turn, detail));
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
        let cities: Vec<(i32, i32)> = game
            .cities()
            .iter()
            .filter(|city| city.owner == SONATA)
            .map(|city| (city.x, city.y))
            .collect();
        let alive: Vec<_> = self
            .force
            .iter()
            .filter_map(|&id| game.unit_by_id(id))
            .collect();
        self.lost = self.force.len() - alive.len();
        let home = !alive.is_empty() && alive.iter().all(|unit| cities.contains(&(unit.x, unit.y)));
        if home && !self.ended.is_empty() && self.home_turn.is_none() {
            self.home_turn = Some(turn);
        }
        let units: Vec<_> = alive
            .iter()
            .map(|unit| json!({ "id": unit.id, "at": (unit.x, unit.y), "hp": unit.hp }))
            .collect();
        json!({
            "turn": turn,
            "force": units,
            "target_owner": self.final_owner,
            "launched": self.launched,
            "expiry": self.expiry,
        })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        let mut checks = vec![
            Check {
                name: "sonata_campaign_launched",
                passed: self.launched.is_some(),
                detail: format!(
                    "launched on turn {:?}, expiry {:?}",
                    self.launched, self.expiry
                ),
            },
            Check {
                name: "sonata_campaign_no_faults",
                passed: self.faults.is_empty(),
                detail: format!("{:?}", self.faults),
            },
        ];
        let end = self.first_end().cloned();
        match self.twist {
            Twist::None => {
                let marched = self.phases.iter().any(|(_, phase)| phase.contains("siege"));
                checks.push(Check {
                    name: "sonata_campaign_marches_to_the_target",
                    passed: marched,
                    detail: format!("phases {:?}", self.phases),
                });
                checks.push(Check {
                    name: "sonata_campaign_takes_the_city",
                    passed: self.captured_turn.is_some()
                        && end.as_ref().is_some_and(|end| end.1 == "campaign_captured"),
                    detail: format!(
                        "city held by {:?} after {completed} turns, taken on turn {:?}; ends {:?}",
                        self.final_owner, self.captured_turn, self.ended
                    ),
                });
            }
            Twist::Reinforce => {
                let aborted = end
                    .as_ref()
                    .is_some_and(|end| end.1 == "campaign_aborted" && end.2.contains("odds"));
                checks.push(Check {
                    name: "sonata_withdraw_aborts_on_odds",
                    passed: aborted && self.captured_turn.is_none(),
                    detail: format!("ends {:?}; city held by {:?}", self.ended, self.final_owner),
                });
                let home_in_time = match (end.as_ref(), self.home_turn) {
                    (Some(end), Some(home)) => home <= end.0 + HOME_WITHIN,
                    _ => false,
                };
                checks.push(Check {
                    name: "sonata_withdraw_force_goes_home",
                    passed: home_in_time && self.lost == 0,
                    detail: format!(
                        "home on turn {:?} (within {HOME_WITHIN} of the end), {} of {} lost",
                        self.home_turn,
                        self.lost,
                        self.force.len()
                    ),
                });
            }
            Twist::Moat => {
                let on_time = match (end.as_ref(), self.expiry) {
                    (Some(end), Some(expiry)) => end.1 == "campaign_expired" && end.0 == expiry,
                    _ => false,
                };
                checks.push(Check {
                    name: "sonata_expiry_ends_on_its_expiry_turn",
                    passed: on_time,
                    detail: format!("expiry {:?}; ends {:?}", self.expiry, self.ended),
                });
            }
        }
        checks
    }
}
