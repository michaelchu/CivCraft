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
//! - `sonata-buildup-siege` (wave 6A): the same nation, but its city stands
//!   on Hills behind City Walls with a fortified Spearman, and a seat 0
//!   Spearman stands in Sonata's sight; Sonata also knows Mathematics, and
//!   roads join its cities to Iron under its capital.
//!   Against the walled Spearman a Swordsman wins about one fight in four.
//!   Passes when Sonata plans the force with siege units, builds a
//!   Catapult in peace, declares war, launches a campaign with siege units,
//!   bombards the city and takes it, with no fault traced.
//!
//! Sonata is Greek (Scientific and Commercial): no militaristic temperament
//! adds to its desire, so the force's opportunity alone carries it to war.
//! The runner seats the agent, so this needs a binary that registers it.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::{Building, Tech},
    sim::{
        CityId, HUMAN, Pact, Production, Simulation, UnitKind, UnitState,
        fixtures::{CivPreset, TileSurface, UnitReadiness, WorldBuilder, capture_known_tiles},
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
const SIEGE_BUILDUP_TURNS: u32 = 70;
/// The walled target's size: big enough that shots on its citizens leave a
/// city to take once the Walls fall (Sonata fires on a city of 3 or more),
/// and small enough that Sonata assumes the one defender it holds.
const WALLED_SIZE: i32 = 3;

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

pub(super) const BUILDUP_SIEGE: Scenario = Scenario::new(
    "sonata-buildup-siege",
    2,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_buildup_siege,
    },
)
.turns(SIEGE_BUILDUP_TURNS)
.agents(AGENTS);

fn setup_buildup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, false)
}

fn setup_buildup_siege(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    staged(map, true)
}

fn staged(map: GeneratedMap, walled: bool) -> (Simulation, Box<dyn ScenarioRun>) {
    let greek: &[Tech] = if walled {
        &[
            Tech::BRONZE_WORKING,
            Tech::WARRIOR_CODE,
            Tech::IRON_WORKING,
            Tech::MATHEMATICS,
        ]
    } else {
        &[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE, Tech::IRON_WORKING]
    };
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::MASONRY]),
            },
            CivPreset {
                id: "greece",
                technologies: Some(greek),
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
        // The walled variant: roads join every city to the Iron under the
        // capital, so all of them can build Swordsmen.
        road: walled.then_some(true),
        ..Default::default()
    });
    if walled {
        world.tile_surface(
            HOME,
            TileSurface {
                terrain: Some(Terrain::Hills),
                resource: Some(Some(Resource::Iron)),
                ..Default::default()
            },
        );
    }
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
    let (size, guard) = if walled {
        world.terrain(target_at, Terrain::Hills);
        (WALLED_SIZE, UnitKind::Spearman)
    } else {
        (3, UnitKind::Warrior)
    };
    let target = world.city(HUMAN, target_at, size);
    world.city_workers(target, size as usize);
    if walled {
        // One citizen entertains, so the town holds its size through the
        // 70 turns: at size 4 Sonata would assume a second defender.
        world.city_workers(target, size as usize - 1);
        world.city_population(target, size, Some([1, 0, 0]));
    }
    // Seat 0 is passive: Coinage keeps its garrison at the one defender.
    world.production_stock(target, Production::Building(Building::COINAGE), 0);
    let defender = world.unit(HUMAN, guard, target_at);
    if walled {
        world.city_improvement(target, Building::CITY_WALLS);
        world.unit_readiness(
            defender,
            UnitReadiness {
                moves_left: 0,
                fuel: 0,
                state: UnitState::Fortified,
            },
        );
    }
    // Seen by Sonata, away from the road to the target: what seat 0
    // fields.
    world.unit(
        HUMAN,
        guard,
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
        walled,
        target,
        siege_planned: None,
        siege_built: Vec::new(),
        launched_siege: None,
        bombarded: Vec::new(),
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

/// A land unit that bombards and cannot take a city.
fn is_siege(kind: UnitKind) -> bool {
    let stats = kind.stats();
    kind.can_bombard() && !kind.is_naval() && stats.attack == 0 && !stats.can_take_city
}

/// The number after `word ` in a trace detail.
fn number_after(detail: &str, word: &str) -> Option<u32> {
    let rest = detail.split(&format!("{word} ")).nth(1)?;
    rest.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

struct Buildup {
    /// The walled variant, `sonata-buildup-siege`.
    walled: bool,
    target: CityId,
    /// The first strike plan asking for siege units: turn and detail.
    siege_planned: Option<(u32, String)>,
    /// Sonata's siege units seen, with the turn each was first seen.
    siege_built: Vec<(u32, u32)>,
    /// Siege units the first campaign committed (its trace's `bombard`).
    launched_siege: Option<u32>,
    /// Turns with the shots campaigns fired.
    bombarded: Vec<(u32, u32)>,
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
            if self.siege_planned.is_none() && number_after(&detail, "siege").is_some_and(|n| n > 0)
            {
                self.siege_planned = Some((turn, detail.clone()));
            }
            let wanted = number_after(&detail, "wanted").unwrap_or(0)
                + number_after(&detail, "siege").unwrap_or(0);
            if self.planned.is_none() && wanted > 0 && !detail.contains("outmatched") {
                self.planned = Some((turn, detail));
            }
        }
        for detail in agent_traces(game, "campaign_bombarded") {
            if let Some(shots) = number_after(&detail, "shots") {
                self.bombarded.push((turn, shots));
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
                self.launched_siege = number_after(&detail, "bombard");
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
            if unit.owner == SONATA
                && is_siege(unit.kind)
                && !self.siege_built.iter().any(|&(id, _)| id == unit.id.get())
            {
                self.siege_built.push((unit.id.get(), turn));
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
            "siege_built": self.siege_built.len(),
            "target_owner": owner,
        })
    }

    fn finish(self: Box<Self>, completed: u32) -> Vec<Check> {
        let built_before_war = self
            .built
            .iter()
            .filter(|&&(_, turn)| self.declared.as_ref().is_none_or(|(war, _)| turn <= *war))
            .count();
        let siege_before_war = self
            .siege_built
            .iter()
            .filter(|&&(_, turn)| self.declared.as_ref().is_none_or(|(war, _)| turn <= *war))
            .count();
        let mut checks = vec![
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
        ];
        if self.walled {
            checks.extend([
                Check {
                    name: "sonata_buildup_siege_plans_siege_units",
                    passed: self.siege_planned.is_some(),
                    detail: format!("first plan with siege units {:?}", self.siege_planned),
                },
                Check {
                    name: "sonata_buildup_siege_builds_siege_units_in_peace",
                    passed: siege_before_war > 0,
                    detail: format!(
                        "{siege_before_war} siege units before the war; (unit, turn first seen) {:?}",
                        self.siege_built
                    ),
                },
                Check {
                    name: "sonata_buildup_siege_launches_with_siege_units",
                    passed: self.launched_siege.is_some_and(|guns| guns > 0),
                    detail: format!("{:?} siege units at launch", self.launched_siege),
                },
                Check {
                    name: "sonata_buildup_siege_bombards_the_city",
                    passed: !self.bombarded.is_empty(),
                    detail: format!("shots by turn {:?}", self.bombarded),
                },
            ]);
        }
        checks
    }
}
