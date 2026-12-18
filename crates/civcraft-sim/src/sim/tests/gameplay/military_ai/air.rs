//! Unit checks and fixtures for private simulation behavior.

use super::super::*;
use crate::world::topology::TilePos;

use crate::sim::fixtures::give_unit_full_movement;

impl Simulation {
    pub fn paradrop_fixture(&mut self) -> (UnitId, (i32, i32), bool) {
        self.units.clear();
        self.sign_pact(HUMAN, 1, Pact::War);
        let home = (10, 24);
        let target = offset_native_by_map(home.0, home.1, 6, 0);
        let outside = offset_native_by_map(home.0, home.1, 11, 0);
        for (x, y) in [home, target, outside] {
            let tile = self.tile_mut(x, y);
            tile.terrain = Terrain::Grassland;
            tile.known_by.set(HUMAN, true);
            tile.hut = false;
            self.set_viewer_seen_at(x, y, true);
        }
        let oil = offset_native_by_map(home.0, home.1, 1, 0);
        let rubber = offset_native_by_map(home.0, home.1, -1, 0);
        self.tile_mut(home.0, home.1).road = true;
        for (position, resource) in [(oil, Resource::Oil), (rubber, Resource::Rubber)] {
            let tile = self.tile_mut(position.0, position.1);
            tile.resource = Some(resource);
            tile.terrain = if resource == Resource::Oil {
                Terrain::Desert
            } else {
                Terrain::Forest
            };
            tile.owner = Some(HUMAN);
            tile.road = true;
        }
        self.create_city(HUMAN, home.0, home.1);
        let base = self.cities.last_mut().unwrap();
        base.buildings.push(Building::AIRPORT);
        self.create_city(1, target.0, target.1);
        self.cities.last_mut().unwrap().size = 2;
        let kind = Production::Unit(UnitKind::Paratrooper);
        let locked = !self.can_produce(&self.cities[0], kind);
        // Advanced Flight unlocks Paratrooper production.
        self.players[HUMAN].known.push(Tech::ADVANCED_FLIGHT);
        let unlocked = self.can_produce(&self.cities[0], kind);
        let actor = self.spawn_unit(HUMAN, UnitKind::Paratrooper, home.0, home.1);
        give_unit_full_movement(self, actor, UnitKind::Paratrooper);
        self.refresh_visibility();
        let mut remembered = vec![vec![false; self.tiles.len()]; self.players.len()];
        for (x, y) in [home, target, outside] {
            remembered[HUMAN][self.map_wrap.index(x, y)] = true;
        }
        self.remember_render_map(&remembered);
        let out_of_range = !self.apply(Command::Paradrop(actor, outside.0, outside.1));
        (actor, target, locked && unlocked && out_of_range)
    }

    pub fn ai_fighter_test(&mut self) -> (bool, bool, bool) {
        self.units.clear();
        self.cities.clear();
        self.sign_pact(HUMAN, 1, Pact::War);
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Grassland;
            tile.base = None;
            tile.hut = false;
            tile.known_by.set(1, true);
            tile.known_by.set(HUMAN, true);
        }
        for index in 0..self.tiles.len() {
            self.set_viewer_visible(index, true);
        }
        let home = (10, 24);
        let enemy_base = offset_native_by_map(home.0, home.1, 4, 0);
        let far = offset_native_by_map(home.0, home.1, 8, 0);
        self.create_city(1, home.0, home.1);
        self.create_city(HUMAN, enemy_base.0, enemy_base.1);
        let fighter = self.spawn_unit(1, UnitKind::Fighter, home.0, home.1);
        let enemy_bomber = self.spawn_unit(HUMAN, UnitKind::Bomber, enemy_base.0, enemy_base.1);
        self.refresh_visibility();
        // Have the enemy bomber launch an observable air raid against player 1
        // so the AI reacts to real observed air threats rather than fog-peeking.
        self.set_viewer_visible_at(home.0, home.1, true);
        self.set_random_seed(0);
        self.apply(Command::Bombard(enemy_bomber, TilePos::new(home.0, home.1)));
        self.run_ai_player(1);
        // Under Civ III Conquests rules, an AI Fighter defending a threatened
        // city against an enemy with fixed-wing aircraft enters Air Superiority
        // CAP from its base instead of flying melee attacks over open terrain.
        let assigned_cap = self.unit_by_id(fighter).is_some_and(|plane| {
            (plane.x, plane.y) == home
                && matches!(plane.order, Some(UnitOrder::AirSuperiority { .. }))
        });
        let bomber_stays_at_base = self
            .unit_by_id(enemy_bomber)
            .is_some_and(|plane| (plane.x, plane.y) == enemy_base);

        let distant = self.spawn_unit(HUMAN, UnitKind::Warrior, far.0, far.1);
        let plane = self.unit_by_id(fighter).unwrap();
        let target = self.unit_by_id(distant).unwrap();
        let skipped = self
            .map_wrap
            .step_distance(home.0, home.1, target.x, target.y)
            > plane.kind.operational_range()
            && !self.can_bombard_tile(plane, target.x, target.y);

        self.restore_aircraft();
        let refueled = self
            .unit_by_id(fighter)
            .is_some_and(|unit| unit.fuel == UnitKind::Fighter.fuel_capacity());
        (assigned_cap && bomber_stays_at_base, skipped, refueled)
    }

    pub fn ai_embarked_paradrop_danger_test(&mut self) {
        self.units.clear();
        self.cities.clear();
        self.players[1].known = vec![Tech::BRONZE_WORKING];
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Sea;
            tile.road = false;
            tile.railroad = false;
            tile.river = false;
            tile.base = None;
            tile.hut = false;
            tile.owner = None;
            tile.known_by.set(1, false);
        }
        let home = (10, 24);
        self.tile_mut(home.0, home.1).terrain = Terrain::Grassland;
        self.create_city(1, home.0, home.1);
        self.sign_pact(1, HUMAN, Pact::War);
        let sea = offset_native_by_map(home.0, home.1, -4, 0);
        let ferry = self.spawn_unit(HUMAN, UnitKind::Transport, sea.0, sea.1);
        let infantry = self.spawn_unit(HUMAN, UnitKind::Warrior, sea.0, sea.1);
        let marine = self.spawn_unit(HUMAN, UnitKind::Marine, sea.0, sea.1);
        assert!(self.board_specific_ship(infantry, ferry));
        assert!(self.board_specific_ship(marine, ferry));
        self.tile_mut(sea.0, sea.1).known_by.set(1, false);
        let city = self.cities[0].clone();
        let arrival = |sim: &Self, id| {
            sim.city_threat_arrivals(&city)
                .find(|(u, _, _)| u.id == id)
                .map(|(_, _, turn)| turn)
        };
        // A transport is a threat. Its hidden manifest must not disclose
        // which units could assault the city immediately.
        let transported = arrival(self, infantry).is_none()
            && arrival(self, marine).is_none()
            && arrival(self, ferry) == Some(1)
            && self.advisor_guard_city_assessment(&city).danger > 0;
        self.remove_units_with_cargo(vec![ferry]);
        let landing = offset_native_by_map(home.0, home.1, 1, 0);
        self.tile_mut(landing.0, landing.1).terrain = Terrain::Grassland;
        let airbase = offset_native_by_map(home.0, home.1, 6, 0);
        self.tile_mut(airbase.0, airbase.1).terrain = Terrain::Grassland;
        self.place_structure(Base::Airfield, HUMAN, airbase);
        self.tile_mut(airbase.0, airbase.1).owner = Some(HUMAN);
        let para = self.spawn_unit(HUMAN, UnitKind::Paratrooper, airbase.0, airbase.1);
        self.tile_mut(airbase.0, airbase.1).known_by.set(1, false);
        let airborne =
            arrival(self, para) == Some(2) && self.advisor_guard_city_assessment(&city).danger > 0;
        let before = self.unit_by_id(para).map(|u| (u.x, u.y));
        self.sign_pact(1, HUMAN, Pact::Peace);
        self.ai.memory.war_plans.insert((1, HUMAN));
        let anticipated = arrival(self, para) == Some(2);
        let after = self.unit_by_id(para).map(|u| (u.x, u.y));
        assert!(transported);
        assert!(airborne);
        assert!(anticipated);
        assert_eq!(before, after);
    }
}

#[cfg(test)]
mod focused_p13_tests {
    use super::*;

    /// Mirrors Civ III behavior.
    #[test]
    fn requirements_use_native_paratrooper_tech_and_range() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (_, _, passed) = sim.paradrop_fixture();
        assert!(passed);
    }
}
