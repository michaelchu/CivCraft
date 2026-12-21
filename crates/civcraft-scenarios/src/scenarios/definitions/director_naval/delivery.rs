//! There is already a friendly foothold. The army planning an attack there
//! must account for the water between its front and the home workshops.

use super::{
    Chart, Check, GeneratedMap, HUMAN, PORT, ROME, SHORE, ScenarioRun, Simulation, Terrain,
    TerrainBase, TilePreset, TileSurface, UnitKind, WorldBuilder, at, capture_known_tiles, islands,
};
use crate::{
    rules::Building,
    sim::{CityId, Pact, Production, UnitId, drive::Drive, lifecycle::CityRemoval},
};
use serde_json::{Value, json};

pub(super) fn reinforce(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    front(map, Channel::Open)
}

pub(super) fn isolated(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    front(map, Channel::Blocked)
}

pub(super) fn recall(map: GeneratedMap) -> (Simulation, Box<dyn ScenarioRun>) {
    front(map, Channel::LostPort)
}

#[derive(PartialEq, Eq)]
enum Channel {
    Open,
    Blocked,
    LostPort,
}

fn front(map: GeneratedMap, channel: Channel) -> (Simulation, Box<dyn ScenarioRun>) {
    let mut game = islands(map, Chart::Rival);
    let workshops: Vec<_> = game
        .cities()
        .iter()
        .filter(|c| c.owner == ROME)
        .map(|c| c.id)
        .collect();
    let mut world = WorldBuilder::new(&mut game);
    if channel == Channel::Blocked {
        for dx in 2..SHORE - 1 {
            for dy in -5..=5 {
                world.tile(
                    at(dx, dy),
                    TilePreset::new(Terrain::Ocean, TerrainBase::Sea),
                );
            }
        }
    }
    for dx in SHORE + 3..=SHORE + 6 {
        for dy in -2..=2 {
            world.grassland(at(dx, dy));
            world.mark_known(ROME, at(dx, dy));
        }
    }
    let port = at(SHORE, 0);
    // Give the outpost enough shields to be a viable workshop when it
    // must equip the army alone. Otherwise it needs outside help.
    let size = if channel == Channel::Blocked {
        for dx in SHORE..=SHORE + 2 {
            for dy in -1..=1 {
                world.tile_surface(
                    at(dx, dy),
                    TileSurface {
                        terrain: Some(Terrain::Plains),
                        irrigation: Some(true),
                        road: Some(true),
                        river: Some(true),
                        ..Default::default()
                    },
                );
            }
        }
        5
    } else {
        2
    };
    let foothold = world.city(ROME, port, size);
    world.city_workers(foothold, size as usize);
    if channel == Channel::Blocked {
        // All four cities choose a fresh order on the same turn.
        world.production_stock(foothold, Production::Building(Building::COINAGE), 0);
    }
    for _ in 0..2 {
        world.unit(ROME, UnitKind::Spearman, port);
    }
    let enemy = at(SHORE + 4, 0);
    let target = world.city(HUMAN, enemy, 4);
    world.city_workers(target, 4);
    world.production_stock(target, Production::Building(Building::COINAGE), 0);
    world.unit(HUMAN, UnitKind::Spearman, enemy);
    world.diplomacy(HUMAN, ROME, Pact::War, 1, [20, 20]);
    for &city in &workshops {
        world.production_stock(city, Production::Building(Building::COINAGE), 0);
    }
    let mut reserves = Vec::new();
    if channel != Channel::Blocked {
        world.unit(ROME, UnitKind::Galley, PORT);
        for _ in 0..5 {
            let soldier = world.unit(ROME, UnitKind::Swordsman, PORT);
            world.unit_experience_rank(soldier, 2);
            reserves.push(soldier);
        }
    }
    world.reconcile_workers();
    world.finish();
    capture_known_tiles(&mut game, ROME);
    (
        game,
        Box::new(Front {
            channel,
            recalled: Vec::new(),
            returned: Vec::new(),
            foothold,
            workshops,
            reserves,
            crossed: Vec::new(),
            delivered: Vec::new(),
            exposed: None,
            orders: Vec::new(),
            local: None,
        }),
    )
}

struct Front {
    channel: Channel,
    recalled: Vec<UnitId>,
    returned: Vec<UnitId>,
    foothold: CityId,
    workshops: Vec<CityId>,
    reserves: Vec<UnitId>,
    crossed: Vec<UnitId>,
    delivered: Vec<(UnitId, u32)>,
    exposed: Option<u32>,
    orders: Vec<(CityId, u32)>,
    local: Option<u32>,
}

impl ScenarioRun for Front {
    fn before_turn(&mut self, game: &mut Simulation, _completed: u32) {
        if self.channel == Channel::LostPort && self.recalled.is_empty() && !self.crossed.is_empty()
        {
            self.recalled.clone_from(&self.crossed);
            game.remove_city_because(self.foothold, CityRemoval::Disaster, None);
        }
    }

    fn observe_turn(&mut self, game: &Simulation, turn: u32) -> Value {
        let troops = || {
            game.units()
                .iter()
                .filter(|u| u.owner == ROME && u.kind.is_military() && !u.kind.is_naval())
        };
        if !troops().any(|u| (u.x, u.y) == PORT && u.transport.is_none()) {
            self.exposed.get_or_insert(turn);
        }
        for unit in troops().filter(|u| self.reserves.contains(&u.id)) {
            if unit.transport.is_some()
                && game.tile(unit.x, unit.y).terrain.is_water()
                && !self.crossed.contains(&unit.id)
            {
                self.crossed.push(unit.id);
            }
            if self.recalled.contains(&unit.id)
                && !self.returned.contains(&unit.id)
                && unit.transport.is_none()
                && game
                    .city_at(unit.x, unit.y)
                    .is_some_and(|c| self.workshops.contains(&c.id) && c.owner == ROME)
            {
                self.returned.push(unit.id);
            }
            if self.crossed.contains(&unit.id)
                && !self.delivered.iter().any(|&(id, _)| id == unit.id)
                && unit.transport.is_none()
                && (unit.x, unit.y) == at(SHORE, 0)
                && game
                    .city_by_id(self.foothold)
                    .is_some_and(|c| c.owner == ROME)
            {
                self.delivered.push((unit.id, turn));
            }
        }
        for city in game.cities().iter().filter(|c| c.owner == ROME) {
            if let Production::Unit(kind) = city.production
                && kind.is_military()
                && !kind.is_naval()
                && kind.stats().attack > kind.stats().defense
            {
                if self.workshops.contains(&city.id) {
                    self.orders.push((city.id, turn));
                } else if city.id == self.foothold {
                    self.local.get_or_insert(turn);
                }
            }
        }
        let orders: Vec<_> = game
            .cities()
            .iter()
            .filter(|c| c.owner == ROME)
            .map(|c| (c.id, c.production.name()))
            .collect();
        json!({
            "turn": turn, "production": orders,
            "recalled": self.recalled, "returned": self.returned,
            "crossed": self.crossed, "delivered": self.delivered, "exposed": self.exposed,
        })
    }

    fn finish(self: Box<Self>, _completed: u32) -> Vec<Check> {
        if self.channel == Channel::LostPort {
            vec![Check {
                name: "director_recalls_ferry_after_losing_foothold",
                passed: !self.recalled.is_empty()
                    && self.returned.len() == self.recalled.len()
                    && self.exposed.is_none(),
                detail: format!(
                    "embarked {:?}, returned {:?}, exposed {:?}",
                    self.recalled, self.returned, self.exposed
                ),
            }]
        } else if self.channel == Channel::Blocked {
            vec![Check {
                name: "director_recruits_only_on_reachable_island",
                passed: self.orders.is_empty() && self.local.is_some(),
                detail: format!(
                    "first local attacker {:?}, unreachable orders {:?}",
                    self.local, self.orders
                ),
            }]
        } else {
            vec![Check {
                name: "director_ferries_existing_reserve_to_friendly_front",
                passed: self.delivered.len() >= 2 && self.exposed.is_none(),
                detail: format!(
                    "reserves {:?}, crossed {:?}, delivered {:?}, port exposed {:?}",
                    self.reserves, self.crossed, self.delivered, self.exposed
                ),
            }]
        }
    }
}
