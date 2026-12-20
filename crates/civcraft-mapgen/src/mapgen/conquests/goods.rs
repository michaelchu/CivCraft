//! Resources (`0x6020d0`), villages (`0x601fd0`) and Bonus Grassland
//! (`0x601ea0`).
use super::Land;
use crate::mapgen::appearance::{RATIOS, appearance_target, terrain_weight};
use crate::mapgen::grid::step;
use crate::random::Civ3Rng;
use crate::world::{Resource, Terrain, TerrainBase, city_site::tiles_round};

/// In the order of `conquests.biq` GOOD, which the draws follow.
const LUXURIES: [Resource; 8] = [
    Resource::Wine,
    Resource::Furs,
    Resource::Dyes,
    Resource::Incense,
    Resource::Spice,
    Resource::Ivory,
    Resource::Silk,
    Resource::Gems,
];
const BONUSES: [Resource; 10] = [
    Resource::Whales,
    Resource::Game,
    Resource::Fish,
    Resource::Cattle,
    Resource::Wheat,
    Resource::Gold,
    Resource::Sugar,
    Resource::TropicalFruit,
    Resource::Oasis,
    Resource::Tobacco,
];
/// The least landmass for a luxury, and the one for its last resort.
const LARGE: usize = 75;
const SMALL: usize = 37;
/// A resource at sea has land among this many places round it.
const IN_REACH: usize = 21;

impl Land<'_> {
    pub(super) fn place_resources(&mut self) {
        let mut rng = self.rng(0x180e3);
        let order = rng.shuffled(self.tiles.len());
        for luxury in LUXURIES {
            self.place_luxury(luxury, &order, &mut rng);
        }
        for (resource, ratio) in RATIOS {
            let mut sites = order.iter();
            for _ in 0..self.target(resource, ratio) {
                self.place_next(resource, &mut sites);
            }
        }
        let mut sites = BONUSES.map(|_| order.iter());
        loop {
            let before = self.resource_count();
            for (bonus, sites) in BONUSES.into_iter().zip(&mut sites) {
                let sides = match terrain_weight(bonus) {
                    ..2 => 6,
                    2..4 => 4,
                    _ => 2,
                };
                if rng.below(sides) < 2 {
                    self.place_next(bonus, sites);
                }
            }
            let count = self.resource_count();
            if count == before || count >= self.tiles.len() / 32 {
                return;
            }
        }
    }

    /// Luxuries do not count toward the total.
    fn resource_count(&self) -> usize {
        let counted = |resource: Resource| !resource.is_luxury();
        self.tiles
            .iter()
            .filter(|t| t.resource.is_some_and(counted))
            .count()
    }

    fn target(&self, resource: Resource, ratio: usize) -> usize {
        appearance_target(self.g.civilization_count, ratio, terrain_weight(resource))
    }

    /// Takes the first place that fits. One that does not will not later.
    fn place_next(&mut self, resource: Resource, sites: &mut std::slice::Iter<usize>) {
        if let Some(&tile) = sites.find(|&&tile| self.may_hold(tile, resource, LARGE)) {
            self.tiles[tile].resource = Some(resource);
        }
    }

    /// All copies of a luxury lie on the landmass of the first, many of them
    /// side by side.
    fn place_luxury(&mut self, luxury: Resource, order: &[usize], rng: &mut Civ3Rng) {
        let ratio = 50 + rng.below(26) + rng.below(26);
        let target = self.target(luxury, ratio);
        let mut home = None;
        let mut placed = 0;
        while placed < target {
            let site = order.iter().enumerate().find_map(|(at, &tile)| {
                let least = if at + 1 < 2 * order.len() / 3 {
                    LARGE
                } else {
                    SMALL
                };
                (home.is_none_or(|home| home == self.masses.of(tile))
                    && self.may_hold(tile, luxury, least))
                .then_some((tile, least))
            });
            let Some((site, least)) = site else {
                return;
            };
            self.tiles[site].resource = Some(luxury);
            home = Some(self.masses.of(site));
            // This copy counts only after those beside it, so there may be one
            // more than the target.
            while placed < target && rng.below(2) == 0 {
                let beside = [1, 2, 3, 4, 5, 6, 7, 0]
                    .into_iter()
                    .filter_map(|direction| step(self.g, site, direction))
                    .find(|&tile| {
                        let same = |&near: &usize| self.tiles[near].resource == Some(luxury);
                        self.g.neighbors(tile).filter(same).count() < 3
                            && self.may_hold(tile, luxury, least)
                    });
                // With no room left, the draws still go on until one fails.
                if let Some(tile) = beside {
                    self.tiles[tile].resource = Some(luxury);
                    placed += 1;
                }
            }
            placed += 1;
        }
    }

    /// Whether a resource may lie here (`0x6031b0`). It minds only what is on
    /// the same landmass.
    fn may_hold(&self, tile: usize, resource: Resource, least: usize) -> bool {
        let here = &self.tiles[tile];
        let mass = self.masses.of(tile);
        if here.resource.is_some()
            || !here.terrain.resource_options().contains(&resource)
            || (resource.is_luxury() && self.masses.size(mass) < least)
        {
            return false;
        }
        let others = |steps| {
            let near = self.g.within(tile, steps);
            near.filter(|&near| self.masses.of(near) == mass)
                .filter_map(|near| self.tiles[near].resource)
        };
        if others(1).any(|other| other != resource || other.is_strategic()) {
            return false;
        }
        let far = 2 + self.margin();
        if resource.is_strategic() && others(far).any(|other| other == resource)
            || resource.is_luxury()
                && others(far).any(|other| other != resource && other.is_luxury())
        {
            return false;
        }
        !here.terrain.is_water()
            || tiles_round(self.g.wrap, self.g.wrap.position(tile), IN_REACH)
                .any(|(_, near)| !self.is_water(near))
    }

    pub(super) fn place_villages(&mut self) {
        let mut rng = self.rng(0x8ace);
        let count = self.tiles.len();
        for _ in 0..count / 32 {
            let tile = rng.map_index(count);
            if !self.is_water(tile)
                && self.tiles[tile].resource.is_none()
                && !self.g.within(tile, 3).any(|near| self.tiles[near].hut)
            {
                self.tiles[tile].hut = true;
            }
        }
    }

    /// The draw falls on the soil, so forests and hills take one too.
    pub(super) fn place_bonus_grassland(&mut self) {
        let mut rng = self.rng(0x8cf78);
        for tile in rng.shuffled(self.tiles.len()) {
            let tile = &mut self.tiles[tile];
            if tile.base_terrain == TerrainBase::Grassland
                && tile.resource.is_none()
                && rng.below(3) == 0
                && tile.terrain == Terrain::Grassland
            {
                tile.terrain = Terrain::GrasslandShield;
            }
        }
    }
}
