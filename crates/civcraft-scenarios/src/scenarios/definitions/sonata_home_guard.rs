//! Sonata's home guard while a campaign forms (design
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`, E5 and E7, wave
//! 7B), staged on open grassland with Sonata in seat 1 and a passive nation
//! in seat 0 at war with it. The runner seats the agent, so it needs a
//! binary that registers it.
//!
//! - `sonata-home-guard`: Sonata's home city holds its garrison and a
//!   reserve of Swordsmen; a second, front city near the passive nation
//!   holds one Spearman with three enemy Archers standing next to it, in
//!   sight. The passive nation's weak city is a worthwhile target. Passes
//!   when a campaign launches against it from the reserve, while the front
//!   city gains defenders up to `FRONT_KEEPS` by `FRONT_BY` and never loses
//!   one afterwards, the home city keeps at least `HOME_KEEPS`, and Sonata
//!   reports no fault. (In the 12-seed games campaigns took every free unit
//!   while front cities stood short; the home guard keeps the nearest units
//!   home for a city short of what E7 asks.)

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::Tech,
    sim::{
        CityId, HUMAN, Pact, Simulation, UnitId, UnitKind,
        fixtures::{CivPreset, TileSurface, WorldBuilder, capture_known_tiles},
    },
    world::{GeneratedMap, Terrain, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const AGENTS: &[(usize, &str)] = &[(SONATA, "sonata")];
const HOME: (i32, i32) = (10, 24);
/// The passive nation's weak city, east of home.
const TARGET_STEPS: i32 = 6;
/// The front city, south-east of home and within `HOLD_DISTANCE` of the
/// target (so on the front of a nation at war with Sonata).
const FRONT_OFFSET: (i32, i32) = (2, 4);
const ARCHERS: usize = 3;
const RESERVE: usize = 6;
const TURNS: u32 = 10;
/// Defenders the front city must hold by turn `FRONT_BY`: E7 asks for at
/// least three (three Archers next to it, and a city on the front of a war
/// keeps two more than its minimum); the reserve walks there in about four
/// turns, with one to spare.
const FRONT_KEEPS: usize = 3;
const FRONT_BY: u32 = 6;
/// The home city's garrison at the start, which it keeps.
const HOME_KEEPS: usize = 2;

pub(super) const HOME_GUARD: Scenario = Scenario::new(
    "sonata-home-guard",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_home_guard,
    },
)
.turns(TURNS)
.agents(AGENTS);

fn setup_home_guard(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "egypt",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE]),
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
    for _ in 0..HOME_KEEPS {
        world.unit(SONATA, UnitKind::Spearman, HOME);
    }
    let reserve: Vec<UnitId> = (0..RESERVE)
        .map(|_| world.unit(SONATA, UnitKind::Swordsman, HOME))
        .collect();
    let front_at = offset_native_by_map(HOME.0, HOME.1, FRONT_OFFSET.0, FRONT_OFFSET.1);
    let front = world.city(SONATA, front_at, 3);
    world.city_workers(front, 3);
    world.unit(SONATA, UnitKind::Spearman, front_at);
    let target_at = offset_native_by_map(HOME.0, HOME.1, TARGET_STEPS, 0);
    let target = world.city(HUMAN, target_at, 2);
    world.city_workers(target, 2);
    world.unit(HUMAN, UnitKind::Warrior, target_at);
    // Three Archers next to the front city, in its sight.
    let camp = offset_native_by_map(front_at.0, front_at.1, 1, 0);
    for _ in 0..ARCHERS {
        world.unit(HUMAN, UnitKind::Archer, camp);
    }
    // A second city, unknown to Sonata, keeps the passive nation alive
    // once the target falls.
    let refuge = offset_native_by_map(HOME.0, HOME.1, 0, -14);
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
    capture_known_tiles(&mut game, SONATA);
    let run = HomeGuard {
        home,
        front,
        reserve,
        launched: None,
        front_defenders: Vec::new(),
        home_defenders: Vec::new(),
        faults: Vec::new(),
        front_owner: None,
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

/// Sonata's land units with a defence standing in `city`.
fn defenders(game: &Simulation, city: CityId) -> usize {
    let Some(city) = game.city_by_id(city) else {
        return 0;
    };
    let at = (city.x, city.y);
    game.units()
        .iter()
        .filter(|unit| unit.owner == SONATA && (unit.x, unit.y) == at)
        .filter(|unit| {
            let kind = unit.kind;
            kind.is_military() && !kind.is_naval() && kind.stats().defense > 0
        })
        .count()
}

struct HomeGuard {
    home: CityId,
    front: CityId,
    reserve: Vec<UnitId>,
    /// The game turn a campaign was first launched, and its unit count.
    launched: Option<(u32, String)>,
    /// Defenders standing in each city after each turn, by game turn.
    front_defenders: Vec<(u32, usize)>,
    home_defenders: Vec<(u32, usize)>,
    faults: Vec<String>,
    front_owner: Option<usize>,
}

impl ScenarioRun for HomeGuard {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["agent.trace"]
    }

    fn observe_turn(&mut self, game: &Simulation, completed: u32) -> Value {
        let turn = game.turn().max(0) as u32;
        for detail in agent_traces(game, "campaign_launched") {
            if self.launched.is_none() {
                self.launched = Some((completed, detail));
            }
        }
        for kind in ["fault_plan_expired", "fault_unassigned_unit"] {
            for detail in agent_traces(game, kind) {
                self.faults.push(format!("turn {turn} {kind}: {detail}"));
            }
        }
        let front = defenders(game, self.front);
        let home = defenders(game, self.home);
        self.front_defenders.push((completed, front));
        self.home_defenders.push((completed, home));
        self.front_owner = game.city_by_id(self.front).map(|city| city.owner);
        let reserve: Vec<_> = self
            .reserve
            .iter()
            .filter_map(|&id| game.unit_by_id(id))
            .map(|unit| json!({ "id": unit.id, "at": (unit.x, unit.y) }))
            .collect();
        json!({
            "turn": turn,
            "front_defenders": front,
            "home_defenders": home,
            "reserve": reserve,
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let reached = self
            .front_defenders
            .iter()
            .find(|&&(_, count)| count >= FRONT_KEEPS)
            .map(|&(turn, _)| turn);
        let kept = reached.is_some_and(|from| {
            let mut best = 0;
            self.front_defenders
                .iter()
                .filter(|&&(turn, _)| turn >= from)
                .all(|&(_, count)| {
                    let held = count >= best;
                    best = best.max(count);
                    held
                })
        });
        let home_min = self
            .home_defenders
            .iter()
            .map(|&(_, count)| count)
            .min()
            .unwrap_or(0);
        vec![
            Check {
                name: "sonata_home_guard_campaign_launched",
                passed: self.launched.is_some(),
                detail: format!("{:?}", self.launched),
            },
            Check {
                name: "sonata_home_guard_front_city_filled",
                passed: reached.is_some_and(|turn| turn <= FRONT_BY),
                detail: format!(
                    "{FRONT_KEEPS} defenders on turn {reached:?} (by {FRONT_BY}); counts {:?}",
                    self.front_defenders
                ),
            },
            Check {
                name: "sonata_home_guard_front_city_kept",
                passed: kept && self.front_owner == Some(SONATA),
                detail: format!(
                    "never fewer than the most held since; owner {:?}",
                    self.front_owner
                ),
            },
            Check {
                name: "sonata_home_guard_home_city_kept",
                passed: home_min >= HOME_KEEPS,
                detail: format!(
                    "fewest at home {home_min}; counts {:?}",
                    self.home_defenders
                ),
            },
            Check {
                name: "sonata_home_guard_no_faults",
                passed: self.faults.is_empty(),
                detail: format!("{:?}", self.faults),
            },
        ]
    }
}
