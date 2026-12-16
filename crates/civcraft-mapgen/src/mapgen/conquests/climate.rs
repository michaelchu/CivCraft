//! A biome for each lot (`0x6011a0`), then forests (`0x601ac0`).
use super::Land;
use super::fractal::{Edges, Fractal};
use crate::mapgen::{Climate, Temperature};
use crate::world::{Terrain, TerrainBase};

/// Biomes by how cold a place is, from 0 at the equator to 90 at a pole.
/// A band excludes both its ends.
struct Biomes {
    plains: [i32; 2],
    desert: [i32; 2],
    jungle_below: i32,
    tundra_above: i32,
    /// Tundra needs this latitude as well.
    tundra_latitude: i32,
    marsh_below: i32,
    /// Percent of marsh for each degree of nearness to water.
    marsh_by_water: i32,
    marsh_on_grass: i32,
    marsh_on_jungle: i32,
}

impl Biomes {
    fn new(climate: Climate, temperature: Temperature) -> Self {
        let (plains, desert, wet, marsh_on_grass, marsh_on_jungle) = match climate {
            Climate::Arid => ([12, 44], [13, 34], -1, 2, 7),
            Climate::Normal => ([14, 42], [17, 30], 0, 5, 10),
            Climate::Wet => ([16, 40], [20, 27], 2, 8, 15),
        };
        let (jungle, tundra_above, tundra_latitude, marsh_below, marsh_by_water) = match temperature
        {
            Temperature::Cool => (3, 35, 45, 10, 3),
            Temperature::Temperate => (4, 50, 60, 12, 5),
            Temperature::Warm => (5, 55, 65, 16, 7),
        };
        Self {
            plains,
            desert,
            jungle_below: jungle + wet,
            tundra_above,
            tundra_latitude,
            marsh_below,
            marsh_by_water,
            marsh_on_grass,
            marsh_on_jungle,
        }
    }

    /// The biome of a place, before marsh.
    fn at(&self, cold: i32, latitude: i32) -> Terrain {
        let within = |[low, high]: [i32; 2]| low < cold && cold < high;
        if cold < self.jungle_below {
            Terrain::Jungle
        } else if cold > self.tundra_above && latitude > self.tundra_latitude {
            Terrain::Tundra
        } else if within(self.desert) {
            Terrain::Desert
        } else if within(self.plains) {
            Terrain::Plains
        } else {
            Terrain::Grassland
        }
    }
}

fn is_raised(terrain: Terrain) -> bool {
    matches!(
        terrain,
        Terrain::Hills | Terrain::Mountains | Terrain::Volcano
    )
}

impl Land<'_> {
    pub(super) fn add_climate(&mut self, lots: &[Option<usize>]) {
        let biomes = Biomes::new(self.settings.climate, self.settings.temperature);
        let noise = Fractal::new(3, Edges::Poles, self.seed.wrapping_add(0x001e_1735));
        let mut rng = self.rng(0x000f_0ff3);
        let order = rng.shuffled(self.tiles.len());
        let mut done = vec![false; self.tiles.len()];
        for tile in order {
            if self.is_water(tile) {
                continue;
            }
            let (_, height) = self.size();
            let place = self.place(tile);
            let latitude = (height / 2 - place.1).abs() * 180 / height;
            let mut cold = latitude + (noise.sample(place, self.size()) - 128) * 30 / 256;
            let wet = |steps| self.g.within(tile, steps).any(|near| self.is_water(near));
            let water = i32::from(wet(1)) + i32::from(wet(2));
            cold += if (23..48).contains(&cold) {
                2 * water
            } else {
                -water
            };
            // Civ III draws here for a pine forest, which we do not tell apart.
            let pines = (biomes.tundra_above + biomes.jungle_below) / 2;
            if pines < cold && cold <= biomes.tundra_above {
                rng.draw();
            }
            if done[tile] {
                continue;
            }
            let mut biome = biomes.at(cold, latitude);
            let marsh = match biome {
                Terrain::Grassland => Some(biomes.marsh_on_grass),
                Terrain::Jungle => Some(biomes.marsh_on_jungle),
                _ => None,
            };
            if let Some(marsh) = marsh.filter(|_| cold < biomes.marsh_below)
                && (rng.below(100) as i32) < marsh + water * biomes.marsh_by_water
            {
                biome = Terrain::Marsh;
            }
            self.spread(biome, tile, lots, &mut done);
        }
        self.add_forests();
    }

    /// Gives the joined flat land of one lot a biome.
    fn spread(&mut self, biome: Terrain, first: usize, lots: &[Option<usize>], done: &mut [bool]) {
        done[first] = true;
        let mut found = vec![first];
        while let Some(tile) = found.pop() {
            if is_raised(self.tiles[tile].terrain) {
                continue;
            }
            self.set(tile, biome);
            for near in self.g.neighbors(tile) {
                if !done[near]
                    && self.masses.of(near) == self.masses.of(tile)
                    && lots[near] == lots[tile]
                    && !is_raised(self.tiles[near].terrain)
                {
                    done[near] = true;
                    found.push(near);
                }
            }
        }
    }

    fn add_forests(&mut self) {
        let noise = Fractal::new(5, Edges::Poles, self.seed.wrapping_add(0x0034_b59e));
        let least = noise.percentile(70);
        for tile in 0..self.tiles.len() {
            let terrain = self.tiles[tile].terrain;
            let bare = matches!(
                terrain,
                Terrain::Grassland | Terrain::Plains | Terrain::Tundra
            );
            let dry = 10 * i32::from(terrain == Terrain::Plains);
            if bare && noise.sample(self.place(tile), self.size()) - dry >= least {
                self.set(tile, Terrain::Forest);
            }
        }
        debug_assert!(self.tiles.iter().all(
            |tile| tile.terrain != Terrain::Forest || tile.base_terrain != TerrainBase::Desert
        ));
    }
}
