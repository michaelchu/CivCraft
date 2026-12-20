//! What a tile is worth to a computer nation as a city site (`0x444250`).

use crate::sim::disband_choice::is_combat_unit;
use crate::sim::{Resource, Simulation};
use crate::world::LAKE_TILES;
use crate::world::city_site::{self, CITY_AREA, NEAR, SiteTally, SiteTile};
use std::sync::Arc;

/// The distance to the nearest city a site loses nothing for.
const IDEAL_DISTANCE: i32 = 5;
/// The tiles of the 5 by 5 block round a tile, in Civ III's order.
const BLOCK: usize = 25;

/// Which tiles a nation may settle.
pub(in crate::sim) struct SiteRules {
    owner: usize,
    /// Tiles in the area of a city, anyone's.
    in_city_area: Vec<bool>,
    /// Camps, and the buildings of other nations.
    occupied: Vec<bool>,
    /// Tiles in the 5 by 5 block round a city.
    beside_city: Vec<bool>,
}

/// What a nation's tiles are worth as city sites.
pub(in crate::sim) struct SiteScores {
    pub(in crate::sim) rules: SiteRules,
    /// Tiles where the nation sees a foreign unit that can fight.
    foreign_fighters: Vec<bool>,
    /// What the capital has, if there is one.
    capital_resources: Option<Arc<[Resource]>>,
    seas: Arc<[usize]>,
    sea_sizes: Vec<usize>,
}

impl SiteRules {
    pub(in crate::sim) fn new(sim: &Simulation, owner: usize) -> Self {
        let none = || vec![false; sim.tiles.len()];
        let (mut in_city_area, mut occupied, mut beside_city) = (none(), none(), none());
        let index = |(x, y): (i32, i32)| sim.map_wrap.index(x, y);
        for city in &sim.cities {
            for (order, at) in sim.tiles_round((city.x, city.y), BLOCK) {
                beside_city[at] = true;
                in_city_area[at] |= order < CITY_AREA;
            }
        }
        for camp in &sim.camps {
            occupied[index(camp.at)] = true;
        }
        for (&at, &builder) in &sim.structures {
            occupied[index(at)] |= builder != owner;
        }
        for colony in &sim.colonies {
            occupied[index((colony.x, colony.y))] |= colony.owner != owner;
        }
        Self {
            owner,
            in_city_area,
            occupied,
            beside_city,
        }
    }

    /// Whether the nation would settle (x, y) at all.
    pub(in crate::sim) fn allow(&self, sim: &Simulation, (x, y): (i32, i32)) -> bool {
        let foreign = |at: usize| sim.tiles[at].owner.is_some_and(|owner| owner != self.owner);
        let here = sim.map_wrap.index(x, y);
        if self.beside_city[here]
            || self.occupied[here]
            || !sim.tiles[here].terrain.allows_city()
            || foreign(here)
        {
            return false;
        }
        let (mut taken, mut held) = (0, 0);
        for (order, at) in sim.tiles_round((x, y), CITY_AREA) {
            taken += i32::from(self.in_city_area[at]);
            held += i32::from(order >= NEAR && foreign(at));
        }
        taken < 10 && held < 4
    }
}

impl SiteScores {
    pub(in crate::sim) fn new(sim: &Simulation, owner: usize) -> Self {
        let mut foreign_fighters = vec![false; sim.tiles.len()];
        for unit in &sim.units {
            let at = sim.map_wrap.index(unit.x, unit.y);
            if !foreign_fighters[at]
                && unit.owner != owner
                && is_combat_unit(unit.kind)
                && sim.unit_visible_to(owner, unit)
            {
                foreign_fighters[at] = true;
            }
        }
        let seas = sim.ocean_labels();
        let mut sea_sizes = vec![0; seas.iter().max().map_or(0, |&most| most + 1)];
        for &sea in seas.iter() {
            sea_sizes[sea] += 1;
        }
        Self {
            rules: SiteRules::new(sim, owner),
            foreign_fighters,
            capital_resources: sim
                .capital_of(owner)
                .map(|capital| sim.connected_resources(capital)),
            seas,
            sea_sizes,
        }
    }

    /// The worth of (x, y), or nothing where the nation would not settle.
    /// Nothing asks whether the nation knows the tiles.
    pub(in crate::sim) fn score(&self, sim: &Simulation, (x, y): (i32, i32)) -> Option<i32> {
        if !self.rules.allow(sim, (x, y)) {
            return None;
        }
        let mut score = city_site::BASE;
        let mut tally = SiteTally::default();
        for (order, at) in sim.tiles_round((x, y), CITY_AREA) {
            score -= i32::from(self.foreign_fighters[at]);
            if self.rules.in_city_area[at] {
                tally.add_taken();
                continue;
            }
            let tile = &sim.tiles[at];
            let seen = SiteTile {
                terrain: tile.terrain,
                resource: tile.resource,
                river: tile.river,
                large_sea: tile.terrain.is_water() && self.sea_sizes[self.seas[at]] > LAKE_TILES,
            };
            tally.add(seen, order, |resource| self.capital_lacks(resource));
        }
        score += tally.total();
        score += city_site::FRESH_WATER * i32::from(sim.has_fresh_water(x, y));
        score += 8 * i32::from(
            sim.map_wrap
                .eight_way_neighbors(x, y)
                .any(|(x, y)| sim.tile(x, y).terrain.is_water()),
        );
        let nearest = sim
            .cities
            .iter()
            .map(|city| (sim.civ3_distance(x, y, city.x, city.y), city.owner))
            .min_by_key(|&(distance, _)| distance);
        if let Some((distance, holder)) = nearest {
            score -= 4 * i32::from(holder != self.rules.owner);
            score -= 8 * (distance - IDEAL_DISTANCE).abs();
        }
        Some(score.max(1))
    }

    fn capital_lacks(&self, resource: Resource) -> bool {
        self.capital_resources
            .as_ref()
            .is_some_and(|has| !has.contains(&resource))
    }
}

impl Simulation {
    /// Tile bit 17 marks coverage by any city's work area, including its center.
    pub(in crate::sim) fn in_city_work_area(&self, at: (i32, i32)) -> bool {
        self.tiles_round(at, CITY_AREA).any(|(_, nearby)| {
            let (x, y) = self.map_wrap.position(nearby);
            self.any_city_at_cached(x, y)
        })
    }

    /// The first `count` places round a tile in Civ III's order, with the
    /// tile index of each that is on the map.
    pub(in crate::sim) fn tiles_round(
        &self,
        at: (i32, i32),
        count: usize,
    ) -> impl Iterator<Item = (usize, usize)> + use<> {
        city_site::tiles_round(self.map_wrap, at, count)
    }
}

#[cfg(test)]
mod tests;
