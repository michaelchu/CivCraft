//! City, religion and settlement fixtures.

use super::{
    Base, Building, CityId, HUMAN, ReviewFixture, Tech, Terrain, TerrainBase, UnitKind,
    offset_native_by_map,
};

impl ReviewFixture<'_> {
    pub fn religion(&mut self, city: CityId) {
        if !self.0.has_tech(HUMAN, Tech::MYSTICISM) {
            self.0.players[HUMAN].known.push(Tech::MYSTICISM);
        }
        assert!(self.0.found_religion(HUMAN, city.get(), 1));
    }

    /// Farmland, oil works and both airfields on open ground, with irrigation
    /// and a mine beside them to compare.
    pub fn improvements(&mut self) {
        ReviewFixture::new(self.0).terrain_layers(false);
        let sim = &mut self.0;
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.base_terrain = TerrainBase::Grassland;
            tile.river = false;
            tile.river_edges = 0;
            tile.road = false;
        }
        let mut set = |dx, dy, change: fn(&mut crate::sim::Tile)| {
            let (x, y) = offset_native_by_map(20, 24, dx, dy);
            change(sim.tile_mut(x, y));
        };
        set(-2, -1, |tile| tile.irrigation = true);
        set(0, -1, |tile| tile.farmland = true);
        set(2, -1, |tile| tile.mine = true);
        set(-2, 1, |tile| tile.oil_well = true);
        set(0, 1, |tile| {
            tile.terrain = Terrain::Coast;
            tile.base_terrain = TerrainBase::Coast;
            tile.oil_platform = true;
        });
        set(2, 1, |tile| tile.base = Some(Base::Airstrip));
        set(0, 3, |tile| tile.base = Some(Base::Airbase));
    }

    /// A second city of ours two tiles east of `city`, working a tile the
    /// two cities share, so `city`'s screen shows Civ III's dark border on a
    /// tile another city is working. Returns that shared tile.
    pub fn shared_city_tiles(&mut self, city: u32) -> (i32, i32) {
        let sim = &mut *self.0;
        let (cx, cy) = sim.city_by_id(city).map(|c| (c.x, c.y)).unwrap();
        // Two native columns east: just outside the radius, which reaches
        // only one tile along the city's own row.
        let (nx, ny) = (cx + 2, cy);
        let shared = sim
            .map_city_radius_at(cx, cy)
            .find_map(|(dx, dy, x, y)| ((dx, dy) == (3, -1)).then_some((x, y)))
            .expect("the radius reaches the tile between the cities");
        sim.units.retain(|unit| (unit.x, unit.y) != (nx, ny));
        for at in [(nx, ny), shared] {
            let tile = sim.tile_mut(at.0, at.1);
            tile.terrain = Terrain::Grassland;
            tile.base_terrain = TerrainBase::Grassland;
            tile.hut = false;
            tile.owner = Some(HUMAN);
        }
        sim.create_city(HUMAN, nx, ny);
        let neighbor = sim.cities.last_mut().unwrap();
        assert_eq!((neighbor.x, neighbor.y), (nx, ny), "neighbor city founded");
        neighbor.name = "Antium".into();
        neighbor.size = 1;
        neighbor.specialists = [0, 0, 0];
        neighbor.worked_tiles = vec![shared];
        let reviewed = sim.cities.iter_mut().find(|c| c.id == city).unwrap();
        if let Some(index) = reviewed.worked_tiles.iter().position(|&at| at == shared) {
            reviewed.worked_tiles.remove(index);
            *reviewed.entertainers_mut() += 1;
        }
        sim.tile_mut(shared.0, shared.1).owner = Some(HUMAN);
        shared
    }

    /// A city of ours that disease has just struck.
    pub fn outbreak(&mut self) {
        self.sprite_gaps();
        let sim = &mut self.0;
        sim.units.clear();
        let at = offset_native_by_map(20, 24, 0, -2);
        let city_id = sim
            .cities
            .iter()
            .find(|city| (city.x, city.y) == at)
            .expect("the sprite-gap fixture has a city there")
            .id;
        sim.outbreaks.report(crate::sim::Outbreak {
            city_id,
            terrain: Terrain::Jungle,
        });
    }

    /// Two cities start We Love the King Day and the second one's then ends,
    /// leaving three reports and fireworks over the first.
    pub fn celebrations(&mut self) {
        self.sprite_gaps();
        let sim = &mut self.0;
        sim.enable_visual_events();
        sim.record_celebration(0, true);
        sim.record_celebration(1, true);
        sim.record_celebration(1, false);
    }

    /// A rival city we have just taken, with ruins of each size nearby.
    pub fn captured_city(&mut self) {
        self.sprite_gaps();
        let sim = &mut self.0;
        sim.units.clear();
        for (dx, size) in [(-2, 0), (0, 1), (2, 2)] {
            let at = offset_native_by_map(20, 24, dx, 1);
            sim.tile_mut(at.0, at.1).hut = false;
            sim.conquests.ruins.insert(at, size);
        }
        let at = offset_native_by_map(20, 24, 3, -2);
        let id = sim
            .cities
            .iter()
            .find(|city| (city.x, city.y) == at)
            .expect("the sprite-gap fixture has a city there")
            .id;
        sim.dispose_of_captured_city(id, HUMAN, 1, 137);
    }

    /// Cities of several sizes, the first of them full of wonders.
    pub fn great_cities(&mut self) {
        use crate::rules::{Building, Genus};
        let sim = &mut self.0;
        for owner in 0..5 {
            if sim.cities.iter().any(|city| city.owner == owner) {
                continue;
            }
            let spot = (5..sim.map_wrap.height() - 5)
                .flat_map(|y| (0..60).map(move |x| (x, y)))
                .find(|&(x, y)| {
                    sim.tiles[sim.map_wrap.index(x, y)].terrain == Terrain::Grassland
                        && sim
                            .cities
                            .iter()
                            .all(|city| (city.x - x).abs() + (city.y - y).abs() > 6)
                });
            if let Some((x, y)) = spot {
                sim.create_city(owner, x, y);
            }
        }
        let wonders: Vec<Building> = Building::all()
            .filter(|building| {
                matches!(
                    building.data().genus,
                    Genus::GreatWonder | Genus::SmallWonder
                )
            })
            .collect();
        for (place, city) in sim.cities.iter_mut().enumerate() {
            city.size = 25 - 5 * place.min(4) as i32;
            city.history = 5000 - 1000 * place.min(4) as i32;
        }
        sim.cities[0].buildings.extend(wonders.iter().take(14));
        if let Some(city) = sim.cities.get_mut(1) {
            city.buildings.extend(wonders.iter().skip(14).take(2));
        }
    }

    /// Four cultural sheets currently represented by the playable roster,
    /// with one city in each supported population band per style.
    ///
    /// UI review scene using Civ III city art.
    pub fn city_sprites(&mut self) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.base_terrain = TerrainBase::Grassland;
            tile.resource = None;
            tile.hut = false;
            tile.base = None;
            tile.owner = None;
            tile.seen = true;
            tile.visible = true;
        }
        let styles = [
            (0, "Roman"),
            (1, "European"),
            (2, "Middle Eastern"),
            (4, "Asian"),
        ];
        for (row, (owner, style)) in styles.into_iter().enumerate() {
            sim.players[owner].known.clear();
            for (col, (size, band)) in [(3, "Small"), (9, "Medium"), (15, "Large")]
                .into_iter()
                .enumerate()
            {
                let x = 15 + col as i32 * 5;
                let y = 17 + row as i32 * 6;
                sim.create_city(owner, x, y);
                let city = sim.cities.last_mut().unwrap();
                city.size = size;
                city.name = format!("{style} {band}");
            }
        }
        sim.reconcile_city_workers();
        sim.refresh_visibility();
        for tile in &mut sim.tiles {
            tile.seen = true;
            tile.visible = true;
        }
    }

    pub fn city_appearance(&mut self) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        for y in 18..=29 {
            for x in 15..=25 {
                let tile = sim.tile_mut(x, y);
                tile.terrain = Terrain::Grassland;
                tile.resource = None;
                tile.hut = false;
                tile.base = None;
                tile.owner = None;
                tile.seen = true;
                tile.visible = true;
            }
        }
        for (owner, x, y, size, name, tech, walls) in [
            (0, 17, 21, 4, "Classical", None, false),
            (1, 22, 21, 5, "Walled Classical", None, true),
            (2, 17, 27, 9, "Industrial", Some(Tech::STEAM_POWER), false),
            (
                3,
                22,
                27,
                17,
                "Modern disorder",
                Some(Tech::SUPERCONDUCTOR),
                true,
            ),
        ] {
            sim.players[owner].known.clear();
            if let Some(tech) = tech {
                sim.players[owner].known.push(tech);
            }
            sim.create_city(owner, x, y);
            let c = sim.cities.last_mut().unwrap();
            c.size = size;
            c.name = name.into();
            if walls {
                c.buildings.push(Building::CITY_WALLS);
            }
            if owner != 3 {
                c.buildings.push(Building::SHAKESPEARES_THEATER);
            }
            sim.spawn_unit(owner, UnitKind::Warrior, x, y);
        }
        sim.reconcile_city_workers();
        sim.refresh_visibility();
        for tile in &mut sim.tiles {
            tile.seen = true;
            tile.visible = true;
        }
    }
}
