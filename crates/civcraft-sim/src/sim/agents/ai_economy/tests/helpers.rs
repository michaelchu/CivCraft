//! The small island the rate tests run on.

use crate::sim::{Building, Government, Simulation, Tech, Terrain, UnitKind};

impl Simulation {
    /// One city of nation 1 with a Barracks and `warriors` Warriors.
    pub(super) fn tax_phase_fixture(
        &mut self,
        size: i32,
        warriors: i32,
        rates: [i32; 3],
        gold: i32,
    ) {
        self.units.clear();
        self.cities.clear();
        self.diplomacy.relations.clear();
        self.ai.memory.government_cache.clear();
        self.ai.memory.war_plans.clear();
        self.ai.memory.guard_targets.clear();
        self.ai.memory.unit_guards.clear();
        self.goto_orders.cancel_all();
        self.city_records.clear_rapture();
        self.players[1].government = Government::DESPOTISM;
        self.players[1].known = vec![Tech::BRONZE_WORKING];
        self.players[1].researching = Tech::WARRIOR_CODE;
        self.players[1].rates = rates;
        self.players[1].gold = gold;
        self.players[1].research = 0;
        self.players[1].last_science = 0;
        for tile in &mut self.tiles {
            tile.terrain = Terrain::Sea;
            tile.resource = None;
            tile.owner = None;
            tile.river = false;
            tile.road = true;
            tile.railroad = false;
            tile.irrigation = false;
            tile.farmland = false;
            tile.mine = false;
            tile.oil_well = false;
            tile.pollution = false;
            tile.fallout = false;
            tile.hut = false;
        }
        // A fully occupied island removes expansion bids without changing
        // city or military wants. Its workable radius still has ample land.
        for (_, _, x, y) in self.map_city_radius_at(12, 24) {
            let tile = self.tile_mut(x, y);
            tile.terrain = Terrain::Grassland;
            tile.river = true;
        }
        self.create_city(1, 12, 24);
        let home = self.cities[0].id;
        self.cities[0].size = size;
        self.cities[0].food = 10;
        self.cities[0].buildings.push(Building::BARRACKS);
        for _ in 0..warriors {
            let id = self.spawn_unit(1, UnitKind::Warrior, 12, 24);
            let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
            unit.home_city = Some(home);
            unit.home_order = id.get();
        }
        let charge = self.spawn_unit(1, UnitKind::Catapult, 12, 24);
        self.request_ai_guard(charge);
        self.reconcile_city_workers();
    }
}
