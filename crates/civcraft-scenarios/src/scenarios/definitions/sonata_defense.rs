//! Sonata's defence (design `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`,
//! E7 and E19), each staged on open grassland with Sonata in seat 1 and a
//! passive nation in seat 0. The runner seats the agent, so these need a
//! binary that registers it.
//!
//! - `sonata-defend`: an attack force two tiles from a Sonata city on a
//!   hill, in sight of its garrison (a unit on a hill sees two tiles), two
//!   moves from striking. Passes when, by the time the force could strike,
//!   the city holds the defenders E7 asks for, worked out here from the
//!   game's own combat powers: one is there, one comes in from the reserve
//!   and one must be bought (a bought unit appears when the turn ends, after
//!   the enemy's next move, so it only counts against a force two moves
//!   away).
//! - `sonata-hold` (wave 5B): a classic AI next door (seat 2) starts a war
//!   plan against Sonata with a modest force, which warns Sonata, and
//!   declares it once its readiness wait runs out. Passes when the war came,
//!   Sonata's border city had City Walls and at least `HOLD_DEFENDERS`
//!   defenders when it did (reinforced from the interior city), and Sonata
//!   still holds the city at the end.
//! - `sonata-outclassed` (wave 6B): as `sonata-hold`, but the neighbour's
//!   force is Legionaries, whose attack beats the defence of Sonata's best
//!   defender (Spearmen), and Sonata knows every Ancient advance, so the
//!   Middle Ages, Feudalism (Pikemen) among them, are open. Passes when Sonata, outclassed, researches Feudalism from
//!   its first turn, and, when the war comes, its border city has City
//!   Walls and at least `HOLD_DEFENDERS` defenders, and holds to the end.
//! - `sonata-heal`: the healing half of `sonata-siege` (the bombardment half
//!   waits for campaigns). A badly wounded unit away from home goes to a
//!   city, stays there until it has healed to `HEAL_DONE`, and does heal.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::{
        Building, Tech,
        native::{CivTrait, civilization},
    },
    sim::{
        CityId, Government, HUMAN, Pact, Production, Simulation, UnitId, UnitKind,
        fixtures::{CivPreset, TileSurface, WorldBuilder},
    },
    world::{GeneratedMap, Terrain, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const AGENTS: &[(usize, &str)] = &[(SONATA, "sonata")];
/// The passive nation's civilization: Industrious and Religious, so E14's
/// aggression prior is 0.3 - 0.05.
const ENEMY_CIV: &str = "egypt";
const HOME: (i32, i32) = (10, 24);
/// The force's moves to the city: it is two tiles away on grassland.
const ARRIVAL: u32 = 2;
const ATTACKERS: usize = 3;

pub(super) const DEFEND: Scenario = Scenario::new(
    "sonata-defend",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_defend,
    },
)
.turns(ARRIVAL + 1)
.agents(AGENTS);

pub(super) const HOLD: Scenario = Scenario::new(
    "sonata-hold",
    2,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_hold,
    },
)
.turns(HOLD_TURNS)
.agents(AGENTS);

pub(super) const OUTCLASSED: Scenario = Scenario::new(
    "sonata-outclassed",
    2,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_outclassed,
    },
)
.turns(HOLD_TURNS)
.agents(AGENTS);

pub(super) const HEAL: Scenario = Scenario::new(
    "sonata-heal",
    1,
    ScenarioKind::Runtime {
        control: Control::Human,
        world: RuntimeWorld::Custom,
        setup: setup_heal,
    },
)
.turns(HEAL_TURNS)
.agents(AGENTS);

/// Two nations on a grassland map; Sonata's city at `HOME` (size 3, under
/// Monarchy so gold can hurry production), the passive nation's far away.
fn staged(map: GeneratedMap, gold: i32) -> (Simulation, CityId) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: ENEMY_CIV,
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE]),
            },
            CivPreset {
                id: "greece",
                technologies: Some(&[Tech::BRONZE_WORKING, Tech::WARRIOR_CODE, Tech::MONARCHY]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, -3000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Grassland),
        ..Default::default()
    });
    let city = world.city(SONATA, HOME, 3);
    world.city_workers(city, 3);
    world.production_stock(city, Production::Building(Building::BARRACKS), 0);
    let far = offset_native_by_map(HOME.0, HOME.1, 14, 0);
    let theirs = world.city(HUMAN, far, 2);
    world.city_workers(theirs, 2);
    world.unit(HUMAN, UnitKind::Spearman, far);
    world.government(SONATA, Government::MONARCHY);
    world.treasury(SONATA, gold);
    for dx in -4..=4 {
        for dy in -4..=4 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    (game, city)
}

fn setup_defend(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, city) = staged(map, 400);
    let mut world = WorldBuilder::new(&mut game);
    world.tile_surface(
        HOME,
        TileSurface {
            terrain: Some(Terrain::Hills),
            ..Default::default()
        },
    );
    world.unit(SONATA, UnitKind::Spearman, HOME);
    // A reserve soldier next to the city, in time to come home.
    world.unit(
        SONATA,
        UnitKind::Spearman,
        offset_native_by_map(HOME.0, HOME.1, 1, 0),
    );
    let attackers: Vec<UnitId> = (0..ATTACKERS)
        .map(|_| {
            world.unit(
                HUMAN,
                UnitKind::Archer,
                offset_native_by_map(HOME.0, HOME.1, -2, 0),
            )
        })
        .collect();
    world.diplomacy(HUMAN, SONATA, Pact::War, 1, [20, 20]);
    world.finish();
    let mut defend = Defend {
        city,
        attackers,
        start: None,
        at_arrival: None,
    };
    defend.start = defend.holding(&game);
    (game, Box::new(defend))
}

/// What the city holds against the force, as observed.
#[derive(Clone, Debug, serde::Serialize)]
struct Holding {
    defenders: usize,
    threat: f64,
    need: usize,
}

struct Defend {
    city: CityId,
    attackers: Vec<UnitId>,
    start: Option<Holding>,
    at_arrival: Option<Holding>,
}

impl Defend {
    /// E7 for the city, from the game's combat powers: each attacker's
    /// chance against the best defender in the city, weighted by the
    /// enemy's aggression prior, and `max(1, ceil(T) + 1)` defenders (the
    /// city is inland and off any border; no neighbour is aggressive).
    fn holding(&self, game: &Simulation) -> Option<Holding> {
        let city = game.city_by_id(self.city)?;
        let defenders: Vec<_> = game
            .units()
            .iter()
            .filter(|unit| unit.owner == SONATA && (unit.x, unit.y) == (city.x, city.y))
            .filter(|unit| unit.kind.is_military() && unit.kind.stats().defense > 0)
            .collect();
        let weight = 1.0 + 0.5 * aggression_prior(ENEMY_CIV);
        let threat: f64 = self
            .attackers
            .iter()
            .filter_map(|&id| game.unit_by_id(id))
            .map(|attacker| {
                let attack = Simulation::attack_power(attacker);
                let chance = defenders
                    .iter()
                    .map(|defender| {
                        let defense =
                            game.defense_power_against(defender, city.x, city.y, attacker.kind);
                        p_win(attack, defense, attacker.hp, defender.hp)
                    })
                    .fold(1.0, f64::min);
                weight * chance
            })
            .sum();
        let need = 1.max((threat - 1e-9).ceil().max(0.0) as usize + 1);
        Some(Holding {
            defenders: defenders.len(),
            threat,
            need,
        })
    }
}

impl ScenarioRun for Defend {
    fn observe_turn(&mut self, game: &Simulation, completed_turns: u32) -> Value {
        // Observed after Sonata's turn, when seat 0 moves next: the force,
        // at full speed, strikes on its move after `ARRIVAL` observations.
        let holding = self.holding(game);
        if completed_turns == ARRIVAL {
            self.at_arrival.clone_from(&holding);
        }
        let units: Vec<_> = game
            .units()
            .iter()
            .filter(|unit| unit.owner == SONATA)
            .map(|unit| json!({ "id": unit.id, "kind": unit.kind.name(), "at": (unit.x, unit.y), "hp": unit.hp }))
            .collect();
        json!({ "holding": holding, "units": units })
    }

    fn finish(self: Box<Self>, completed_turns: u32) -> Vec<Check> {
        // As many as E7 asked for on first sight of the force, and as many
        // as it asks for now.
        let asked = self.start.as_ref().map_or(0, |holding| holding.need);
        let held = self
            .at_arrival
            .as_ref()
            .is_some_and(|holding| holding.defenders >= holding.need.max(asked));
        vec![
            Check {
                name: "sonata_defend_starts_short",
                passed: self
                    .start
                    .as_ref()
                    .is_some_and(|holding| holding.defenders < holding.need),
                detail: format!("before Sonata's first turn: {:?}", self.start),
            },
            Check {
                name: "sonata_defend_garrison_ready_before_arrival",
                passed: held,
                detail: format!(
                    "after turn {ARRIVAL} of {completed_turns}, when the force could strike: {:?}",
                    self.at_arrival
                ),
            },
        ]
    }
}

/// E14's aggression prior of a civilization from its verified traits.
fn aggression_prior(id: &str) -> f64 {
    let Some(civ) = civilization(id) else {
        return 1.0;
    };
    let change = [
        (CivTrait::Militaristic, 0.25),
        (CivTrait::Expansionist, 0.05),
        (CivTrait::Religious, -0.05),
    ]
    .into_iter()
    .filter(|&(civ_trait, _)| civ.has_trait(civ_trait))
    .map(|(_, change)| change)
    .sum::<f64>();
    (0.3 + change).clamp(0.0, 1.0)
}

/// The chance an attacker wins (the game's round-by-round formula).
fn p_win(attack: i32, defense: i32, attacker_hp: i32, defender_hp: i32) -> f64 {
    if attack <= 0 || attacker_hp <= 0 {
        return 0.0;
    }
    if defense <= 0 || defender_hp <= 0 {
        return 1.0;
    }
    let p = f64::from(attack) / f64::from(attack + defense);
    let mut term = p.powi(defender_hp);
    let mut sum = term;
    for k in 1..attacker_hp {
        term *= f64::from(defender_hp - 1 + k) / f64::from(k) * (1.0 - p);
        sum += term;
    }
    sum.clamp(0.0, 1.0)
}

/// The classic AI's seat in `sonata-hold`.
const NEIGHBOUR: usize = 2;
/// Turns from the warning to the neighbour's plan.
const HOLD_WARNING: u32 = 8;
/// The run: the neighbour's march, and the turns of war after it.
const HOLD_TURNS: u32 = 20;
/// The border city's defenders Sonata should have when the war comes: one,
/// and two more on the front of a nation preparing war (E7, wave 5B).
const HOLD_DEFENDERS: usize = 3;
/// The neighbour's city, east of Sonata's border city, and Sonata's
/// interior city west of it.
const HOLD_RIVAL_DX: i32 = 7;
const HOLD_INTERIOR_DX: i32 = -6;

fn setup_hold(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (game, border) = staged_front(
        map,
        "greece",
        &[
            Tech::BRONZE_WORKING,
            Tech::WARRIOR_CODE,
            Tech::MASONRY,
            Tech::ALPHABET,
            Tech::MONARCHY,
        ],
        &[
            UnitKind::Archer,
            UnitKind::Archer,
            UnitKind::Archer,
            UnitKind::Swordsman,
            UnitKind::Swordsman,
        ],
    );
    (game, Box::new(Hold::new(border)))
}

fn setup_outclassed(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    // Every Ancient advance, so that the Middle Ages, Feudalism among them,
    // are open (Feudalism names no prerequisite of its own).
    let known: Vec<Tech> = Tech::all()
        .filter(|tech| tech.is_researchable_advance() && tech.era() == Tech::BRONZE_WORKING.era())
        .collect();
    // Babylon: no unique defender (Greece's Hoplites match a Legionary).
    let (mut game, border) = staged_front(
        map,
        "babylon",
        &known,
        &[
            UnitKind::Legionary,
            UnitKind::Legionary,
            UnitKind::Legionary,
            UnitKind::Legionary,
            UnitKind::Archer,
            UnitKind::Archer,
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.research_project(SONATA, Tech::POTTERY, 1);
    world.finish();
    (
        game,
        Box::new(Outclassed {
            hold: Hold::new(border),
            first_research: None,
        }),
    )
}

/// `sonata-hold`'s world: Sonata's border city at `HOME` with one
/// Spearman and an interior city with three, a classic AI neighbour east
/// of it with `force` beside its city, and a passive nation far away.
/// Sonata plays `civilization`, knows `known` and has seen the force.
fn staged_front(
    map: GeneratedMap,
    civilization: &'static str,
    known: &[Tech],
    force: &[UnitKind],
) -> (Simulation, CityId) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: ENEMY_CIV,
                technologies: Some(&[Tech::BRONZE_WORKING]),
            },
            CivPreset {
                id: civilization,
                technologies: Some(known),
            },
            CivPreset {
                id: "rome",
                technologies: Some(&[
                    Tech::BRONZE_WORKING,
                    Tech::WARRIOR_CODE,
                    Tech::IRON_WORKING,
                    Tech::MASONRY,
                ]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(20, -3000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Grassland),
        ..Default::default()
    });
    // Sonata: the border city with one Spearman, the interior city with
    // three (two to spare), under Monarchy with some gold.
    let border = world.city(SONATA, HOME, 4);
    world.city_workers(border, 4);
    world.production_stock(border, Production::Building(Building::BARRACKS), 0);
    world.unit(SONATA, UnitKind::Spearman, HOME);
    let interior_at = offset_native_by_map(HOME.0, HOME.1, HOLD_INTERIOR_DX, 0);
    let interior = world.city(SONATA, interior_at, 3);
    world.city_workers(interior, 3);
    for _ in 0..3 {
        world.unit(SONATA, UnitKind::Spearman, interior_at);
    }
    world.government(SONATA, Government::MONARCHY);
    world.treasury(SONATA, 200);
    // The neighbour: a guarded city and a modest force beside it.
    let rival_at = offset_native_by_map(HOME.0, HOME.1, HOLD_RIVAL_DX, 0);
    let rival = world.city(NEIGHBOUR, rival_at, 4);
    world.city_workers(rival, 4);
    world.unit(NEIGHBOUR, UnitKind::Spearman, rival_at);
    world.unit(NEIGHBOUR, UnitKind::Spearman, rival_at);
    let camp = offset_native_by_map(rival_at.0, rival_at.1, -1, 0);
    for &kind in force {
        world.unit(NEIGHBOUR, kind, camp);
    }
    world.treasury(NEIGHBOUR, 100);
    world.ai_control(NEIGHBOUR, true);
    // The seat 0 nation stays far away and out of the way.
    let far = offset_native_by_map(HOME.0, HOME.1, -18, 0);
    let theirs = world.city(HUMAN, far, 2);
    world.city_workers(theirs, 2);
    world.unit(HUMAN, UnitKind::Spearman, far);
    // Sonata knows the land between, and has seen the neighbour's city: a
    // Warrior stands beside it when the game starts.
    for dx in -8..=10 {
        for dy in -4..=4 {
            world.mark_known(SONATA, offset_native_by_map(HOME.0, HOME.1, dx, dy));
        }
    }
    let lookout = offset_native_by_map(rival_at.0, rival_at.1, 1, 0);
    world.unit(SONATA, UnitKind::Warrior, lookout);
    world.diplomacy(NEIGHBOUR, SONATA, Pact::Peace, 0, [12, 12]);
    world.diplomacy(HUMAN, SONATA, Pact::Peace, 0, [0, 0]);
    world.diplomacy(HUMAN, NEIGHBOUR, Pact::Peace, 0, [0, 0]);
    world.finish();
    (game, border)
}

/// The border city as observed after a turn.
#[derive(Clone, Debug, serde::Serialize)]
struct Stand {
    turn: u32,
    owner: usize,
    defenders: usize,
    walls: bool,
    at_war: bool,
}

struct Hold {
    city: CityId,
    /// The first turn observed at war with the neighbour.
    war_turn: Option<u32>,
    /// The city as it stood the turn before, ahead of the opening assault:
    /// a war opens with its first attack (LAT-42), which may cost a defender
    /// before the turn is observed.
    at_war: Option<Stand>,
    /// The most of the neighbour's units seen next to the city at once.
    nearby: usize,
    last: Option<Stand>,
}

impl Hold {
    fn new(city: CityId) -> Self {
        Self {
            city,
            war_turn: None,
            at_war: None,
            nearby: 0,
            last: None,
        }
    }

    fn stand(&self, game: &Simulation, turn: u32) -> Option<Stand> {
        let city = game.city_by_id(self.city)?;
        let defenders = game
            .units()
            .iter()
            .filter(|unit| unit.owner == SONATA && (unit.x, unit.y) == (city.x, city.y))
            .filter(|unit| unit.kind.is_military() && unit.kind.stats().defense > 0)
            .count();
        Some(Stand {
            turn,
            owner: city.owner,
            defenders,
            walls: city.buildings.contains(&Building::CITY_WALLS),
            at_war: game.pact(NEIGHBOUR, SONATA) == Pact::War,
        })
    }
}

impl ScenarioRun for Hold {
    /// Sonata is warned once the runner has seated it. The neighbour sets out
    /// later: computer nations plan their wars in secret.
    fn before_turn(&mut self, game: &mut Simulation, completed_turns: u32) {
        if completed_turns == 0 {
            WorldBuilder::new(game).war_warning(NEIGHBOUR, SONATA);
        } else if completed_turns == HOLD_WARNING {
            WorldBuilder::new(game).war_plan(NEIGHBOUR, SONATA);
        }
    }

    fn observe_turn(&mut self, game: &Simulation, completed_turns: u32) -> Value {
        let stand = self.stand(game, completed_turns);
        if let Some(city) = game.city_by_id(self.city) {
            self.nearby = game
                .units()
                .iter()
                .filter(|unit| unit.owner == NEIGHBOUR)
                .filter(|unit| game.map_distance(unit.x, unit.y, city.x, city.y) <= 1)
                .count()
                .max(self.nearby);
        }
        if self.war_turn.is_none() && stand.as_ref().is_some_and(|stand| stand.at_war) {
            self.war_turn = Some(completed_turns);
            self.at_war = self.last.clone().or_else(|| stand.clone());
        }
        let units: Vec<_> = game
            .units()
            .iter()
            .filter(|unit| unit.owner == SONATA || unit.owner == NEIGHBOUR)
            .map(|unit| json!({ "owner": unit.owner, "kind": unit.kind.name(), "at": (unit.x, unit.y), "hp": unit.hp }))
            .collect();
        self.last.clone_from(&stand);
        json!({ "stand": stand, "units": units })
    }

    fn finish(self: Box<Self>, completed_turns: u32) -> Vec<Check> {
        vec![
            Check {
                name: "sonata_hold_war_declared",
                passed: self.war_turn.is_some(),
                detail: format!(
                    "the neighbour declared war after turn {:?} of {completed_turns}",
                    self.war_turn
                ),
            },
            Check {
                name: "sonata_hold_walled_before_war",
                passed: self.at_war.as_ref().is_some_and(|stand| stand.walls),
                detail: format!("when the war came: {:?}", self.at_war),
            },
            Check {
                name: "sonata_hold_garrisoned_before_war",
                passed: self
                    .at_war
                    .as_ref()
                    .is_some_and(|stand| stand.defenders >= HOLD_DEFENDERS),
                detail: format!(
                    "at least {HOLD_DEFENDERS} defenders when the war came: {:?}",
                    self.at_war
                ),
            },
            Check {
                name: "sonata_hold_keeps_the_city",
                passed: self
                    .last
                    .as_ref()
                    .is_some_and(|stand| stand.owner == SONATA),
                detail: format!(
                    "at the end: {:?}; most neighbour units next to it {}",
                    self.last, self.nearby
                ),
            },
        ]
    }
}

/// `sonata-outclassed`: `sonata-hold` against Legionaries, with the
/// research Sonata chose on its first turn.
struct Outclassed {
    hold: Hold,
    first_research: Option<Tech>,
}

impl ScenarioRun for Outclassed {
    fn before_turn(&mut self, game: &mut Simulation, completed_turns: u32) {
        self.hold.before_turn(game, completed_turns);
    }

    fn observe_turn(&mut self, game: &Simulation, completed_turns: u32) -> Value {
        let researching = game.players()[SONATA].researching;
        if completed_turns == 1 {
            self.first_research = Some(researching);
        }
        let mut observed = self.hold.observe_turn(game, completed_turns);
        observed["researching"] = json!(researching.name());
        observed["knows_feudalism"] =
            json!(game.players()[SONATA].known.contains(&Tech::FEUDALISM));
        observed
    }

    fn finish(self: Box<Self>, completed_turns: u32) -> Vec<Check> {
        let legionary = UnitKind::Legionary.stats().attack;
        let spearman = UnitKind::Spearman.stats().defense;
        let mut checks = vec![
            Check {
                name: "sonata_outclassed_is_outclassed",
                passed: legionary > spearman,
                detail: format!("Legionary attack {legionary} against Spearman defence {spearman}"),
            },
            Check {
                name: "sonata_outclassed_researches_defence",
                passed: self.first_research == Some(Tech::FEUDALISM),
                detail: format!(
                    "researching after Sonata's first turn: {:?}",
                    self.first_research.map(Tech::name)
                ),
            },
        ];
        checks.extend(
            Box::new(self.hold)
                .finish(completed_turns)
                .into_iter()
                .map(|check| Check {
                    name: match check.name {
                        "sonata_hold_war_declared" => "sonata_outclassed_war_declared",
                        "sonata_hold_walled_before_war" => "sonata_outclassed_walled_before_war",
                        "sonata_hold_garrisoned_before_war" => {
                            "sonata_outclassed_garrisoned_before_war"
                        }
                        _ => "sonata_outclassed_keeps_the_city",
                    },
                    ..check
                }),
        );
        checks
    }
}

const HEAL_TURNS: u32 = 12;
/// E19's thresholds, as in Sonata's constants.
const HEAL_DONE: f64 = 0.9;

fn setup_heal(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, city) = staged(map, 50);
    let mut world = WorldBuilder::new(&mut game);
    world.unit(SONATA, UnitKind::Spearman, HOME);
    world.unit(SONATA, UnitKind::Spearman, HOME);
    let wounded = world.unit(
        SONATA,
        UnitKind::Horseman,
        offset_native_by_map(HOME.0, HOME.1, 3, 0),
    );
    world.unit_hit_points(wounded, 1);
    // It fought last turn, so it does not heal before Sonata's first turn.
    world.unit_moved(wounded, true);
    world.finish();
    (
        game,
        Box::new(Heal {
            city,
            wounded,
            reached: None,
            left_early: None,
            healed: None,
            max_hp: 0,
            hp: 1,
        }),
    )
}

struct Heal {
    city: CityId,
    wounded: UnitId,
    /// The turn it first stood in the city.
    reached: Option<u32>,
    /// A turn it was out of the city again before healing.
    left_early: Option<u32>,
    /// The turn it reached `HEAL_DONE`.
    healed: Option<u32>,
    max_hp: i32,
    hp: i32,
}

impl ScenarioRun for Heal {
    fn observe_turn(&mut self, game: &Simulation, completed_turns: u32) -> Value {
        let (Some(unit), Some(city)) = (game.unit_by_id(self.wounded), game.city_by_id(self.city))
        else {
            return json!({ "alive": false });
        };
        let in_city = (unit.x, unit.y) == (city.x, city.y);
        self.max_hp = unit.max_hit_points();
        self.hp = unit.hp;
        let whole = f64::from(unit.hp) >= HEAL_DONE * f64::from(self.max_hp);
        if in_city && self.reached.is_none() {
            self.reached = Some(completed_turns);
        }
        if self.reached.is_some() && self.healed.is_none() && !in_city && !whole {
            self.left_early.get_or_insert(completed_turns);
        }
        if whole && self.healed.is_none() && completed_turns > 0 {
            self.healed = Some(completed_turns);
        }
        json!({ "hp": unit.hp, "max_hp": self.max_hp, "in_city": in_city, "at": (unit.x, unit.y) })
    }

    fn finish(self: Box<Self>, _completed_turns: u32) -> Vec<Check> {
        vec![
            Check {
                name: "sonata_heal_goes_to_a_city",
                passed: self.reached.is_some_and(|turn| turn <= 3),
                detail: format!(
                    "the wounded Horseman reached the city on turn {:?}",
                    self.reached
                ),
            },
            Check {
                name: "sonata_heal_stays_until_healed",
                passed: self.left_early.is_none(),
                detail: format!("left the city before healing on turn {:?}", self.left_early),
            },
            Check {
                name: "sonata_heal_heals",
                passed: self.healed.is_some(),
                detail: format!(
                    "healed on turn {:?}; {} of {} hit points at the end",
                    self.healed, self.hp, self.max_hp
                ),
            },
        ]
    }
}
