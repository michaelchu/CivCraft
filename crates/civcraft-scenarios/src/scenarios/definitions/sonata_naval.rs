//! Sonata's amphibious campaigns (design
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`, E20), staged on
//! two islands in an ocean, with Sonata in seat 1 and a passive nation in
//! seat 0 at war with it. Sonata's island holds a coastal city with a
//! garrison of Spearmen and a reserve of three Swordsmen; the passive
//! nation's city stands on a second island across a Coast channel (safe for
//! Galleys before Astronomy), known to Sonata from an earlier look. A
//! further passive city, far away and unknown to Sonata, keeps seat 0 alive.
//! The runner seats the agent, so these need a binary that registers it.
//!
//! - `sonata-sea-invasion`: Sonata has no ships. Passes when it builds a
//!   transport, launches a campaign by sea, lands beside the city and takes
//!   it.
//! - `sonata-sea-escort`: two Galleys and a Frigate wait in Sonata's port,
//!   and a passive Galley of the rival lies in the channel. Passes when the
//!   campaign goes by sea and, on every turn its loaded transports end at
//!   sea, an escort shares their tile, or the fleet waits in port; no ship
//!   or soldier is lost.
//! - `sonata-sea-abort`: two Galleys wait in the port; once the force is
//!   at sea, five Spearmen join the target's garrison. Passes when the
//!   campaign aborts before the force lands, without taking the city, and
//!   the whole force is back in Sonata's cities, none lost.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::{Building, Tech},
    sim::{
        CityId, HUMAN, Pact, Production, Simulation, UnitId, UnitKind,
        fixtures::{CivPreset, TilePreset, TileSurface, WorldBuilder, capture_known_tiles},
    },
    world::{GeneratedMap, Terrain, TerrainBase, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const AGENTS: &[(usize, &str)] = &[(SONATA, "sonata")];
const HOME: (i32, i32) = (10, 24);
/// Steps from Sonata's port to the target city.
const TARGET_STEPS: i32 = 9;
const INVASION_TURNS: u32 = 45;
const ESCORT_TURNS: u32 = 30;
const ABORT_TURNS: u32 = 30;
/// Turns after the abort by which the force must be home.
const HOME_WITHIN: u32 = 10;
/// Spearmen that join the target's garrison in `sonata-sea-abort`.
const REINFORCEMENTS: usize = 5;

pub(super) const INVASION: Scenario = Scenario::new(
    "sonata-sea-invasion",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_invasion,
    },
)
.turns(INVASION_TURNS)
.agents(AGENTS);

pub(super) const ESCORT: Scenario = Scenario::new(
    "sonata-sea-escort",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_escort,
    },
)
.turns(ESCORT_TURNS)
.agents(AGENTS);

pub(super) const ABORT: Scenario = Scenario::new(
    "sonata-sea-abort",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_abort,
    },
)
.turns(ABORT_TURNS)
.agents(AGENTS);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Twist {
    Invade,
    Escort,
    Reinforce,
}

fn at(dx: i32, dy: i32) -> (i32, i32) {
    offset_native_by_map(HOME.0, HOME.1, dx, dy)
}

fn setup_invasion(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, Twist::Invade)
}

fn setup_escort(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, Twist::Escort)
}

fn setup_abort(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, Twist::Reinforce)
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
                technologies: Some(&[
                    Tech::BRONZE_WORKING,
                    Tech::WARRIOR_CODE,
                    Tech::IRON_WORKING,
                    Tech::ALPHABET,
                    Tech::MAP_MAKING,
                ]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, -3000);
    world.completed_great_wonders();
    // A Coast sea around and between the islands: open Sea or Ocean would
    // sink a Galley before Astronomy.
    for dx in -7..=TARGET_STEPS + 4 {
        for dy in -5..=5 {
            world.tile(
                at(dx, dy),
                TilePreset::new(Terrain::Coast, TerrainBase::Sea),
            );
        }
    }
    // Sonata's island: irrigated Plains west of the port.
    let plains = TileSurface {
        terrain: Some(Terrain::Plains),
        irrigation: Some(true),
        resource: Some(None),
        river: Some(false),
        ..Default::default()
    };
    for dx in -5..=0 {
        for dy in -3..=3 {
            world.grassland(at(dx, dy));
            world.tile_surface(at(dx, dy), plains);
        }
    }
    // The target's island, with the target on its western shore.
    for dx in TARGET_STEPS..=TARGET_STEPS + 3 {
        for dy in -2..=2 {
            world.grassland(at(dx, dy));
        }
    }
    let home = world.city(SONATA, HOME, 4);
    world.city_workers(home, 4);
    // A second city on Sonata's island shares the upkeep.
    let inland = world.city(SONATA, at(-4, 0), 3);
    world.city_workers(inland, 3);
    for _ in 0..3 {
        world.unit(SONATA, UnitKind::Spearman, HOME);
    }
    let force: Vec<UnitId> = (0..3)
        .map(|_| world.unit(SONATA, UnitKind::Swordsman, HOME))
        .collect();
    let mut ships = Vec::new();
    if twist != Twist::Invade {
        for _ in 0..2 {
            ships.push(world.unit(SONATA, UnitKind::Galley, HOME));
        }
    }
    if twist == Twist::Escort {
        ships.push(world.unit(SONATA, UnitKind::Frigate, HOME));
        // A rival Galley lies in the channel, in sight of the port.
        world.unit(HUMAN, UnitKind::Galley, at(2, 1));
    }
    let target_at = at(TARGET_STEPS, 0);
    let target = world.city(HUMAN, target_at, 2);
    world.city_workers(target, 2);
    // The passive cities build no more defenders.
    world.production_stock(target, Production::Building(Building::BARRACKS), 0);
    world.unit(HUMAN, UnitKind::Warrior, target_at);
    // A second city, unknown to Sonata, keeps the passive nation alive once
    // the target falls.
    let refuge = (30, 4);
    world.grassland(refuge);
    let second = world.city(HUMAN, refuge, 2);
    world.city_workers(second, 2);
    world.production_stock(second, Production::Building(Building::BARRACKS), 0);
    world.unit(HUMAN, UnitKind::Warrior, refuge);
    world.treasury(SONATA, 300);
    for dx in -8..=TARGET_STEPS + 4 {
        for dy in -6..=6 {
            world.mark_known(SONATA, at(dx, dy));
        }
    }
    world.diplomacy(HUMAN, SONATA, Pact::War, 1, [-5000, -5000]);
    world.reconcile_workers();
    world.finish();
    // Sonata remembers the target city (and the rival Galley) from an
    // earlier look.
    capture_known_tiles(&mut game, SONATA);
    let run = Invasion {
        twist,
        target,
        target_at,
        force,
        ships,
        launched: None,
        by_sea: false,
        transport_built: false,
        sailed: Vec::new(),
        waited: Vec::new(),
        landed: Vec::new(),
        unescorted: Vec::new(),
        twisted: false,
        ended: Vec::new(),
        captured_turn: None,
        home_turn: None,
        faults: Vec::new(),
        final_owner: None,
        lost: 0,
        ships_lost: 0,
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

fn is_transport(kind: UnitKind) -> bool {
    kind.transport_capacity() > 0
}

struct Invasion {
    twist: Twist,
    target: CityId,
    target_at: (i32, i32),
    force: Vec<UnitId>,
    /// Ships staged at the start.
    ships: Vec<UnitId>,
    launched: Option<u32>,
    by_sea: bool,
    transport_built: bool,
    sailed: Vec<u32>,
    waited: Vec<u32>,
    landed: Vec<u32>,
    /// Turns a loaded transport ended at sea with no escort on its tile.
    unescorted: Vec<String>,
    twisted: bool,
    ended: Vec<(u32, &'static str, String)>,
    captured_turn: Option<u32>,
    /// The first turn after an end with every surviving force unit in one of
    /// Sonata's cities.
    home_turn: Option<u32>,
    faults: Vec<String>,
    final_owner: Option<usize>,
    lost: usize,
    ships_lost: usize,
}

impl Invasion {
    /// Whether a force unit is aboard a ship on open water.
    fn at_sea(&self, game: &Simulation) -> bool {
        self.force
            .iter()
            .filter_map(|&id| game.unit_by_id(id))
            .any(|unit| {
                unit.transport.is_some()
                    && game.tile(unit.x, unit.y).terrain.is_water()
                    && game.city_at(unit.x, unit.y).is_none()
            })
    }
}

impl ScenarioRun for Invasion {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace", "unit.built"]
    }

    fn before_turn(&mut self, game: &mut Simulation, _completed: u32) {
        if self.twist != Twist::Reinforce || self.twisted || !self.at_sea(game) {
            return;
        }
        self.twisted = true;
        let mut world = WorldBuilder::new(game);
        for _ in 0..REINFORCEMENTS {
            world.unit(HUMAN, UnitKind::Spearman, self.target_at);
        }
        world.finish();
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        let turn = game.turn().max(0) as u32;
        for detail in agent_traces(game, "campaign_launched") {
            if self.launched.is_none() {
                self.launched = Some(turn);
                self.by_sea = detail.contains("by sea");
            }
        }
        for _ in agent_traces(game, "fleet_sailed") {
            self.sailed.push(turn);
        }
        for _ in agent_traces(game, "fleet_waits") {
            self.waited.push(turn);
        }
        for _ in agent_traces(game, "fleet_landed") {
            self.landed.push(turn);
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
        let own: Vec<_> = game
            .units()
            .iter()
            .filter(|unit| unit.owner == SONATA)
            .collect();
        if own.iter().any(|unit| {
            is_transport(unit.kind) && !self.ships.contains(&unit.id) && unit.transport.is_none()
        }) {
            self.transport_built = true;
        }
        // Loaded transports at sea need an escort on their tile.
        for ship in own.iter().filter(|unit| is_transport(unit.kind)) {
            let loaded = own.iter().any(|unit| unit.transport == Some(ship.id));
            let at_sea = game.tile(ship.x, ship.y).terrain.is_water()
                && game.city_at(ship.x, ship.y).is_none();
            let escorted = own.iter().any(|unit| {
                (unit.x, unit.y) == (ship.x, ship.y)
                    && !is_transport(unit.kind)
                    && unit.kind.is_naval()
                    && unit.kind.is_military()
            });
            if loaded && at_sea && !escorted {
                self.unescorted.push(format!(
                    "turn {turn} ship {} at {:?}",
                    ship.id,
                    (ship.x, ship.y)
                ));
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
        self.ships_lost = self
            .ships
            .iter()
            .filter(|&&id| game.unit_by_id(id).is_none())
            .count();
        let home = !alive.is_empty()
            && alive
                .iter()
                .all(|unit| cities.contains(&(unit.x, unit.y)) && unit.transport.is_none());
        if home && !self.ended.is_empty() && self.home_turn.is_none() {
            self.home_turn = Some(turn);
        }
        let units: Vec<_> = alive
            .iter()
            .map(|unit| {
                json!({ "id": unit.id, "at": (unit.x, unit.y), "hp": unit.hp,
                    "aboard": unit.transport })
            })
            .collect();
        let fleet: Vec<_> = own
            .iter()
            .filter(|unit| unit.kind.is_naval())
            .map(|unit| json!({ "id": unit.id, "kind": unit.kind.name(), "at": (unit.x, unit.y) }))
            .collect();
        json!({
            "turn": turn,
            "force": units,
            "fleet": fleet,
            "target_owner": self.final_owner,
            "launched": self.launched,
        })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        let mut checks = vec![
            Check {
                name: "sonata_sea_campaign_launched_by_sea",
                passed: self.launched.is_some() && self.by_sea,
                detail: format!(
                    "launched on turn {:?}, by sea {}",
                    self.launched, self.by_sea
                ),
            },
            Check {
                name: "sonata_sea_no_faults",
                passed: self.faults.is_empty(),
                detail: format!("{:?}", self.faults),
            },
        ];
        let end = self.ended.first().cloned();
        match self.twist {
            Twist::Invade => {
                checks.push(Check {
                    name: "sonata_sea_invasion_builds_a_transport",
                    passed: self.transport_built,
                    detail: format!("transport built {}", self.transport_built),
                });
                checks.push(Check {
                    name: "sonata_sea_invasion_sails_and_lands",
                    passed: !self.sailed.is_empty() && !self.landed.is_empty(),
                    detail: format!("sailed {:?}, landed {:?}", self.sailed, self.landed),
                });
                checks.push(Check {
                    name: "sonata_sea_invasion_takes_the_city",
                    passed: self.captured_turn.is_some()
                        && end.as_ref().is_some_and(|end| end.1 == "campaign_captured"),
                    detail: format!(
                        "city held by {:?} after {completed} turns, taken on turn {:?}; ends {:?}",
                        self.final_owner, self.captured_turn, self.ended
                    ),
                });
            }
            Twist::Escort => {
                let sailed_escorted = !self.sailed.is_empty() && self.unescorted.is_empty();
                let waited = self.sailed.is_empty() && !self.waited.is_empty();
                checks.push(Check {
                    name: "sonata_sea_escort_sails_escorted_or_waits",
                    passed: sailed_escorted || waited,
                    detail: format!(
                        "sailed {:?}, waited {:?}, unescorted {:?}",
                        self.sailed, self.waited, self.unescorted
                    ),
                });
                checks.push(Check {
                    name: "sonata_sea_escort_loses_nothing",
                    passed: self.lost == 0 && self.ships_lost == 0,
                    detail: format!(
                        "{} of {} soldiers and {} of {} ships lost",
                        self.lost,
                        self.force.len(),
                        self.ships_lost,
                        self.ships.len()
                    ),
                });
            }
            Twist::Reinforce => {
                checks.push(Check {
                    name: "sonata_sea_abort_reinforced_at_sea",
                    passed: self.twisted,
                    detail: format!("reinforced {}", self.twisted),
                });
                let aborted = end.as_ref().is_some_and(|end| end.1 == "campaign_aborted");
                checks.push(Check {
                    name: "sonata_sea_abort_turns_back_before_landing",
                    passed: aborted && self.captured_turn.is_none() && self.landed.is_empty(),
                    detail: format!(
                        "ends {:?}; landed {:?}; city held by {:?}",
                        self.ended, self.landed, self.final_owner
                    ),
                });
                let home_in_time = match (end.as_ref(), self.home_turn) {
                    (Some(end), Some(home)) => home <= end.0 + HOME_WITHIN,
                    _ => false,
                };
                checks.push(Check {
                    name: "sonata_sea_abort_force_comes_home",
                    passed: home_in_time && self.lost == 0 && self.ships_lost == 0,
                    detail: format!(
                        "home on turn {:?} (within {HOME_WITHIN} of the end), {} of {} soldiers \
                         and {} ships lost",
                        self.home_turn,
                        self.lost,
                        self.force.len(),
                        self.ships_lost
                    ),
                });
            }
        }
        checks
    }
}
