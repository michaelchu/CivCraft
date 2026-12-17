//! The ships of barbarians: an empty one wanders, a loaded one makes for the
//! nearest beach beside an enemy city.

use super::Simulation;
use crate::sim::movement::MoveFragments;
use crate::sim::normal_paths::GotoTask;
use crate::sim::{EIGHT_WAY_DIRS, MoveResult, Unit, UnitId};

impl Simulation {
    pub(super) fn run_barbarian_ship(&mut self, boat: &Unit) {
        let cargo: Vec<UnitId> = self
            .cargo_units_ordered(boat.id)
            .map(|unit| unit.id)
            .collect();
        if cargo.is_empty() {
            self.wander_unit(boat.id);
            return;
        }
        let city_beside = (0..EIGHT_WAY_DIRS.len()).find(|&direction| {
            self.map_wrap
                .eight_way_neighbor(boat.x, boat.y, direction)
                .and_then(|(x, y)| self.city_at(x, y))
                .is_some_and(|city| self.at_war(city.owner, boat.owner))
        });
        if let Some(direction) = city_beside {
            for &id in &cargo {
                if self
                    .unit_by_id(id)
                    .is_some_and(|unit| unit.kind.has_marine_attack())
                    && self.try_move_unit(id, direction) != MoveResult::Blocked
                {
                    return;
                }
            }
        }
        let Some(((x, y), beach)) = self.barbarian_landing(boat) else {
            self.wander_unit(boat.id);
            return;
        };
        if (boat.x, boat.y) != (x, y) {
            self.set_goto_order(boat.id, beach);
            if let Some((path, _)) = self.ai_goto_path(boat, (x, y), GotoTask::None) {
                self.follow_source_ai_path(boat.id, path);
            }
        }
        if self
            .unit_by_id(boat.id)
            .is_some_and(|boat| (boat.x, boat.y) == (x, y))
            && let Some(direction) = self.step_towards((x, y), beach)
        {
            for id in cargo {
                self.try_move_unit(id, direction);
            }
        }
    }

    /// The water tile to land from and the beach, the fewest turns away.
    fn barbarian_landing(&self, boat: &Unit) -> Option<((i32, i32), (i32, i32))> {
        let landings: Vec<((i32, i32), (i32, i32))> = self
            .cities
            .iter()
            .filter(|city| self.at_war(city.owner, boat.owner))
            .flat_map(|city| self.map_wrap.eight_way_neighbors(city.x, city.y))
            .filter(|&(x, y)| {
                !self.tile(x, y).terrain.is_water()
                    && !self.any_unit_at(x, y, |unit| unit.owner != boat.owner)
                    && self
                        .city_at(x, y)
                        .is_none_or(|city| city.owner == boat.owner)
            })
            .flat_map(|beach| {
                self.map_wrap
                    .eight_way_neighbors(beach.0, beach.1)
                    .filter(|&(x, y)| self.tile(x, y).terrain.is_water())
                    .map(move |water| (water, beach))
            })
            .collect();
        let waters: Vec<(i32, i32)> = landings.iter().map(|&(water, _)| water).collect();
        let allowance = self.movement_allowance(boat);
        let first = MoveFragments::new(boat.moves_left);
        self.route_costs_to_many(boat, &waters)
            .into_iter()
            .zip(landings)
            .filter_map(|(cost, landing)| Some((cost?.additional_turns(first, allowance), landing)))
            .min_by_key(|&(turns, _)| turns)
            .map(|(_, landing)| landing)
    }
}
