//! Map knowledge, fog, border and route fixtures.

use super::{
    Building, HUMAN, ReviewFixture, ReviewState, Tech, Terrain, TerrainBase, UnitId, UnitKind,
    offset_native_by_map,
};

/// Where the lost-cities scene puts its cities, with their names and sizes.
fn lost_city_sites() -> [((i32, i32), &'static str, i32); 2] {
    [
        (offset_native_by_map(20, 24, -3, 0), "Veii", 8),
        (offset_native_by_map(20, 24, 3, 0), "Cumae", 3),
    ]
}

impl ReviewFixture<'_> {
    /// Leave the starting units in place so both sides survive the turn.
    pub fn turn_route(&mut self) -> (UnitId, (i32, i32)) {
        let sim = &mut *self.0;
        for step in 0..=5 {
            let (x, y) = offset_native_by_map(20, 24, step, 0);
            let tile = sim.tile_mut(x, y);
            tile.terrain = Terrain::Grassland;
            tile.base_terrain = TerrainBase::Grassland;
            tile.known_by.set(HUMAN, true);
        }
        let id = sim.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        (id, offset_native_by_map(20, 24, 5, 0))
    }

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
            tile.mine = false;
            tile.hut = false;
            tile.resource = None;
            tile.river = false;
            tile.base = None;
            tile.owner = None;
            tile.known_by.fill(false);
        }
        sim.set_viewer_view_everywhere(false, false);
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
        (scout, (20, 24))
    }

    /// Two cities of ours, Veii and Cumae, with no unit of ours near them and
    /// a rival at war whose capital is far away.
    pub fn lost_cities(&mut self) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        sim.observed_map = Default::default();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.base_terrain = TerrainBase::Grassland;
            tile.resource = None;
            tile.hut = false;
            tile.river = false;
            tile.river_edges = 0;
            tile.owner = None;
            tile.known_by.fill(false);
        }
        sim.set_viewer_view_everywhere(false, false);
        sim.create_city(1, 2, 4);
        sim.create_city(HUMAN, 2, 44);
        for ((x, y), name, size) in lost_city_sites() {
            sim.create_city(HUMAN, x, y);
            let city = sim.cities.last_mut().unwrap();
            city.name = name.into();
            city.size = size;
        }
        sim.sign_pact(HUMAN, 1, crate::sim::Pact::War);
        sim.reconcile_city_workers();
        sim.refresh_visibility();
    }

    /// The rival walks into both: it keeps Veii and burns little Cumae.
    pub fn take_lost_cities(&mut self) {
        for ((x, y), ..) in lost_city_sites() {
            let taker = self.0.spawn_unit(1, UnitKind::Warrior, x, y);
            self.0.capture_city_if_needed(taker, x, y);
        }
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
        }
        sim.clear_viewer_last_seen_owners();
        for dy in -4..=4 {
            for dx in -4..=4 {
                let (x, y) = offset_native_by_map(20, 24, dx, dy);
                let tile = sim.tile_mut(x, y);
                tile.terrain = Terrain::Grassland;
                tile.river = false;
                tile.owner = Some(if dx <= 0 { HUMAN } else { 1 });
                tile.known_by.fill(true);
                sim.set_viewer_last_seen_owner_at(x, y, Some(if dx <= 0 { HUMAN } else { 1 }));
                sim.set_viewer_view_at(x, y, true, true);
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
            tile.pollution = false;
            tile.fallout = false;
            tile.base = None;
            tile.mine = false;
            tile.owner = None;
            tile.border_city = None;
        }
        sim.clear_viewer_view();
        let id = sim.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        sim.refresh_visibility();
        for y in 0..sim.map_wrap.height() {
            for x in 0..sim.map_wrap.width() {
                let distance = sim.map_wrap.step_distance(x, y, 20, 24);
                sim.tile_mut(x, y).known_by.set(HUMAN, distance <= 6);
                sim.set_viewer_view_at(x, y, distance <= 6, distance <= 3);
            }
        }
        id
    }

    /// Staged gallery knowledge is explicit and isolated from campaign sight.
    /// Freeze the staged art for remembered cells as if the fixture had been seen.
    pub fn record_knowledge(&mut self) {
        let sim = &mut *self.0;
        let visible: Vec<Vec<bool>> = (0..sim.players.len())
            .map(|owner| {
                (0..sim.tiles.len())
                    .map(|index| sim.is_viewer(owner) && sim.viewer_has_seen(index))
                    .collect()
            })
            .collect();
        sim.remember_render_map(&visible);
    }

    pub fn remember_all_tiles(&mut self) {
        let sim = &mut *self.0;
        for tile in &mut sim.tiles {
            tile.known_by.set(HUMAN, true);
        }
        sim.set_viewer_view_everywhere(true, false);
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
        (id, offset_native_by_map(20, 24, 3, 0))
    }

    pub fn reveal_all_tiles(&mut self) {
        let sim = &mut *self.0;
        for tile in &mut sim.tiles {
            tile.known_by.set(HUMAN, true);
        }
        sim.set_viewer_view_everywhere(true, true);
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
                let seen = distance <= 6;
                let tile = sim.tile_mut(x, y);
                tile.known_by.fill(false);
                tile.known_by.set(HUMAN, seen);
                tile.owner = ((16..=29).contains(&x) && (20..=28).contains(&y))
                    .then_some(if x <= 20 { HUMAN } else { 1 });
                let owner = tile.owner;
                sim.set_viewer_view_at(x, y, seen, distance <= 2);
                sim.set_viewer_last_seen_owner_at(x, y, if seen { owner } else { None });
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

    /// Whether the map draws both cities of [`ReviewFixture::lost_cities`] as
    /// ours, or once `taken` Veii as the rival's and ruins for Cumae.
    pub fn lost_cities_valid(self, taken: bool) -> bool {
        let sim = self.0;
        let views = sim.rendered_city_views();
        let drawn = lost_city_sites().map(|((x, y), ..)| {
            let city = views.iter().find(|city| (city.x, city.y) == (x, y));
            let tile = sim.render_tile_view(x, y);
            (
                city.map(|city| (city.owner, city.production.is_some())),
                tile.ruins.is_some(),
                tile.visible,
            )
        });
        if taken {
            drawn == [(Some((1, false)), false, false), (None, true, false)]
        } else {
            drawn == [(Some((HUMAN, true)), false, true); 2]
        }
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
