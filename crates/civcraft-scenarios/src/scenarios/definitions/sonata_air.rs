//! Sonata's aircraft (wave 8B of the design
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`, E18), staged on
//! open grassland with Sonata in seat 1 and a passive nation in seat 0 at
//! war with it. The runner seats the agent, so these need a binary that
//! registers it.
//!
//! - `sonata-air-strike`: the `sonata-siege` stage (a city of five on Hills
//!   behind City Walls, six tiles away, holding two fortified Spearmen and
//!   watched by a Sonata Warrior; six Archers in Sonata's reserve) with three
//!   Bombers in Sonata's city instead of Catapults. Six Archers alone are no
//!   campaign against the walled Spearman (`sonata-siege-control`). Passes
//!   when the Bombers strike the city, a campaign launches, and the city
//!   falls after the first strike.
//! - `sonata-air-cover`: seat 0 holds a city six tiles from Sonata's with a
//!   Fighter that flies recon over Sonata's city at the start of every turn
//!   and a Bomber that then raids it; Sonata's city holds two Fighters and
//!   three TOW Infantry and knows Rocketry. Passes when a Fighter flies
//!   air superiority over the city, intercepts a raid, and the city, once
//!   bombed, builds counter-air (a SAM Battery or an anti-air unit).
//! - `sonata-air-recon`: seat 0's city of four, six tiles from Sonata's,
//!   is remembered from an earlier look (at size two, with nobody in it) but
//!   out of sight; it now holds two Spearmen. Sonata's city holds a Fighter.
//!   Passes when the Fighter flies recon over the city and the flight shows
//!   Sonata the city and both Spearmen.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::{Building, Tech},
    sim::{
        CityId, Command, HUMAN, Pact, Production, Simulation, UnitId, UnitKind, UnitState,
        fixtures::{CivPreset, TileSurface, UnitReadiness, WorldBuilder, capture_known_tiles},
    },
    world::{
        GeneratedMap, Terrain,
        topology::{TilePos, offset_native_by_map},
    },
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const AGENTS: &[(usize, &str)] = &[(SONATA, "sonata")];
const HOME: (i32, i32) = (10, 24);

pub(super) const STRIKE: Scenario = Scenario::new(
    "sonata-air-strike",
    2,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_strike,
    },
)
.turns(STRIKE_TURNS)
.agents(AGENTS);

pub(super) const COVER: Scenario = Scenario::new(
    "sonata-air-cover",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_cover,
    },
)
.turns(COVER_TURNS)
.agents(AGENTS);

pub(super) const RECON: Scenario = Scenario::new(
    "sonata-air-recon",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_recon,
    },
)
.turns(RECON_TURNS)
.agents(AGENTS);

/// A grassland world with Sonata's city of four at [`HOME`] and a passive
/// seat 0 at war with it, three `defender`s in the city, Sonata knowing the
/// tiles within eight steps.
fn stage(map: GeneratedMap, ours: &'static [Tech], defender: UnitKind) -> (Simulation, CityId) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::MASONRY]),
            },
            CivPreset {
                id: "rome",
                technologies: Some(ours),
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
    world.production_stock(home, Production::Building(Building::BARRACKS), 0);
    for _ in 0..3 {
        world.unit(SONATA, defender, HOME);
    }
    // A second seat 0 city, unknown to Sonata, keeps seat 0 alive.
    let refuge = offset_native_by_map(HOME.0, HOME.1, 0, 14);
    let second = world.city(HUMAN, refuge, 2);
    world.city_workers(second, 2);
    world.production_stock(second, Production::Building(Building::COINAGE), 0);
    world.unit(HUMAN, UnitKind::Warrior, refuge);
    world.treasury(SONATA, 400);
    for dx in -8..=8 {
        for dy in -8..=8 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    world.diplomacy(HUMAN, SONATA, Pact::War, 1, [20, 20]);
    world.finish();
    (game, home)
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

fn faults(game: &Simulation, turn: u32, into: &mut Vec<String>) {
    for kind in ["fault_plan_expired", "fault_unassigned_unit"] {
        for detail in agent_traces(game, kind) {
            into.push(format!("turn {turn} {kind}: {detail}"));
        }
    }
}

fn game_turn(game: &Simulation) -> u32 {
    game.turn().max(0) as u32
}

/// The tile `(x, y)` written as Sonata's traces write it.
fn tile_text((x, y): (i32, i32)) -> String {
    format!("({x}, {y})")
}

// --- sonata-air-strike ---

const STRIKE_TURNS: u32 = 30;
const TARGET_STEPS: i32 = 6;
const ARCHERS: usize = 6;
const TARGET_SIZE: i32 = 5;
const BOMBERS: usize = 3;
const GUARDS: usize = 2;

fn setup_strike(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, _) = stage(
        map,
        &[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE],
        UnitKind::Spearman,
    );
    let target_at = offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS, 0);
    let target = {
        let mut world = WorldBuilder::new(&mut game);
        world.terrain(target_at, Terrain::Hills);
        world.unit(SONATA, UnitKind::Spearman, HOME);
        for _ in 0..ARCHERS {
            world.unit(SONATA, UnitKind::Archer, HOME);
        }
        for _ in 0..BOMBERS {
            world.unit(SONATA, UnitKind::Bomber, HOME);
        }
        let target = world.city(HUMAN, target_at, TARGET_SIZE);
        world.city_workers(target, TARGET_SIZE as usize);
        world.city_improvement(target, Building::CITY_WALLS);
        world.production_stock(target, Production::Building(Building::COINAGE), 0);
        // Two guards: Bombers kill, and with one the strike could leave the
        // city empty, with nothing left for a campaign to be planned against.
        for _ in 0..GUARDS {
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
        // A Warrior beside the city watches it.
        let lookout_at = offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS - 1, 0);
        world.unit(SONATA, UnitKind::Warrior, lookout_at);
        world.finish();
        target
    };
    capture_known_tiles(&mut game, SONATA);
    let run = Strike {
        target,
        target_at,
        strikes: Vec::new(),
        launched: None,
        captured_turn: None,
        faults: Vec::new(),
        final_owner: None,
    };
    (game, Box::new(run))
}

struct Strike {
    target: CityId,
    target_at: (i32, i32),
    /// Turns with an air strike on the target city.
    strikes: Vec<u32>,
    launched: Option<u32>,
    captured_turn: Option<u32>,
    faults: Vec<String>,
    final_owner: Option<usize>,
}

impl ScenarioRun for Strike {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        let turn = game_turn(game);
        let at = tile_text(self.target_at);
        for detail in agent_traces(game, "air_strike") {
            if detail.contains(&format!("at {at} city")) {
                self.strikes.push(turn);
            }
        }
        if self.launched.is_none() && !agent_traces(game, "campaign_launched").is_empty() {
            self.launched = Some(turn);
        }
        faults(game, turn, &mut self.faults);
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
            "walls": city.is_some_and(|city| city.has_building(Building::CITY_WALLS)),
            "size": city.map(|city| city.size),
            "defenders": defenders,
            "strikes": self.strikes,
            "launched": self.launched,
        })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        let first = self.strikes.first().copied();
        vec![
            Check {
                name: "sonata_air_strike_no_faults",
                passed: self.faults.is_empty(),
                detail: format!("{:?}", self.faults),
            },
            Check {
                name: "sonata_air_strike_bombs_the_city",
                passed: first.is_some_and(|first| self.captured_turn.is_none_or(|t| first <= t)),
                detail: format!(
                    "strikes on turns {:?}; taken on turn {:?}",
                    self.strikes, self.captured_turn
                ),
            },
            Check {
                name: "sonata_air_strike_launches_a_campaign",
                passed: self.launched.is_some(),
                detail: format!("launched on turn {:?}", self.launched),
            },
            Check {
                name: "sonata_air_strike_takes_the_city",
                passed: self.captured_turn.is_some(),
                detail: format!(
                    "city held by {:?} after {completed} turns, taken on turn {:?}",
                    self.final_owner, self.captured_turn
                ),
            },
        ]
    }
}

// --- sonata-air-cover ---

const COVER_TURNS: u32 = 12;
const RAIDER_STEPS: i32 = 6;
const FIGHTERS: usize = 2;

fn setup_cover(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, home) = stage(
        map,
        &[
            Tech::BRONZE_WORKING,
            Tech::WARRIOR_CODE,
            Tech::FLIGHT,
            Tech::ROCKETRY,
        ],
        UnitKind::TOWInfantry,
    );
    let base_at = offset_native_by_map(HOME.0, HOME.1, RAIDER_STEPS, 0);
    let bomber = {
        let mut world = WorldBuilder::new(&mut game);
        for _ in 0..FIGHTERS {
            world.unit(SONATA, UnitKind::Fighter, HOME);
        }
        let base = world.city(HUMAN, base_at, 4);
        world.city_workers(base, 4);
        world.production_stock(base, Production::Building(Building::COINAGE), 0);
        world.unit(HUMAN, UnitKind::Spearman, base_at);
        let bomber = world.unit(HUMAN, UnitKind::Bomber, base_at);
        let scout = world.unit(HUMAN, UnitKind::Fighter, base_at);
        world.mark_known(HUMAN, HOME);
        world.finish();
        (bomber, scout)
    };
    let (bomber, scout) = bomber;
    capture_known_tiles(&mut game, SONATA);
    let run = Cover {
        home,
        bomber,
        scout,
        raids: 0,
        caps: Vec::new(),
        interceptions: Vec::new(),
        counter_air: None,
        faults: Vec::new(),
    };
    (game, Box::new(run))
}

struct Cover {
    home: CityId,
    bomber: UnitId,
    /// Seat 0's Fighter, whose recon flight shows the Bomber its target.
    scout: UnitId,
    raids: u32,
    /// Turns Sonata set a fighter on air superiority.
    caps: Vec<u32>,
    /// Turns a Sonata fighter intercepted the raid.
    interceptions: Vec<u32>,
    /// The counter-air Sonata's city first built, and the turn.
    counter_air: Option<(u32, String)>,
    faults: Vec<String>,
}

impl ScenarioRun for Cover {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace", "military.air_mission"]
    }

    /// At the start of each turn seat 0's Fighter flies recon over Sonata's
    /// city (a bombing run needs the target in sight), then its Bomber
    /// raids it. Either flight may be intercepted.
    fn before_turn(&mut self, game: &mut Simulation, _completed: u32) {
        let Some(city) = game.city_by_id(self.home) else {
            return;
        };
        let (x, y) = (city.x, city.y);
        if game.unit_by_id(self.scout).is_some() {
            game.apply(Command::Recon(self.scout, x, y));
        }
        if game.unit_by_id(self.bomber).is_some()
            && game.apply(Command::Bombard(self.bomber, TilePos::new(x, y)))
        {
            self.raids += 1;
        }
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        let turn = game_turn(game);
        if !agent_traces(game, "air_cap").is_empty() {
            self.caps.push(turn);
        }
        let intercepted = game.trace().pending_events().iter().any(|event| {
            event.kind == "military.air_mission"
                && event.payload["owner"] == SONATA
                && event.payload["mission"] == "interception"
        });
        if intercepted {
            self.interceptions.push(turn);
        }
        faults(game, turn, &mut self.faults);
        let city = game.city_by_id(self.home);
        if self.counter_air.is_none()
            && let Some(city) = city
        {
            let built = city
                .has_building(Building::SAM_BATTERY)
                .then(|| "SAM Battery".to_owned());
            let building = match city.production {
                Production::Building(Building::SAM_BATTERY) => Some("SAM Battery".to_owned()),
                Production::Unit(kind) if kind.air_stats().counters_air => {
                    Some(kind.name().to_owned())
                }
                _ => None,
            };
            if let Some(what) = built.or(building) {
                self.counter_air = Some((turn, what));
            }
        }
        json!({
            "turn": turn,
            "raids": self.raids,
            "bomber_alive": game.unit_by_id(self.bomber).is_some(),
            "caps": self.caps,
            "interceptions": self.interceptions,
            "production": city.map(|city| format!("{:?}", city.production)),
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        vec![
            Check {
                name: "sonata_air_cover_no_faults",
                passed: self.faults.is_empty(),
                detail: format!("{:?}", self.faults),
            },
            Check {
                name: "sonata_air_cover_flies_air_superiority",
                passed: !self.caps.is_empty(),
                detail: format!("air superiority set on turns {:?}", self.caps),
            },
            Check {
                name: "sonata_air_cover_intercepts_a_raid",
                passed: !self.interceptions.is_empty(),
                detail: format!(
                    "{} raids; interceptions on turns {:?}",
                    self.raids, self.interceptions
                ),
            },
            Check {
                name: "sonata_air_cover_builds_counter_air",
                passed: self.counter_air.is_some(),
                detail: format!("{:?}", self.counter_air),
            },
        ]
    }
}

// --- sonata-air-recon ---

const RECON_TURNS: u32 = 4;
const RECON_STEPS: i32 = 6;
const HIDDEN_DEFENDERS: usize = 2;

fn setup_recon(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, _) = stage(
        map,
        &[Tech::BRONZE_WORKING, Tech::FLIGHT],
        UnitKind::Spearman,
    );
    let target_at = offset_native_by_map(HOME.0, HOME.1, RECON_STEPS, 0);
    let target = {
        let mut world = WorldBuilder::new(&mut game);
        world.unit(SONATA, UnitKind::Fighter, HOME);
        let target = world.city(HUMAN, target_at, 2);
        world.city_workers(target, 2);
        world.production_stock(target, Production::Building(Building::COINAGE), 0);
        world.finish();
        target
    };
    // Sonata saw the city once, small and empty; since then it has grown
    // and two Spearmen have come in.
    capture_known_tiles(&mut game, SONATA);
    {
        let mut world = WorldBuilder::new(&mut game);
        world.city_population(target, 4, None);
        world.city_workers(target, 4);
        for _ in 0..HIDDEN_DEFENDERS {
            world.unit(HUMAN, UnitKind::Spearman, target_at);
        }
        world.finish();
    }
    let run = Recon {
        target_at,
        recons: Vec::new(),
        faults: Vec::new(),
    };
    (game, Box::new(run))
}

struct Recon {
    target_at: (i32, i32),
    /// Each recon over the target: turn and trace detail.
    recons: Vec<(u32, String)>,
    faults: Vec<String>,
}

impl ScenarioRun for Recon {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn observe_turn(&mut self, game: &Simulation, _completed: u32) -> Value {
        let turn = game_turn(game);
        let at = tile_text(self.target_at);
        for detail in agent_traces(game, "air_recon") {
            if detail.contains(&format!("over {at}")) {
                self.recons.push((turn, detail));
            }
        }
        faults(game, turn, &mut self.faults);
        json!({ "turn": turn, "recons": self.recons })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let shown = format!("in_sight true units {HIDDEN_DEFENDERS}");
        vec![
            Check {
                name: "sonata_air_recon_no_faults",
                passed: self.faults.is_empty(),
                detail: format!("{:?}", self.faults),
            },
            Check {
                name: "sonata_air_recon_flies_over_the_city",
                passed: !self.recons.is_empty(),
                detail: format!("{:?}", self.recons),
            },
            Check {
                name: "sonata_air_recon_reveals_the_defenders",
                passed: self
                    .recons
                    .iter()
                    .any(|(_, detail)| detail.contains(&shown)),
                detail: format!("{:?}", self.recons),
            },
        ]
    }
}
