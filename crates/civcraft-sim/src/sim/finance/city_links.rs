//! Which cities are joined by roads, rails or Harbors.

use crate::sim::{CityId, Pact, Simulation};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
struct CityComponents {
    parents: Vec<usize>,
    ranks: Vec<u8>,
}

impl CityComponents {
    fn new(size: usize) -> Self {
        Self {
            parents: (0..size).collect(),
            ranks: vec![0; size],
        }
    }

    fn find(&mut self, index: usize) -> usize {
        let mut root = index;
        while self.parents[root] != root {
            root = self.parents[root];
        }
        let mut current = index;
        while self.parents[current] != current {
            let next = self.parents[current];
            self.parents[current] = root;
            current = next;
        }
        root
    }

    fn connect(&mut self, first: usize, second: usize) {
        let mut first = self.find(first);
        let mut second = self.find(second);
        if first == second {
            return;
        }
        if self.ranks[first] < self.ranks[second] {
            std::mem::swap(&mut first, &mut second);
        }
        self.parents[second] = first;
        if self.ranks[first] == self.ranks[second] {
            self.ranks[first] += 1;
        }
    }
}

impl Simulation {
    /// Pairs of cities of different nations, not at war, that are joined. Faith
    /// travels between them.
    pub(in crate::sim) fn linked_foreign_cities(&self) -> BTreeSet<(CityId, CityId)> {
        if self.cities.len() < 2 {
            return BTreeSet::new();
        }
        let components = self.connected_city_components();
        let mut pairs = BTreeSet::new();
        for (index, from) in self.cities.iter().enumerate() {
            let Some(&component) = components.get(&from.id) else {
                continue;
            };
            for to in &self.cities[index + 1..] {
                if from.owner != to.owner
                    && components.get(&to.id) == Some(&component)
                    && self.contacted_pact(from.owner, to.owner) != Some(Pact::War)
                {
                    pairs.insert((from.id.min(to.id), from.id.max(to.id)));
                }
            }
        }
        pairs
    }

    pub(in crate::sim) fn connected_city_components(&self) -> BTreeMap<CityId, usize> {
        use crate::sim::harbor_network::{HARBOR_WATER_TIERS, harbor_water_tier_of};
        let tile_count = self.tiles.len();
        // Nodes: land tiles, then one copy of the water per Harbor tier
        // (coastal; with sea; with sea and ocean), then the cities.
        let water_layer = |tier: u8, index: usize| tile_count * (1 + usize::from(tier)) + index;
        let city_offset = tile_count * (1 + usize::from(HARBOR_WATER_TIERS));
        let mut components = CityComponents::new(city_offset + self.cities.len());
        let road_tiles: Vec<_> = self
            .tiles
            .iter()
            .map(|tile| !tile.terrain.is_water() && (tile.road || tile.railroad))
            .collect();
        let water_tiers: Vec<_> = self
            .tiles
            .iter()
            .map(|tile| harbor_water_tier_of(tile.terrain))
            .collect();

        for index in 0..tile_count {
            let (x, y) = self.map_wrap.position(index);
            for (nx, ny) in self.map_wrap.eight_way_neighbors(x, y) {
                let neighbor = self.map_wrap.index(nx, ny);
                if road_tiles[index] && road_tiles[neighbor] {
                    components.connect(index, neighbor);
                }
                if let (Some(here), Some(there)) = (water_tiers[index], water_tiers[neighbor]) {
                    for tier in here.max(there)..HARBOR_WATER_TIERS {
                        components.connect(water_layer(tier, index), water_layer(tier, neighbor));
                    }
                }
            }
        }

        for (city_index, city) in self.cities.iter().enumerate() {
            let hub = city_offset + city_index;
            let center = self.map_wrap.index(city.x, city.y);
            if road_tiles[center] {
                components.connect(hub, center);
            }
            let harbor = city
                .has_building(crate::rules::Building::HARBOR)
                .then(|| self.harbor_water_tier(city.owner));
            for (nx, ny) in self.map_wrap.eight_way_neighbors(city.x, city.y) {
                let neighbor = self.map_wrap.index(nx, ny);
                if road_tiles[neighbor] {
                    components.connect(hub, neighbor);
                }
                // A Harbor joins every water layer its owner may use, so two
                // cities link by water only along a route both can use.
                if let (Some(reach), Some(needed)) = (harbor, water_tiers[neighbor]) {
                    for tier in needed..=reach {
                        components.connect(hub, water_layer(tier, neighbor));
                    }
                }
            }
        }

        self.cities
            .iter()
            .enumerate()
            .map(|(city_index, city)| (city.id, components.find(city_offset + city_index)))
            .collect()
    }
}

#[cfg(test)]
mod tests;
