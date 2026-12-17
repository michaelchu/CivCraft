//! Resource and hut placement during world generation.

use crate::mapgen::{
    BoundedRandom, GeneratedTile, Generator, HutPlacementSettings, MapGenerationSettings, Terrain,
};

/// Visit each candidate once, with no preference for low map indices.
fn candidates(rng: &mut impl BoundedRandom, mut sites: Vec<usize>) -> Vec<usize> {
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
        let sites = (0..tiles.len())
            .filter(|&i| {
                let terrain = tiles[i].terrain;
                !reserved[i]
                    && !terrain.resource_options().is_empty()
                    && (!terrain.is_water()
                        || settings.ocean_resources
                        || self.near_safe_coast(tiles, i, settings))
            })
            .collect();
        for i in candidates(rng, sites) {
            if reserved[i] || rng.below(1000) >= settings.specials_per_thousand {
                continue;
            }
            let options = tiles[i].terrain.resource_options();
            tiles[i].resource = Some(options[rng.below(options.len() as i32) as usize]);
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

    pub(in crate::mapgen::genesis) fn place_map_huts<R: BoundedRandom>(
        &self,
        tiles: &mut [GeneratedTile],
        rng: &mut R,
        settings: MapGenerationSettings,
    ) {
        let target = settings.huts_per_thousand * tiles.len() as i32 / 1000;
        let mut reserved = vec![false; tiles.len()];
        let mut placed = 0;
        let mut sites = Vec::new();
        for (i, tile) in tiles.iter().enumerate() {
            if tile.hut {
                placed += 1;
                self.reserve_hut_area(i, &mut reserved);
            } else if hut_is_eligible(self, i, tile.terrain, settings.hut_placement) {
                sites.push(i);
            }
        }
        for i in candidates(rng, sites) {
            if placed >= target {
                break;
            }
            if reserved[i] {
                continue;
            }
            tiles[i].hut = true;
            placed += 1;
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
