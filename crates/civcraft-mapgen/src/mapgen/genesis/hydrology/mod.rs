//! Build the shelf and lake mask before routing rivers. Incision updates
//! tile altitudes before land classification reads the surrounding slopes.
mod drainage;
mod rivers;
use super::{GeneratedTile, Generator, Terrain, TerrainBase, climate::Weather, shores};
pub(super) use drainage::Drainage;
#[cfg(test)]
pub(super) use rivers::tests::validate;

pub(super) fn route(
    g: &Generator,
    elevation: &[f32],
    shore: i32,
    weather: &Weather,
) -> Vec<GeneratedTile> {
    let mut terrain: Vec<_> = elevation
        .iter()
        .map(|&z| {
            if z > 0. {
                Terrain::Grassland
            } else {
                Terrain::Ocean
            }
        })
        .collect();
    let lakes = g.finish_water(&mut terrain);
    shores::vary_shelves(g, &mut terrain, elevation);
    let mut tiles: Vec<_> = terrain
        .into_iter()
        .enumerate()
        .map(|(i, mut t)| {
            if g.is_polar_cap_tile(i) {
                t = Terrain::Ocean;
            }
            let base = match t {
                Terrain::Ocean => TerrainBase::Ocean,
                Terrain::Sea => TerrainBase::Sea,
                Terrain::Coast => TerrainBase::Coast,
                _ => TerrainBase::Grassland,
            };
            let altitude = if t.is_water() {
                shore - 1 + (elevation[i] * (shore - 1) as f32) as i32
            } else {
                shore + 1 + (elevation[i] * (999 - shore) as f32) as i32
            };
            GeneratedTile {
                terrain: t,
                base_terrain: base,
                altitude,
                river: false,
                river_edges: 0,
                hut: false,
                resource: None,
            }
        })
        .collect();
    rivers::route(g, &mut tiles, &weather.rain, shore, &lakes);

    tiles
}
impl Generator {
    /// Return the inland lake tiles so drainage can distinguish them from
    /// open water even though both use the same Coast terrain.
    pub(in crate::mapgen) fn finish_water(&self, terrain: &mut [Terrain]) -> Vec<usize> {
        // OpenCiv3's FixContinentalShelf pass converts water next to land to
        // Coast, then converts Ocean next to Coast to Sea. It preserves the
        // generator's initial depth classes beyond those two shelf rules.
        // This is an implementation reference; Civ III's original internal
        // algorithm is not documented in the manual.
        for tile in 0..terrain.len() {
            if !matches!(terrain[tile], Terrain::Sea | Terrain::Ocean) {
                continue;
            }
            if self.neighbors(tile).any(|next| !terrain[next].is_water()) {
                terrain[tile] = Terrain::Coast;
            }
        }
        for tile in 0..terrain.len() {
            if terrain[tile] == Terrain::Ocean
                && self
                    .neighbors(tile)
                    .any(|next| terrain[next] == Terrain::Coast)
            {
                terrain[tile] = Terrain::Sea;
            }
        }

        self.finish_lakes(terrain)
    }

    fn finish_lakes(&self, terrain: &mut [Terrain]) -> Vec<usize> {
        let mut lakes = Vec::new();
        let mut landmass = vec![None; self.wrap.tile_count()];
        for (id, group) in self.components(terrain, false).into_iter().enumerate() {
            for tile in group {
                landmass[tile] = Some(id);
            }
        }
        for basin in self
            .components(terrain, true)
            .into_iter()
            .filter(|group| group.len() <= 14)
        {
            let mut shore = basin
                .iter()
                .flat_map(|&tile| self.neighbors(tile))
                .filter_map(|tile| landmass[tile]);
            if let Some(continent) = shore.next()
                && shore.all(|id| id == continent)
            {
                for tile in basin {
                    // Civ III uses Coast for small inland water bodies; Lake
                    // is retained only to load older CivCraft saves.
                    terrain[tile] = Terrain::Coast;
                    lakes.push(tile);
                }
            }
        }
        lakes
    }
}
