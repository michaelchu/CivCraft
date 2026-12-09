//! Road requests for owned deposits needed by unfinished spaceship projects.

use super::super::{BARBARIANS, Tech, buildings, spaceship};
use super::{HashSet, Simulation, WorkKind, WorkerRequest};
use crate::rules::Requirement;
use std::collections::VecDeque;

impl Simulation {
    pub(super) fn space_resource_road_requests(&self, owner: usize) -> Vec<WorkerRequest> {
        if owner == BARBARIANS || !self.players[owner].ai || !self.space_race.apollo_completed() {
            return Vec::new();
        }
        let Some(mut probe) = self
            .player_units_ordered(owner)
            .find(|unit| {
                unit.kind.is_worker()
                    && unit.transport.is_none()
                    && unit.moves_left > 0
                    && unit.work_left == 0
            })
            .cloned()
        else {
            return Vec::new();
        };
        if !self.ai_space_commitment(owner) {
            return Vec::new();
        }
        let _profile = self
            .trace
            .profiler()
            .scope("worker.space_resource_requests");
        let mut needed = Vec::new();
        for (part, &(building, _)) in spaceship::SPACE_PART_PROJECTS.iter().enumerate() {
            let requirements = building.data().requirements;
            if self.space_race.ship(owner).built[part] != 0
                || requirements.iter().any(|&(requirement, present)| {
                    matches!(requirement, Requirement::Tech(id) if self.has_tech(owner, Tech(id)) != present)
                })
            {
                continue;
            }
            for &(requirement, present) in requirements {
                if let Requirement::Resource(id) = requirement
                    && present
                    && let Some(resource) = buildings::requirement_resource(id)
                    && self.resource_visible_to(owner, resource)
                    && !needed.contains(&resource)
                {
                    needed.push(resource);
                }
            }
        }
        needed.retain(|resource| {
            self.tiles.iter().any(|tile| {
                tile.owner == Some(owner)
                    && tile.known_by[owner]
                    && tile.active_resource() == Some(*resource)
            })
        });
        if needed.is_empty() {
            return Vec::new();
        }

        // The resource rule needs a road link to one owned city. Start from
        // all those cities: existing roads are free and each missing road costs
        // one job. Ferry, foreign-border and worker legality remain unchanged.
        let mut frontier = VecDeque::new();
        let mut costs = vec![usize::MAX; self.tiles.len()];
        let mut parents = vec![None; self.tiles.len()];
        let mut can_build_road = vec![None; self.tiles.len()];
        for city in self.player_cities_ordered(owner) {
            let index = self.map_wrap.index(city.x, city.y);
            costs[index] = 0;
            frontier.push_back((index, 0));
        }
        let mut requests = Vec::new();
        let mut requested = HashSet::new();
        while let Some((index, cost)) = frontier.pop_front() {
            if costs[index] != cost {
                continue;
            }
            let (x, y) = self.map_wrap.position(index);
            if let Some(resource) = self.tiles[index].active_resource()
                && let Some(need) = needed.iter().position(|&needed| needed == resource)
            {
                let mut cursor = index;
                let mut gaps = Vec::new();
                while let Some(previous) = parents[cursor] {
                    if !self.tiles[cursor].road {
                        gaps.push(cursor);
                    }
                    cursor = previous;
                }
                if gaps.iter().all(|&gap| {
                    let (x, y) = self.map_wrap.position(gap);
                    self.worker_safe_tile(owner, x, y)
                }) {
                    let (cx, cy) = self.map_wrap.position(cursor);
                    let city = self.city_at(cx, cy).expect("road search starts at a city");
                    for gap in gaps.into_iter().rev().filter(|&gap| requested.insert(gap)) {
                        requests.push(WorkerRequest {
                            city: city.id,
                            destination: self.map_wrap.position(gap),
                            activity: WorkKind::Road,
                            want: 1,
                        });
                    }
                    needed.remove(need);
                    if needed.is_empty() {
                        break;
                    }
                }
            }
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let next = self.map_wrap.index(nx, ny);
                let tile = &self.tiles[next];
                let build_road = !tile.road;
                let next_cost = cost + usize::from(build_road);
                if tile.owner != Some(owner)
                    || !tile.known_by[owner]
                    || next_cost >= costs[next]
                    || (build_road
                        && !*can_build_road[next].get_or_insert_with(|| {
                            (probe.x, probe.y) = (nx, ny);
                            self.worker_projection(&probe, WorkKind::Road).is_some()
                        }))
                {
                    continue;
                }
                parents[next] = Some(index);
                costs[next] = next_cost;
                if build_road {
                    frontier.push_back((next, next_cost));
                } else {
                    frontier.push_front((next, next_cost));
                }
            }
        }
        requests
    }
}
