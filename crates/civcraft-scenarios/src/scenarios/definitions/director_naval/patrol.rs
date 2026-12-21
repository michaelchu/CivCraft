//! A scout must return information, and a local interception must actually
//! harm the threatening ship. A task assignment alone satisfies neither.

use super::{
    Chart, Check, GeneratedMap, HUMAN, PORT, ROME, SHORE, ScenarioRun, Simulation, UnitKind,
    WorldBuilder, at, islands,
};
use crate::sim::{Pact, UnitId};
use serde_json::{Value, json};

pub(super) fn explore(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = islands(map, Chart::Uncharted);
    let mut world = WorldBuilder::new(&mut game);
    let ship = world.unit(ROME, UnitKind::Galley, PORT);
    world.finish();
    // Count discoveries beyond the reach of the two towns and their troops.
    let unknown = (4..=SHORE)
        .flat_map(|dx| (-4..=4).map(move |dy| at(dx, dy)))
        .filter(|&(x, y)| !game.tile(x, y).known_by[ROME])
        .collect();
    (
        game,
        Box::new(Scout {
            ship,
            unknown,
            safe: true,
            discovered: 0,
            sailed: false,
        }),
    )
}

struct Scout {
    ship: UnitId,
    unknown: Vec<(i32, i32)>,
    safe: bool,
    discovered: usize,
    sailed: bool,
}

impl ScenarioRun for Scout {
    fn observe_turn(&mut self, game: &Simulation, _turn: u32) -> Value {
        let position = game.unit_by_id(self.ship).map(|ship| (ship.x, ship.y));
        if let Some((x, y)) = position {
            let terrain = game.tile(x, y).terrain;
            self.sailed |= terrain == super::Terrain::Coast;
            self.safe &= !terrain.is_water() || terrain == super::Terrain::Coast;
        } else {
            self.safe = false;
        }
        self.discovered = self
            .unknown
            .iter()
            .filter(|&&(x, y)| game.tile(x, y).known_by[ROME])
            .count();
        json!({"ship": self.ship, "position": position, "newly_charted": self.discovered})
    }
    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        vec![Check {
            name: "director_isolated_rome_charts_new_water_safely",
            passed: self.sailed && self.safe && self.discovered * 2 >= self.unknown.len(),
            detail: format!(
                "sailed {}, safe {}, charted {} of {} unknown channel tiles",
                self.sailed,
                self.safe,
                self.discovered,
                self.unknown.len()
            ),
        }]
    }
}

pub(super) fn intercept(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = islands(map, Chart::Fertile);
    let mut world = WorldBuilder::new(&mut game);
    world.diplomacy(HUMAN, ROME, Pact::War, 1, [20, 20]);
    let frigate = world.unit(ROME, UnitKind::Frigate, PORT);
    world.unit_experience_rank(frigate, 3);
    let galley = world.unit(HUMAN, UnitKind::Galley, at(1, 0));
    world.finish();
    let hp = game.unit_by_id(galley).unwrap().hp;
    (
        game,
        Box::new(Interception {
            frigate,
            galley,
            hp,
            damage: 0,
            survived: false,
        }),
    )
}

struct Interception {
    frigate: UnitId,
    galley: UnitId,
    hp: i32,
    damage: i32,
    survived: bool,
}

impl ScenarioRun for Interception {
    fn observe_turn(&mut self, game: &Simulation, _turn: u32) -> Value {
        self.survived = game.unit_by_id(self.frigate).is_some();
        self.damage = self.hp - game.unit_by_id(self.galley).map_or(0, |u| u.hp);
        json!({"frigate": self.frigate, "galley": self.galley, "damage": self.damage})
    }
    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        vec![Check {
            name: "director_frigate_intercepts_hostile_galley",
            passed: self.survived && self.damage > 0,
            detail: format!(
                "frigate survived {}, galley lost {} of {} HP",
                self.survived, self.damage, self.hp
            ),
        }]
    }
}
