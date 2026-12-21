//! A second trip to a contested beach. The opponent reinforces the port
//! only after Rome's first landing. The replacement troops and ship must
//! come from Rome's existing reserve, with the first fleet still offshore.

use super::{
    Check, GeneratedMap, HUMAN, PORT, ROME, SHORE, ScenarioRun, Simulation, UnitKind, WorldBuilder,
    at, expedition,
};
use crate::sim::{CityId, Pact, UnitId};
use serde_json::{Value, json};

pub(super) fn reinforce(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    let (mut game, target) = expedition::rival(map, Pact::War);
    let mut world = WorldBuilder::new(&mut game);
    world.unit(ROME, UnitKind::Galley, PORT);
    world.finish();
    (
        game,
        Box::new(Siege {
            target,
            landed: None,
            first: Vec::new(),
            home: Vec::new(),
            offshore: Vec::new(),
            spare: Vec::new(),
            withdrew: None,
            crossed: Vec::new(),
            captured: None,
            delivered: None,
            exposed: None,
        }),
    )
}

struct Siege {
    target: CityId,
    landed: Option<u32>,
    first: Vec<UnitId>,
    home: Vec<UnitId>,
    offshore: Vec<UnitId>,
    spare: Vec<UnitId>,
    withdrew: Option<u32>,
    crossed: Vec<(UnitId, UnitId)>,
    captured: Option<u32>,
    delivered: Option<(UnitId, u32)>,
    exposed: Option<u32>,
}

impl ScenarioRun for Siege {
    fn before_turn(&mut self, game: &mut Simulation, completed: u32) {
        if self.landed != Some(completed) || self.captured.is_some() {
            return;
        }
        let mut world = WorldBuilder::new(game);
        // Reinforce with veterans who can hold out against the first
        // party. Weaker defenders fall before a Galley can cross.
        for _ in 0..2 {
            let guard = world.unit(HUMAN, UnitKind::Spearman, at(SHORE, 0));
            world.unit_experience_rank(guard, 2);
        }
        world.finish();
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let (x, y) = at(SHORE, 0);
        if game
            .city_by_id(self.target)
            .is_none_or(|c| c.owner != HUMAN)
        {
            self.captured.get_or_insert(turn);
        }
        let troops = || {
            game.units()
                .iter()
                .filter(|u| u.owner == ROME && u.kind.is_military() && !u.kind.is_naval())
        };
        let beach: Vec<_> = troops()
            .filter(|u| u.transport.is_none() && game.map_distance(x, y, u.x, u.y) == 1)
            .map(|u| u.id)
            .collect();
        let ships: Vec<_> = game
            .units()
            .iter()
            .filter(|u| {
                u.owner == ROME
                    && u.kind == UnitKind::Galley
                    && game.map_distance(x, y, u.x, u.y) <= 2
            })
            .map(|u| u.id)
            .collect();
        let home: Vec<_> = troops()
            .filter(|u| u.transport.is_none() && (u.x, u.y) == PORT)
            .map(|u| u.id)
            .collect();
        if home.is_empty() {
            self.exposed.get_or_insert(turn);
        }
        if self.landed.is_none() && !beach.is_empty() && self.captured.is_none() {
            self.landed = Some(turn);
            self.first.clone_from(&beach);
            self.home.clone_from(&home);
            self.offshore.clone_from(&ships);
            self.spare = game
                .units()
                .iter()
                .filter(|u| u.owner == ROME && u.kind == UnitKind::Galley && (u.x, u.y) == PORT)
                .map(|u| u.id)
                .collect();
        }
        if self.landed.is_some()
            && self.captured.is_none()
            && self.delivered.is_none()
            && game.at_war(ROME, HUMAN)
        {
            if !self.offshore.iter().all(|id| ships.contains(id)) {
                self.withdrew.get_or_insert(turn);
            }
            for u in troops().filter(|u| self.home.contains(&u.id)) {
                if let Some(carrier) = u.transport
                    && game.tile(u.x, u.y).terrain.is_water()
                    && self.spare.contains(&carrier)
                    && !self.crossed.contains(&(u.id, carrier))
                {
                    self.crossed.push((u.id, carrier));
                }
                if beach.contains(&u.id)
                    && self.crossed.iter().any(|&(id, _)| id == u.id)
                    && self.first.iter().any(|id| beach.contains(id))
                    && !self.offshore.is_empty()
                {
                    self.delivered.get_or_insert((u.id, turn));
                }
            }
        }
        json!({"turn":turn, "target":self.target, "captured":self.captured, "beach":beach,
            "ships":ships, "home":home, "crossed":self.crossed, "delivered":self.delivered})
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        vec![Check {
            name: "director_reinforces_active_siege_before_capture",
            passed: self.delivered.is_some() && self.exposed.is_none() && self.withdrew.is_none(),
            detail: format!(
                "landing {:?}, offshore {:?}, reserve crossings {:?}, delivered {:?}, capture {:?}, home exposed {:?}, fleet withdrew {:?}",
                self.landed,
                self.offshore,
                self.crossed,
                self.delivered,
                self.captured,
                self.exposed,
                self.withdrew,
            ),
        }]
    }
}
