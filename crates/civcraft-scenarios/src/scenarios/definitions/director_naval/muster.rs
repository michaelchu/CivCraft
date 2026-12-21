//! A deep-water transport must reach its shallow escort independently.
//! Once assembled, both ships can use the ordinary coastal invasion route.

use super::{
    Check, GeneratedMap, HUMAN, PORT, ROME as PORTUGAL, SHORE, ScenarioRun, Simulation, Tech,
    Terrain, UnitKind, WorldBuilder, at, capture_known_tiles, expedition,
};
use crate::sim::{Pact, UnitId};
use serde_json::{Value, json};

pub(super) fn assemble(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    // Start without the usual two Galleys and Frigate. Declare war as
    // part of setup, before the Director makes its first decision.
    let (mut game, _) = expedition::rival(map, Pact::Peace);
    let mut world = WorldBuilder::new(&mut game);
    world.civilization_identity(PORTUGAL, "portugal");
    world.add_technology(PORTUGAL, Tech::ASTRONOMY);
    world.diplomacy(HUMAN, PORTUGAL, Pact::War, 1, [20, 20]);

    // Close the ends of the Ocean strip around a small coastal basin.
    // There is no shallow detour, even around a wrapped map. The strip
    // is entirely behind the port relative to the eastbound voyage.
    for dx in -4..=0 {
        for dy in -8..=-3 {
            let tile = at(dx, dy);
            let terrain = if dx == -2 && (-7..=-6).contains(&dy) {
                Terrain::Coast
            } else {
                Terrain::Ocean
            };
            world.terrain(tile, terrain);
            world.mark_known(PORTUGAL, tile);
        }
    }
    let carrier = world.unit(PORTUGAL, UnitKind::Carrack, at(-2, -6));
    let escort = world.unit(PORTUGAL, UnitKind::Curragh, PORT);
    // The visible hostile ship calls for an escort without threatening
    // the outbound channel. A scout already has eyes on the objective.
    world.unit(HUMAN, UnitKind::Curragh, at(-2, -7));
    world.unit(PORTUGAL, UnitKind::Scout, at(SHORE + 1, 0));
    world.finish();
    capture_known_tiles(&mut game, PORTUGAL);
    (
        game,
        Box::new(Muster {
            carrier,
            escort,
            met: None,
            sailed: None,
            aboard: Vec::new(),
            landed: None,
            invalid: None,
        }),
    )
}

struct Muster {
    carrier: UnitId,
    escort: UnitId,
    met: Option<u32>,
    sailed: Option<u32>,
    aboard: Vec<UnitId>,
    landed: Option<(UnitId, u32)>,
    invalid: Option<u32>,
}

impl ScenarioRun for Muster {
    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let position = |id| game.unit_by_id(id).map(|u| (u.x, u.y));
        let carrier = position(self.carrier);
        let escort = position(self.escort);
        let together = carrier.is_some() && carrier == escort;
        if self.landed.is_none() {
            if !game.has_tech(PORTUGAL, Tech::ASTRONOMY)
                || game.has_tech(PORTUGAL, Tech::NAVIGATION)
                || game.has_tech(PORTUGAL, Tech::MAGNETISM)
                || escort.is_none_or(|(x, y)| game.tile(x, y).terrain == Terrain::Ocean)
                || (self.sailed.is_some() && !together)
            {
                self.invalid.get_or_insert(turn);
            }
            if together && carrier == Some(PORT) {
                self.met.get_or_insert(turn);
            }
            if self.met.is_some()
                && self.sailed.is_none()
                && together
                && carrier.is_some_and(|(x, y)| game.tile(x, y).terrain == Terrain::Coast)
            {
                self.aboard = game
                    .units()
                    .iter()
                    .filter(|u| {
                        u.owner == PORTUGAL
                            && u.kind == UnitKind::Swordsman
                            && u.transport == Some(self.carrier)
                    })
                    .map(|u| u.id)
                    .collect();
                if !self.aboard.is_empty() {
                    self.sailed = Some(turn);
                }
            }
            let (x, y) = at(SHORE, 0);
            self.landed = self.aboard.iter().find_map(|&id| {
                let u = game.unit_by_id(id)?;
                (u.transport.is_none()
                    && !game.tile(u.x, u.y).terrain.is_water()
                    && game.map_distance(x, y, u.x, u.y) == 1)
                    .then_some((id, turn))
            });
        }
        json!({"turn": turn, "carrack": carrier, "curragh": escort,
            "met": self.met, "sailed": self.sailed, "embarked": self.aboard,
            "landed": self.landed, "invalid": self.invalid})
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        vec![Check {
            name: "director_musters_independently_then_lands_with_shallow_escort",
            passed: self.landed.is_some() && self.invalid.is_none(),
            detail: format!(
                "met in port {:?}, sailed together {:?}, landed {:?}, changed safety or lost escort {:?}",
                self.met, self.sailed, self.landed, self.invalid
            ),
        }]
    }
}
