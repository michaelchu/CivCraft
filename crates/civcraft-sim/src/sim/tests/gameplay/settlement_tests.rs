//! Unit checks and fixtures for private simulation behavior.

use super::*;

impl Simulation {
    pub fn ai_expansion_test(&mut self) -> (bool, bool, bool) {
        self.units.clear();
        self.flatten_terrain(Terrain::Sea);
        let (x, y) = (10, 24);
        for step in 0..=6 {
            let (tx, ty) = offset_native_by_map(x, y, step, 0);
            self.tile_mut(tx, ty).terrain = Terrain::Grassland;
        }
        // The historical oracle map is only 48 tiles tall, so keep the
        // third established city inside its bounded southern edge.
        for (cx, cy) in [(x, y), (20, 38), (24, 44)] {
            self.tile_mut(cx, cy).terrain = Terrain::Grassland;
            self.create_city(1, cx, cy);
        }
        let (ix, iy) = offset_native_by_map(x, y, 0, -7);
        self.tile_mut(ix, iy).terrain = Terrain::Grassland;
        self.tile_mut(ix, iy).river = true;
        self.cities[0].size = 3;
        self.reconcile_city_workers();
        self.spawn_unit(1, UnitKind::Warrior, x, y);
        // A landmass of ten tiles or fewer trains no Settlers (LAT-19).
        let islet_trains_none =
            self.choose_ai_production(1, self.cities[0].id) != Production::Unit(UnitKind::Settler);
        let id = self.spawn_unit(1, UnitKind::Settler, x, y);
        let founder = self.units.last().unwrap();
        let destination = self.best_city_site(founder).map(|site| site.at);
        let reachable = destination
            .is_some_and(|site| (3..=6).any(|step| site == offset_native_by_map(x, y, step, 0)));
        self.run_ai_player(1);
        let first_leg = self
            .units
            .iter()
            .any(|unit| unit.id == id && (unit.x, unit.y) != (x, y))
            && self.cities.len() == 3;
        for _ in 0..6 {
            if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == id) {
                unit.moves_left = MOVE_FRAGMENTS;
            } else {
                break;
            }
            self.run_ai_player(1);
        }
        let fourth_city = first_leg
            && self.cities.len() == 4
            && self
                .cities
                .last()
                .is_some_and(|city| Some((city.x, city.y)) == destination && city.owner == 1);
        (islet_trains_none, reachable, fourth_city)
    }
}
