//! Situational AI governments: peace/war bias, trait contrast and stability.
//!
//! Each run pairs a militaristic nation (Rome) with an otherwise identical
//! non-militaristic one (India) in a matched comparison campaign, so the trait
//! effect is isolated from the rest of the world.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::Tech,
    sim::{
        Government, Pact, Simulation, UnitKind,
        drive::Drive,
        fixtures::{CivPreset, TileSurface, WorldBuilder},
        trace::Collector,
    },
    world::{GeneratedMap, Terrain},
};
use serde_json::{Value, json};

const RIVAL: usize = 0;
const SUBJECT: usize = 1;
const EVENTS: &[&str] = &["government.changed"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    /// Both nations are at war from the first turn.
    War,
    /// Both nations are at peace and start in a military government.
    Peace,
    /// War, then peace, then war again, to catch flip-flops and loops.
    Cycle,
    /// A Republic whose city has been rioting: leave it once, never repeat it.
    Disorder,
    /// Peace, but no peace-family government is available to adopt.
    Locked,
}

pub(super) const WAR: Scenario = scenario("government-situation-war", war_setup);
pub(super) const PEACE: Scenario = scenario("government-situation-peace", peace_setup);
pub(super) const CYCLE: Scenario = scenario("government-situation-cycle", cycle_setup);
pub(super) const DISORDER: Scenario =
    scenario("government-situation-disorder", disorder_setup).turns(4);
pub(super) const LOCKED: Scenario = scenario("government-situation-locked", locked_setup);

const fn scenario(id: &'static str, setup: crate::scenarios::ScenarioSetup) -> Scenario {
    Scenario::new(
        id,
        1,
        ScenarioKind::Runtime {
            control: Control::Human,
            world: RuntimeWorld::Custom,
            setup,
        },
    )
}

fn war_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    build(map, Case::War)
}

fn peace_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    build(map, Case::Peace)
}

fn cycle_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    build(map, Case::Cycle)
}

fn disorder_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    build(map, Case::Disorder)
}

fn locked_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    build(map, Case::Locked)
}

fn build(map: GeneratedMap, case: Case) -> (Simulation, Box<dyn ScenarioRun>) {
    let locked = case == Case::Locked;
    let technologies = [
        Tech::ALPHABET,
        Tech::BRONZE_WORKING,
        Tech::MONARCHY,
        Tech::THE_REPUBLIC,
    ];
    // Locked: the peace family needs The Republic, which neither nation has.
    let technologies = if locked {
        &technologies[..3]
    } else {
        &technologies[..]
    };
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &["egypt", "rome"].map(|id| CivPreset {
            id,
            technologies: Some(technologies),
        }),
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(100, -1000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::GrasslandShield),
        road: Some(true),
        ..Default::default()
    });
    for (owner, position, size) in [
        (SUBJECT, (10, 24), 4),
        (SUBJECT, (14, 24), 4),
        (RIVAL, (10, 40), 3),
    ] {
        let city = world.city(owner, position, size);
        world.city_workers(city, size as usize);
        world.unit(owner, UnitKind::Spearman, position);
        if case == Case::Disorder && owner == SUBJECT && position == (10, 24) {
            world.city_disorder_streak(city, 10);
        }
    }
    world.treasury(SUBJECT, 500);
    world.last_science(SUBJECT, 20);
    let pact = if matches!(case, Case::Peace | Case::Disorder | Case::Locked) {
        Pact::Peace
    } else {
        Pact::War
    };
    world.diplomacy(SUBJECT, RIVAL, pact, 1, [0; 2]);
    match case {
        Case::Peace | Case::Locked => world.government(SUBJECT, Government::MONARCHY),
        Case::Disorder => world.government(SUBJECT, Government::REPUBLIC),
        _ => {}
    }
    world.finish();
    let mut control = game.clone();
    WorldBuilder::new(&mut control).civilization_identity(SUBJECT, "india");
    control.set_trace(Collector::enabled(
        EVENTS.iter().map(|kind| (*kind).into()).collect(),
        1024,
    ));
    (
        game,
        Box::new(Pair {
            case,
            control,
            militaristic: Track::default(),
            peaceful: Track::default(),
        }),
    )
}

#[derive(Default)]
struct Track {
    start: Option<&'static str>,
    governments: Vec<&'static str>,
    revolutions: Vec<(u32, String, String)>,
}

impl Track {
    fn observe(&mut self, game: &Simulation, turn: u32) -> Value {
        let government = game.players()[SUBJECT].government.name();
        self.start.get_or_insert(government);
        self.governments.push(government);
        for event in game.trace().pending_events() {
            let payload = &event.payload;
            if event.kind == "government.changed"
                && payload["owner"] == SUBJECT
                && payload["reason"] == "revolution_started"
            {
                self.revolutions.push((
                    turn,
                    payload["previous"].as_str().unwrap_or_default().to_owned(),
                    payload["target"].as_str().unwrap_or_default().to_owned(),
                ));
            }
        }
        json!({"government": government, "revolutions": self.revolutions.len()})
    }

    fn last(&self) -> &'static str {
        self.governments.last().copied().unwrap_or_default()
    }

    /// A revolution into the government the nation already has is a loop.
    fn repeats(&self) -> usize {
        self.revolutions
            .iter()
            .filter(|(_, previous, target)| previous == target)
            .count()
    }

    /// A revolution back into the government the previous one left, within
    /// a few turns: A -> B -> A.
    fn flip_flops(&self) -> usize {
        self.revolutions
            .windows(2)
            .filter(|pair| pair[1].0 - pair[0].0 <= 30 && pair[1].2 == pair[0].1)
            .count()
    }
}

fn in_family(names: &[String], government: &str) -> bool {
    names
        .iter()
        .any(|name| name.eq_ignore_ascii_case(government))
}

struct Pair {
    case: Case,
    control: Simulation,
    militaristic: Track,
    peaceful: Track,
}

impl ScenarioRun for Pair {
    fn trace_kinds(&self) -> &'static [&'static str] {
        EVENTS
    }

    fn comparison_game(&mut self) -> Option<&mut Simulation> {
        Some(&mut self.control)
    }

    fn before_turn(&mut self, game: &mut Simulation, completed_turns: u32) {
        if self.case != Case::Cycle {
            return;
        }
        let pact = match completed_turns {
            8 => Pact::Peace,
            16 => Pact::War,
            _ => return,
        };
        game.sign_pact(SUBJECT, RIVAL, pact);
        self.control.sign_pact(SUBJECT, RIVAL, pact);
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let militaristic = self.militaristic.observe(game, turn);
        let peaceful = self.peaceful.observe(&self.control, turn);
        self.control.trace_mut().drain();
        json!({"rome": militaristic, "india": peaceful})
    }

    fn finish(self: Box<Self>, turns: u32) -> Vec<Check> {
        let catalog = crate::rules::native::government_situation();
        let (rome, india) = (&self.militaristic, &self.peaceful);
        let mut checks = vec![Check {
            name: "no_government_loops",
            passed: turns > 0
                && rome.repeats() == 0
                && india.repeats() == 0
                && rome.flip_flops() == 0
                && india.flip_flops() == 0,
            detail: format!(
                "Rome revolutions {:?}, India revolutions {:?}",
                rome.revolutions, india.revolutions
            ),
        }];
        match self.case {
            Case::War => checks.push(Check {
                name: "militaristic_holds_war_government",
                passed: in_family(&catalog.war, rome.last()),
                detail: format!(
                    "Rome ended in {}; India (non-militaristic) in {}",
                    rome.last(),
                    india.last()
                ),
            }),
            Case::Peace => checks.push(Check {
                name: "peace_moves_peaceful_civilization_and_militaristic_keeps_military",
                passed: in_family(&catalog.peace, india.last())
                    && in_family(&catalog.war, rome.last()),
                detail: format!(
                    "Both started in {}; Rome (militaristic) ended in {}, India in {}",
                    rome.start.unwrap_or_default(),
                    rome.last(),
                    india.last()
                ),
            }),
            Case::Cycle => checks.push(Check {
                name: "bounded_revolutions_across_war_peace_war",
                // Rome keeps its military government throughout; India takes the
                // peace government once and has no churn in either direction.
                passed: rome.revolutions.len() <= 1
                    && india.revolutions.len() <= 3
                    && in_family(&catalog.war, rome.last())
                    && india
                        .governments
                        .iter()
                        .any(|g| in_family(&catalog.peace, g)),
                detail: format!(
                    "Rome {} and India {} revolutions over war, peace, war; Rome {:?}, India {:?}",
                    rome.revolutions.len(),
                    india.revolutions.len(),
                    rome.governments,
                    india.governments
                ),
            }),
            Case::Locked => checks.push(Check {
                name: "unavailable_peace_government_is_never_adopted",
                passed: rome.revolutions.is_empty()
                    && india.revolutions.is_empty()
                    && rome.last() == "Monarchy"
                    && india.last() == "Monarchy",
                detail: format!(
                    "No Republic technology: Rome {:?}, India {:?}",
                    rome.governments.last(),
                    india.governments.last()
                ),
            }),
            Case::Disorder => checks.push(Check {
                name: "disorder_prone_government_is_kept_not_looped",
                // Civ III leaves the AI's choice undefined and Freeciv only
                // lowers the score (-6 / turns percent), so a rioting city
                // alone must not start a revolution that anarchy then undoes.
                passed: [rome, india]
                    .iter()
                    .all(|track| track.revolutions.is_empty() && track.last() == "Republic"),
                detail: format!(
                    "Rome revolutions {:?}, India revolutions {:?}",
                    rome.revolutions, india.revolutions
                ),
            }),
        }
        checks
    }
}
