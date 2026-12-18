//! Resource and hut placement during world generation.

use crate::mapgen::{
    BoundedRandom, GeneratedTile, Generator, HutPlacementSettings, MapGenerationSettings, Terrain,
};

/// Visit each candidate once, with no preference for low map indices.
fn candidates(rng: &mut impl BoundedRandom, count: usize) -> Vec<usize> {
    let mut sites: Vec<_> = (0..count).collect();
    for i in 0..sites.len() {
        let offset = rng.below((sites.len() - i) as i32) as usize;
        sites.swap(i, i + offset);
    }
    sites
}

fn hut_is_eligible(
    generator: &Generator,
    tile: usize,
    terrain: Terrain,
    settings: HutPlacementSettings,
) -> bool {
    if settings.land_only && terrain.is_water() {
        return false;
    }
    let (_, y) = generator.wrap.position(tile);
    let signed_latitude = 1000 - 2000 * y / (generator.wrap.height() - 1);
    (settings.minimum_latitude..=settings.maximum_latitude).contains(&signed_latitude)
}

impl Generator {
    /// The radius-one scan includes the tile itself. Resource placement
    /// visits every tile, so avoid storing a sight footprint for each one.
    fn resource_neighborhood(&self, tile: usize) -> impl Iterator<Item = usize> + use<> {
        std::iter::once(tile).chain(self.neighbors(tile))
    }

    pub(in crate::mapgen::genesis) fn place_map_resources<R: BoundedRandom>(
        &self,
        tiles: &mut [GeneratedTile],
        rng: &mut R,
        settings: MapGenerationSettings,
    ) {
        // Reserve neighbors only when a resource is present. Account for
        // pre-existing resources before consuming the first chance roll.
        let mut reserved = vec![false; tiles.len()];
        for (i, tile) in tiles.iter().enumerate() {
            if tile.resource.is_some() {
                for j in self.resource_neighborhood(i) {
                    reserved[j] = true;
                }
            }
        }
        // Shuffle the whole grid. The roll belongs to a coordinate even
        // if another deposit blocks it or its terrain no longer qualifies.
        for i in candidates(rng, tiles.len()) {
            let terrain = tiles[i].terrain;
            let options = terrain.resource_options();
            let chance = rng.below(1000);
            // MapRng skips draws with fewer than two outcomes.
            let choice = rng.below(options.len().max(2) as i32) as usize;
            if chance >= settings.specials_per_thousand
                || reserved[i]
                || options.is_empty()
                || (terrain.is_water()
                    && !settings.ocean_resources
                    && !self.near_safe_coast(tiles, i, settings))
            {
                continue;
            }
            tiles[i].resource = Some(options[choice % options.len()]);
            for neighbor in self.resource_neighborhood(i) {
                reserved[neighbor] = true;
            }
        }
    }

    fn near_safe_coast(
        &self,
        tiles: &[GeneratedTile],
        tile: usize,
        settings: MapGenerationSettings,
    ) -> bool {
        self.resource_neighborhood(tile).any(|neighbor| {
            // Land is always safe.
            !settings
                .ocean_depths
                .unsafe_coast_for_terrain(tiles[neighbor].terrain)
                .unwrap_or(false)
        })
    }

    /// Place villages using Conquests `0x601fd0`'s whole-map attempt budget:
    /// draw `huts_per_thousand * tile_count / 1000` candidate sites across the
    /// entire map, letting water, resource tiles and radius-3 spacing consume
    /// attempts rather than packing the whole budget onto land.
    pub(in crate::mapgen::genesis) fn place_map_huts<R: BoundedRandom>(
        &self,
        tiles: &mut [GeneratedTile],
        rng: &mut R,
        settings: MapGenerationSettings,
    ) {
        let attempts = (settings.huts_per_thousand * tiles.len() as i32 / 1000).max(0) as usize;
        let mut reserved = vec![false; tiles.len()];
        for (i, tile) in tiles.iter().enumerate() {
            if tile.hut {
                self.reserve_hut_area(i, &mut reserved);
            }
        }
        for i in candidates(rng, tiles.len()).into_iter().take(attempts) {
            if reserved[i]
                || tiles[i].resource.is_some()
                || !hut_is_eligible(self, i, tiles[i].terrain, settings.hut_placement)
            {
                continue;
            }
            tiles[i].hut = true;
            self.reserve_hut_area(i, &mut reserved);
        }
    }

    fn reserve_hut_area(&self, pick: usize, reserved: &mut [bool]) {
        // Hut placement is a one-off scan. Don't retain these neighborhoods
        // in the gameplay sight cache across successive worlds.
        let (x, y) = self.wrap.position(pick);
        for (nx, ny, _) in self.wrap.tiles_within_steps(x, y, 3) {
            reserved[self.wrap.index(nx, ny)] = true;
        }
    }
}

#[cfg(test)]
mod tests;
