//! Focused scenarios for Sonata's economy (spec
//! `docs/superpowers/specs/2026-12-12-sonata-ai-design.md`, "Focused
//! scenarios"): site choice (E3), exploration (E17), disorder (E15),
//! recovery (E8) and government (E10). Seat 1 is played by Sonata, seat 0
//! by the classic AI, on staged land in an ocean campaign (no barbarians).
//!
//! - `sonata-leave-despotism` (wave 8A): two Sonata seats on identical
//!   irrigated land under Despotism, seat 1 knowing Monarchy and seat 2
//!   (the parallel control) not. Seat 1 revolts at its first reviews,
//!   through the anarchy, and ends ahead of the control in citizens and
//!   stored food.
//!
//! - `sonata-anarchy-taxmen` (wave 14): a Sonata seat knowing Monarchy,
//!   under Despotism with six cities, three Spearmen in each and too little
//!   gold for seven turns of anarchy's unit upkeep. It revolts by
//!   `TAXMEN_REVOLT_BY`, pays the anarchy with taxmen, adopts Monarchy, and
//!   loses no unit, suffers no forced upkeep loss and keeps no taxman after.
//!
//! - `sonata-food-floor` (wave 13): a size-2 city under Despotism works two
//!   forests with free grassland beside it, growing nothing. Within
//!   `FOOD_FLOOR_TURNS` it works the grassland instead (E15's food floor),
//!   makes at least `GROW_FOOD_FLOOR` food a turn and keeps a shield.
//!
//! The runner seats the agent, so these need a binary that registers it.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::{
    rules::{Building, Tech},
    sim::{
        CityId, Government, Simulation, UnitId, UnitKind,
        drive::Drive,
        fixtures::{CivPreset, TileSurface, WorldBuilder},
        lifecycle::CityRemoval,
    },
    world::{
        GeneratedMap, Resource, Terrain,
        topology::{MapWrap, offset_native_by_map},
    },
};
use serde_json::{Value, json};

const SONATA: usize = 1;
const RIVAL: usize = 0;
/// Sonata's home, and the rival's, far apart on the map.
const HOME: (i32, i32) = (10, 20);
const AWAY: (i32, i32) = (28, 20);

const SETTLE_TURNS: u32 = 20;
/// The share of the continent the explorer must uncover.
const EXPLORED_PERCENT: usize = 75;
const EXPLORE_TURNS: u32 = 30;
const DISORDER_TURNS: u32 = 3;
const RECOVER_TURNS: u32 = 12;
const GOVERNMENT_TURNS: u32 = 40;
/// `sonata-leave-despotism`: the control seat, its home, the run's length
/// and the turn by which the revolution must have started.
const CONTROL_SEAT: usize = 2;
const CONTROL_HOME: (i32, i32) = (10, 34);
const LEAVE_TURNS: u32 = 30;
const REVOLT_BY: u32 = 10;
/// `sonata-anarchy-taxmen`: the run's length, the turn by which the
/// revolution must have started and the treasury at the start. Without
/// taxmen the anarchy's bill would be about 200 gold by turn 13, which the
/// treasury does not reach by `TAXMEN_REVOLT_BY`.
const TAXMEN_TURNS: u32 = 24;
const TAXMEN_REVOLT_BY: u32 = 14;
const TAXMEN_TREASURY: i32 = 80;
/// `sonata-thin-gain` (wave 14): the last turn its revolution may start,
/// and a treasury that holds the anarchy's bill from the start.
const THIN_REVOLT_BY: u32 = 10;
const THIN_TREASURY: i32 = 300;
/// `sonata-food-floor`: the run's length and the spec's `GROW_FOOD_FLOOR`.
const FOOD_FLOOR_TURNS: u32 = 3;
const GROW_FOOD_FLOOR: i32 = 2;
/// The spec's `RECOVER_TURNS` and `GOV_COMMIT_TURNS`.
const RECOVER_WITHIN: u32 = 10;
const GOV_COMMIT_TURNS: u32 = 24;
/// The analyzer's flip-flop window: returning to a government left this
/// recently is a flip-flop.
const FLIP_FLOP_TURNS: u32 = 30;

pub(super) const SETTLE: Scenario = Scenario::new(
    "sonata-settle",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: settle_setup,
    },
)
.turns(SETTLE_TURNS)
.agents(&[(SONATA, "sonata")]);

pub(super) const EXPLORE: Scenario = Scenario::new(
    "sonata-explore",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: explore_setup,
    },
)
.turns(EXPLORE_TURNS)
.agents(&[(SONATA, "sonata")]);

pub(super) const DISORDER: Scenario = Scenario::new(
    "sonata-disorder",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: disorder_setup,
    },
)
.turns(DISORDER_TURNS)
.agents(&[(SONATA, "sonata")]);

pub(super) const RECOVER: Scenario = Scenario::new(
    "sonata-recover",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: recover_setup,
    },
)
.turns(RECOVER_TURNS)
.agents(&[(SONATA, "sonata")]);

pub(super) const LEAVE_DESPOTISM: Scenario = Scenario::new(
    "sonata-leave-despotism",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: leave_despotism_setup,
    },
)
.turns(LEAVE_TURNS)
.agents(&[(SONATA, "sonata"), (CONTROL_SEAT, "sonata")]);

pub(super) const ANARCHY_TAXMEN: Scenario = Scenario::new(
    "sonata-anarchy-taxmen",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: anarchy_taxmen_setup,
    },
)
.turns(TAXMEN_TURNS)
.agents(&[(SONATA, "sonata")]);

pub(super) const THIN_GAIN: Scenario = Scenario::new(
    "sonata-thin-gain",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: thin_gain_setup,
    },
)
.turns(TAXMEN_TURNS)
.agents(&[(SONATA, "sonata")]);

pub(super) const GOVERNMENT: Scenario = Scenario::new(
    "sonata-government",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: government_setup,
    },
)
.turns(GOVERNMENT_TURNS)
.agents(&[(SONATA, "sonata")]);

pub(super) const FOOD_FLOOR: Scenario = Scenario::new(
    "sonata-food-floor",
    1,
    ScenarioKind::Runtime {
        control: Control::AllAi,
        world: RuntimeWorld::Custom,
        setup: food_floor_setup,
    },
)
.turns(FOOD_FLOOR_TURNS)
.agents(&[(SONATA, "sonata")]);

/// An ocean campaign with Rome in seat 0 and Korea (Sonata) in seat 1,
/// Sonata knowing `techs` and the classic AI its catalog defaults.
fn campaign(map: GeneratedMap, techs: &[Tech]) -> Simulation {
    WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "rome",
                technologies: None,
            },
            CivPreset {
                id: "korea",
                technologies: Some(techs),
            },
        ],
    )
}

/// Every map tile within `radius` steps of `centre`.
fn disc(game: &Simulation, centre: (i32, i32), radius: i32) -> Vec<(i32, i32)> {
    let wrap = game.map_wrap();
    (0..wrap.height())
        .flat_map(|y| (0..wrap.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| wrap.step_distance(centre.0, centre.1, x, y) <= radius)
        .collect()
}

fn land(world: &mut WorldBuilder<'_>, tiles: &[(i32, i32)], surface: TileSurface) {
    for &tile in tiles {
        world.tile_surface(tile, surface);
    }
}

fn grassland() -> TileSurface {
    TileSurface {
        terrain: Some(Terrain::Grassland),
        resource: Some(None),
        hut: Some(false),
        ..Default::default()
    }
}

/// The rival's small home far away, so it lives but does not interfere.
fn rival_home(game: &mut Simulation) {
    let tiles = disc(game, AWAY, 2);
    let mut world = WorldBuilder::new(game);
    land(&mut world, &tiles, grassland());
    world.city(RIVAL, AWAY, 3);
    world.unit(RIVAL, UnitKind::Spearman, AWAY);
}

/// The advances leading to `goal`, and `goal`.
fn advances_to(goal: Tech) -> Vec<Tech> {
    let mut known = vec![goal];
    let mut next = 0;
    while next < known.len() {
        for &prerequisite in known[next].prerequisites() {
            if !known.contains(&prerequisite) {
                known.push(prerequisite);
            }
        }
        next += 1;
    }
    known
}

/// Sonata's government after each turn, and its revolutions, from the
/// trace.
fn revolutions(game: &Simulation, turn: u32) -> Vec<(u32, String, String)> {
    game.trace()
        .pending_events()
        .iter()
        .filter(|event| {
            event.kind == "government.changed"
                && event.payload["owner"] == SONATA
                && event.payload["reason"] == "revolution_started"
        })
        .map(|event| {
            (
                turn,
                event.payload["previous"].as_str().unwrap_or("").to_owned(),
                event.payload["target"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect()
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

fn forced_losses(game: &Simulation) -> usize {
    game.trace()
        .pending_events()
        .iter()
        .filter(|event| {
            event.kind == "economy.upkeep_shortfall"
                && event.payload["owner"] == SONATA
                && matches!(
                    event.payload["action"].as_str(),
                    Some("building_sale" | "unit_upkeep_action")
                )
        })
        .count()
}

fn rioting(game: &Simulation) -> Vec<CityId> {
    game.cities_owned_by(SONATA)
        .filter(|city| game.city_forecast(city).disorder)
        .map(|city| city.id)
        .collect()
}

// --- sonata-settle ---

/// The best site: river grassland with wheat, four steps from the capital,
/// in a desert that is poor everywhere else.
fn settle_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = campaign(map, &[]);
    rival_home(&mut game);
    let site = offset_native_by_map(HOME.0, HOME.1, 4, 0);
    let desert = disc(&game, HOME, 7);
    let oasis = disc(&game, site, 2);
    let mut world = WorldBuilder::new(&mut game);
    land(
        &mut world,
        &desert,
        TileSurface {
            terrain: Some(Terrain::Desert),
            resource: Some(None),
            hut: Some(false),
            ..Default::default()
        },
    );
    land(
        &mut world,
        &oasis,
        TileSurface {
            terrain: Some(Terrain::Grassland),
            river: Some(true),
            ..Default::default()
        },
    );
    for (index, &tile) in oasis.iter().enumerate() {
        if index % 3 == 0 {
            world.tile_surface(
                tile,
                TileSurface {
                    resource: Some(Some(Resource::Wheat)),
                    ..Default::default()
                },
            );
        }
    }
    world.tile_surface(HOME, grassland());
    let capital = world.city(SONATA, HOME, 3);
    world.city_workers(capital, 3);
    world.unit(SONATA, UnitKind::Spearman, HOME);
    let settler = world.unit(SONATA, UnitKind::Settler, HOME);
    for &tile in &desert {
        world.mark_known(SONATA, tile);
    }
    world.finish();
    let wrap = game.map_wrap();
    (
        game,
        Box::new(Settle {
            wrap,
            site,
            capital,
            settler,
            last: Some(HOME),
            idle: 0,
            longest_idle: 0,
            founded: None,
        }),
    )
}

struct Settle {
    wrap: MapWrap,
    site: (i32, i32),
    capital: CityId,
    settler: UnitId,
    last: Option<(i32, i32)>,
    idle: u32,
    longest_idle: u32,
    founded: Option<((i32, i32), u32)>,
}

impl ScenarioRun for Settle {
    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let at = game
            .units()
            .iter()
            .find(|unit| unit.id == self.settler)
            .map(|unit| (unit.x, unit.y));
        match (at, self.last) {
            (Some(now), Some(before)) if now == before => {
                self.idle += 1;
                self.longest_idle = self.longest_idle.max(self.idle);
            }
            _ => self.idle = 0,
        }
        self.last = at;
        if self.founded.is_none()
            && let Some(city) = game
                .cities_owned_by(SONATA)
                .find(|city| city.id != self.capital)
        {
            self.founded = Some(((city.x, city.y), turn));
        }
        json!({ "settler": at, "founded": self.founded.map(|(at, _)| at) })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let distance = self
            .founded
            .map(|((x, y), _)| self.wrap.step_distance(x, y, self.site.0, self.site.1));
        vec![
            Check {
                name: "sonata_settles_the_best_site",
                passed: distance.is_some_and(|steps| steps <= 1),
                detail: format!(
                    "founded {:?}, best site {:?}, {distance:?} steps apart",
                    self.founded, self.site
                ),
            },
            Check {
                name: "sonata_settler_never_idle",
                passed: self.longest_idle <= 2,
                detail: format!("longest idle run {} turns (max 2)", self.longest_idle),
            },
        ]
    }
}

// --- sonata-explore ---

/// A continent of six steps' radius with Sonata's capital and a
/// Horseman (Sonata explores with its fastest cheap soldier) at one side
/// and the rival's city nine steps away at the far shore. At peace the
/// rival's borders are closed, so only the land outside them counts.
fn explore_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = campaign(map, &[]);
    let rival = offset_native_by_map(HOME.0, HOME.1, 9, 0);
    let centre = offset_native_by_map(HOME.0, HOME.1, 3, 0);
    let continent = disc(&game, centre, 6);
    let mut world = WorldBuilder::new(&mut game);
    land(&mut world, &continent, grassland());
    let capital = world.city(SONATA, HOME, 2);
    world.city_workers(capital, 2);
    world.unit(SONATA, UnitKind::Spearman, HOME);
    world.unit(SONATA, UnitKind::Horseman, HOME);
    world.city(RIVAL, rival, 2);
    world.unit(RIVAL, UnitKind::Spearman, rival);
    world.finish();
    (
        game,
        Box::new(Explore {
            continent,
            met: None,
            open: 0,
            known: 0,
        }),
    )
}

struct Explore {
    continent: Vec<(i32, i32)>,
    met: Option<u32>,
    /// Continent tiles outside the rival's borders, and those known.
    open: usize,
    known: usize,
}

impl ScenarioRun for Explore {
    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        if self.met.is_none() && game.contacted_pact(SONATA, RIVAL).is_some() {
            self.met = Some(turn);
        }
        let open: Vec<(i32, i32)> = self
            .continent
            .iter()
            .copied()
            .filter(|&(x, y)| game.tile(x, y).owner != Some(RIVAL))
            .collect();
        self.open = open.len();
        self.known = open
            .iter()
            .filter(|&&(x, y)| game.tile(x, y).known_by[SONATA])
            .count();
        json!({ "met": self.met, "known": self.known, "open": self.open })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let share = self.known * 100 / self.open.max(1);
        vec![
            Check {
                name: "sonata_explorer_meets_the_rival",
                passed: self.met.is_some(),
                detail: format!("met the rival on turn {:?}", self.met),
            },
            Check {
                name: "sonata_explorer_uncovers_the_continent",
                passed: share >= EXPLORED_PERCENT,
                detail: format!(
                    "{} of {} continent tiles outside the rival's borders known ({share}%, need {EXPLORED_PERCENT}%)",
                    self.known, self.open
                ),
            },
        ]
    }
}

// --- sonata-disorder ---

/// A size-6 Despotism city with no luxury, temple or entertainers, rioting
/// from the start.
fn disorder_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = campaign(map, &[Tech::BRONZE_WORKING, Tech::ALPHABET]);
    rival_home(&mut game);
    let home = disc(&game, HOME, 3);
    let mut world = WorldBuilder::new(&mut game);
    land(
        &mut world,
        &home,
        TileSurface {
            irrigation: Some(true),
            ..grassland()
        },
    );
    let city = world.city(SONATA, HOME, 6);
    world.city_workers(city, 6);
    world.unit(SONATA, UnitKind::Spearman, HOME);
    world.government(SONATA, Government::DESPOTISM);
    world.tax_rates(SONATA, [60, 40, 0]);
    world.treasury(SONATA, 50);
    world.finish();
    let starts_rioting = game
        .city_by_id(city)
        .is_some_and(|city| game.city_forecast(city).disorder);
    (
        game,
        Box::new(Disorder {
            city,
            starts_rioting,
            orderly: Vec::new(),
            remedy: Vec::new(),
        }),
    )
}

/// A size-2 city on grassland, its ring half forest and half grassland,
/// working the two forests to the west: no food to spare.
fn food_floor_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = campaign(map, &[Tech::BRONZE_WORKING]);
    rival_home(&mut game);
    let home = disc(&game, HOME, 3);
    let ring = disc(&game, HOME, 1);
    let forests: Vec<(i32, i32)> = ring.iter().copied().filter(|&(x, _)| x < HOME.0).collect();
    let mut world = WorldBuilder::new(&mut game);
    land(&mut world, &home, grassland());
    land(
        &mut world,
        &forests,
        TileSurface {
            terrain: Some(Terrain::Forest),
            ..grassland()
        },
    );
    let city = world.city(SONATA, HOME, 2);
    world.city_workers(city, 2);
    world.city_workforce(city, &forests[..2], [0, 0, 0]);
    world.unit(SONATA, UnitKind::Spearman, HOME);
    world.government(SONATA, Government::DESPOTISM);
    world.treasury(SONATA, 50);
    world.finish();
    let start = surpluses(&game, city);
    (
        game,
        Box::new(FoodFloor {
            city,
            forests,
            start,
            turns: Vec::new(),
        }),
    )
}

/// The city's food and shield surplus, as the seat's view gives them.
fn surpluses(game: &Simulation, city: CityId) -> Option<(i32, i32)> {
    let city = game.city_by_id(city)?;
    let forecast = game.city_forecast(city);
    Some((
        forecast.food_surplus(city.size, forecast.support.food),
        forecast.shield_surplus(),
    ))
}

struct FoodFloor {
    city: CityId,
    forests: Vec<(i32, i32)>,
    /// The city's food and shield surplus at the start.
    start: Option<(i32, i32)>,
    /// Forests worked, food and shield surplus after each turn.
    turns: Vec<(usize, i32, i32)>,
}

impl ScenarioRun for FoodFloor {
    fn observe_turn(&mut self, game: &Simulation, _turn: u32) -> Value {
        let Some(city) = game.city_by_id(self.city) else {
            self.turns.push((0, i32::MIN, i32::MIN));
            return json!({ "city": null });
        };
        let (food, shields) = surpluses(game, self.city).unwrap_or((i32::MIN, i32::MIN));
        let forests = city
            .worked_tiles
            .iter()
            .filter(|tile| self.forests.contains(tile))
            .count();
        self.turns.push((forests, food, shields));
        json!({
            "size": city.size,
            "forests_worked": forests,
            "food": food,
            "shields": shields,
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let last = self.turns.last().copied();
        vec![
            Check {
                name: "sonata_food_floor_starts_short",
                passed: self
                    .start
                    .is_some_and(|(food, _)| (0..GROW_FOOD_FLOOR).contains(&food)),
                detail: format!("(food, shields) at the start: {:?}", self.start),
            },
            Check {
                name: "sonata_food_floor_works_food",
                passed: last
                    .is_some_and(|(_, food, shields)| food >= GROW_FOOD_FLOOR && shields >= 1),
                detail: format!(
                    "(forests worked, food, shields) after each turn {:?}",
                    self.turns
                ),
            },
        ]
    }
}

struct Disorder {
    city: CityId,
    starts_rioting: bool,
    /// Whether the city was orderly after each turn.
    orderly: Vec<bool>,
    /// Luxury rate and entertainers after each turn.
    remedy: Vec<(i32, i32)>,
}

impl ScenarioRun for Disorder {
    fn observe_turn(&mut self, game: &Simulation, _turn: u32) -> Value {
        let city = game.city_by_id(self.city);
        let orderly = city.is_some_and(|city| !game.city_forecast(city).disorder);
        let luxury = game.players()[SONATA].rates[2];
        let entertainers = city.map_or(0, |city| city.entertainers());
        self.orderly.push(orderly);
        self.remedy.push((luxury, entertainers));
        json!({ "orderly": orderly, "luxury": luxury, "entertainers": entertainers })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        vec![
            Check {
                name: "sonata_disorder_city_starts_rioting",
                passed: self.starts_rioting,
                detail: format!("rioting at the start: {}", self.starts_rioting),
            },
            Check {
                name: "sonata_disorder_calmed_next_turn",
                passed: self.orderly.first() == Some(&true)
                    && self
                        .remedy
                        .first()
                        .is_some_and(|&(luxury, entertainers)| luxury > 0 || entertainers > 0),
                detail: format!(
                    "orderly after each turn {:?}, (luxury, entertainers) {:?}",
                    self.orderly, self.remedy
                ),
            },
            Check {
                name: "sonata_disorder_stays_orderly",
                passed: !self.orderly.is_empty() && self.orderly.iter().all(|&orderly| orderly),
                detail: format!("orderly after each turn {:?}", self.orderly),
            },
        ]
    }
}

// --- sonata-recover ---

/// Three size-6 cities with more building upkeep than their tax can carry
/// and rioting at the start; on turn `CITY_LOST_TURN` the third is lost to
/// a disaster. Debt cannot be shown to the seat: the game settles a
/// treasury that cannot pay before the seat's next turn with a forced
/// loss, so the scenario starts it in funds that the deficit will drain.
fn recover_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = campaign(
        map,
        &advances_to(Tech::MONARCHY)
            .into_iter()
            .chain([Tech::WRITING, Tech::POTTERY, Tech::MASONRY])
            .collect::<Vec<_>>(),
    );
    rival_home(&mut game);
    let positions = [
        HOME,
        offset_native_by_map(HOME.0, HOME.1, 4, 0),
        offset_native_by_map(HOME.0, HOME.1, 0, 4),
    ];
    let home = disc(&game, offset_native_by_map(HOME.0, HOME.1, 2, 2), 6);
    let mut world = WorldBuilder::new(&mut game);
    land(&mut world, &home, grassland());
    let mut cities = Vec::new();
    for position in positions {
        let city = world.city(SONATA, position, 6);
        world.city_workers(city, 6);
        world.city_buildings(
            city,
            &[
                Building::LIBRARY,
                Building::GRANARY,
                Building::BARRACKS,
                Building::CITY_WALLS,
            ],
        );
        world.unit(SONATA, UnitKind::Spearman, position);
        cities.push(city);
    }
    world.government(SONATA, Government::DESPOTISM);
    world.tax_rates(SONATA, [60, 40, 0]);
    world.treasury(SONATA, 30);
    world.finish();
    let starts = (game.players()[SONATA].gold, rioting(&game).len());
    (
        game,
        Box::new(Recover {
            doomed: cities[2],
            starts,
            entered: None,
            left: None,
            losses: 0,
            end: (0, 0),
        }),
    )
}

/// The turn the third city is lost.
const CITY_LOST_TURN: u32 = 3;

struct Recover {
    doomed: CityId,
    /// Treasury and rioting cities at the start.
    starts: (i32, usize),
    entered: Option<u32>,
    left: Option<u32>,
    losses: usize,
    /// Treasury and rioting cities after the last turn.
    end: (i32, usize),
}

impl ScenarioRun for Recover {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["economy.upkeep_shortfall", "agent.trace"]
    }

    fn before_turn(&mut self, game: &mut Simulation, completed: u32) {
        if completed + 1 == CITY_LOST_TURN {
            game.remove_city_because(self.doomed, CityRemoval::Disaster, None);
        }
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        for change in agent_traces(game, "posture") {
            if change.ends_with("to Recover") && self.entered.is_none() {
                self.entered = Some(turn);
            } else if change.starts_with("Recover to") && self.entered.is_some() {
                self.left.get_or_insert(turn);
            }
        }
        self.losses += forced_losses(game);
        self.end = (game.players()[SONATA].gold, rioting(game).len());
        json!({ "treasury": self.end.0, "rioting": self.end.1, "losses": self.losses })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let within = match (self.entered, self.left) {
            (Some(entered), Some(left)) => left <= entered + RECOVER_WITHIN,
            _ => false,
        };
        vec![
            Check {
                name: "sonata_recover_starts_in_deficit_and_disorder",
                passed: self.starts.1 > 0,
                detail: format!(
                    "treasury {} and {} rioting cities at the start",
                    self.starts.0, self.starts.1
                ),
            },
            Check {
                name: "sonata_recover_left_in_time",
                passed: within,
                detail: format!(
                    "entered Recover on turn {:?}, left on turn {:?} (within {RECOVER_WITHIN})",
                    self.entered, self.left
                ),
            },
            Check {
                name: "sonata_recover_no_upkeep_losses",
                passed: self.losses == 0,
                detail: format!("{} forced upkeep losses", self.losses),
            },
            Check {
                name: "sonata_recover_ends_solvent_and_orderly",
                passed: self.end.0 >= 0 && self.end.1 == 0,
                detail: format!(
                    "treasury {} and {} rioting cities at the end",
                    self.end.0, self.end.1
                ),
            },
        ]
    }
}

// --- sonata-government ---

/// Four irrigated cities under Despotism that know Monarchy: its food on
/// irrigated grassland repays the anarchy, and the treasury pays for it.
fn government_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = campaign(map, &advances_to(Tech::MONARCHY));
    rival_home(&mut game);
    let sites = [
        HOME,
        offset_native_by_map(HOME.0, HOME.1, 4, 0),
        offset_native_by_map(HOME.0, HOME.1, 0, 4),
        offset_native_by_map(HOME.0, HOME.1, 4, 4),
    ];
    let home = disc(&game, offset_native_by_map(HOME.0, HOME.1, 2, 2), 6);
    let mut world = WorldBuilder::new(&mut game);
    land(
        &mut world,
        &home,
        TileSurface {
            irrigation: Some(true),
            ..grassland()
        },
    );
    for &position in &sites {
        let city = world.city(SONATA, position, 4);
        world.city_workers(city, 4);
        world.unit(SONATA, UnitKind::Spearman, position);
    }
    world.government(SONATA, Government::DESPOTISM);
    world.treasury(SONATA, 150);
    world.finish();
    (
        game,
        Box::new(Governments {
            revolutions: Vec::new(),
            government: Vec::new(),
        }),
    )
}

struct Governments {
    /// Turn, government left and government asked for.
    revolutions: Vec<(u32, String, String)>,
    /// Sonata's government after each turn.
    government: Vec<String>,
}

impl ScenarioRun for Governments {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["government.changed"]
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        self.revolutions.extend(revolutions(game, turn));
        let government = game.players()[SONATA].government.name().to_owned();
        self.government.push(government.clone());
        json!({ "government": government })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let turns: Vec<u32> = self.revolutions.iter().map(|(turn, ..)| *turn).collect();
        let committed = turns
            .windows(2)
            .all(|pair| pair[1] >= pair[0] + GOV_COMMIT_TURNS);
        // A revolution back to a government left within the flip-flop
        // window, or to the government it leaves.
        let flip_flop = self.revolutions.iter().any(|(turn, from, to)| {
            from == to
                || self.revolutions.iter().any(|(earlier, left, _)| {
                    earlier < turn && left == to && turn - earlier <= FLIP_FLOP_TURNS
                })
        });
        let adopted = self
            .government
            .last()
            .is_some_and(|government| government != "Despotism" && government != "Anarchy");
        vec![
            Check {
                name: "sonata_government_switch_repays",
                passed: adopted,
                detail: format!(
                    "revolutions {:?}; government at the end {:?}",
                    self.revolutions,
                    self.government.last()
                ),
            },
            Check {
                name: "sonata_government_commits",
                passed: committed,
                detail: format!(
                    "revolutions on turns {turns:?} (at least {GOV_COMMIT_TURNS} apart)"
                ),
            },
            Check {
                name: "sonata_government_no_flip_flop",
                passed: !flip_flop,
                detail: format!("revolutions {:?}", self.revolutions),
            },
        ]
    }
}

// --- sonata-leave-despotism (wave 8A) ---

/// Seat 1 (Korea, knowing Monarchy) and seat 2 (Greece, the control, only
/// Bronze Working), each with three size-2 cities on irrigated grassland
/// (Despotism takes a food from each such tile) and a Spearman in each;
/// the classic AI in seat 0 far away.
fn leave_despotism_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let monarchy = advances_to(Tech::MONARCHY);
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "rome",
                technologies: None,
            },
            CivPreset {
                id: "korea",
                technologies: Some(&monarchy),
            },
            CivPreset {
                id: "greece",
                technologies: Some(&[Tech::BRONZE_WORKING]),
            },
        ],
    );
    rival_home(&mut game);
    let mut cities = Vec::new();
    for (seat, home) in [(SONATA, HOME), (CONTROL_SEAT, CONTROL_HOME)] {
        let tiles = disc(&game, offset_native_by_map(home.0, home.1, 2, 1), 5);
        let mut world = WorldBuilder::new(&mut game);
        land(
            &mut world,
            &tiles,
            TileSurface {
                irrigation: Some(true),
                ..grassland()
            },
        );
        for (dx, dy) in [(0, 0), (4, 0), (2, 3)] {
            let position = offset_native_by_map(home.0, home.1, dx, dy);
            let city = world.city(seat, position, 2);
            world.city_workers(city, 2);
            world.unit(seat, UnitKind::Spearman, position);
            cities.push((seat, city));
        }
        world.government(seat, Government::DESPOTISM);
        world.treasury(seat, 150);
        world.finish();
    }
    (
        game,
        Box::new(LeaveDespotism {
            cities,
            revolutions: Vec::new(),
            government: Vec::new(),
            standing: Vec::new(),
        }),
    )
}

struct LeaveDespotism {
    cities: Vec<(usize, CityId)>,
    revolutions: Vec<(u32, String, String)>,
    /// Seat 1's government after each turn.
    government: Vec<String>,
    /// Each seat's (citizens, food stored) after each turn.
    standing: Vec<[(i32, i32); 2]>,
}

impl LeaveDespotism {
    fn standing(&self, game: &Simulation, seat: usize) -> (i32, i32) {
        self.cities
            .iter()
            .filter(|(owner, _)| *owner == seat)
            .filter_map(|(_, id)| game.city_by_id(*id))
            .filter(|city| city.owner == seat)
            .fold((0, 0), |(size, food), city| {
                (size + city.size, food + city.food)
            })
    }
}

impl ScenarioRun for LeaveDespotism {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["government.changed"]
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        self.revolutions.extend(revolutions(game, turn));
        let government = game.players()[SONATA].government.name().to_owned();
        self.government.push(government.clone());
        let standing = [
            self.standing(game, SONATA),
            self.standing(game, CONTROL_SEAT),
        ];
        self.standing.push(standing);
        json!({
            "government": government,
            "control_government": game.players()[CONTROL_SEAT].government.name(),
            "standing": standing,
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let revolted = self
            .revolutions
            .first()
            .is_some_and(|(turn, _, to)| *turn <= REVOLT_BY && to == "Monarchy");
        let adopted = self.government.last().is_some_and(|g| g == "Monarchy");
        let end = self.standing.last().copied().unwrap_or_default();
        let ahead = end[0] > end[1];
        vec![
            Check {
                name: "sonata_leave_despotism_revolts_early",
                passed: revolted && adopted,
                detail: format!(
                    "revolutions {:?} (by turn {REVOLT_BY}); government at the end {:?}",
                    self.revolutions,
                    self.government.last()
                ),
            },
            Check {
                name: "sonata_leave_despotism_comes_out_ahead",
                passed: ahead,
                detail: format!(
                    "(citizens, food stored) at the end: Monarchy seat {:?}, Despotism control {:?}",
                    end[0], end[1]
                ),
            },
        ]
    }
}

// --- sonata-anarchy-taxmen (wave 14) ---

/// Seat 1 (Korea, knowing Monarchy) with six size-4 cities on irrigated,
/// roaded grassland and forest, three Spearmen in each (all free under
/// Despotism, each a gold a turn in anarchy) and `TAXMEN_TREASURY` gold;
/// the classic AI in seat 0 far away.
fn anarchy_taxmen_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let game = taxmen_world(map, |x, y| (x + y) % 3 != 0, 0, TAXMEN_TREASURY);
    (
        game,
        Box::new(AnarchyTaxmen::new(
            TAXMEN_REVOLT_BY,
            [
                "sonata_anarchy_taxmen_revolts",
                "sonata_anarchy_taxmen_pay_the_units",
            ],
            true,
        )),
    )
}

/// The six Korean cities of `sonata-anarchy-taxmen`: forest where
/// `(x + y) % 3 == 0`, elsewhere roaded grassland, irrigated where
/// `irrigated` says; a fourth Spearman in the first `fourth_spearmen`
/// cities; `treasury` gold.
fn taxmen_world(
    map: GeneratedMap,
    irrigated: fn(i32, i32) -> bool,
    fourth_spearmen: usize,
    treasury: i32,
) -> Simulation {
    let mut game = campaign(map, &advances_to(Tech::MONARCHY));
    rival_home(&mut game);
    let tiles = disc(&game, offset_native_by_map(HOME.0, HOME.1, 3, 1), 6);
    let mut world = WorldBuilder::new(&mut game);
    for &(x, y) in &tiles {
        let surface = if (x + y) % 3 == 0 {
            TileSurface {
                terrain: Some(Terrain::Forest),
                ..grassland()
            }
        } else {
            TileSurface {
                irrigation: Some(irrigated(x, y)),
                road: Some(true),
                ..grassland()
            }
        };
        world.tile_surface((x, y), surface);
    }
    let sites = [(0, 0), (4, 0), (8, 0), (0, 4), (4, 4), (8, 4)];
    for (index, (dx, dy)) in sites.into_iter().enumerate() {
        let position = offset_native_by_map(HOME.0, HOME.1, dx, dy);
        let city = world.city(SONATA, position, 4);
        world.city_workers(city, 4);
        for _ in 0..3 + usize::from(index < fourth_spearmen) {
            world.unit(SONATA, UnitKind::Spearman, position);
        }
    }
    world.government(SONATA, Government::DESPOTISM);
    world.treasury(SONATA, treasury);
    world.finish();
    game
}

// --- sonata-thin-gain (wave 14) ---

/// The cities of `sonata-anarchy-taxmen` with no irrigation, so that
/// Despotism's tile penalty takes almost nothing, a fourth Spearman in
/// two of them (two more gold under Monarchy, free under Despotism), and
/// `THIN_TREASURY` gold, so that the bill is in hand from the start:
/// Monarchy's gain in E10's `V` is about 1 in 74, under `GOV_MIN_GAIN`, as
/// in the wave-13 games that never left Despotism.
fn thin_gain_setup(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let game = taxmen_world(map, |_, _| false, 2, THIN_TREASURY);
    (
        game,
        Box::new(AnarchyTaxmen::new(
            THIN_REVOLT_BY,
            ["sonata_thin_gain_revolts", "sonata_thin_gain_pay_the_units"],
            false,
        )),
    )
}

struct AnarchyTaxmen {
    /// The last turn the revolution may start.
    revolt_by: u32,
    /// The checks' names: the revolution, the units paid.
    names: [&'static str; 2],
    /// Whether taxmen must have worked in the anarchy (not where the
    /// treasury pays all of it).
    taxmen_required: bool,
    revolutions: Vec<(u32, String, String)>,
    /// Sonata's government after each turn.
    government: Vec<String>,
    /// Sonata's units after the turn the anarchy began, and the fewest
    /// after any turn of it.
    units_at_anarchy: Option<usize>,
    fewest_in_anarchy: Option<usize>,
    forced: usize,
    /// Turns of anarchy with a taxman at work.
    taxman_turns: u32,
    /// Taxmen left after the anarchy ended.
    taxmen_after: i32,
}

impl AnarchyTaxmen {
    fn new(revolt_by: u32, names: [&'static str; 2], taxmen_required: bool) -> Self {
        Self {
            revolt_by,
            names,
            taxmen_required,
            revolutions: Vec::new(),
            government: Vec::new(),
            units_at_anarchy: None,
            fewest_in_anarchy: None,
            forced: 0,
            taxman_turns: 0,
            taxmen_after: 0,
        }
    }
}

impl ScenarioRun for AnarchyTaxmen {
    fn trace_kinds(&self) -> &'static [&'static str] {
        &["government.changed", "economy.upkeep_shortfall"]
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        self.revolutions.extend(revolutions(game, turn));
        self.forced += forced_losses(game);
        let government = game.players()[SONATA].government;
        self.government.push(government.name().to_owned());
        let units = game.units_owned_by(SONATA).count();
        let taxmen: i32 = game
            .cities_owned_by(SONATA)
            .map(|city| city.specialists[1])
            .sum();
        if government == Government::ANARCHY {
            self.units_at_anarchy.get_or_insert(units);
            self.fewest_in_anarchy = Some(self.fewest_in_anarchy.map_or(units, |n| n.min(units)));
            if taxmen > 0 {
                self.taxman_turns += 1;
            }
        } else if self.units_at_anarchy.is_some() {
            self.taxmen_after = taxmen;
        }
        json!({
            "government": government.name(),
            "treasury": game.players()[SONATA].gold,
            "units": units,
            "taxmen": taxmen,
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        let revolted = self
            .revolutions
            .first()
            .is_some_and(|(turn, _, to)| *turn <= self.revolt_by && to == "Monarchy");
        let adopted = self.government.last().is_some_and(|g| g == "Monarchy");
        let kept = matches!(
            (self.units_at_anarchy, self.fewest_in_anarchy),
            (Some(start), Some(fewest)) if fewest >= start
        );
        vec![
            Check {
                name: self.names[0],
                passed: revolted && adopted,
                detail: format!(
                    "revolutions {:?} (by turn {}); government at the end {:?}",
                    self.revolutions,
                    self.revolt_by,
                    self.government.last()
                ),
            },
            Check {
                name: self.names[1],
                passed: self.forced == 0
                    && kept
                    && (self.taxman_turns > 0 || !self.taxmen_required)
                    && self.taxmen_after == 0,
                detail: format!(
                    "forced upkeep losses {}, units as the anarchy began {:?}, fewest in it {:?}, \
                     anarchy turns with taxmen {}, taxmen after it {}",
                    self.forced,
                    self.units_at_anarchy,
                    self.fewest_in_anarchy,
                    self.taxman_turns,
                    self.taxmen_after
                ),
            },
        ]
    }
}
