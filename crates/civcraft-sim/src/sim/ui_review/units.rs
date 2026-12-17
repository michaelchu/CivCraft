//! Unit, Army and garrison fixtures.

use super::{
    Building, HUMAN, ReviewFixture, Terrain, TerrainBase, UnitId, UnitKind, UnitState, WorkKind,
    offset_native_by_map,
};

impl ReviewFixture<'_> {
    /// Give the capital the training facility and iron for the upgrade dialogs.
    pub fn upgradeable_warrior(&mut self) -> UnitId {
        let city = &mut self.0.cities[0];
        let (x, y) = (city.x, city.y);
        if !city.buildings.contains(&Building::BARRACKS) {
            city.buildings.push(Building::BARRACKS);
        }
        self.0.tile_mut(x, y).resource = Some(crate::sim::Resource::Iron);
        self.warrior(x, y)
    }

    pub fn warrior(&mut self, x: i32, y: i32) -> UnitId {
        self.0
            .spawn_unit(crate::sim::HUMAN, crate::sim::UnitKind::Warrior, x, y)
    }

    pub fn worker(&mut self, x: i32, y: i32) -> UnitId {
        self.0.spawn_unit(HUMAN, UnitKind::Worker, x, y)
    }

    /// A Worker on irrigated Grassland at (`x`, `y`), three turns into
    /// building a road.
    pub fn busy_worker(&mut self, x: i32, y: i32) -> UnitId {
        let sim = &mut *self.0;
        let tile = sim.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.irrigation = true;
        tile.mine = false;
        tile.road = false;
        let id = sim.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        let rate = sim.activity_rate(sim.unit_by_id(id).unwrap());
        let unit = sim.units.iter_mut().find(|unit| unit.id == id).unwrap();
        unit.work_kind = Some(WorkKind::Road);
        unit.work_left = rate * 3;
        id
    }

    /// `city`'s governor manages its citizens.
    pub fn governed(&mut self, city: crate::sim::CityId) {
        self.0.governors.cities.insert(
            city,
            crate::sim::CityGovernor {
                active: true,
                settings: crate::sim::GovernorSettings::FOUNDING,
            },
        );
    }

    pub fn leader_army(&mut self) -> UnitId {
        let sim = &mut self.0;
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.resource = None;
            tile.river = false;
            tile.hut = false;
            tile.base = None;
        }
        for (x, y) in [(10, 24), (16, 24), (22, 24), (28, 24)] {
            sim.create_city(HUMAN, x, y);
        }
        let leader = sim.spawn_unit(HUMAN, UnitKind::Leader, 10, 24);
        sim.refresh_visibility();
        sim.refresh_score_snapshot();
        ReviewFixture::new(sim).record_knowledge();
        leader
    }

    pub fn loaded_army(&mut self) -> UnitId {
        self.leader_army();
        let sim = &mut self.0;
        let year = sim.year;
        let city = sim
            .cities
            .iter_mut()
            .find(|city| city.x == 10 && city.y == 24)
            .unwrap();
        if !city.buildings.contains(&Building::PENTAGON) {
            city.buildings.push(Building::PENTAGON);
        }
        city.record_culture_building(Building::PENTAGON, HUMAN, year);
        let army = sim.spawn_unit(HUMAN, UnitKind::Army, 10, 24);
        for kind in [UnitKind::Swordsman, UnitKind::Spearman, UnitKind::Warrior] {
            let member = sim.spawn_unit(HUMAN, kind, 10, 24);
            assert!(sim.board_specific_ship(member, army));
        }
        ReviewFixture::new(sim).record_knowledge();
        army
    }

    pub fn ai_city_garrisons(&mut self) {
        let sim = &mut self.0;
        ReviewFixture::new(sim).fog();
        sim.units.clear();
        sim.observed_map = Default::default();
        for (x, y, name, state) in [
            (17, 24, "Idle Defender", UnitState::Idle),
            (21, 24, "Fortified Defender", UnitState::Fortified),
            (25, 24, "Sentry Defender", UnitState::Sentry),
            (21, 30, "Remembered City", UnitState::Fortified),
        ] {
            sim.create_city(1, x, y);
            sim.cities.last_mut().unwrap().name = name.into();
            let id = sim.spawn_unit(1, UnitKind::Spearman, x, y);
            sim.units.iter_mut().find(|u| u.id == id).unwrap().state = state;
        }
        for y in 0..sim.map_wrap.height() {
            for x in 0..sim.map_wrap.width() {
                let known = sim.map_wrap.step_distance(x, y, 21, 25) <= 7;
                sim.tile_mut(x, y).known_by.set(HUMAN, known);
                sim.set_viewer_view_at(x, y, known, known && y <= 26);
            }
        }
        ReviewFixture::new(sim).record_knowledge();
    }

    /// Our own Worker and Leader above, a captured Worker and a Scientific
    /// Leader below.
    pub fn special_units(&mut self) {
        self.improvements();
        let sim = &mut self.0;
        for tile in &mut sim.tiles {
            tile.irrigation = false;
            tile.mine = false;
            tile.base = None;
            tile.hut = false;
            tile.terrain = Terrain::Grassland;
            tile.base_terrain = TerrainBase::Grassland;
        }
        for (dx, dy, kind, special) in [
            (-1, -1, UnitKind::Worker, false),
            (1, -1, UnitKind::Leader, false),
            (-1, 1, UnitKind::Worker, true),
            (1, 1, UnitKind::Leader, true),
        ] {
            let (x, y) = offset_native_by_map(20, 24, dx, dy);
            let id = sim.spawn_unit(HUMAN, kind, x, y);
            let unit = sim.units.iter_mut().find(|unit| unit.id == id).unwrap();
            if special && kind == UnitKind::Worker {
                unit.nationality = 1;
            }
            unit.scientific = special && kind == UnitKind::Leader;
        }
        sim.refresh_visibility();
    }

    /// Walled towns and a walled city, a spread of villages, and a Worker and
    /// Settler of modern times.
    pub fn sprite_gaps(&mut self) {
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
        let at = |dx, dy| offset_native_by_map(20, 24, dx, dy);
        for (dx, size) in [(-3, 3), (0, 5), (3, 9)] {
            let (x, y) = at(dx, -2);
            sim.create_city(HUMAN, x, y);
            let city = sim.cities.last_mut().unwrap();
            city.size = size;
            city.buildings.push(crate::rules::Building::CITY_WALLS);
        }
        for dx in [-3, -1, 1, 3] {
            let (x, y) = at(dx, 1);
            sim.tile_mut(x, y).hut = true;
        }
        sim.players[HUMAN].known = crate::rules::Tech::all().collect();
        for (dx, kind) in [(-1, UnitKind::Worker), (1, UnitKind::Settler)] {
            let (x, y) = at(dx, 3);
            sim.spawn_unit(HUMAN, kind, x, y);
        }
    }

    pub fn unit_status(&mut self) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        for y in 18..=33 {
            for x in 15..=25 {
                let tile = sim.tile_mut(x, y);
                tile.terrain = Terrain::Grassland;
                tile.resource = None;
                tile.hut = false;
                tile.base = None;
                tile.owner = None;
                sim.set_viewer_view_at(x, y, true, true);
            }
        }
        for (i, (hp, veteran, state, work)) in [
            (20, 0, UnitState::Idle, None),
            (10, 1, UnitState::Fortified, None),
            (2, 2, UnitState::Sentry, None),
            (20, 0, UnitState::Idle, Some(WorkKind::Road)),
            (20, 0, UnitState::Idle, Some(WorkKind::Mine)),
            (20, 0, UnitState::Idle, Some(WorkKind::Irrigation)),
        ]
        .into_iter()
        .enumerate()
        {
            let kind = if work.is_some() {
                UnitKind::Worker
            } else {
                UnitKind::Rifleman
            };
            let id = sim.spawn_unit(
                HUMAN,
                kind,
                17 + (i % 3) as i32 * 3,
                21 + (i / 3) as i32 * 5,
            );
            let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
            u.set_experience_rank(veteran);
            u.hp = hp.min(u.max_hit_points());
            u.state = state;
            u.work_kind = work;
            u.work_left = i32::from(work.is_some()) * 3;
        }
        for (kind, x, automated) in [
            (UnitKind::Worker, 17, true),
            (UnitKind::Warrior, 20, true),
            (UnitKind::Rifleman, 23, false),
        ] {
            let id = sim.spawn_unit(HUMAN, kind, x, 31);
            let unit = sim.units.iter_mut().find(|u| u.id == id).unwrap();
            unit.automated = automated;
            if !automated {
                unit.state = UnitState::Fortifying;
                unit.set_experience_rank(1);
            }
            if !automated {
                sim.spawn_unit(HUMAN, UnitKind::Warrior, x, 31);
            }
        }
    }
}
