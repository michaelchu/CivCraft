//! Unit checks and fixtures for private simulation behavior.

use super::super::*;

impl Simulation {
    pub fn ai_fortifications_test(&mut self) -> (bool, bool, bool) {
        self.units.clear();
        self.cities.clear();
        self.diplomacy.relations.clear();
        self.flatten_terrain(Terrain::Grassland);
        let (x, y) = (10, 24);
        let (nx, ny) = offset_native_by_map(x, y, 1, 0);
        let (tx, ty) = offset_native_by_map(x, y, 2, 0);
        self.create_city(1, x, y);
        self.players[1]
            .known
            .extend([Tech::GUNPOWDER, Tech::MASONRY]);
        // Musketmen require connected Saltpeter in the Conquests roster.
        self.tile_mut(x, y).road = true;
        let saltpeter = self.tile_mut(nx, ny);
        saltpeter.terrain = Terrain::Hills;
        saltpeter.resource = Some(Resource::Saltpeter);
        saltpeter.road = true;
        saltpeter.owner = Some(1);
        let immediate = self.spawn_unit(HUMAN, UnitKind::Cannon, nx, ny);
        let empty = self.unit_buildable(&self.cities[0], UnitKind::Musketman);
        self.units.retain(|unit| unit.id != immediate);
        let cannon = self.spawn_unit(HUMAN, UnitKind::Cannon, tx, ty);
        let guard = self.spawn_unit(1, UnitKind::Musketman, x, y);
        self.spawn_unit(1, UnitKind::Musketman, x, y);
        self.cities[0].production = Production::Building(Building::GRANARY);
        // Inspect combat effects directly; city-wide production priority is
        // not a source-defined roster rule.
        let defender = self.unit_by_id(guard).unwrap();
        let land_bonus =
            self.defense_power_with_building(
                defender,
                x,
                y,
                UnitKind::Cannon,
                Some(Building::CITY_WALLS),
            ) > self.defense_power_with_building(defender, x, y, UnitKind::Cannon, None);
        self.units.retain(|unit| unit.id != cannon);
        self.tile_mut(nx, ny).terrain = Terrain::Sea;
        self.spawn_unit(HUMAN, UnitKind::Battleship, nx, ny);
        let defender = self.unit_by_id(guard).unwrap();
        let ordinary = self.defense_power_with_building(defender, x, y, UnitKind::Battleship, None);
        let naval = self.defense_power_with_building(
            defender,
            x,
            y,
            UnitKind::Battleship,
            Some(Building::CITY_WALLS),
        ) > ordinary
            && self.defense_power_with_building(
                defender,
                x,
                y,
                UnitKind::Battleship,
                Some(Building::COASTAL_DEFENSE),
            ) == ordinary;
        (empty, land_bonus, naval)
    }

    pub fn ai_city_defense_test(&mut self) -> (bool, bool, bool) {
        self.units.clear();
        let (x, y) = (10, 24);
        let (nx, ny) = offset_native_by_map(x, y, 1, 0);
        self.tile_mut(x, y).terrain = Terrain::Grassland;
        self.tile_mut(x, y).river = false;
        for (adjacent_x, adjacent_y) in self.map_wrap.eight_way_neighbors(x, y) {
            let tile = self.tile_mut(adjacent_x, adjacent_y);
            tile.terrain = Terrain::Grassland;
            tile.river = false;
        }
        self.tile_mut(nx, ny).terrain = Terrain::Grassland;
        self.create_city(1, x, y);
        self.players[1].known.extend([
            Tech::BRONZE_WORKING,
            Tech::GUNPOWDER,
            Tech::AMPHIBIOUS_WARFARE,
        ]);
        let saltpeter = offset_native_by_map(x, y, -1, 0);
        let resource = self.tile_mut(saltpeter.0, saltpeter.1);
        resource.terrain = Terrain::Desert;
        resource.owner = Some(1);
        resource.resource = Some(Resource::Saltpeter);
        resource.road = true;
        let source_defender = |game: &Simulation| {
            let kind = game.preferred_city_defender(&game.cities[0]);
            super::super::action_rules::unit_has_role(kind, "DefendGood")
                || super::super::action_rules::unit_has_role(kind, "DefendOk")
        };
        let budget = source_defender(self);
        self.cities[0].shields = 20;
        let stocked = source_defender(self);
        self.cities[0].shields = 0;
        // Isolate the defender recruitment choice from the native veteran
        // training-building stage, which can replace a sub-emergency bid.
        self.cities[0].buildings.push(Building::BARRACKS);
        self.spawn_unit(1, UnitKind::Warrior, x, y);
        self.cities[0].production = Production::Building(Building::GRANARY);
        let no_emergency_bid = self.native_city_defense_choice(&self.cities[0]).0.is_none();
        let city = self.cities[0].id;
        self.manage_city_order(city);
        let quiet = no_emergency_bid
            && self.cities[0].production == Production::Building(Building::GRANARY);
        self.sign_pact(1, HUMAN, Pact::War);
        self.units
            .retain(|unit| !(unit.owner == 1 && (unit.x, unit.y) == (x, y)));
        self.spawn_unit(HUMAN, UnitKind::Warrior, nx, ny);
        self.manage_city_order(city);
        let responded = matches!(self.cities[0].production, Production::Unit(kind)
            if super::super::action_rules::unit_has_role(kind, "DefendGood")
                || super::super::action_rules::unit_has_role(kind, "DefendOk"));
        (budget && stocked, quiet, responded)
    }
}

#[cfg(test)]
mod focused_p13_tests {}
