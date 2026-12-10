//! Map knowledge, fog, border and route fixtures.

use super::{
    Building, HUMAN, ReviewFixture, ReviewState, Tech, Terrain, TerrainBase, UnitId, UnitKind,
    offset_native_by_map,
};

impl ReviewFixture<'_> {
    /// Gallery scenario: a city and its road are remembered while changes to
    /// the live tile and city remain hidden until the scout returns.
    pub fn observed_map(&mut self) -> (UnitId, (i32, i32)) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        sim.observed_map = Default::default();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.road = false;
            tile.railroad = false;
            tile.irrigation = false;
            tile.farmland = false;
            tile.mine = false;
            tile.hut = false;
            tile.resource = None;
            tile.river = false;
            tile.base = None;
            tile.owner = None;
            tile.seen = false;
            tile.visible = false;
            tile.known_by.fill(false);
        }
        sim.players[1].known.clear();
        sim.create_city(1, 20, 24);
        let c = sim.cities.last_mut().unwrap();
        c.name = "Remembered Athens".into();
        c.size = 5;
        c.buildings.push(Building::CITY_WALLS);
        let scout = sim.spawn_unit(HUMAN, UnitKind::Explorer, 19, 24);
        sim.tile_mut(20, 24).road = true;
        sim.tile_mut(19, 23).terrain = Terrain::Forest;
        sim.refresh_visibility();
        let unit = sim.units.iter_mut().find(|u| u.id == scout).unwrap();
        unit.x = 4;
        unit.y = 24;
        sim.refresh_visibility();
        let c = sim.cities.last_mut().unwrap();
        c.name = "Rebuilt Athens".into();
        c.size = 13;
        c.buildings.retain(|b| *b != Building::CITY_WALLS);
        sim.players[1].known.push(Tech::ROCKETRY);
        sim.tile_mut(20, 24).road = false;
        sim.tile_mut(20, 24).railroad = false;
        sim.tile_mut(20, 24).terrain = Terrain::Desert;
        sim.tile_mut(20, 24).irrigation = true;
        sim.tile_mut(19, 23).terrain = Terrain::Hills;
        sim.refresh_visibility();
        (UnitId::new(scout), (20, 24))
    }

    pub fn reobserve_map(&mut self) {
        let sim = &mut *self.0;
        let viewer = sim.viewer();
        let unit = sim.units.iter_mut().find(|u| u.owner == viewer).unwrap();
        unit.x = 19;
        unit.y = 24;
        sim.refresh_visibility();
    }

    /// Isolated visual fixture for the two sides of a shared national boundary.
    pub fn touching_borders(&mut self) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        for (owner, dx, name) in [(HUMAN, -2, "Rome"), (1, 2, "Athens")] {
            let (x, y) = offset_native_by_map(20, 24, dx, 0);
            sim.tile_mut(x, y).terrain = Terrain::Grassland;
            sim.create_city(owner, x, y);
            sim.cities.last_mut().unwrap().name = name.into();
        }
        for tile in &mut sim.tiles {
            tile.owner = None;
            tile.last_seen_owner = None;
        }
        for dy in -4..=4 {
            for dx in -4..=4 {
                let (x, y) = offset_native_by_map(20, 24, dx, dy);
                let tile = sim.tile_mut(x, y);
                tile.terrain = Terrain::Grassland;
                tile.river = false;
                tile.owner = Some(if dx <= 0 { HUMAN } else { 1 });
                tile.last_seen_owner = tile.owner;
                tile.seen = true;
                tile.visible = true;
                tile.known_by.fill(true);
            }
        }
    }

    pub fn fog(&mut self) -> UnitId {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.base_terrain = TerrainBase::Grassland;
            tile.altitude = 0;
            tile.hut = false;
            tile.river = false;
            tile.river_edges = 0;
            tile.resource = None;
            tile.road = false;
            tile.railroad = false;
            tile.irrigation = false;
            tile.farmland = false;
            tile.pollution = false;
            tile.fallout = false;
            tile.base = None;
            tile.mine = false;
            tile.oil_well = false;
            tile.oil_platform = false;
            tile.seen = false;
            tile.visible = false;
            tile.owner = None;
            tile.border_city = None;
            tile.last_seen_owner = None;
            tile.stealth_visible = false;
        }
        let id = sim.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        sim.refresh_visibility();
        for y in 0..sim.map_wrap.height() {
            for x in 0..sim.map_wrap.width() {
                let distance = sim.map_wrap.step_distance(x, y, 20, 24);
                let tile = sim.tile_mut(x, y);
                tile.seen = distance <= 6;
                tile.visible = distance <= 3;
                tile.known_by.set(HUMAN, tile.seen);
            }
        }
        UnitId::new(id)
    }

    /// Staged gallery knowledge is explicit and isolated from campaign sight.
    /// Freeze the staged art for remembered cells as if the fixture had been seen.
    pub fn record_knowledge(&mut self) {
        let sim = &mut *self.0;
        let visible: Vec<Vec<bool>> = (0..sim.players.len())
            .map(|owner| {
                sim.tiles
                    .iter()
                    .map(|tile| owner == HUMAN && tile.seen)
                    .collect()
            })
            .collect();
        sim.remember_render_map(&visible);
    }

    pub fn remember_all_tiles(&mut self) {
        let sim = &mut *self.0;
        for tile in &mut sim.tiles {
            tile.seen = true;
            tile.visible = false;
            tile.known_by.set(HUMAN, true);
        }
        ReviewFixture::new(sim).record_knowledge();
    }

    pub fn route_setup(&mut self) -> (UnitId, (i32, i32)) {
        let sim = &mut *self.0;
        ReviewFixture::new(sim).terrain_layers(false);
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
        }
        let (x, y) = offset_native_by_map(20, 24, -2, 0);
        let id = sim.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        (UnitId::new(id), offset_native_by_map(20, 24, 3, 0))
    }

    pub fn reveal_all_tiles(&mut self) {
        let sim = &mut *self.0;
        for tile in &mut sim.tiles {
            tile.seen = true;
            tile.visible = true;
            tile.known_by.set(HUMAN, true);
        }
        ReviewFixture::new(sim).record_knowledge();
    }

    /// Three city knowledge states and two territories crossing the fog fringe.
    pub fn borders_fog_cities(&mut self) {
        let sim = &mut *self.0;
        ReviewFixture::new(sim).fog();
        sim.units.clear();
        sim.observed_map = Default::default();
        for (owner, x, name) in [
            (HUMAN, 18, "Visible Rome"),
            (1, 23, "Remembered Babylon"),
            (1, 28, "Unknown City"),
        ] {
            sim.create_city(owner, x, 24);
            sim.cities.last_mut().unwrap().name = name.into();
        }
        for y in 0..sim.map_wrap.height() {
            for x in 0..sim.map_wrap.width() {
                let distance = sim.map_wrap.step_distance(x, y, 20, 24);
                let tile = sim.tile_mut(x, y);
                tile.seen = distance <= 6;
                tile.visible = distance <= 2;
                tile.known_by.fill(false);
                tile.known_by.set(HUMAN, tile.seen);
                tile.owner = ((16..=29).contains(&x) && (20..=28).contains(&y))
                    .then_some(if x <= 20 { HUMAN } else { 1 });
                tile.last_seen_owner = if tile.seen { tile.owner } else { None };
            }
        }
        ReviewFixture::new(sim).record_knowledge();
    }
}

impl ReviewState<'_> {
    /// Real simulation fallout, independent of what the human currently sees.
    pub fn tile_has_fallout(self, x: i32, y: i32) -> bool {
        self.0.tile(x, y).fallout
    }

    pub fn observed_map_valid(self, reobserved: bool) -> bool {
        let sim = self.0;
        let city = sim
            .render_cities()
            .into_iter()
            .find(|c| c.city.x == 20 && c.city.y == 24);
        if reobserved {
            sim.render_tile(20, 24).terrain == Terrain::Desert
                && !sim.render_tile(20, 24).road
                && city.is_some_and(|c| {
                    c.city.name == "Rebuilt Athens" && c.city.size == 13 && !c.remembered
                })
        } else {
            sim.render_tile(20, 24).terrain == Terrain::Grassland
                && sim.render_tile(20, 24).road
                && city.is_some_and(|c| {
                    c.city.name == "Remembered Athens" && c.city.size == 5 && c.remembered
                })
        }
    }
}
