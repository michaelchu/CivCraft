//! A late-game race that begins before the contender has any spaceship parts.
//! Civ III rules: ten distinct parts, and the tenth wins the space race.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::sim::CityId;
use crate::{
    rules::{Building, Tech},
    sim::{
        HUMAN, Simulation, VictoryKind, drive::Drive, fixtures::space_victory_campaign,
        lifecycle::CityRemoval, trace::Entity,
    },
    world::GeneratedMap,
};
use serde_json::{Value, json};

const CONTENDER: usize = 1;
const DEADLINE: u32 = 110;
// Darwin's Voyage no longer boosts science (Civ III's Theory of Evolution grants
// advances instead), so the contender researches only the two gating advances.
const MISSING: [Tech; 2] = [Tech::SPACE_FLIGHT, Tech::SUPERCONDUCTOR];

pub(super) const SCENARIO: Scenario = Scenario::new(
    "space-victory",
    2,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup,
    },
)
.turns(DEADLINE);

pub(super) const INDUSTRIAL_LOSS: Scenario = Scenario::new(
    "space-industrial-loss",
    3,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: setup_industrial_loss,
    },
)
.turns(RECOVERY_DEADLINE);

pub fn setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (game, audit) = campaign(map);
    (game, Box::new(audit))
}

fn campaign(map: GeneratedMap) -> (Simulation, SpaceVictory) {
    let (game, capital, frontier) = space_victory_campaign(map);
    (
        game,
        SpaceVictory {
            capital,
            frontier,
            planned: Default::default(),
            first_part: Default::default(),
            completed: Default::default(),
            victory: Default::default(),
            contender_won: Default::default(),
            at_war_at_victory: Default::default(),
            held_frontier: Default::default(),
        },
    )
}

struct SpaceVictory {
    capital: CityId,
    frontier: CityId,
    planned: Option<u32>,
    first_part: Option<u32>,
    completed: Option<u32>,
    victory: Option<u32>,
    contender_won: bool,
    at_war_at_victory: bool,
    held_frontier: bool,
}

/// The contender, not the Roman seat (which knows every advance and can race
/// too), ended the game by launching its ship.
fn contender_won_space_race(game: &Simulation) -> bool {
    game.game_result() == Some((VictoryKind::Space, Some(CONTENDER)))
}

impl ScenarioRun for SpaceVictory {
    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let built = game.spaceship_progress(CONTENDER);
        let rival = game.spaceship_progress(HUMAN);
        let strategy = game.strategic_priorities(CONTENDER);
        let research = game.players()[CONTENDER].researching;
        let capital_held = game
            .city_by_id(self.capital)
            .is_some_and(|city| city.owner == CONTENDER);
        let frontier = game
            .city_by_id(self.frontier)
            .filter(|city| city.owner == CONTENDER);
        let guarded = frontier.is_some_and(|city| {
            game.units().iter().any(|unit| {
                unit.owner == CONTENDER
                    && unit.kind.is_military()
                    && (unit.x, unit.y) == (city.x, city.y)
            })
        });
        if built == [0; 10]
            && strategy.space_program
            && (MISSING.contains(&research)
                || MISSING
                    .into_iter()
                    .any(|advance| game.has_tech(CONTENDER, advance)))
        {
            self.planned.get_or_insert(turn);
        }
        if built != [0; 10] {
            self.first_part.get_or_insert(turn);
        }
        if built == [1; 10] {
            self.completed.get_or_insert(turn);
        }
        if game.game_over().is_some() && self.victory.is_none() {
            self.victory = Some(turn);
            self.contender_won = contender_won_space_race(game);
            // Recorded, not required: with no ceasefire to lapse, the old
            // war usually ends in a lasting peace before the ship is done.
            self.at_war_at_victory = game.at_war(CONTENDER, HUMAN);
            self.held_frontier = capital_held && guarded;
        }
        json!({
            "research": research.name(),
            "apollo": game.cities().iter().find(|city| city.has_building(Building::APOLLO_PROGRAM)).map(|city| city.owner),
            "built": built,
            "rival_built": rival,
            "game_over": game.game_over(),
            "rates": game.players()[CONTENDER].rates,
            "gold": game.players()[CONTENDER].gold,
            "war": game.at_war(CONTENDER, HUMAN),
            "frontier_guarded": guarded,
            "capital_held": capital_held,
            "space_program": strategy.space_program,
            "industrial_shields": game.cities_owned_by(CONTENDER)
                .filter(|city| city.has_building(Building::FACTORY))
                .map(|city| (city.id, game.city_forecast(city).shield_surplus()))
                .collect::<Vec<_>>(),
        })
    }

    fn finish(self: Box<Self>, _: u32) -> Vec<Check> {
        vec![
            Check {
                name: "space_research_precedes_first_part",
                passed: self
                    .planned
                    .zip(self.first_part)
                    .is_some_and(|(plan, first)| plan < first),
                detail: format!(
                    "Research commitment on {:?}, first part on {:?}",
                    self.planned, self.first_part
                ),
            },
            Check {
                name: "space_builds_full_ship_and_wins",
                passed: self.contender_won
                    && self
                        .completed
                        .zip(self.victory)
                        .is_some_and(|(complete, victory)| {
                            complete == victory && victory <= DEADLINE
                        }),
                detail: format!(
                    "Contender's tenth part on {:?}, game over on {:?} within {DEADLINE} turns, \
                     contender won the space race {}",
                    self.completed, self.victory, self.contender_won
                ),
            },
            Check {
                name: "space_wins_with_defended_frontier",
                passed: self.held_frontier,
                detail: format!(
                    "At victory: guarded frontier and capital {}, war {}",
                    self.held_frontier, self.at_war_at_victory
                ),
            },
        ]
    }
}

const PARTS: [Building; 10] = [
    Building::SS_THRUSTERS,
    Building::SS_ENGINE,
    Building::SS_DOCKING_BAY,
    Building::SS_COCKPIT,
    Building::SS_FUEL_CELLS,
    Building::SS_LIFE_SUPPORT_SYSTEM,
    Building::SS_STASIS_CHAMBER,
    Building::SS_STORAGE_SUPPLY,
    Building::SS_PLANETARY_PARTY_LOUNGE,
    Building::SS_EXTERIOR_CASING,
];
const RECOVERY_DEADLINE: u32 = 150;

fn setup_industrial_loss(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (game, baseline) = campaign(map);
    (
        game,
        Box::new(IndustrialLoss {
            frontier: baseline.frontier,
            loss: Default::default(),
            parts_before: Default::default(),
            original_part_sites: Default::default(),
            completed_part_sites: Default::default(),
            replacement: Default::default(),
            victory: Default::default(),
            contender_won: Default::default(),
            defended_at_victory: Default::default(),
            at_war_at_victory: Default::default(),
        }),
    )
}

struct IndustrialLoss {
    frontier: CityId,
    loss: Option<(u32, CityId, Building)>,
    parts_before: [usize; 10],
    original_part_sites: Vec<CityId>,
    completed_part_sites: Vec<CityId>,
    replacement: Option<(u32, CityId)>,
    victory: Option<u32>,
    contender_won: bool,
    defended_at_victory: bool,
    at_war_at_victory: bool,
}

impl ScenarioRun for IndustrialLoss {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["production.completed"]
    }

    fn before_turn(&mut self, game: &mut Simulation, completed: u32) {
        let built = game.spaceship_progress(CONTENDER);
        if self.loss.is_some() || built.iter().sum::<usize>() < 5 || game.game_over().is_some() {
            return;
        }
        // A part is built once, so the loss must fall on the only city at
        // work on its part: with a second city on the same part, that city's
        // completion would be the original work and no replacement. Until
        // such a city exists the loss waits a turn.
        let building = |part| {
            game.cities_owned_by(CONTENDER)
                .filter(|city| city.production == crate::sim::Production::Building(part))
                .count()
        };
        let site = game
            .cities_owned_by(CONTENDER)
            .filter(|city| city.id != self.frontier && !city.has_building(Building::PALACE))
            .filter_map(|city| match city.production {
                crate::sim::Production::Building(part)
                    if PARTS.contains(&part) && building(part) == 1 =>
                {
                    Some((game.city_forecast(city).shield_surplus(), city.id, part))
                }
                _ => None,
            })
            .max_by_key(|&(shields, city, _)| (shields, std::cmp::Reverse(city)));
        if let Some((_, city, part)) = site {
            self.loss = Some((completed + 1, city, part));
            self.parts_before = built;
            self.original_part_sites = game
                .cities_owned_by(CONTENDER)
                .filter(|city| city.production == crate::sim::Production::Building(part))
                .map(|city| city.id)
                .collect();
            game.remove_city_because(city, CityRemoval::Disaster, None);
        }
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let built = game.spaceship_progress(CONTENDER);
        let war = game.at_war(CONTENDER, HUMAN);
        let frontier_guarded = game.city_by_id(self.frontier).is_some_and(|city| {
            city.owner == CONTENDER
                && game.units().iter().any(|unit| {
                    unit.owner == CONTENDER
                        && unit.kind.is_military()
                        && (unit.x, unit.y) == (city.x, city.y)
                })
        });
        if let Some((_, _, part)) = self.loss {
            for event in game.trace().pending_events().iter().filter(|event| {
                event.kind == "production.completed"
                    && event.entities.contains(&Entity::Civilization(CONTENDER))
                    && event.payload["item"] == part.data().name
            }) {
                if let Some(city) = event.entities.iter().find_map(|entity| match entity {
                    Entity::City(id) => Some(*id),
                    _ => None,
                }) {
                    // An existing site can take on more work after completing
                    // its first in-flight copy.
                    if !self.original_part_sites.contains(&city)
                        || self.completed_part_sites.contains(&city)
                    {
                        self.replacement.get_or_insert((turn, city));
                    }
                    self.completed_part_sites.push(city);
                }
            }
            if game.game_over().is_some() && self.victory.is_none() {
                self.victory = Some(turn);
                self.contender_won = contender_won_space_race(game);
                self.defended_at_victory = frontier_guarded;
                self.at_war_at_victory = war;
            }
        }
        json!({
            "industrial_loss": self.loss.map(|(turn, city, part)| json!({"turn": turn, "city": city, "part": part.data().name})),
            "built": built, "game_over": game.game_over(), "active_war": war, "frontier_guarded": frontier_guarded,
            "replacement_completion": self.replacement,
            "part_sites": game.cities_owned_by(CONTENDER).filter_map(|city| match city.production {
                crate::sim::Production::Building(part) if PARTS.contains(&part) => Some((city.id, part.data().name)),
                _ => None,
            }).collect::<Vec<_>>(),
        })
    }

    fn finish(self: Box<Self>, _: u32) -> Vec<Check> {
        vec![
            Check {
                name: "space_loses_active_part_city",
                passed: self.loss.is_some(),
                detail: format!(
                    "Lost {:?} with parts already built {:?}",
                    self.loss
                        .map(|(turn, city, part)| (turn, city, part.data().name)),
                    self.parts_before
                ),
            },
            Check {
                name: "space_replaces_lost_production",
                passed: self.replacement.is_some(),
                detail: format!(
                    "New or repeat completion of the interrupted part type (turn, city) {:?}",
                    self.replacement
                ),
            },
            Check {
                name: "space_wins_after_industrial_loss",
                passed: self.victory.is_some_and(|turn| turn <= RECOVERY_DEADLINE)
                    && self.contender_won
                    && self.defended_at_victory,
                detail: format!(
                    "Game over {:?} by turn {RECOVERY_DEADLINE}, contender won the space race {}, \
                     defended frontier {}, war {}",
                    self.victory,
                    self.contender_won,
                    self.defended_at_victory,
                    self.at_war_at_victory
                ),
            },
        ]
    }
}
