//! Peacetime investment in lift and a wartime follow-up across the same
//! channel. No reinforcements are handed to the agent after the capture.

use super::{
    Chart, Check, GeneratedMap, HUMAN, PORT, ROME, SHORE, ScenarioRun, Simulation, UnitKind,
    WorldBuilder, at, capture_known_tiles, islands,
};
use crate::{
    rules::Building,
    sim::{CityId, Pact, Production, UnitId},
};
use serde_json::{Value, json};

pub(super) fn rival(map: GeneratedMap, pact: Pact) -> (Simulation, CityId) {
    let mut game = islands(map, Chart::Rival);
    let mut world = WorldBuilder::new(&mut game);
    let shore = at(SHORE, 0);
    let size = if pact == Pact::Peace { 6 } else { 4 };
    let target = world.city(HUMAN, shore, size);
    world.city_workers(target, size as usize);
    world.production_stock(target, Production::Building(Building::COINAGE), 0);
    world.unit(HUMAN, UnitKind::Warrior, shore);
    world.diplomacy(HUMAN, ROME, pact, 1, [20, 20]);
    for _ in 0..6 {
        let sword = world.unit(ROME, UnitKind::Swordsman, PORT);
        world.unit_experience_rank(sword, 2);
    }
    if pact == Pact::War {
        world.unit(ROME, UnitKind::Frigate, PORT);
        for _ in 0..2 {
            world.unit(ROME, UnitKind::Galley, PORT);
        }
    }
    world.reconcile_workers();
    world.finish();
    capture_known_tiles(&mut game, ROME);
    (game, target)
}

pub(super) fn prepare(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (game, _) = rival(map, Pact::Peace);
    (game, Box::<Preparation>::default())
}

#[derive(Default)]
struct Preparation {
    built: Option<(UnitId, u32)>,
    war: Option<u32>,
}

impl ScenarioRun for Preparation {
    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        if game.at_war(ROME, HUMAN) {
            self.war.get_or_insert(turn);
        }
        if self.war.is_none()
            && let Some(ship) = game
                .units()
                .iter()
                .find(|u| u.owner == ROME && u.kind.is_naval() && u.kind.transport_capacity() > 0)
        {
            self.built.get_or_insert((ship.id, turn));
        }
        json!({"turn": turn, "first_transport": self.built, "war": self.war,
            "production": game.cities().iter().filter(|c| c.owner == ROME).map(|c| c.production.name()).collect::<Vec<_>>()})
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        vec![Check {
            name: "director_completes_transport_before_overseas_war",
            passed: self.built.is_some(),
            detail: format!(
                "first transport and turn {:?}, first war {:?}",
                self.built, self.war
            ),
        }]
    }
}

pub(super) fn reinforce(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (game, target) = rival(map, Pact::War);
    (
        game,
        Box::new(Resupply {
            target,
            captured: None,
            held: false,
            reserves: Vec::new(),
            crossed: Vec::new(),
            delivered: None,
            exposed: None,
        }),
    )
}

struct Resupply {
    target: CityId,
    captured: Option<u32>,
    held: bool,
    reserves: Vec<UnitId>,
    crossed: Vec<UnitId>,
    delivered: Option<(UnitId, u32)>,
    exposed: Option<u32>,
}

impl ScenarioRun for Resupply {
    fn before_turn(&mut self, game: &mut Simulation, completed: u32) {
        if self.captured != Some(completed) {
            return;
        }
        // Two counterattackers appear beside the port. Leave the landing
        // party intact and test the reaction to the real defence available.
        let flank = [
            at(SHORE + 1, 0),
            at(SHORE + 1, -1),
            at(SHORE + 1, 1),
            at(SHORE, -1),
            at(SHORE, 1),
        ]
        .into_iter()
        .find(|tile| !game.units().iter().any(|u| (u.x, u.y) == *tile))
        .expect("one spare tile beside the captured port");
        let mut world = WorldBuilder::new(game);
        for _ in 0..2 {
            world.unit(HUMAN, UnitKind::Swordsman, flank);
        }
        world.finish();
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let troops = || {
            game.units()
                .iter()
                .filter(|u| u.owner == ROME && u.kind.is_military() && !u.kind.is_naval())
        };
        let in_port = || troops().filter(|u| (u.x, u.y) == PORT && u.transport.is_none());
        if in_port().next().is_none() {
            self.exposed.get_or_insert(turn);
        }
        self.held = game
            .city_by_id(self.target)
            .is_some_and(|c| c.owner == ROME);
        if self.held && self.captured.is_none() {
            self.captured = Some(turn);
            self.reserves = in_port().map(|u| u.id).collect();
        }
        for unit in troops().filter(|u| self.reserves.contains(&u.id)) {
            if unit.transport.is_some()
                && game.tile(unit.x, unit.y).terrain.is_water()
                && !self.crossed.contains(&unit.id)
            {
                self.crossed.push(unit.id);
            }
            if self.held
                && self.crossed.contains(&unit.id)
                && unit.transport.is_none()
                && (unit.x, unit.y) == at(SHORE, 0)
            {
                self.delivered.get_or_insert((unit.id, turn));
            }
        }
        json!({
            "turn": turn, "target": self.target, "held": self.held,
            "waiting_at_capture": self.reserves, "crossed": self.crossed, "delivered": self.delivered,
            "troops": troops().map(|u|(u.id,u.x,u.y,u.transport)).collect::<Vec<_>>(),
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        vec![
            Check {
                name: "director_captures_and_holds_overseas_port",
                passed: self.captured.is_some() && self.held,
                detail: format!("capture {:?}, held {}", self.captured, self.held),
            },
            Check {
                name: "director_sends_home_reserves_to_captured_port",
                passed: self.delivered.is_some() && self.exposed.is_none(),
                detail: format!(
                    "waiting at capture {:?}, crossed {:?}, arrived {:?}, home port exposed {:?}",
                    self.reserves, self.crossed, self.delivered, self.exposed
                ),
            },
        ]
    }
}
