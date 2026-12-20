//! Wars a computer nation plans in secret: its units march on a city while
//! both are at peace, and the first attack declares the war.

use super::super::{Control, RuntimeWorld, ScenarioKind};
use super::{Check, Scenario, ScenarioRun};
use crate::sim::CityId;
use crate::sim::UnitId;
use crate::{
    rules::{Building, Tech},
    sim::{
        HUMAN, Pact, Production, Simulation, UnitKind,
        fixtures::{CivPreset, TileSurface, WorldBuilder},
    },
    world::{GeneratedMap, Resource, Terrain, topology::offset_native_by_map},
};
use serde_json::{Value, json};

const ATTACKER: usize = 1;

const fn scenario(
    name: &'static str,
    setup: fn(GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>),
) -> Scenario {
    Scenario::new(
        name,
        1,
        ScenarioKind::Runtime {
            control: Control::Human,
            world: RuntimeWorld::Custom,
            setup,
        },
    )
}

pub(super) const BORDER_OFFENSIVE: Scenario =
    scenario("border-offensive", |map| setup_land(map, 8)).turns(50);
pub(super) const DISTANT_OFFENSIVE: Scenario =
    scenario("distant-offensive", |map| setup_land(map, 14)).turns(60);
pub(super) const OVERSEAS_OFFENSIVE: Scenario =
    scenario("overseas-offensive", setup_overseas).turns(75);

/// The person's city stands `distance` tiles east of the attacker's.
fn setup_land(map: GeneratedMap, distance: i32) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "inca",
                technologies: None,
            },
            CivPreset {
                id: "france",
                technologies: Some(&[Tech::WARRIOR_CODE, Tech::BRONZE_WORKING, Tech::IRON_WORKING]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(40, -2000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::GrasslandShield),
        road: Some(true),
        ..Default::default()
    });
    let home = (8, 24);
    let front = offset_native_by_map(home.0, home.1, distance, 0);
    world.tile_surface(
        home,
        TileSurface {
            terrain: Some(Terrain::Hills),
            resource: Some(Some(Resource::Iron)),
            ..Default::default()
        },
    );
    let offensive = Offensive::found(&mut world, home, front, 4);
    for _ in 0..4 {
        world.unit(ATTACKER, UnitKind::Swordsman, home);
    }
    for dx in 0..=distance {
        for dy in -3..=3 {
            world.mark_known(ATTACKER, offset_native_by_map(home.0, home.1, dx, dy));
        }
    }
    world.war_plan(ATTACKER, HUMAN);
    world.finish();
    (game, Box::new(offensive))
}

fn setup_overseas(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = WorldBuilder::ocean_campaign(
        map,
        &[
            CivPreset {
                id: "inca",
                technologies: None,
            },
            CivPreset {
                id: "france",
                technologies: Some(&[
                    Tech::WARRIOR_CODE,
                    Tech::BRONZE_WORKING,
                    Tech::IRON_WORKING,
                    Tech::MAP_MAKING,
                ]),
            },
        ],
    );
    let mut world = WorldBuilder::new(&mut game);
    world.start_at(40, -2000);
    world.map_surface(TileSurface {
        terrain: Some(Terrain::Coast),
        ..Default::default()
    });
    let home = (10, 24);
    let target_pos = offset_native_by_map(home.0, home.1, 8, 0);
    // Home island: 5 productive land tiles with Iron, leaving east/south coastal access.
    let home_island = [
        home,
        offset_native_by_map(home.0, home.1, -1, 0),
        offset_native_by_map(home.0, home.1, -1, -1),
        offset_native_by_map(home.0, home.1, 0, -1),
        offset_native_by_map(home.0, home.1, -2, 0),
    ];
    for tile in home_island {
        world.tile_surface(
            tile,
            TileSurface {
                terrain: Some(Terrain::GrasslandShield),
                road: Some(true),
                ..Default::default()
            },
        );
    }
    world.tile_surface(
        home,
        TileSurface {
            terrain: Some(Terrain::Hills),
            resource: Some(Some(Resource::Iron)),
            road: Some(true),
            ..Default::default()
        },
    );
    // Target island: 3 land tiles separated by sea from home island.
    let target_island = [
        target_pos,
        offset_native_by_map(target_pos.0, target_pos.1, 1, 0),
        offset_native_by_map(target_pos.0, target_pos.1, 0, 1),
    ];
    for tile in target_island {
        world.tile_surface(
            tile,
            TileSurface {
                terrain: Some(Terrain::Grassland),
                ..Default::default()
            },
        );
    }

    let mut offensive = Offensive::found(&mut world, home, target_pos, 5);
    offensive.overseas = true;
    for dx in -3..=11 {
        for dy in -4..=4 {
            world.mark_known(ATTACKER, offset_native_by_map(home.0, home.1, dx, dy));
        }
    }
    world.war_plan(ATTACKER, HUMAN);
    world.finish();
    (game, Box::new(offensive))
}

struct Offensive {
    home: (i32, i32),
    target: CityId,
    defender: UnitId,
    overseas: bool,
    built_transport: bool,
    /// The plan stood while the two were at peace, and its soldiers marched.
    marched_in_peace: bool,
    always_guarded: bool,
    first_war: Option<u32>,
    /// The war began with an army at the city.
    opened_at_the_city: bool,
    captured: Option<u32>,
}

impl Offensive {
    fn found(world: &mut WorldBuilder<'_>, home: (i32, i32), front: (i32, i32), size: i32) -> Self {
        let home_city = world.city(ATTACKER, home, size);
        let target = world.city(HUMAN, front, 2);
        world.city_workers(home_city, size as usize);
        world.city_workers(target, 2);
        world.production_stock(target, Production::Building(Building::COINAGE), 0);
        world.unit(ATTACKER, UnitKind::Spearman, home);
        let defender = world.unit(HUMAN, UnitKind::Spearman, front);
        world.treasury(ATTACKER, 120);
        world.diplomacy(ATTACKER, HUMAN, Pact::Peace, 1, [20, 20]);
        Self {
            home,
            target,
            defender,
            overseas: false,
            built_transport: false,
            marched_in_peace: false,
            always_guarded: true,
            first_war: None,
            opened_at_the_city: false,
            captured: None,
        }
    }
}

impl ScenarioRun for Offensive {
    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let at_war = game.at_war(ATTACKER, HUMAN);
        let city = game.city_by_id(self.target);
        let owner = city.map(|city| city.owner);
        let mine = || game.units().iter().filter(|unit| unit.owner == ATTACKER);
        let near = city.map_or(0, |city| {
            mine()
                .filter(|unit| unit.kind.can_occupy_city())
                .filter(|unit| game.map_distance(unit.x, unit.y, city.x, city.y) <= 2)
                .count()
        });
        let garrison = mine().any(|unit| {
            unit.kind.is_military()
                && !unit.kind.is_naval()
                && unit.kind.stats().defense > 0
                && (unit.x, unit.y) == self.home
        });
        self.built_transport |= mine().any(|unit| unit.kind.transport_capacity() > 0);
        self.always_guarded &= garrison;
        if at_war {
            if self.first_war.is_none() {
                self.first_war = Some(turn);
                self.opened_at_the_city = near > 0
                    || game
                        .unit_by_id(self.defender)
                        .is_none_or(|unit| unit.hp < 3);
            }
        } else if self.first_war.is_none() {
            self.marched_in_peace |= mine().any(|unit| {
                unit.kind.can_occupy_city()
                    && game.map_distance(unit.x, unit.y, self.home.0, self.home.1) > 2
            });
        }
        if owner == Some(ATTACKER) || city.is_none() {
            self.captured.get_or_insert(turn);
        }
        json!({
            "at_war": at_war,
            "attackers_at_the_city": near,
            "garrison": garrison,
            "target_owner": owner,
        })
    }

    fn finish(self: Box<Self>, _: u32) -> Vec<Check> {
        vec![
            Check {
                name: "planned_war_opened_by_the_first_attack",
                passed: self.first_war.is_some()
                    && self.opened_at_the_city
                    && (self.overseas || self.marched_in_peace),
                detail: format!(
                    "War on {:?}; marched in peace: {}; an army at the city: {}",
                    self.first_war, self.marched_in_peace, self.opened_at_the_city
                ),
            },
            Check {
                name: "planned_war_crossed_the_sea",
                passed: !self.overseas || self.built_transport,
                detail: format!("Built a transport: {}", self.built_transport),
            },
            Check {
                name: "planned_war_kept_a_home_garrison",
                passed: self.always_guarded,
                detail: "A unit that can defend stood at home on every turn".into(),
            },
            Check {
                name: "planned_war_took_the_city",
                passed: self.captured.is_some(),
                detail: format!("Taken on {:?}", self.captured),
            },
        ]
    }
}
