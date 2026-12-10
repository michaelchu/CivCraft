//! The shared campaign fixture used by the panel and advisor scenes.

use super::{
    Building, CityId, HUMAN, PLAYER_COUNT, Pact, Production, ReviewFixture, Tech, Terrain, UnitKind,
};

impl ReviewFixture<'_> {
    /// The human capital and the rival city the panel scenes open.
    pub fn fixture(&mut self) -> (CityId, CityId) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        sim.players[HUMAN].known = Tech::all().collect();
        sim.players[HUMAN].gold = 12_345_678;
        sim.players[HUMAN].researching = Tech::FISSION;
        sim.players[HUMAN].research_goal = Tech::SUPERCONDUCTOR;
        for tile in &mut sim.tiles {
            tile.known_by.fill(true);
        }
        for index in 0..sim.tiles.len() {
            sim.set_human_seen(index, true);
        }
        sim.tile_mut(20, 24).terrain = Terrain::Grassland;
        sim.create_city(HUMAN, 20, 24);
        let city = sim.cities[0].id;
        sim.cities[0].name = "Rome on the Northern Coast".into();
        sim.cities[0].size = 12;
        sim.cities[0].specialists = [2, 2, 1];
        sim.cities[0].buildings.extend([
            Building::LIBRARY,
            Building::MARKETPLACE,
            Building::TEMPLE,
        ]);
        sim.cities[0].worklist = vec![
            Production::Unit(UnitKind::Worker),
            Production::Building(Building::CITY_WALLS),
            Production::Unit(UnitKind::Marine),
        ];
        for kind in [
            UnitKind::Worker,
            UnitKind::Warrior,
            UnitKind::Marine,
            UnitKind::Rifleman,
            UnitKind::Guerilla,
        ] {
            sim.spawn_unit(HUMAN, kind, 20, 24);
        }
        for owner in 1..PLAYER_COUNT {
            let p = (10 + owner as i32 * 2, 32);
            sim.tile_mut(p.0, p.1).terrain = Terrain::Grassland;
            sim.create_city(owner, p.0, p.1);
            sim.sign_pact(HUMAN, owner, Pact::Peace);
        }
        ReviewFixture::new(sim).contacts();
        for x in [16, 20, 24] {
            sim.tile_mut(x, 40).terrain = Terrain::Grassland;
            sim.create_city(1, x, 40);
        }
        sim.world_seed = 18_446_744_073_709_551_615;
        let rival = sim.cities_owned_by(1).next().unwrap().id;
        let c = sim.cities.iter_mut().find(|c| c.id == rival).unwrap();
        c.name = "Athens of the Eastern Mediterranean".into();
        c.size = 8;
        c.buildings.extend([
            Building::LIBRARY,
            Building::MARKETPLACE,
            Building::TEMPLE,
            Building::CITY_WALLS,
        ]);
        sim.reconcile_city_workers();
        sim.refresh_visibility();
        for tile in &mut sim.tiles {
            tile.known_by.set(HUMAN, true);
        }
        ReviewFixture::new(sim).contacts();
        (CityId::new(city), CityId::new(rival))
    }
}
