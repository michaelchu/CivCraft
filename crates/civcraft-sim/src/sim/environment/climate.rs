//! Global warming as in Conquests (`0x4fdc0c`, ENV-01).

use crate::sim::{Contamination, Simulation, Terrain, terrain_work::ground_beneath};

/// What global warming and the cleanup advisor remember between turns.
#[derive(Clone, Default)]
pub(in crate::sim) struct ClimateState {
    /// Nuclear weapons that went off and meltdowns so far (`0xa74e90`).
    nuclear_events: i32,
    /// Tiles with pollution, then fallout, at the last environmental update.
    current: [i32; 2],
}

impl ClimateState {
    pub(in crate::sim) fn restore(nuclear_events: i32, current: [i32; 2]) -> Self {
        Self {
            nuclear_events,
            current,
        }
    }
    pub(in crate::sim) fn nuclear_events(&self) -> i32 {
        self.nuclear_events
    }
    pub(in crate::sim) fn record_nuclear_event(&mut self) {
        self.nuclear_events = self.nuclear_events.saturating_add(1);
    }
    pub(in crate::sim) fn current(&self) -> [i32; 2] {
        self.current
    }
    #[cfg(test)]
    pub(in crate::sim) fn set_current(&mut self, current: [i32; 2]) {
        self.current = current;
    }
}

impl Simulation {
    /// How much a Worker's advisor wants `target` cleaned: by the tiles counted
    /// at the last update, not a recount after Workers have cleaned some.
    pub(in crate::sim) fn worker_climate_urgency(&self, target: Contamination) -> i32 {
        50 * self.climate.current[usize::from(target == Contamination::Fallout)]
    }

    /// The pollution points of every city, and the square of the nuclear
    /// events so far. Polluted tiles do not count.
    pub(in crate::sim) fn world_pollution(&self) -> i32 {
        let cities: i32 = self
            .cities
            .iter()
            .map(|city| Self::city_pollution(city).total())
            .sum();
        let nuclear = self.climate.nuclear_events;
        cities.saturating_add(nuclear.saturating_mul(nuclear))
    }

    pub(in crate::sim) fn update_climate(&mut self) {
        self.climate.current = [Contamination::Pollution, Contamination::Fallout].map(|target| {
            let dirty = self.tiles.iter().filter(|t| t.has_contamination(target));
            dirty.count() as i32
        });
        let pollution = self.world_pollution();
        let tiles = self.tiles.len() as i32;
        for _ in 0..=pollution / 10 {
            if self.rand_below(tiles) < pollution {
                let index = self.rand_below(tiles) as usize;
                let (x, y) = self.map_wrap.position(index);
                self.degrade_tile(x, y);
            }
        }
    }

    /// What BIQ TERR `pollutionEffect` makes of the tile. Marsh, hills,
    /// tundra and water stay as they are.
    fn degraded_terrain(&self, x: i32, y: i32) -> Option<Terrain> {
        let tile = self.tile(x, y);
        match tile.terrain {
            Terrain::Grassland | Terrain::GrasslandShield => Some(Terrain::Plains),
            Terrain::Plains => Some(Terrain::Desert),
            Terrain::Forest | Terrain::Jungle => Some(
                self.forests
                    .planted
                    .get(&(x, y))
                    .copied()
                    .unwrap_or_else(|| ground_beneath(tile, Terrain::Grassland)),
            ),
            _ => None,
        }
    }

    /// Global warming or a nuclear weapon wears a tile down, taking its
    /// irrigation and mine (`0x4fde4c`).
    pub(in crate::sim) fn degrade_tile(&mut self, x: i32, y: i32) {
        let Some(target) = self.degraded_terrain(x, y) else {
            return;
        };
        let viewer = self.viewer();
        let from = self.tile(x, y).terrain;
        self.alter_terrain(x, y, target);
        let tile = self.tile_mut(x, y);
        tile.irrigation = false;
        tile.farmland = false;
        tile.mine = false;
        if tile.owner == Some(viewer) {
            self.report_warmed_tile((x, y), from, target);
        }
    }

    /// Global warming changed a tile of our own land: `GLOBALWARMING`.
    /// `GLOBALWARMING_FOREST_JUNGLE` is not used: its words carry a stray
    /// quotation mark, and a forest's change reads as well this way.
    pub(in crate::sim) fn report_warmed_tile(
        &mut self,
        (x, y): (i32, i32),
        from: Terrain,
        to: Terrain,
    ) {
        let (from, to) = (from.name(), to.name());
        self.add_event(format!("Global Warming has turned {from} into {to}!"));
        self.in_script_words(
            "GLOBALWARMING",
            &[("$TERRAIN0", from.to_owned()), ("$TERRAIN1", to.to_owned())],
        );
        self.caption_last_notice_at(x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Building, HUMAN};
    use crate::world::TerrainBase;

    #[test]
    fn worker_disaster_priority_uses_last_update_counts_until_the_next_update() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.climate.current = [6, 2];
        for tile in &mut game.tiles {
            tile.pollution = false;
            tile.fallout = false;
        }
        // Cleaning during a worker phase does not alter the counts already
        // supplied to that phase's advisor.
        assert_eq!(game.worker_climate_urgency(Contamination::Pollution), 300);
        assert_eq!(game.worker_climate_urgency(Contamination::Fallout), 100);
        game.update_climate();
        assert_eq!(game.climate.current, [0, 0]);
    }

    /// 60 points and five nuclear events make 85; dirty tiles add nothing.
    #[test]
    fn world_pollution_is_city_points_and_nuclear_events_squared() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.create_city(HUMAN, 12, 24);
        game.cities[0].size = 12;
        game.cities[0].buildings = vec![Building::PALACE];
        assert_eq!(game.world_pollution(), 0);
        for tile in game.tiles.iter_mut().take(40) {
            tile.pollution = true;
        }
        game.cities[0].size = 72;
        for _ in 0..5 {
            game.climate.record_nuclear_event();
        }
        assert_eq!(game.world_pollution(), 85);
    }

    #[test]
    fn a_clean_world_never_warms_and_a_dirty_one_does() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        for _ in 0..200 {
            game.update_climate();
        }
        assert!(game.tiles.iter().all(|t| t.terrain == Terrain::Grassland));
        // Enough that every one of its tries passes.
        while game.world_pollution() < game.tiles.len() as i32 {
            game.climate.record_nuclear_event();
        }
        let tries = game.world_pollution() as usize / 10 + 1;
        game.update_climate();
        let warmed = game.tiles.iter().filter(|t| t.terrain == Terrain::Plains);
        let warmed = warmed.count();
        assert!(warmed > 0 && warmed <= tries, "{warmed} of {tries}");
    }

    #[test]
    fn degraded_land_follows_the_civ_iii_table_and_loses_its_works() {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let at = (12, 24);
        let mut after = |terrain, base| {
            let tile = game.tile_mut(at.0, at.1);
            tile.terrain = terrain;
            tile.base_terrain = base;
            tile.irrigation = true;
            tile.mine = true;
            tile.road = true;
            game.degrade_tile(at.0, at.1);
            let tile = game.tile(at.0, at.1);
            assert_eq!(tile.irrigation || tile.mine, tile.terrain == terrain);
            assert!(tile.road);
            tile.terrain
        };
        use Terrain::*;
        for (from, base, to) in [
            (Grassland, TerrainBase::Grassland, Plains),
            (GrasslandShield, TerrainBase::Grassland, Plains),
            (Plains, TerrainBase::Plains, Desert),
            (Forest, TerrainBase::Plains, Plains),
            (Forest, TerrainBase::Tundra, Tundra),
            (Jungle, TerrainBase::Grassland, Grassland),
            (Marsh, TerrainBase::Grassland, Marsh),
            (Desert, TerrainBase::Desert, Desert),
            (Tundra, TerrainBase::Tundra, Tundra),
            (Hills, TerrainBase::Grassland, Hills),
        ] {
            assert_eq!(after(from, base), to, "{from:?}");
        }
    }

    #[test]
    fn global_warming_names_each_change_to_our_own_land() {
        let mut game = Simulation::flat_world(Terrain::Plains);
        game.tile_mut(12, 24).owner = Some(game.viewer());
        let last = game.last_notification_id();
        game.degrade_tile(12, 24);
        game.degrade_tile(20, 24);
        assert_eq!(game.script_tags_since(last), ["GLOBALWARMING"]);
    }
}
