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
    world.diplomacy(HUMAN, SONATA, Pact::War, 1, [-5000, -5000]);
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
