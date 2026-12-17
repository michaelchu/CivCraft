//! The search that finds where a road would join two networks.

use super::Simulation;
use std::collections::VecDeque;

/// The fewest-new-tiles routes found from our network.
pub(super) struct RoadSearch {
    pub(super) parents: Vec<Option<usize>>,
    /// Tiles in order of the new road needed to reach them.
    pub(super) reached: Vec<usize>,
}

impl Simulation {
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
pub(super) fn network_tiles(network: &[bool]) -> impl Iterator<Item = usize> + '_ {
    (0..network.len()).filter(|&index| network[index])
}
