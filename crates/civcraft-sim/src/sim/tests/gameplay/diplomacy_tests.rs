//! Unit checks and fixtures for private simulation behavior.

use super::*;

impl Simulation {
    pub fn map_snapshot_test(&mut self) {
        self.units.clear();
        let (x, y) = (23, 36);
        self.tile_mut(x, y).terrain = Terrain::Grassland;
        self.spawn_unit(1, UnitKind::Warrior, x, y);
        self.refresh_visibility();
        self.units.clear();
        self.tile_mut(x, y).terrain = Terrain::Plains;
        self.refresh_visibility();
        self.tile_mut(x, y).owner = Some(1);
        self.set_viewer_seen_at(x, y, false);
        self.tile_mut(x, y).known_by.set(HUMAN, false);
        self.transfer_treaty_map(1, HUMAN, TreatyMap::Territory);
        assert!(self.viewer_has_seen_at(x, y));
        assert!(!self.viewer_sees_at(x, y));
        assert!(
            self.observed_route_tile(HUMAN, x, y)
                .is_some_and(|tile| tile.terrain == Terrain::Grassland)
        );
    }

    pub fn diplomacy_test_tick(&mut self, turns: i32) {
        for _ in 0..turns {
            self.turn += 1;
            self.advance_diplomacy();
            self.begin_diplomatic_phase();
            self.run_begin_phase_diplomacy();
        }
    }

    pub fn diplomacy_test_technologies(&mut self, exchange: bool) {
        self.players[HUMAN].known = vec![Tech::ALPHABET];
        self.players[1].known = vec![Tech::ALPHABET];
        if exchange {
            let writing = Tech::all().find(|tech| tech.name() == "Writing").unwrap();
            self.players[HUMAN].known.push(Tech::POTTERY);
            self.players[1].known.push(writing);
            self.players[HUMAN].gold = 100;
            self.players[1].last_science = 4;
        }
    }

    pub fn diplomacy_test_allied_exchange(&mut self) {
        let currency = Tech::all().find(|tech| tech.name() == "Currency").unwrap();
        let human_path = self.research_path(HUMAN, currency);
        let mut rival_path = self.research_path(1, currency);
        rival_path.retain(|&tech| tech != currency);
        self.players[HUMAN].known.extend(human_path);
        self.players[1].known.extend(rival_path);
        self.players[1].known.push(Tech::WARRIOR_CODE);
        // Isolate the quote consumer with an explicitly controlled prior-
        // phase adv_want snapshot. This is not a claim that a locked
        // Marketplace produces this want in the native building advisor.
        // Choose a minimal premium that survives both native integer halves
        // (gold equivalent, then alliance discount) throughout these ticks.
        let until = self.turn + 13;
        let base_bulbs = 3 * self.target_cost(1, currency);
        let premium_want = 4 - base_bulbs.rem_euclid(4);
        let mut retained = vec![0.0; Tech::storage_len()];
        retained[currency.0] = (until.max(1) * premium_want) as f32 + 0.25;
        self.ai.memory.tech_wants.insert(1, retained);
        // Keep affordability independent of the desktop opening campaign's
        // incidental early spending; the assertion covers the quoted premium.
        self.players[1].gold = self.players[1].gold.max(1000);
        self.diplomacy_test_tick(13);
    }

    pub fn diplomacy_test_unit(&mut self, rival: usize) -> Option<(UnitId, i32, i32, usize)> {
        let city = self.cities_owned_by(rival).next()?;
        let (x, y) = (city.x, city.y);
        let (start_x, start_y, direction) =
            (0..topology::EIGHT_WAY_DIRS.len()).find_map(|neighbor| {
                let (start_x, start_y) = self.map_wrap.eight_way_neighbor(x, y, neighbor)?;
                if self
                    .units
                    .iter()
                    .any(|unit| (unit.x, unit.y) == (start_x, start_y))
                {
                    return None;
                }
                let direction = (0..topology::EIGHT_WAY_DIRS.len()).find(|&direction| {
                    self.map_wrap
                        .eight_way_neighbor(start_x, start_y, direction)
                        == Some((x, y))
                })?;
                Some((start_x, start_y, direction))
            })?;
        self.tile_mut(x, y).terrain = Terrain::Grassland;
        self.tile_mut(start_x, start_y).terrain = Terrain::Grassland;
        let id = self.spawn_unit(HUMAN, UnitKind::Warrior, start_x, start_y);
        Some((id, x, y, direction))
    }

    /// Set up late-game civil-war conditions for the scenario test.
    pub fn civil_war_test(&mut self) -> Option<(UnitId, usize)> {
        let city = self.cities_owned_by(HUMAN).next()?;
        let (x, y) = (city.x, city.y);
        let (direction, (capital_x, capital_y)) =
            (0..topology::EIGHT_WAY_DIRS.len()).find_map(|direction| {
                let target = self.map_wrap.eight_way_neighbor(x, y, direction)?;
                self.cities
                    .iter()
                    .all(|city| (city.x, city.y) != target)
                    .then_some((direction, target))
            })?;
        self.units
            .retain(|unit| (unit.x, unit.y) != (capital_x, capital_y));
        self.tile_mut(capital_x, capital_y).terrain = Terrain::Grassland;
        // Use a fresh rival so the target is its primary capital.
        let rival = 1;
        self.sign_pact(HUMAN, rival, Pact::War);
        for city in self.cities.iter_mut().filter(|city| city.owner == rival) {
            city.buildings
                .retain(|&building| building != Building::PALACE);
        }
        self.create_city(rival, capital_x, capital_y);
        let capital = self.cities.last_mut()?;
        if !capital.buildings.contains(&Building::PALACE) {
            capital.buildings.push(Building::PALACE);
        }
        capital.size = 8;
        for index in 0..self.tiles.len() {
            if self
                .cities
                .iter()
                .filter(|city| city.owner == rival)
                .count()
                >= 10
            {
                break;
            }
            let (nx, ny) = self.map_wrap.position(index);
            if self.map_distance(x, y, nx, ny) > 5 && self.can_found_at(nx, ny) {
                self.create_city(rival, nx, ny);
                self.cities.last_mut()?.size = 8;
            }
        }
        self.players[rival].government = Government::DESPOTISM;
        self.players[rival].rates = [60, 40, 0];
        self.players[HUMAN].government = Government::DEMOCRACY;
        self.refresh_visibility();
        Some((self.spawn_unit(HUMAN, UnitKind::Warrior, x, y), direction))
    }
}
