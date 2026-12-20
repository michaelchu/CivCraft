//! Fresh water where there is none (`0x5fcf50`), and the last touches to
//! shores and soils.
use super::{Land, Masses};
use crate::mapgen::grid::step;
use crate::world::{Terrain, TerrainBase};

/// A landmass of this size gets fresh water.
const LARGE: usize = 75;

impl Land<'_> {
    fn is_irrigable(&self, tile: usize) -> bool {
        matches!(
            self.tiles[tile].terrain,
            Terrain::Desert | Terrain::Plains | Terrain::Grassland | Terrain::FloodPlains
        )
    }

    /// One tile of water on each large landmass whose fields have no lake.
    pub(super) fn add_lakes(&mut self) {
        let order = self.rng(0x7c0).skip(3).shuffled(self.tiles.len());
        for mass in 0..self.masses.count() {
            if self.masses.land(mass).is_none_or(|size| size < LARGE) {
                continue;
            }
            let here = || {
                let on = |&&tile: &&usize| self.masses.of(tile) == mass;
                order.iter().filter(on).copied()
            };
            if here().any(|tile| {
                self.is_irrigable(tile)
                    && self.g.neighbors(tile).any(|near| self.masses.is_lake(near))
            }) {
                continue;
            }
            let around = |tile, fits: &dyn Fn(usize) -> bool| self.g.within(tile, 1).all(fits);
            let lake = here()
                .find(|&tile| around(tile, &|near| self.is_irrigable(near)))
                .or_else(|| here().find(|&tile| around(tile, &|near| !self.is_water(near))));
            if let Some(tile) = lake {
                self.set(tile, Terrain::Coast);
            }
        }
        self.masses = Masses::new(self.g.wrap, &self.tiles);
    }

    pub(super) fn smooth(&mut self) {
        self.smooth_tundra();
        self.part_soils();
    }

    /// Tundra gives way beside desert and plains, and all water against the
    /// land is coast.
    fn smooth_tundra(&mut self) {
        for tile in 0..self.tiles.len() {
            let land = |near: &usize| !self.is_water(*near);
            let mut near = self.g.neighbors(tile).filter(land);
            let soil = |near: usize| self.tiles[near].base_terrain;
            match self.tiles[tile].base_terrain {
                TerrainBase::Tundra
                    if near.any(|near| {
                        matches!(soil(near), TerrainBase::Desert | TerrainBase::Plains)
                    }) =>
                {
                    self.tiles[tile].base_terrain = TerrainBase::Grassland;
                    if self.tiles[tile].terrain == Terrain::Tundra {
                        self.tiles[tile].terrain = Terrain::Grassland;
                    }
                }
                TerrainBase::Sea | TerrainBase::Ocean if near.next().is_some() => {
                    self.set(tile, Terrain::Coast);
                }
                _ => {}
            }
        }
    }

    /// No four soils meet: the art has no tile for it (`0x5fbb90`). The tile
    /// south of the corner takes the soil of one beside it, and loses what
    /// stood on it.
    pub(super) fn part_soils(&mut self) {
        let mut redrawn = false;
        for tile in 0..self.tiles.len() {
            let [north, east, west] = [0, 1, 7].map(|way| step(self.g, tile, way));
            let soil = |tile: Option<usize>| {
                tile.map_or(TerrainBase::Coast, |tile| self.tiles[tile].base_terrain)
            };
            let soils = [north, west, east, Some(tile)].map(soil);
            if (1..4).any(|at| soils[..at].contains(&soils[at])) {
                continue;
            }
            let (_, row) = self.place(tile);
            let beside = if row % 2 == 1 {
                [east, west]
            } else {
                [west, east]
            };
            let alike = |&near: &usize| self.is_water(near) == self.is_water(tile);
            if let Some(near) = beside.into_iter().flatten().find(alike) {
                self.lay(tile, self.tiles[near].base_terrain);
            } else if let Some(north) = north {
                self.lay(tile, self.tiles[north].base_terrain);
                if let Some(south) = step(self.g, tile, 4).filter(|&at| self.is_water(at)) {
                    self.set(south, Terrain::Coast);
                }
                redrawn = true;
            }
        }
        if redrawn {
            self.masses = Masses::new(self.g.wrap, &self.tiles);
        }
    }

    fn lay(&mut self, tile: usize, soil: TerrainBase) {
        let terrain = match soil {
            TerrainBase::Desert if self.turns_past(tile) => Terrain::FloodPlains,
            TerrainBase::Desert => Terrain::Desert,
            TerrainBase::Plains => Terrain::Plains,
            TerrainBase::Tundra => Terrain::Tundra,
            TerrainBase::Coast => Terrain::Coast,
            TerrainBase::Sea => Terrain::Sea,
            TerrainBase::Ocean => Terrain::Ocean,
            TerrainBase::Grassland | TerrainBase::Ice => Terrain::Grassland,
        };
        self.set(tile, terrain);
    }
}
