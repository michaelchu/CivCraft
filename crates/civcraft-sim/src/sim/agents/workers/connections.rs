//! Road jobs that tie an empire together, as Civ III workers do.

use super::super::BARBARIANS;
use super::{Simulation, Unit, WorkKind, WorkerRequest};
use std::collections::VecDeque;

/// One job in flight for every this many workers, so tile work goes on.
const WORKERS_PER_ROAD_JOB: usize = 3;

/// The fewest-new-tiles routes found from our network.
pub(super) struct RoadSearch {
    pub(super) parents: Vec<Option<usize>>,
    /// Tiles in order of the new road needed to reach them.
    pub(super) reached: Vec<usize>,
}

impl Simulation {
    /// Road tiles to build next: toward cities cut off from the capital, then
    /// luxury and strategic deposits, then friendly neighbours.
    pub(in crate::sim) fn connection_road_requests(&self, owner: usize) -> Vec<WorkerRequest> {
        if owner == BARBARIANS {
            return Vec::new();
        }
        let ai = self.is_ai_controlled(owner);
        let workers: Vec<&Unit> = self
            .player_units_ordered(owner)
            .filter(|unit| {
                unit.kind.is_worker() && unit.transport.is_none() && (ai || unit.automated)
            })
            .collect();
        let Some(&first) = workers.first() else {
            return Vec::new();
        };
        let jobs = (workers.len() / WORKERS_PER_ROAD_JOB).max(1);
        // A very small workforce links cities and otherwise improves tiles.
        let city_links_only = workers.len() < WORKERS_PER_ROAD_JOB;
        let Some(capital) = self.capital_of(owner) else {
            return Vec::new();
        };
        let _profile = self.trace.profiler().scope("worker.connection_requests");
        let (_, network) = self.city_resource_flood(capital);
        let continents = self.continent_labels();
        let worker_lands: Vec<_> = workers
            .iter()
            .map(|unit| continents[self.map_wrap.index(unit.x, unit.y)])
            .collect();
        let mut probe = first.clone();
        let mut buildable = vec![None; self.tiles.len()];
        let mut can_build = |index: usize| {
            *buildable[index].get_or_insert_with(|| {
                let (x, y) = self.map_wrap.position(index);
                (probe.x, probe.y) = (x, y);
                self.worker_safe_tile(owner, x, y)
                    && self.worker_projection(&probe, WorkKind::Road).is_some()
            })
        };
        // A job nobody can take must not hold up the ones behind it.
        let takeable = |index: usize| {
            let (x, y) = self.map_wrap.position(index);
            worker_lands.contains(&continents[index])
                && !self.any_unit_at(x, y, |unit| {
                    if unit.owner == owner {
                        unit.kind.is_worker() && unit.work_left == 0 && !(ai || unit.automated)
                    } else {
                        owner != unit.owner
                    }
                })
        };

        let mut gaps: Vec<usize> = Vec::new();
        let add_route = |gaps: &mut Vec<usize>, search: &RoadSearch, target: usize| {
            let mut path = Vec::new();
            let mut cursor = target;
            while !network[cursor] {
                let tile = &self.tiles[cursor];
                // Their side of a road to a neighbour is theirs to build.
                if !tile.road
                    && tile.owner.is_none_or(|other| other == owner)
                    && !gaps.contains(&cursor)
                    && takeable(cursor)
                {
                    path.push(cursor);
                }
                let Some(previous) = search.parents[cursor] else {
                    break;
                };
                cursor = previous;
            }
            gaps.extend(path.into_iter().rev());
        };

        let home = self.road_search(owner, network_tiles(&network), None, false, &mut can_build);
        let mut targets: Vec<(u8, usize)> = Vec::new();
        for &index in home.reached.iter().filter(|&&index| !network[index]) {
            let (x, y) = self.map_wrap.position(index);
            let tile = &self.tiles[index];
            if self
                .city_at_cached(x, y)
                .is_some_and(|city| city.owner == owner)
            {
                targets.push((0, index));
            } else if !city_links_only
                && tile.owner == Some(owner)
                && tile.active_resource().is_some_and(|resource| {
                    (resource.is_luxury() || resource.is_strategic())
                        && self.resource_visible_to(owner, resource)
                })
            {
                targets.push((1, index));
            }
        }
        // Stable, so nearer targets of one kind stay first.
        targets.sort_by_key(|&(kind, _)| kind);
        for (_, target) in targets {
            if gaps.len() >= jobs {
                break;
            }
            add_route(&mut gaps, &home, target);
        }

        if !city_links_only && gaps.len() < jobs {
            let components = self.connected_trade_city_components();
            for other in 0..self.civilization_count {
                if gaps.len() >= jobs
                    || other == owner
                    || !self.player_alive(other)
                    || self.contacted_pact(owner, other).is_none()
                    || self.at_war(owner, other)
                {
                    continue;
                }
                let Some(theirs) = self.capital_of(other) else {
                    continue;
                };
                if components.get(&theirs.id) == components.get(&capital.id) {
                    continue;
                }
                // Head for their own network, so both sides build one road.
                let (_, goal) = self.city_resource_flood(theirs);
                let search = self.road_search(
                    owner,
                    network_tiles(&network),
                    Some(other),
                    false,
                    &mut can_build,
                );
                if let Some(&target) = search.reached.iter().find(|&&index| goal[index]) {
                    add_route(&mut gaps, &search, target);
                }
            }
        }

        gaps.into_iter()
            .take(jobs)
            .map(|gap| WorkerRequest {
                city: capital.id,
                destination: self.map_wrap.position(gap),
                activity: WorkKind::Road,
                want: 1,
            })
            .collect()
    }

    /// Searches known land from `starts`, free along existing roads, each
    /// missing road costing one job (a 0-1 BFS). Our own and, unless
    /// `own_land_only`, unclaimed tiles must be buildable; `through` may also
    /// be crossed. Equal-cost ties keep the order of `starts`.
    pub(super) fn road_search(
        &self,
        owner: usize,
        starts: impl IntoIterator<Item = usize>,
        through: Option<usize>,
        own_land_only: bool,
        can_build: &mut dyn FnMut(usize) -> bool,
    ) -> RoadSearch {
        let mut costs = vec![usize::MAX; self.tiles.len()];
        let mut search = RoadSearch {
            parents: vec![None; self.tiles.len()],
            reached: Vec::new(),
        };
        let mut frontier = VecDeque::new();
        for index in starts {
            costs[index] = 0;
            frontier.push_back((index, 0));
        }
        while let Some((index, cost)) = frontier.pop_front() {
            if costs[index] != cost {
                continue;
            }
            search.reached.push(index);
            let (x, y) = self.map_wrap.position(index);
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let next = self.map_wrap.index(nx, ny);
                let tile = &self.tiles[next];
                let build = !tile.road;
                let next_cost = cost + usize::from(build);
                let foreign = tile.owner.is_some_and(|other| other != owner);
                if (foreign && tile.owner != through)
                    || (own_land_only && tile.owner.is_none())
                    || !tile.known_by[owner]
                    || tile.terrain.is_water()
                    || next_cost >= costs[next]
                    || (build && !foreign && !can_build(next))
                {
                    continue;
                }
                search.parents[next] = Some(index);
                costs[next] = next_cost;
                if build {
                    frontier.push_back((next, next_cost));
                } else {
                    frontier.push_front((next, next_cost));
                }
            }
        }
        search
    }
}

/// The tiles of a road network, in map order.
fn network_tiles(network: &[bool]) -> impl Iterator<Item = usize> + '_ {
    (0..network.len()).filter(|&index| network[index])
}

#[cfg(test)]
mod tests {
    use super::super::super::{Pact, Resource, Tech};
    use super::super::{Terrain, UnitKind};
    use super::*;
    use crate::sim::UnitId;

    /// Player 1 owns a flat, roadless strip with its capital at (8, 20) and
    /// another city at (13, 20).
    fn empire() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.diplomacy.relations.clear();
        for y in 18..=22 {
            for x in 4..=22 {
                let tile = game.tile_mut(x, y);
                tile.terrain = Terrain::Grassland;
                tile.resource = None;
                tile.road = false;
                tile.railroad = false;
                tile.owner = Some(1);
                tile.known_by.set(1, true);
            }
        }
        game.create_city(1, 8, 20);
        game.create_city(1, 13, 20);
        // Founding redraws borders; claim the strip again.
        for y in 18..=22 {
            for x in 4..=22 {
                game.tile_mut(x, y).owner = Some(1);
            }
        }
        for _ in 0..3 {
            game.spawn_unit(1, UnitKind::Worker, 8, 20);
        }
        game
    }

    fn pave(game: &mut Simulation, requests: &[WorkerRequest]) {
        for request in requests {
            let (x, y) = request.destination;
            game.tile_mut(x, y).road = true;
        }
    }

    /// Builds every job as it is offered until none is left.
    fn build_all(game: &mut Simulation) {
        for _ in 0..100 {
            let requests = game.connection_road_requests(1);
            if requests.is_empty() {
                return;
            }
            pave(game, &requests);
        }
        panic!("road jobs never finish");
    }

    fn cities_linked(game: &Simulation) -> bool {
        let parts = game.connected_trade_city_components();
        let ids: Vec<_> = game.cities_owned_by(1).map(|city| city.id).collect();
        ids.iter().all(|id| parts.get(id) == parts.get(&ids[0]))
    }

    fn wine(game: &mut Simulation, x: i32, y: i32) {
        game.tile_mut(x, y).resource = Some(Resource::Wine);
    }

    fn has_wine(game: &Simulation) -> bool {
        let capital = game.capital_of(1).unwrap();
        game.connected_resources(capital).contains(&Resource::Wine)
    }

    #[test]
    fn jobs_link_a_city_to_the_capital() {
        let mut game = empire();
        assert!(!cities_linked(&game));
        build_all(&mut game);
        assert!(cities_linked(&game));
    }

    #[test]
    fn cities_come_before_deposits() {
        let mut game = empire();
        wine(&mut game, 5, 20);
        while !cities_linked(&game) {
            let requests = game.connection_road_requests(1);
            assert!(!has_wine(&game));
            pave(&mut game, &requests);
        }
        build_all(&mut game);
        assert!(has_wine(&game));
    }

    #[test]
    fn open_jobs_follow_the_number_of_workers() {
        let mut game = empire();
        assert_eq!(game.connection_road_requests(1).len(), 1);
        for _ in 0..3 {
            game.spawn_unit(1, UnitKind::Worker, 8, 20);
        }
        assert_eq!(game.connection_road_requests(1).len(), 2);
    }

    #[test]
    fn a_friendly_neighbour_is_roaded_toward_but_not_an_enemy() {
        let mut game = empire();
        for y in 18..=22 {
            for x in 18..=22 {
                game.tile_mut(x, y).owner = Some(2);
            }
        }
        game.create_city(2, 20, 20);
        // Their coastal water reaches past one of our cities.
        let water = game.tile_mut(14, 20);
        water.terrain = Terrain::Ocean;
        water.owner = Some(2);
        build_all(&mut game);
        let mut enemy = game.clone();
        game.set_scenario_diplomacy(1, 2, Pact::Peace, 1, [0; 2]);
        game.make_diplomatic_contact(1, 2);
        enemy.set_scenario_diplomacy(1, 2, Pact::War, 1, [0; 2]);
        enemy.make_diplomatic_contact(1, 2);
        assert!(enemy.connection_road_requests(1).is_empty());
        for y in 18..=22 {
            for x in 4..=22 {
                game.tile_mut(x, y).known_by.set(2, true);
            }
        }
        for _ in 0..3 {
            game.spawn_unit(2, UnitKind::Worker, 20, 20);
        }
        // Each side builds only in its own and unclaimed land, and they meet.
        for _ in 0..100 {
            let mut jobs = game.connection_road_requests(1);
            assert!(jobs.iter().all(|job| {
                let (x, y) = job.destination;
                game.tile(x, y).owner != Some(2)
            }));
            jobs.extend(game.connection_road_requests(2));
            pave(&mut game, &jobs);
        }
        assert!(game.capitals_connected(1, 2));
    }

    #[test]
    fn one_or_two_workers_only_take_city_links() {
        let mut game = empire();
        build_all(&mut game);
        wine(&mut game, 5, 20);
        assert!(!game.connection_road_requests(1).is_empty());
        game.units.truncate(2);
        assert!(game.connection_road_requests(1).is_empty());
    }

    #[test]
    fn a_blocked_job_gives_way_to_the_next() {
        let mut game = empire();
        let first = game.connection_road_requests(1)[0].destination;
        game.spawn_unit(2, UnitKind::Warrior, first.0, first.1);
        let next = game.connection_road_requests(1);
        assert!(!next.is_empty());
        assert_ne!(next[0].destination, first);
    }

    #[test]
    fn unseen_deposits_get_no_road() {
        let mut game = empire();
        build_all(&mut game);
        let hill = game.tile_mut(5, 20);
        hill.terrain = Terrain::Hills;
        hill.resource = Some(Resource::Iron);
        game.players[1].known.clear();
        assert!(!game.resource_visible_to(1, Resource::Iron));
        assert!(game.connection_road_requests(1).is_empty());
        game.players[1].known = Tech::all().collect();
        assert!(!game.connection_road_requests(1).is_empty());
    }

    #[test]
    fn a_worker_at_sea_does_not_stop_the_others() {
        let mut game = empire();
        let first = game.player_units_ordered(1).next().unwrap().id;
        game.units
            .iter_mut()
            .find(|unit| unit.id == first)
            .unwrap()
            .transport = Some(UnitId::new(9999));
        assert!(!game.connection_road_requests(1).is_empty());
    }

    #[test]
    fn resources_travel_along_unclaimed_roads() {
        let mut game = empire();
        wine(&mut game, 5, 20);
        build_all(&mut game);
        // Everything between the capital and the wine is nobody's.
        for index in 0..game.tiles.len() {
            let position = game.map_wrap.position(index);
            if game.tiles[index].road && position != (5, 20) {
                game.tiles[index].owner = None;
            }
        }
        assert!(has_wine(&game));
        let capital = game.capital_of(1).unwrap().clone();
        assert!(game.resource_connected_to_city(&capital, Resource::Wine));
    }

    #[test]
    fn an_automated_worker_of_the_player_takes_the_job() {
        let mut game = empire();
        game.players[1].control = crate::sim::ControlMode::Inert;
        let id = game.spawn_unit(1, UnitKind::Worker, 8, 20);
        game.units
            .iter_mut()
            .find(|u| u.id == id)
            .unwrap()
            .automated = true;
        let job = game.connection_road_requests(1)[0].destination;
        let unit = game.units.iter_mut().find(|u| u.id == id).unwrap();
        (unit.x, unit.y) = job;
        game.run_auto_worker(id);
        let worker = game.unit_by_id(id).unwrap();
        assert_eq!((worker.x, worker.y), job);
        assert!(worker.work_left > 0);
    }
}
