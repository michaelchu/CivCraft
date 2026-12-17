//! Implements terrain work behavior within the sim subsystem.

use crate::sim::{Simulation, Terrain, Tile, Unit, WorkKind, lifecycle};

/// A site can pay once, even if no city accepted its first clearing.
/// Planting records the actual prior terrain, which can differ from the map base.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub(in crate::sim) struct ForestHistory {
    pub(in crate::sim) cleared: std::collections::BTreeSet<(i32, i32)>,
    pub(in crate::sim) planted: std::collections::BTreeMap<(i32, i32), Terrain>,
}

/// The land under a wood, or `otherwise` where none is recorded.
pub(in crate::sim) fn ground_beneath(tile: &Tile, otherwise: Terrain) -> Terrain {
    use crate::world::TerrainBase;
    match tile.base_terrain {
        TerrainBase::Grassland => Terrain::Grassland,
        TerrainBase::Tundra => Terrain::Tundra,
        TerrainBase::Plains => Terrain::Plains,
        _ => otherwise,
    }
}

impl Simulation {
    pub(in crate::sim) fn credit_forest(&mut self, owner: usize, x: i32, y: i32) {
        if !self.forests.cleared.insert((x, y)) {
            return;
        }
        for (_, _, nx, ny) in self.map_wrap.city_radius_ordered(x, y).skip(1) {
            if let Some(index) = self.cities.iter().position(|city| {
                (city.x, city.y) == (nx, ny)
                    && city.owner == owner
                    && self.outside_shield_room(city).is_some()
            }) {
                self.add_salvaged_shields(index, 10);
                break;
            }
        }
    }

    /// Runs `evaluate` with `tile` standing in for the real tile at `position`,
    /// then puts the real tile back. The swap runs no callbacks, so ownership,
    /// units, activity and the random stream stay as they were.
    pub(in crate::sim) fn with_virtual_tile<R>(
        &mut self,
        position: (i32, i32),
        tile: crate::sim::Tile,
        evaluate: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let original = std::mem::replace(self.tile_mut(position.0, position.1), tile);
        let result = evaluate(self);
        *self.tile_mut(position.0, position.1) = original;
        result
    }

    pub fn terrain_work(&self, unit: &Unit, kind: WorkKind) -> Option<(Terrain, i32)> {
        let tile = self.tile(unit.x, unit.y);
        let rules = crate::sim::movement_rules::MovementRules::campaign();
        let terrain = rules.terrain_data(tile.terrain).ok()?;
        let result = match kind {
            WorkKind::Cultivate => terrain.cultivate_result,
            WorkKind::Plant => terrain.plant_result,
            _ => return None,
        }?;
        let mut target = result.civ3_terrain()?;
        if tile.terrain == Terrain::Forest && kind == WorkKind::Cultivate {
            target = self
                .forests
                .planted
                .get(&(unit.x, unit.y))
                .copied()
                .unwrap_or_else(|| ground_beneath(tile, target));
        }
        let time = self.work_activity_time_fail_closed(kind, tile.terrain);
        if time <= 0 {
            return None;
        }
        // Never on a city, nor on another civilization's land (`0x56b5f0`).
        if unit.transport.is_some()
            || self.city_at(unit.x, unit.y).is_some()
            || tile.owner.is_some_and(|owner| owner != unit.owner)
        {
            return None;
        }
        self.terrain_change_allowed(unit.x, unit.y, target)
            .then_some((target, time))
    }

    pub(in crate::sim) fn terrain_change_allowed(&self, x: i32, y: i32, target: Terrain) -> bool {
        if (target.is_water() || target == Terrain::Glacier)
            && self.cities.iter().any(|city| (city.x, city.y) == (x, y))
        {
            return false;
        }
        let old = self.tile(x, y).terrain;
        if target.is_water() == old.is_water() {
            return true;
        }
        let adjacent: Vec<_> = self.map_wrap.eight_way_neighbors(x, y).collect();
        let water = adjacent
            .iter()
            .filter(|&&(nx, ny)| self.tile(nx, ny).terrain.is_water())
            .count();
        if target.is_water() {
            water * 100 >= adjacent.len() * 10
        } else {
            (adjacent.len() - water) * 100 >= adjacent.len() * 30
        }
    }

    pub(in crate::sim) fn alter_terrain(&mut self, x: i32, y: i32, target: Terrain) {
        let old = self.tile(x, y).terrain;
        if target == Terrain::Forest
            && matches!(old, Terrain::Grassland | Terrain::Plains | Terrain::Tundra)
        {
            self.forests.planted.insert((x, y), old);
        } else if target != Terrain::Forest {
            self.forests.planted.remove(&(x, y));
        }
        let tile = self.tile_mut(x, y);
        let changed_class = tile.terrain.is_water() != target.is_water();
        tile.apply_terrain_change(target);
        for unit in self
            .units
            .iter_mut()
            .filter(|unit| (unit.x, unit.y) == (x, y))
        {
            if unit
                .work_kind
                .is_some_and(|kind| matches!(kind, WorkKind::Cultivate | WorkKind::Plant))
            {
                unit.clear_work();
            }
        }
        if !changed_class {
            return;
        }
        let stranded: Vec<_> = self
            .units
            .iter()
            .filter(|unit| (unit.x, unit.y) == (x, y) && unit.transport.is_none())
            .filter(|unit| !unit.kind.is_aircraft() && unit.kind.is_naval() != target.is_water())
            .map(|unit| unit.id)
            .collect();
        for id in stranded {
            let Some(unit) = self.unit_by_id(id) else {
                continue;
            };
            let destination = self.map_wrap.eight_way_neighbors(x, y).find(|&(nx, ny)| {
                self.movement_cost_for(unit, nx, ny).is_some()
                    && !self.treaty_blocks_move(unit, nx, ny)
                    && !self.any_unit_at(nx, ny, |other| self.at_war(unit.owner, other.owner))
                    && !self.cities.iter().any(|city| {
                        (city.x, city.y) == (nx, ny) && self.at_war(city.owner, unit.owner)
                    })
            });
            // Land cargo can stand on the newly reclaimed tile while the ship moves.
            for passenger in self
                .units
                .iter_mut()
                .filter(|unit| unit.transport == Some(id))
            {
                passenger.transport = None;
                passenger.clear_work();
            }
            if let Some((nx, ny)) = destination {
                let unit = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
                (unit.x, unit.y) = (nx, ny);
                unit.clear_work();
                unit.moves_left = 0;
            } else {
                if let Some(unit) = self.units.iter().find(|unit| unit.id == id) {
                    self.trace
                        .unit_removed(self.turn, unit, lifecycle::UnitRemoval::TerrainLoss);
                }
                self.units.retain(|unit| unit.id != id);
                self.discard_unit_ai(id);
            }
        }
        self.refresh_visibility();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Building, Command, HUMAN, Resource, Tech, UnitKind, offset_native_by_map};

    /// City tile output reads each terrain's own Conquests record, so Civ III
    /// identities no longer fall back to the C2C3 record they borrow.
    #[test]
    fn city_tiles_yield_their_conquests_terrain_record() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        let city = game.cities[0].clone();
        let worked = offset_native_by_map(10, 20, 1, 0);
        let yields = |game: &Simulation, terrain: Terrain, road: bool, mine: bool| {
            let mut tile = game.tile(worked.0, worked.1).clone();
            (tile.terrain, tile.resource, tile.river) = (terrain, None, false);
            (tile.road, tile.mine, tile.irrigation, tile.railroad) = (road, mine, false, false);
            game.ruleset_city_tile_yields(
                &city,
                worked,
                &tile,
                false,
                false,
                None,
                crate::sim::Government::MONARCHY,
            )
        };
        assert_eq!(yields(&game, Terrain::FloodPlains, false, false), (3, 0, 0));
        assert_eq!(
            yields(&game, Terrain::GrasslandShield, false, false),
            (2, 1, 0)
        );
        assert_eq!(yields(&game, Terrain::Volcano, false, false), (0, 3, 0));
        assert_eq!(yields(&game, Terrain::Grassland, false, true), (2, 1, 0));
        assert_eq!(yields(&game, Terrain::Hills, true, false), (1, 1, 1));
        assert_eq!(yields(&game, Terrain::Ocean, false, false), (0, 0, 0));
    }

    /// Conquests records decide where workers may mine or irrigate and where
    /// cities may stand.
    #[test]
    fn workers_and_settlers_follow_conquests_terrain_rules() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let (x, y) = (10, 20);
        let tile = game.tile_mut(x, y);
        (tile.terrain, tile.resource, tile.river) = (Terrain::Grassland, None, false);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        assert!(game.apply(Command::Work(worker, WorkKind::Mine)));

        let hills = offset_native_by_map(x, y, 2, 0);
        let tile = game.tile_mut(hills.0, hills.1);
        (tile.terrain, tile.resource, tile.river) = (Terrain::Hills, None, true);
        let hill_worker = game.spawn_unit(HUMAN, UnitKind::Worker, hills.0, hills.1);
        assert!(!game.apply(Command::Work(hill_worker, WorkKind::Irrigation)));

        let marsh = offset_native_by_map(x, y, 0, 4);
        let tile = game.tile_mut(marsh.0, marsh.1);
        (tile.terrain, tile.resource) = (Terrain::Marsh, None);
        let settler = game.spawn_unit(HUMAN, UnitKind::Settler, marsh.0, marsh.1);
        assert!(!game.apply(Command::FoundCity(settler)));
        game.tile_mut(marsh.0, marsh.1).terrain = Terrain::Plains;
        assert!(game.apply(Command::FoundCity(settler)));
    }

    #[test]
    fn terrain_changes_report_the_same_duration_as_work_orders() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);

        game.tile_mut(x, y).terrain = Terrain::Forest;
        use crate::world::TerrainBase;
        for (base, result) in [
            (TerrainBase::Plains, Terrain::Plains),
            (TerrainBase::Grassland, Terrain::Grassland),
            (TerrainBase::Tundra, Terrain::Tundra),
        ] {
            game.tile_mut(x, y).base_terrain = base;
            assert_eq!(
                game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Cultivate),
                Some((result, 4))
            );
        }
        game.tile_mut(x, y).terrain = Terrain::Jungle;
        assert_eq!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Cultivate),
            Some((Terrain::Grassland, 24))
        );
        game.tile_mut(x, y).terrain = Terrain::Marsh;
        assert_eq!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Cultivate),
            Some((Terrain::Grassland, 16))
        );
        game.tile_mut(x, y).terrain = Terrain::Forest;
        assert_eq!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Plant),
            None
        );

        game.tile_mut(x, y).terrain = Terrain::Grassland;
        assert_eq!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Plant),
            Some((Terrain::Forest, 9))
        );
        assert_eq!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Cultivate),
            None
        );

        // Neither on another civilization's land nor on a city.
        game.tile_mut(x, y).owner = Some(1);
        assert_eq!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Plant),
            None
        );
        game.tile_mut(x, y).owner = Some(HUMAN);
        assert!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Plant)
                .is_some()
        );
        game.create_city(HUMAN, x, y);
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        assert_eq!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Plant),
            None
        );
    }

    #[test]
    fn transported_workers_build_oil_platforms_but_not_land_improvements() {
        let game = Simulation::new(crate::test_support::seeded_map());
        game.transport_worker_actions_test();
    }

    #[test]
    fn deep_ocean_oil_platform_requires_technology_and_enables_offshore_shields() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        let (sx, sy) = offset_native_by_map(x, y, 1, 0);
        game.tile_mut(x, y).terrain = Terrain::Grassland;
        game.tile_mut(sx, sy).terrain = Terrain::Ocean;
        game.tile_mut(sx, sy).resource = Some(Resource::Oil);
        game.create_city(HUMAN, x, y);
        let ship = game.spawn_unit(HUMAN, UnitKind::Transport, sx, sy);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, sx, sy);
        assert!(game.apply(Command::BoardOrDeboard(worker)));
        assert!(!game.apply(Command::Work(ship, WorkKind::OilPlatform)));
        game.players[HUMAN].known.push(Tech::MINIATURIZATION);
        game.cities[0].worked_tiles = vec![(sx, sy)];
        game.cities[0].buildings.push(Building::OFFSHORE_PLATFORM);
        let before = game.city_yields(&game.cities[0]).1;
        assert!(game.apply(Command::Work(worker, WorkKind::OilPlatform)));
        for _ in 0..10 {
            game.update_activities_and_restore();
        }
        assert!(game.tile(sx, sy).oil_platform);
        // The Offshore Platform already gave its shield.
        assert_eq!(game.city_yields(&game.cities[0]).1, before);
    }

    /// Flood Plains borrow the Desert record for yields but take no mine, so
    /// workers cannot spend turns on a mine that would add nothing.
    #[test]
    fn flood_plains_cannot_be_mined_though_desert_can() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::FloodPlains;
        game.tile_mut(x, y).resource = None;
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        assert!(!game.apply(Command::Work(worker, WorkKind::Mine)));
        assert!(!game.tile(x, y).mine);

        game.tile_mut(x, y).terrain = Terrain::Desert;
        assert!(game.apply(Command::Work(worker, WorkKind::Mine)));
    }

    #[test]
    fn oil_well_requires_refining_and_mined_oil_terrain_then_adds_a_shield() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Desert;
        game.tile_mut(x, y).mine = true;
        game.tile_mut(x, y).resource = Some(Resource::Oil);
        let before = game.tile(x, y).yields().1;
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);

        assert!(!game.apply(Command::Work(worker, WorkKind::OilWell)));
        game.players[HUMAN].known.push(Tech::REFINING);
        assert!(game.apply(Command::Work(worker, WorkKind::OilWell)));
        for _ in 0..5 {
            game.update_activities_and_restore();
        }

        let tile = game.tile(x, y);
        assert!(tile.oil_well);
        assert!(tile.mine);
        assert_eq!(tile.yields().1, before + 1);

        let glacier = offset_native_by_map(x, y, 1, 0);
        game.tile_mut(glacier.0, glacier.1).terrain = Terrain::Glacier;
        game.tile_mut(glacier.0, glacier.1).mine = true;
        game.tile_mut(glacier.0, glacier.1).resource = Some(Resource::Oil);
        let second_worker = game.spawn_unit(HUMAN, UnitKind::Worker, glacier.0, glacier.1);
        assert!(game.apply(Command::Work(second_worker, WorkKind::OilWell)));
    }

    #[test]
    fn clearing_forest_credits_the_nearest_owned_city() {
        let mut game = Simulation::empty_grassland_world();
        game.create_city(HUMAN, 20, 40);
        game.create_city(HUMAN, 11, 20);
        for city in &mut game.cities {
            city.production = crate::sim::Production::Unit(UnitKind::Settler);
        }
        game.tile_mut(10, 20).terrain = Terrain::Forest;
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 20);
        assert!(game.apply(Command::Work(worker, WorkKind::Cultivate)));
        for _ in 0..10 {
            game.update_activities_and_restore();
        }
        assert_eq!(game.cities[0].shields, 0);
        assert_eq!(game.cities[1].shields, 10);
        assert!(game.cities[1].bought_production);
        game.credit_forest(HUMAN, 10, 20);
        assert_eq!(game.cities[1].shields, 10);
    }

    #[test]
    fn forest_without_recipient_cannot_pay_after_a_city_is_founded() {
        let mut game = Simulation::empty_grassland_world();
        game.create_city(HUMAN, 20, 40);
        game.credit_forest(HUMAN, 10, 20);
        assert_eq!(game.cities[0].shields, 0);
        game.create_city(HUMAN, 11, 20);
        game.cities[1].production = crate::sim::Production::Unit(UnitKind::Settler);
        game.credit_forest(HUMAN, 10, 20);
        assert_eq!(game.cities[1].shields, 0);
        game.alter_terrain(10, 20, Terrain::Forest);
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, 10, 20);
        assert_eq!(
            game.terrain_work(game.unit_by_id(worker).unwrap(), WorkKind::Cultivate),
            Some((Terrain::Grassland, 4))
        );
    }

    #[test]
    fn workers_cultivate_terrain_but_have_no_transform_action() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let (x, y) = (10, 20);
        game.tile_mut(x, y).terrain = Terrain::Forest;
        game.tile_mut(x, y).base_terrain = crate::world::TerrainBase::Plains;
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        assert!(game.apply(Command::Work(worker, WorkKind::Cultivate)));
        for _ in 0..10 {
            game.update_activities_and_restore();
        }
        assert_eq!(game.tile(x, y).terrain, Terrain::Plains);
    }
}
