//! What a tile is worth to a computer nation as a city site (`0x444250`).

use crate::sim::disband_choice::is_combat_unit;
use crate::sim::{Resource, Simulation, Tile};
use std::sync::Arc;

/// Every site starts from this, so only a refused tile scores nothing.
const BASE: i32 = 1_000_000;
/// The distance to the nearest city a site loses nothing for.
const IDEAL_DISTANCE: i32 = 5;
/// The tiles of the 5 by 5 block round a tile, in Civ III's order.
const BLOCK: usize = 25;
/// The tiles a city may work, its own among them.
const CITY_AREA: usize = 21;
/// The tile itself and its neighbours.
const NEAR: usize = 9;
/// A body of water with more tiles than this gives a shield on each.
const SMALL_SEA: i32 = 20;

/// Civ III's numbering of the tiles round a place (`0x5f66a0`): the place
/// itself, then ring after ring. Steps are along the rows of the map, where
/// a tile's corners lie two apart.
pub(in crate::sim) fn nearby_offset(index: i32) -> (i32, i32) {
    if index == 0 {
        return (0, 0);
    }
    let mut ring = 1;
    while index >= (2 * ring + 1) * (2 * ring + 1) {
        ring += 1;
    }
    // The place on its ring, counted from one.
    let mut place = index - (2 * ring - 1) * (2 * ring - 1) + 1;
    if ring > 1 {
        // The corners of the larger rings come last.
        match 8 * ring - place {
            3 => return (0, -2 * ring),
            2 => return (2 * ring, 0),
            1 => return (0, 2 * ring),
            0 => return (-2 * ring, 0),
            _ => {}
        }
        for side in 1..4 {
            place += i32::from(place >= 2 * ring * side);
        }
    }
    if place <= 2 * ring {
        (place, place - 2 * ring)
    } else if place <= 4 * ring {
        (4 * ring - place, place - 2 * ring)
    } else if place <= 6 * ring {
        (4 * ring - place, 6 * ring - place)
    } else {
        (place - 8 * ring, 6 * ring - place)
    }
}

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
    sea_sizes: Vec<i32>,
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
        let mut score = 0;
        let (mut rich, mut fair, mut poor, mut taken) = (0, 0, 0, 0);
        for (order, at) in sim.tiles_round((x, y), CITY_AREA) {
            score -= i32::from(self.foreign_fighters[at]);
            if self.rules.in_city_area[at] {
                taken += 1;
                continue;
            }
            let tile = &sim.tiles[at];
            score += self.resource_worth(tile, order < NEAR) + i32::from(tile.river);
            let (food, shields, commerce) = self.improved_yields(tile, at, order == 0);
            match (food, shields > 0, commerce > 0) {
                (3.., true, _) => rich += 1,
                (3.., false, true) => score += 1,
                (2.., true, _) | (2.., _, true) => fair += 1,
                (1.., true, _) | (1.., _, true) => poor += 1,
                (0, _, _) => score -= 1,
                _ => {}
            }
        }
        score += poor / 3 + 2 * (rich - taken) + fair / 2;
        score += 4 * i32::from(sim.has_fresh_water(x, y));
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
        Some((BASE + score).max(1))
    }

    /// Technology makes no difference: a nation is drawn to Iron it cannot
    /// yet see.
    fn resource_worth(&self, tile: &Tile, near: bool) -> i32 {
        let Some(resource) = tile.resource else {
            return 0;
        };
        if !resource.is_luxury() && !resource.is_strategic() {
            return 1;
        }
        let lacking = self
            .capital_resources
            .as_ref()
            .is_some_and(|has| !has.contains(&resource));
        let worth = match (lacking, near) {
            (true, true) => 8,
            (true, false) | (false, true) => 4,
            (false, false) => 2,
        };
        worth + i32::from(resource.is_luxury())
    }

    /// Food, shields and commerce with every improvement the terrain takes,
    /// whatever the nation has learned.
    fn improved_yields(&self, tile: &Tile, at: usize, centre: bool) -> (i32, i32, i32) {
        let terrain = tile.terrain;
        let (food, shields, commerce) = terrain.yields_with_resource(tile.resource, false);
        let water = terrain.is_water();
        let food = if centre {
            2
        } else {
            food + terrain.irrigation_bonus() + i32::from(water)
        };
        let large_sea = water && self.sea_sizes[self.seas[at]] > SMALL_SEA;
        (
            food,
            shields + terrain.mine_bonus() + i32::from(large_sea),
            commerce + terrain.road_trade_bonus(),
        )
    }
}

impl Simulation {
    /// The first `count` places, 81 at most, round a tile in Civ III's order,
    /// with the tile index of each that is on the map.
    pub(in crate::sim) fn tiles_round(
        &self,
        (x, y): (i32, i32),
        count: usize,
    ) -> impl Iterator<Item = (usize, usize)> + '_ {
        static OFFSETS: std::sync::LazyLock<[(i32, i32); 290]> =
            std::sync::LazyLock::new(|| std::array::from_fn(|order| nearby_offset(order as i32)));
        let offsets = &OFFSETS[..count];
        let column = 2 * x + y.rem_euclid(2);
        offsets
            .iter()
            .enumerate()
            .filter_map(move |(order, (dx, dy))| {
                let row = y + dy;
                let (x, y) = self
                    .map_wrap
                    .normalize((column + dx - row.rem_euclid(2)).div_euclid(2), row)?;
                Some((order, self.map_wrap.index(x, y)))
            })
    }
}

#[cfg(test)]
mod tests;
