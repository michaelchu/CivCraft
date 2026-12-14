//! Terrain, river, coast and seam fixtures.

use super::{
    Base, Building, HUMAN, ReviewFixture, Terrain, TerrainBase, UnitId, UnitKind,
    offset_native_by_map,
};
use crate::sim::CityId;

impl ReviewFixture<'_> {
    /// Controlled artwork cases: diagonal desert course, bends, forks and a
    /// lake with six distinct mouths on its perimeter.
    pub fn rivers(&mut self, fogged: bool) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.owner = None;
            tile.river = false;
            tile.river_edges = 0;
        }
        sim.clear_viewer_last_seen_owners();
        for dy in -7..=7 {
            for dx in -7..=7 {
                let (x, y) = offset_native_by_map(20, 24, dx, dy);
                let tile = sim.tile_mut(x, y);
                tile.terrain = Terrain::Desert;
                tile.base_terrain = TerrainBase::Desert;
                tile.river = false;
                tile.river_edges = 0;
                tile.resource = None;
                tile.hut = false;
                tile.road = false;
                tile.railroad = false;
                tile.irrigation = false;
                tile.farmland = false;
                tile.mine = false;
                tile.oil_well = false;
                tile.oil_platform = false;
                tile.pollution = false;
                tile.fallout = false;
                tile.base = None;
                tile.known_by.fill(true);
                sim.set_viewer_view_at(x, y, true, true);
            }
        }
        let at = |u, v| offset_native_by_map(20, 24, u, v);
        for (u, v) in [(-1, -1), (4, 0), (5, 4)]
            .into_iter()
            .chain((-4..=-2).flat_map(|u| (2..=4).map(move |v| (u, v))))
        {
            let (x, y) = at(u, v);
            let tile = sim.tile_mut(x, y);
            tile.terrain = Terrain::Lake;
            tile.base_terrain = TerrainBase::Coast;
        }

        // Each coordinate identifies the west tile of a junction. A unit
        // step along either map axis has two diagonal, reciprocal banks.
        // Drawing from tile-center flags instead creates point sprites.
        let paths: &[&[(i32, i32)]] = &[
            &[
                (-5, -4),
                (-4, -4),
                (-4, -3),
                (-3, -3),
                (-3, -2),
                (-2, -2),
                (-2, -1),
                (-1, -1),
            ],
            &[
                (1, -4),
                (2, -4),
                (2, -3),
                (2, -2),
                (3, -2),
                (3, -1),
                (3, 0),
                (4, 0),
            ],
            &[(2, 3), (3, 3), (4, 3), (4, 4), (5, 4)],
            &[(3, 5), (3, 4), (3, 3)],
            &[(-5, 0), (-5, 1), (-5, 2), (-4, 2)],
            &[(-3, 0), (-3, 1), (-3, 2), (-2, 2)],
            &[(0, 3), (-1, 3), (-2, 3), (-2, 4)],
            &[(-2, 7), (-2, 6), (-2, 5), (-3, 5)],
            &[(-4, 7), (-4, 6), (-4, 5), (-5, 5)],
            &[(-7, 4), (-6, 4), (-5, 4), (-5, 3)],
        ];
        for path in paths {
            for segment in path.windows(2) {
                let (u, v) = segment[0];
                let (x, y) = segment[1];
                let banks = match (x - u, y - v) {
                    (1, 0) | (-1, 0) => [(u.max(x), v - 1, 5), (u.max(x), v, 1)],
                    (0, 1) | (0, -1) => [(u + 1, v.min(y), 7), (u, v.min(y), 3)],
                    _ => unreachable!("nonadjacent review junctions"),
                };
                for (a, b, direction) in banks {
                    let (x, y) = at(a, b);
                    let tile = sim.tile_mut(x, y);
                    tile.river_edges |= 1 << direction;
                    tile.river = !tile.terrain.is_water();
                }
            }
        }
        if fogged {
            let (x, y) = offset_native_by_map(20, 24, -1, -1);
            let tile = sim.tile_mut(x, y);
            tile.known_by.set(HUMAN, false);
            sim.set_viewer_view_at(x, y, false, false);
            let (x, y) = offset_native_by_map(20, 24, 3, -1);
            sim.set_viewer_visible_at(x, y, false);
        }
        sim.clear_notifications();
        sim.add_event(
            "River artwork fixture: diagonal desert course, bends, forks and six lake outlets.",
        );
    }

    /// Reveals the generated map for visual inspection without changing any
    /// terrain, river flags, extras, RNG or starting positions.
    pub fn generated_river_focus(&mut self) -> Option<(i32, i32)> {
        let sim = &mut *self.0;
        let target = (0..sim.map_wrap.height())
            .flat_map(|y| (0..sim.map_wrap.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| sim.tile(x, y).river)
            .min_by_key(|&(x, y)| {
                let diagonal: Vec<_> = [(1, 1), (-1, -1)]
                    .into_iter()
                    .filter_map(|(dx, dy)| {
                        sim.map_wrap
                            .offset(x, y, dx, dy)
                            .map(|p| sim.tile(p.0, p.1))
                    })
                    .collect();
                let lake = diagonal.iter().any(|t| t.terrain == Terrain::Lake);
                let link = diagonal.iter().any(|t| t.terrain.is_water() || t.river);
                (
                    !link,
                    sim.tile(x, y).terrain != Terrain::Desert,
                    !lake,
                    y,
                    x,
                )
            });
        for tile in &mut sim.tiles {
            tile.known_by.set(HUMAN, true);
        }
        sim.set_viewer_view_everywhere(true, true);
        for index in 0..sim.tiles.len() {
            sim.remember_seat_owner(HUMAN, index);
        }
        target
    }

    /// Controlled combinations through the normal shared world/city renderer.
    pub fn terrain_layers(&mut self, layers: bool) -> Option<CityId> {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.base_terrain = TerrainBase::Grassland;
            tile.road = false;
            tile.railroad = false;
            tile.river = false;
            tile.river_edges = 0;
            tile.mine = false;
            tile.irrigation = false;
            tile.farmland = false;
            tile.oil_well = false;
            tile.oil_platform = false;
            tile.hut = false;
            tile.resource = None;
            tile.base = None;
            tile.pollution = false;
            tile.fallout = false;
            tile.owner = None;
            tile.known_by.fill(true);
        }
        sim.clear_viewer_last_seen_owners();
        sim.set_viewer_view_everywhere(true, true);
        if layers {
            for dx in -4..=4 {
                let (x, y) = offset_native_by_map(20, 24, dx, 0);
                let tile = sim.tile_mut(x, y);
                tile.river = true;
                tile.road = true;
                tile.irrigation = true;
                if dx < 0 {
                    tile.railroad = true;
                }
                if dx == 2 {
                    tile.base = Some(Base::Fortress);
                }
                if dx == -3 {
                    tile.mine = true;
                }
                if dx == -4 {
                    tile.hut = true;
                }
                if dx == -1 {
                    tile.fallout = true;
                }
            }
            sim.create_city(HUMAN, 20, 24);
            let city = sim.cities.last_mut().unwrap();
            city.name = "River Crossing".into();
            city.buildings.push(Building::CITY_WALLS);
            let id = city.id;
            sim.tile_mut(20, 24).pollution = true;
            sim.tile_mut(20, 24).irrigation = true;
            sim.tile_mut(20, 24).river = true;
            sim.tile_mut(20, 24).road = true;
            crate::sim::topology::rebuild_river_edges(sim.map_wrap, &mut sim.tiles);
            sim.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
            Some(id)
        } else {
            for dy in -4..=4 {
                for dx in -4..=4 {
                    let (x, y) = offset_native_by_map(20, 24, dx, dy);
                    let terrain = match (dx, dy) {
                        (_, -4..=-3) => {
                            if dx < 0 {
                                Terrain::Sea
                            } else {
                                Terrain::Glacier
                            }
                        }
                        (-4..=-2, -2..=0) => {
                            if (dx + dy) % 2 == 0 {
                                Terrain::Forest
                            } else {
                                Terrain::Jungle
                            }
                        }
                        (1..=4, -2..=0) => {
                            if dx % 2 == 0 {
                                Terrain::Mountains
                            } else {
                                Terrain::Hills
                            }
                        }
                        (_, 1..=4) => match dx {
                            -4..=-3 => Terrain::Desert,
                            -2..=-1 => Terrain::Plains,
                            0 => Terrain::Grassland,
                            1..=2 => Terrain::Marsh,
                            _ => Terrain::Tundra,
                        },
                        _ => Terrain::Grassland,
                    };
                    let tile = sim.tile_mut(x, y);
                    tile.terrain = terrain;
                    tile.base_terrain = match terrain {
                        Terrain::Glacier => TerrainBase::Ice,
                        Terrain::Coast | Terrain::Lake => TerrainBase::Coast,
                        Terrain::Sea => TerrainBase::Sea,
                        Terrain::Ocean => TerrainBase::Ocean,
                        Terrain::Desert | Terrain::FloodPlains => TerrainBase::Desert,
                        Terrain::Plains | Terrain::Hills | Terrain::Mountains => {
                            TerrainBase::Plains
                        }
                        Terrain::Tundra => TerrainBase::Tundra,
                        Terrain::Grassland | Terrain::GrasslandShield => TerrainBase::Grassland,
                        Terrain::Forest | Terrain::Jungle | Terrain::Marsh | Terrain::Volcano => {
                            TerrainBase::Grassland
                        }
                    };
                }
            }
            crate::sim::topology::rebuild_river_edges(sim.map_wrap, &mut sim.tiles);
            None
        }
    }

    pub fn terrain_biomes(&mut self) {
        let sim = &mut *self.0;
        // Rows of matching biome/feature pairs, including cold relief, for
        // selection QA. No campaign generation or simulation rule changes.
        for (dy, base) in [
            (-1, TerrainBase::Grassland),
            (1, TerrainBase::Plains),
            (3, TerrainBase::Tundra),
        ] {
            for (dx, terrain) in [
                (-3, Terrain::Forest),
                (-2, Terrain::Forest),
                (0, Terrain::Mountains),
                (2, Terrain::Volcano),
            ] {
                let (x, y) = offset_native_by_map(20, 24, dx, dy);
                let tile = sim.tile_mut(x, y);
                tile.terrain = terrain;
                tile.base_terrain = base;
            }
        }
    }

    /// Place every known resource in view for sprite review.
    pub fn resource_shadows(&mut self) {
        let sim = &mut *self.0;
        use crate::sim::Resource::*;

        ReviewFixture::new(sim).terrain_layers(false);
        let land_resources = [
            (Terrain::Mountains, Aluminum),
            (Terrain::Hills, Coal),
            (Terrain::Grassland, Horses),
            (Terrain::Mountains, Iron),
            (Terrain::Desert, Oil),
            (Terrain::Jungle, Rubber),
            (Terrain::Hills, Saltpeter),
            (Terrain::Mountains, Uranium),
            (Terrain::Jungle, Dyes),
            (Terrain::Forest, Furs),
            (Terrain::Jungle, Gems),
            (Terrain::Desert, Incense),
            (Terrain::Plains, Ivory),
            (Terrain::Forest, Silk),
            (Terrain::Marsh, Spice),
            (Terrain::Grassland, Wine),
            (Terrain::Grassland, Cattle),
            (Terrain::Mountains, Gold),
            (Terrain::Tundra, Game),
            (Terrain::Desert, Oasis),
            (Terrain::Jungle, Sugar),
            (Terrain::Grassland, Tobacco),
            (Terrain::Jungle, TropicalFruit),
            (Terrain::Plains, Wheat),
        ];
        for (index, (terrain, resource)) in land_resources.into_iter().enumerate() {
            let dx = index as i32 % 6 - 3;
            let dy = index as i32 / 6 - 2;
            let (x, y) = offset_native_by_map(20, 24, dx, dy);
            let tile = sim.tile_mut(x, y);
            tile.terrain = terrain;
            tile.base_terrain = match terrain {
                Terrain::Glacier => TerrainBase::Ice,
                Terrain::Coast | Terrain::Lake => TerrainBase::Coast,
                Terrain::Sea => TerrainBase::Sea,
                Terrain::Ocean => TerrainBase::Ocean,
                Terrain::Desert | Terrain::FloodPlains => TerrainBase::Desert,
                Terrain::Plains | Terrain::Hills | Terrain::Mountains => TerrainBase::Plains,
                Terrain::Tundra => TerrainBase::Tundra,
                Terrain::Grassland | Terrain::GrasslandShield => TerrainBase::Grassland,
                Terrain::Forest | Terrain::Jungle | Terrain::Marsh | Terrain::Volcano => {
                    TerrainBase::Grassland
                }
            };
            tile.resource = Some(resource);
        }

        // Give the ocean resources a broad, connected coastal sea so the
        // Whales and Fish do not look like they are sitting in a tiny pond.
        for dy in 1..=3 {
            for dx in 3..=6 {
                let (x, y) = offset_native_by_map(20, 24, dx, dy);
                sim.tile_mut(x, y).terrain = Terrain::Sea;
            }
        }
        for (dx, resource) in [(3, Fish), (4, Whales)] {
            let (x, y) = offset_native_by_map(20, 24, dx, 2);
            sim.tile_mut(x, y).resource = Some(resource);
        }
    }

    pub fn terrain_seams(&mut self) {
        let sim = &mut *self.0;
        ReviewFixture::new(sim).terrain_layers(false);
        let kinds = [
            Terrain::Coast,
            Terrain::Sea,
            Terrain::Ocean,
            Terrain::Lake,
            Terrain::Glacier,
            Terrain::Desert,
            Terrain::Plains,
            Terrain::Grassland,
            Terrain::GrasslandShield,
            Terrain::Forest,
            Terrain::Jungle,
            Terrain::Hills,
            Terrain::Mountains,
            Terrain::Marsh,
            Terrain::Tundra,
            Terrain::FloodPlains,
            Terrain::Volcano,
        ];
        for tile in 0..sim.tiles.len() {
            let (x, y) = (
                tile as i32 % sim.map_wrap.width(),
                tile as i32 / sim.map_wrap.width(),
            );
            sim.tiles[tile].terrain = kinds[((x / 4 + (y / 4) * 3) as usize) % kinds.len()];
        }
    }

    /// A controlled island with evenly spaced Civ III water-depth rings.
    /// This isolates atlas transitions from procedural coastline generation.
    ///
    /// UI review scene using Civ III water terrain art.
    pub fn water_depth_scene(&mut self) {
        let sim = &mut *self.0;
        ReviewFixture::new(sim).terrain_layers(false);
        for tile in 0..sim.tiles.len() {
            sim.tiles[tile].terrain = Terrain::Ocean;
        }
        for dy in -8i32..=8 {
            for dx in -8i32..=8 {
                let distance = crate::sim::topology::isohex_vector_distance(dx, dy);
                let terrain = match distance {
                    0..=3 => Terrain::Grassland,
                    4..=5 => Terrain::Coast,
                    6..=8 => Terrain::Sea,
                    _ => Terrain::Ocean,
                };
                let (x, y) = sim
                    .map_wrap
                    .offset(20, 24, dx, dy)
                    .expect("the water-depth bands stay inside the bounded map");
                sim.tile_mut(x, y).terrain = terrain;
            }
        }
    }

    pub fn ice_transitions(&mut self) {
        let sim = &mut *self.0;
        ReviewFixture::new(sim).terrain_layers(false);
        for dy in -8i32..=8 {
            for dx in -8i32..=8 {
                let (x, y) = offset_native_by_map(20, 24, dx, dy);
                let ground = if dx.abs() <= 2 && dy.abs() <= 2 {
                    Terrain::Glacier
                } else if dy < -2 {
                    Terrain::Desert
                } else if dx > 2 {
                    Terrain::Grassland
                } else if dy > 2 {
                    Terrain::Plains
                } else {
                    Terrain::Marsh
                };
                sim.tile_mut(x, y).terrain = ground;
            }
        }
    }

    pub fn wrap_seam(&mut self) -> UnitId {
        let sim = &mut *self.0;
        ReviewFixture::new(sim).terrain_layers(false);
        for (index, tile) in sim.tiles.iter_mut().enumerate() {
            let y = index as i32 / sim.map_wrap.width();
            tile.terrain = if y == 0 {
                Terrain::Tundra
            } else if y == sim.map_wrap.height() - 1 {
                Terrain::Desert
            } else {
                Terrain::Grassland
            };
            tile.owner = None;
        }
        sim.clear_viewer_last_seen_owners();
        sim.set_viewer_view_everywhere(true, true);
        ReviewFixture::new(sim).record_knowledge();
        sim.spawn_unit(HUMAN, UnitKind::Warrior, 12, 0)
    }
}
