//! Road requests for owned deposits needed by unfinished spaceship projects.

use super::super::{BARBARIANS, Tech, buildings, spaceship};
use super::{HashSet, Simulation, WorkKind, WorkerRequest};
use crate::rules::Requirement;

impl Simulation {
    pub(super) fn space_resource_road_requests(&self, owner: usize) -> Vec<WorkerRequest> {
        if owner == BARBARIANS
            || !self.is_ai_controlled(owner)
            || !self.space_race.apollo_completed()
        {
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

        // The resource rule needs a road link to one owned city. Search from
        // all those cities, in city order: existing roads are free and each
        // missing road costs one job. Ferry, foreign-border and worker
        // legality remain unchanged.
        let mut buildable = vec![None; self.tiles.len()];
        let mut can_build = |index: usize| {
            *buildable[index].get_or_insert_with(|| {
                (probe.x, probe.y) = self.map_wrap.position(index);
                self.worker_projection(&probe, WorkKind::Road).is_some()
            })
        };
        let starts: Vec<usize> = self
            .player_cities_ordered(owner)
            .map(|city| self.map_wrap.index(city.x, city.y))
            .collect();
        let search = self.road_search(owner, starts, None, true, &mut can_build);
        let mut requests = Vec::new();
        let mut requested = HashSet::new();
        for &index in &search.reached {
            let Some(need) = self.tiles[index]
                .active_resource()
                .and_then(|resource| needed.iter().position(|&needed| needed == resource))
            else {
                continue;
            };
            let mut cursor = index;
            let mut gaps = Vec::new();
            while let Some(previous) = search.parents[cursor] {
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
        requests
    }
}
