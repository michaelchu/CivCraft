//! What a computer's Worker builds once the tiles its cities use are done
//! (`0x45ea70`, LAT-17, LAT-18): colonies, Radar Towers, and Fortresses on
//! guarded narrow passes, then roads everywhere. With nothing left it joins
//! its city. It never builds an Airfield or an Outpost, and a
//! person's automated Worker builds none of these.

use super::planning::{WorkMap, WorkerPlan};
use super::{Base, HashSet, Simulation, Unit, UnitKind, WorkKind, WorkerRoutes};
use crate::sim::City;
use crate::sim::state::unit_catalog_data::UnitAiStrategy;

/// A pass parts its land into pieces larger than this (`0x5e2b29`).
const PASS_LAND: usize = 25;

impl Simulation {
    /// The job of a computer's Worker: `tile_job`, unless it is only for a
    /// tile no city works and a strategic resource waits for a colony.
    pub(super) fn computer_worker_job(
        &self,
        actor: &Unit,
        state: &WorkMap,
        tile_job: Option<WorkerPlan>,
    ) -> Option<WorkerPlan> {
        if !self.is_classic(actor.owner)
            || !actor.kind.is_worker()
            || actor.transport.is_some()
            || self.home_city_of_worker(actor).is_none()
            || tile_job
                .as_ref()
                .is_some_and(|plan| plan.worked || plan.request.is_some())
        {
            return tile_job;
        }
        self.colony_job(actor, state, true)
            .or(tile_job)
            .or_else(|| self.radar_tower_job(actor, state))
            .or_else(|| self.colony_job(actor, state, false))
            .or_else(|| self.pass_job(actor, state))
            .or_else(|| self.any_road_job(actor, state))
    }

    /// The nearest road or railroad missing on our own land (`0x46154f`).
    fn any_road_job(&self, actor: &Unit, state: &WorkMap) -> Option<WorkerPlan> {
        let sites = self.own_sites(actor, |probe| {
            [WorkKind::Railroad, WorkKind::Road]
                .into_iter()
                .find(|&kind| self.worker_projection(probe, kind).is_some())
        });
        self.nearest_outwork(actor, state, sites)
    }

    fn nearest_outwork(
        &self,
        actor: &Unit,
        state: &WorkMap,
        mut sites: Vec<(usize, WorkKind)>,
    ) -> Option<WorkerPlan> {
        if sites.is_empty() {
            return None;
        }
        let targets = sites.iter().map(|&(index, _)| index).collect();
        let routes = self.worker_routes_to(actor, Some(targets));
        sites.sort_by_key(|&(index, _)| (routes.costs[index], index));
        sites.into_iter().find_map(|(index, activity)| {
            self.outwork(
                actor,
                state,
                &routes,
                self.map_wrap.position(index),
                activity,
            )
        })
    }

    /// A computer's Worker without a job goes to its city and joins it, if
    /// the food lasts and there is room (`0x461868`).
    pub(super) fn retire_worker(&mut self, actor: &Unit) {
        let Some((city, at)) = self
            .home_city_of_worker(actor)
            .map(|city| (city.id, (city.x, city.y)))
        else {
            return;
        };
        if (actor.x, actor.y) != at {
            let goal = self.map_wrap.index(at.0, at.1);
            let routes = self.worker_routes_to(actor, Some(HashSet::from([goal])));
            let Some(path) = routes.path(at) else {
                return;
            };
            self.follow_grid_path(actor.id, path);
        }
        self.join_city(actor.id, city);
    }

    /// `actor`'s plan to do `activity` on `at`, if nobody else does.
    fn outwork(
        &self,
        actor: &Unit,
        state: &WorkMap,
        routes: &WorkerRoutes,
        at: (i32, i32),
        activity: WorkKind,
    ) -> Option<WorkerPlan> {
        let cost = routes.costs[self.map_wrap.index(at.0, at.1)];
        if cost == i32::MAX || self.other_worker_at(actor, at) {
            return None;
        }
        let allowance = self.unit_move_rate(actor).max(1);
        let arrival = (cost + allowance - actor.moves_left.max(0)) / allowance;
        if !self.worker_can_reserve(actor, at, arrival, state) {
            return None;
        }
        Some(WorkerPlan {
            destination: at,
            activity,
            path: routes.path(at)?,
            arrival,
            delay: arrival,
            old: 0.0,
            new: 0.0,
            extra: 0.0,
            worked: false,
            request: None,
        })
    }

    fn other_worker_at(&self, actor: &Unit, (x, y): (i32, i32)) -> bool {
        self.any_unit_at(x, y, |unit| {
            unit.id != actor.id && unit.owner == actor.owner && unit.kind.is_worker()
        })
    }

    /// A colony on the nearest deposit outside every border (`0x460330`,
    /// `0x460d9c`), with the road to it first. `needed` looks only for
    /// strategic resources the Worker's city lacks; otherwise any resource
    /// counts, and one the city lacks is worth eight times the way.
    fn colony_job(&self, actor: &Unit, state: &WorkMap, needed: bool) -> Option<WorkerPlan> {
        let home = self.home_city_of_worker(actor)?;
        let continents = self.continent_labels();
        let land = |(x, y): (i32, i32)| continents[self.map_wrap.index(x, y)];
        let here = land((actor.x, actor.y));
        let cities = self
            .cities_owned_by(actor.owner)
            .filter(|city| land((city.x, city.y)) == here)
            .count();
        if cities < 2 || land((home.x, home.y)) != here {
            return None;
        }
        let mut probe = actor.clone();
        let mut sites = Vec::new();
        for (index, tile) in self.tiles.iter().enumerate() {
            if tile.resource.is_none()
                || tile.owner.is_some()
                || !tile.known_by[actor.owner]
                || continents[index] != here
            {
                continue;
            }
            (probe.x, probe.y) = self.map_wrap.position(index);
            let Some(resource) = self.colony_resource(&probe) else {
                continue;
            };
            let lacking = !self.resource_connected_to_city(home, resource);
            if needed && !(resource.is_strategic() && lacking)
                || !self.worker_safe_tile(actor.owner, probe.x, probe.y)
            {
                continue;
            }
            sites.push((index, lacking));
        }
        if sites.is_empty() || !self.trade_network_joins(self.capital_of(actor.owner)?, home) {
            return None;
        }
        (probe.x, probe.y) = (home.x, home.y);
        let targets = sites.iter().map(|&(index, _)| index).collect();
        let from_home = self.worker_routes_to(&probe, Some(targets));
        sites.retain(|&(index, _)| from_home.costs[index] != i32::MAX);
        sites.sort_by_key(|&(index, lacking)| {
            let way = from_home.costs[index];
            (if lacking { way / 8 } else { way }, index)
        });
        for (index, _) in sites {
            let site = self.map_wrap.position(index);
            let mut at = (home.x, home.y);
            let way: Vec<(i32, i32)> = from_home
                .path(site)?
                .into_iter()
                .filter_map(|(dx, dy)| {
                    at = self.map_wrap.eight_way_offset(at.0, at.1, dx, dy)?;
                    Some(at)
                })
                .collect();
            // One Worker sees to each colony and its road.
            if way.iter().any(|&(x, y)| {
                self.tile(x, y).owner.is_none() && self.other_worker_at(actor, (x, y))
            }) || state
                .orders
                .iter()
                .any(|(&id, (goal, _))| id != actor.id && way.contains(goal))
            {
                continue;
            }
            let gap = way
                .into_iter()
                .find(|&(x, y)| !self.tile(x, y).road && self.city_at(x, y).is_none());
            let goal = gap.unwrap_or(site);
            (probe.x, probe.y) = goal;
            let activity = if gap.is_some() {
                WorkKind::Road
            } else if self.base_work_time(&probe, Base::Fort).is_some() {
                // A computer fortifies the site first (`0x4645f7`).
                WorkKind::BuildBase(Base::Fort)
            } else {
                WorkKind::Colony
            };
            if activity == WorkKind::Road && self.worker_projection(&probe, activity).is_none() {
                continue;
            }
            let goal_index = self.map_wrap.index(goal.0, goal.1);
            let routes = self.worker_routes_to(actor, Some(HashSet::from([goal_index])));
            if let Some(plan) = self.outwork(actor, state, &routes, goal, activity) {
                return Some(plan);
            }
        }
        None
    }

    fn home_city_of_worker(&self, actor: &Unit) -> Option<&City> {
        self.cities_owned_by(actor.owner)
            .min_by_key(|city| self.map_distance(actor.x, actor.y, city.x, city.y))
    }

    /// A Radar Tower on our own tile with the highest score (`0x460864`).
    fn radar_tower_job(&self, actor: &Unit, state: &WorkMap) -> Option<WorkerPlan> {
        let job = WorkKind::BuildBase(Base::RadarTower);
        let sites = self.own_sites(actor, |probe| {
            self.base_work_time(probe, Base::RadarTower)?;
            self.radar_tower_score(actor.owner, (probe.x, probe.y))
        });
        let targets: HashSet<usize> = sites.iter().map(|&(index, _)| index).collect();
        if targets.is_empty() {
            return None;
        }
        let routes = self.worker_routes_to(actor, Some(targets));
        let mut ranked = sites;
        ranked.sort_by_key(|&(index, score)| (-score, routes.costs[index], index));
        ranked.into_iter().find_map(|(index, _)| {
            self.outwork(actor, state, &routes, self.map_wrap.position(index), job)
        })
    }

    /// How good (x, y) is for a Radar Tower: 1000, its defense bonus in
    /// percent and 100 for each tile beside it that is not ours, divided by 1
    /// plus 4 for each of our towers within three tiles and 1 for each at
    /// four. None within two tiles of one, whose range covers it.
    pub(super) fn radar_tower_score(&self, owner: usize, (x, y): (i32, i32)) -> Option<i32> {
        let mut share = 1;
        for (&(tx, ty), &builder) in &self.structures {
            if builder != owner || self.tile(tx, ty).base != Some(Base::RadarTower) {
                continue;
            }
            share += match self.map_wrap.step_distance(tx, ty, x, y) {
                ..=2 => return None,
                3 => 4,
                4 => 1,
                _ => 0,
            };
        }
        let tile = self.tile(x, y);
        let river = if tile.river {
            crate::rules::engine_rules::extra_by_name("River")
                .map_or(0, |river| river.defense_bonus)
        } else {
            0
        };
        let foreign = self
            .map_wrap
            .eight_way_neighbors(x, y)
            .filter(|&(x, y)| self.tile(x, y).owner != Some(owner))
            .count() as i32;
        Some((1000 + tile.terrain.defense_bonus() + river + 100 * foreign) / share)
    }

    /// A Barricade, or a Fortress first, on our narrow pass that a defending
    /// unit holds (`0x4611ed`).
    fn pass_job(&self, actor: &Unit, state: &WorkMap) -> Option<WorkerPlan> {
        let guarded = |at: (i32, i32)| {
            self.any_unit_at(at.0, at.1, |unit| {
                unit.owner == actor.owner && is_defender(unit.kind)
            })
        };
        let sites = self.own_sites(actor, |probe| {
            let at = (probe.x, probe.y);
            if !guarded(at) {
                return None;
            }
            [Base::Barricade, Base::Fortress, Base::Fort]
                .into_iter()
                .find(|&base| self.base_work_time(probe, base).is_some())
                .filter(|_| self.is_narrow_pass(at))
                .map(WorkKind::BuildBase)
        });
        self.nearest_outwork(actor, state, sites)
    }

    /// Our tiles on the Worker's land without a structure, that `judge`
    /// finds a use for.
    fn own_sites<T>(&self, actor: &Unit, judge: impl Fn(&Unit) -> Option<T>) -> Vec<(usize, T)> {
        let continents = self.continent_labels();
        let here = continents[self.map_wrap.index(actor.x, actor.y)];
        let mut probe = actor.clone();
        self.tiles
            .iter()
            .enumerate()
            .filter(|&(index, tile)| {
                tile.owner == Some(actor.owner)
                    && continents[index] == here
                    && tile.base.is_none_or(Base::is_fortification)
            })
            .filter_map(|(index, _)| {
                (probe.x, probe.y) = self.map_wrap.position(index);
                let found = judge(&probe)?;
                self.worker_safe_tile(actor.owner, probe.x, probe.y)
                    .then_some((index, found))
            })
            .collect()
    }

    /// Whether the land falls apart without this tile, with more than 25
    /// tiles on one side and on the rest (`0x5e2420`). Two of its four sides
    /// at least must be other land or water; two that touch at a corner of
    /// the same count as one, so a plain coast is no pass.
    pub(super) fn is_narrow_pass(&self, (x, y): (i32, i32)) -> bool {
        if self.tile(x, y).terrain.is_water() {
            return false;
        }
        let continents = self.continent_labels();
        let here = continents[self.map_wrap.index(x, y)];
        let other = |direction: usize| {
            self.map_wrap
                .eight_way_neighbor(x, y, direction)
                .is_none_or(|(x, y)| continents[self.map_wrap.index(x, y)] != here)
        };
        // EIGHT_WAY_DIRS alternates corners and sides.
        let closed = [1, 3, 5, 7].map(other);
        let mut count = closed.iter().filter(|&&closed| closed).count();
        for side in 0..4 {
            if closed[side] && closed[(side + 1) % 4] && other((2 * side + 2) % 8) {
                count -= 1;
            }
        }
        if count < 2 {
            return false;
        }
        let size = continents.iter().filter(|&&label| label == here).count();
        let mut seen = vec![false; self.tiles.len()];
        seen[self.map_wrap.index(x, y)] = true;
        self.map_wrap.eight_way_neighbors(x, y).any(|start| {
            let first = self.map_wrap.index(start.0, start.1);
            if continents[first] != here || std::mem::replace(&mut seen[first], true) {
                return false;
            }
            let mut open = vec![start];
            let mut area = 0;
            while let Some((x, y)) = open.pop() {
                area += 1;
                for (x, y) in self.map_wrap.eight_way_neighbors(x, y) {
                    let index = self.map_wrap.index(x, y);
                    if continents[index] == here && !std::mem::replace(&mut seen[index], true) {
                        open.push((x, y));
                    }
                }
            }
            area > PASS_LAND && area + PASS_LAND < size
        })
    }
}

fn is_defender(kind: UnitKind) -> bool {
    kind.has_ai_strategy(UnitAiStrategy::Defense)
}

#[cfg(test)]
mod tests;
