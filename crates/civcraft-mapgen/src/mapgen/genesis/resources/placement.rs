//! Resource and hut placement during world generation.

use crate::mapgen::{
    BoundedRandom, GeneratedTile, Generator, HutPlacementSettings, MapGenerationSettings,
    OceanDepthSettings, Terrain, TerrainMapgenProperties, random_tile,
};
use crate::world::Resource;

/// Freeciv's `pick_resource` is reservoir sampling over positive resource
/// weights. CivCraft keeps its Civ III candidate catalog, with equal weights
/// until that catalog supplies explicit weights of its own.
fn pick_weighted_resource<R, I>(resources: I, rng: &mut R) -> Option<Resource>
where
    R: BoundedRandom,
    I: IntoIterator<Item = (Resource, i32)>,
{
    let mut total_weight = 0;
    let mut selected = None;
    for (resource, weight) in resources {
        if weight <= 0 {
            continue;
        }
        total_weight += weight;
        if weight > rng.below(total_weight) {
            selected = Some(resource);
        }
    }
    selected
}

fn pick_equal_weight_resource<R: BoundedRandom>(
    resources: &[Resource],
    rng: &mut R,
) -> Option<Resource> {
    pick_weighted_resource(resources.iter().copied().map(|resource| (resource, 1)), rng)
}

/// Uses the civ2civ3 unsafe-coast rule applied to Civ III terrain identities.
fn terrain_is_unsafe_coast(
    terrain: Terrain,
    ocean_depths: OceanDepthSettings,
    terrain_properties: &[TerrainMapgenProperties],
) -> bool {
    if let Some(unsafe_coast) = ocean_depths.unsafe_coast_for_terrain(terrain) {
        return unsafe_coast;
    }
    crate::mapgen::terrain::start_scoring_properties(terrain, terrain_properties)
        .map(|(properties, _)| properties.unsafe_coast)
        .unwrap_or(false)
}

/// Follows Freeciv's hut placement eligibility.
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
    // CivCraft has no independent latitude-bound settings. Its current world
    // model uses Freeciv's full -1000..=1000 range on the bounded Y axis.
    let signed_latitude = 1000 - 2000 * y / (generator.wrap.height() - 1);
    (settings.minimum_latitude..=settings.maximum_latitude).contains(&signed_latitude)
}

impl Generator {
    /// The radius-one scan includes the tile itself. Resource placement
    /// visits every tile, so avoid storing a sight footprint for each one.
    fn resource_neighborhood(&self, tile: usize) -> impl Iterator<Item = usize> + use<> {
        std::iter::once(tile).chain(self.neighbors(tile))
    }

    /// Follows Freeciv's resource placement.
    pub(in crate::mapgen::genesis) fn place_map_resources<R: BoundedRandom>(
        &self,
        tiles: &mut [GeneratedTile],
        rng: &mut R,
        settings: MapGenerationSettings,
        terrain_properties: &[TerrainMapgenProperties],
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
        for tile in 0..tiles.len() {
            if reserved[tile] {
                continue;
            }
            if rng.below(1000) >= settings.specials_per_thousand {
                continue;
            }

            // This intentionally follows the chance roll. Freeciv consumes a
            // roll for unsafe ocean tiles before rejecting their resources.
            if tiles[tile].terrain.is_water()
                && !settings.ocean_resources
                && !self.near_safe_coast(tiles, tile, settings, terrain_properties)
            {
                continue;
            }

            if let Some(resource) =
                pick_equal_weight_resource(tiles[tile].terrain.resource_options(), rng)
            {
                tiles[tile].resource = Some(resource);
                for j in self.resource_neighborhood(tile) {
                    reserved[j] = true;
                }
            }
        }
    }

    /// Follows Freeciv's safe-coast adjacency test.
    fn near_safe_coast(
        &self,
        tiles: &[GeneratedTile],
        tile: usize,
        settings: MapGenerationSettings,
        terrain_properties: &[TerrainMapgenProperties],
    ) -> bool {
        self.resource_neighborhood(tile).any(|neighbor| {
            !terrain_is_unsafe_coast(
                tiles[neighbor].terrain,
                settings.ocean_depths,
                terrain_properties,
            )
        })
    }

    /// Follows Freeciv's hut placement.
    pub(in crate::mapgen::genesis) fn place_map_huts<R: BoundedRandom>(
        &self,
        tiles: &mut [GeneratedTile],
        rng: &mut R,
        settings: MapGenerationSettings,
        starters: &[Terrain],
    ) {
        // Preserve enough legal starts even when island quotas fail on scarce land.
        let site = |i, t: &GeneratedTile| {
            super::super::starts::start_row(self, i) && !t.hut && starters.contains(&t.terrain)
        };
        let mut free_sites = tiles
            .iter()
            .enumerate()
            .filter(|&(i, t)| site(i, t))
            .count();
        let mut remaining = settings.huts_per_thousand * self.wrap.tile_count() as i32 / 1000;
        let mut reserved = vec![false; self.wrap.tile_count()];
        for _ in 0..self.wrap.tile_count() * 2 {
            if remaining <= 0 {
                break;
            }
            let Some(pick) = random_tile(self.wrap.tile_count(), rng, |tile| !reserved[tile])
            else {
                break;
            };
            // Freeciv consumes one hut attempt even when no generated Hut
            // extra is eligible on the chosen tile, then reserves the region.
            remaining -= 1;
            let uses_site = site(pick, &tiles[pick]);
            if (!uses_site || free_sites > self.civilization_count)
                && hut_is_eligible(self, pick, tiles[pick].terrain, settings.hut_placement)
            {
                free_sites -= usize::from(uses_site);
                // C2C3 has one generated Hut extra. `rand_extra_for_tile()`
                // still calls `fc_rand(1)`, which returns zero without
                // advancing the source RNG state.
                let _hut_option = rng.below(1);
                tiles[pick].hut = true;
            }
            self.reserve_hut_area(pick, &mut reserved);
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
