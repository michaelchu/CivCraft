//! Road jobs that tie an empire together, as Civ III workers do.

use super::*;
use std::collections::VecDeque;

/// One job in flight for every this many workers, so tile work goes on.
const WORKERS_PER_ROAD_JOB: usize = 3;

impl Simulation {
    /// Road tiles to build next: toward cities cut off from the capital, then
    /// luxury and strategic deposits, then friendly neighbours.
    pub(in crate::sim) fn connection_road_requests(&self, owner: usize) -> Vec<WorkerRequest> {
        if owner == BARBARIANS {
            return Vec::new();
        }
        let ai = self.players[owner].ai;
        let mut workers = self
            .player_units_ordered(owner)
            .filter(|unit| unit.kind.is_worker() && (ai || unit.automated));
        let Some(mut probe) = workers.next().cloned() else {
            return Vec::new();
        };
        let jobs = ((workers.count() + 1) / WORKERS_PER_ROAD_JOB).max(1);
        let Some(capital) = self.capital_of(owner) else {
            return Vec::new();
        };
        let _profile = self.trace.profiler().scope("worker.connection_requests");
        let (_, network) = self.city_resource_flood(capital);

        // Neighbours still worth reaching toward.
        let components = self.connected_trade_city_components();
        let mut neighbours: Vec<usize> = (0..self.civilization_count)
            .filter(|&other| {
                other != owner
                    && self.player_alive(other)
                    && self.contacted_pact(owner, other).is_some()
                    && !self.at_war(owner, other)
                    && self.capital_of(other).is_some_and(|theirs| {
                        components.get(&theirs.id) != components.get(&capital.id)
                    })
            })
            .collect();
        let borders = |index: usize, other: usize| {
            let (x, y) = self.map_wrap.position(index);
            self.map_wrap
                .eight_way_neighbors(x, y)
                .any(|(nx, ny)| self.tile(nx, ny).owner == Some(other))
        };
        // A road already at their border is as far as we can build.
        neighbours.retain(|&other| {
            !(0..self.tiles.len()).any(|index| network[index] && borders(index, other))
        });

        // Fewest new tiles first, starting from the whole connected network.
        let mut costs = vec![usize::MAX; self.tiles.len()];
        let mut parents = vec![None; self.tiles.len()];
        let mut buildable = vec![None; self.tiles.len()];
        let mut frontier = VecDeque::new();
        for index in (0..self.tiles.len()).filter(|&index| network[index]) {
            costs[index] = 0;
            frontier.push_back((index, 0));
        }
        let mut targets: Vec<(u8, usize)> = Vec::new();
        while let Some((index, cost)) = frontier.pop_front() {
            if costs[index] != cost {
                continue;
            }
            let (x, y) = self.map_wrap.position(index);
            let tile = &self.tiles[index];
            if !network[index] {
                if self
                    .city_at_cached(x, y)
                    .is_some_and(|city| city.owner == owner)
                {
                    targets.push((0, index));
                } else if tile.owner == Some(owner)
                    && tile
                        .active_resource()
                        .is_some_and(|r| r.is_luxury() || r.is_strategic())
                {
                    targets.push((1, index));
                }
            }
            neighbours.retain(|&other| {
                let reached = borders(index, other);
                if reached {
                    targets.push((2, index));
                }
                !reached
            });
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let next = self.map_wrap.index(nx, ny);
                let tile = &self.tiles[next];
                let build = !tile.road;
                let next_cost = cost + usize::from(build);
                if tile.owner.is_some_and(|other| other != owner)
                    || !tile.known_by[owner]
                    || tile.terrain.is_water()
                    || next_cost >= costs[next]
                    || (build
                        && !*buildable[next].get_or_insert_with(|| {
                            (probe.x, probe.y) = (nx, ny);
                            self.worker_safe_tile(owner, nx, ny)
                                && self.worker_projection(&probe, WorkKind::Road).is_some()
                        }))
                {
                    continue;
                }
                parents[next] = Some(index);
                costs[next] = next_cost;
                if build {
                    frontier.push_back((next, next_cost));
                } else {
                    frontier.push_front((next, next_cost));
                }
            }
        }

        // Stable, so nearer targets of one kind stay first.
        targets.sort_by_key(|&(kind, _)| kind);
        let mut gaps: Vec<usize> = Vec::new();
        for (_, target) in targets {
            let mut path = Vec::new();
            let mut cursor = target;
            while !network[cursor] {
                if !self.tiles[cursor].road && !gaps.contains(&cursor) {
                    path.push(cursor);
                }
                let Some(previous) = parents[cursor] else {
                    break;
                };
                cursor = previous;
            }
            gaps.extend(path.into_iter().rev());
            if gaps.len() >= jobs {
                break;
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Player 1 owns a flat, roadless strip with its capital at (8, 20) and
    /// another city at (13, 20).
    fn empire() -> Simulation {
        let mut game = Simulation::new(crate::mapgen::generate(42));
        game.units.clear();
        game.cities.clear();
        game.diplomacy.clear();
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
        game.spawn_unit(1, UnitKind::Worker, 8, 20);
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
        for _ in 0..5 {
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
        build_all(&mut game);
        let mut enemy = game.clone();
        game.set_scenario_diplomacy(1, 2, Pact::Peace, 1, [0; 2]);
        game.make_diplomatic_contact(1, 2);
        enemy.set_scenario_diplomacy(1, 2, Pact::War, 1, [0; 2]);
        enemy.make_diplomatic_contact(1, 2);
        assert!(enemy.connection_road_requests(1).is_empty());
        build_all(&mut game);
        // Their side of the border finishes the link.
        for x in 18..20 {
            game.tile_mut(x, 20).road = true;
        }
        assert!(game.capitals_connected(1, 2));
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
        game.players[1].ai = false;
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
