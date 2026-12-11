//! Climate pressure and its effects on the game world.

use crate::rules::terrain_catalog::{EngineTerrain, TerrainFlag};
use crate::sim::{Contamination, MAP_H, MAP_W, Simulation, Terrain};

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct ClimatePressure {
    accumulated: i32,
    level: i32,
}

const MAP_AREA: i32 = MAP_W * MAP_H;
const GLOBAL_WARMING_SUSTAINED_TURNS: i32 = 3;

/// Environmental upset state, indexed by pollution then fallout.
#[derive(Clone)]
pub(in crate::sim) struct ClimateState {
    pressure: [ClimatePressure; 2],
    /// Contaminated tiles counted by the last environmental update.
    current: [i32; 2],
}

impl Default for ClimateState {
    fn default() -> Self {
        Self::new(MAP_AREA as usize)
    }
}

impl ClimateState {
    pub(in crate::sim) fn new(area: usize) -> Self {
        Self::restore(
            [
                ClimatePressure {
                    accumulated: 0,
                    level: 1,
                },
                ClimatePressure::new(area),
            ],
            [0; 2],
        )
    }
    /// Rebuilds the state from the two parts the save format stores apart.
    pub(in crate::sim) fn restore(pressure: [ClimatePressure; 2], current: [i32; 2]) -> Self {
        Self { pressure, current }
    }
    pub(in crate::sim) fn pressure(&self) -> &[ClimatePressure; 2] {
        &self.pressure
    }
    pub(in crate::sim) fn current(&self) -> [i32; 2] {
        self.current
    }
    #[cfg(test)]
    pub(in crate::sim) fn set_current(&mut self, current: [i32; 2]) {
        self.current = current;
    }
}

impl ClimatePressure {
    fn new(area: usize) -> Self {
        Self {
            accumulated: 0,
            level: (area as i32 + 499) / 500,
        }
    }
}
impl Default for ClimatePressure {
    fn default() -> Self {
        Self {
            accumulated: 0,
            level: (MAP_AREA + 499) / 500,
        }
    }
}

impl Simulation {
    pub(in crate::sim) fn worker_climate_urgency(&self, target: Contamination) -> i32 {
        let index = usize::from(target == Contamination::Fallout);
        let pressure = self.climate.pressure[index];
        // autoworkers.c: cached heating/cooling from the last environmental
        // update, not a recount after workers have already cleaned tiles.
        50 * self.climate.current[index] / ((pressure.level + 1) / 2).max(1) + pressure.accumulated
    }

    pub(in crate::sim) fn global_warming_threshold(bout: i32) -> i32 {
        8 + 2 * (bout.max(1) - 1)
    }

    fn global_warming_target(terrain: Terrain) -> Option<Terrain> {
        match terrain {
            Terrain::Forest | Terrain::Jungle => Some(Terrain::Grassland),
            Terrain::Grassland | Terrain::GrasslandShield => Some(Terrain::Plains),
            Terrain::Plains => Some(Terrain::Desert),
            _ => None,
        }
    }

    pub(in crate::sim) fn update_climate(&mut self) {
        let pollution_count = self
            .tiles
            .iter()
            .filter(|tile| tile.has_contamination(Contamination::Pollution))
            .count() as i32;
        self.climate.current[0] = pollution_count;
        let mut warming = self.climate.pressure[0];
        let bout = warming.level.max(1);
        if pollution_count >= Self::global_warming_threshold(bout) {
            warming.accumulated += 1;
            if warming.accumulated >= GLOBAL_WARMING_SUSTAINED_TURNS {
                let strength =
                    (self.map_wrap.width() / 10 + self.map_wrap.height() / 10).max(1) + bout * 2;
                self.change_climate(true, strength);
                warming.accumulated = 0;
                warming.level = bout + 1;
            }
        } else {
            warming.accumulated = 0;
        }
        self.climate.pressure[0] = warming;

        let fallout_count = self
            .tiles
            .iter()
            .filter(|tile| tile.has_contamination(Contamination::Fallout))
            .count() as i32;
        // srv_main.c:update_environmental_upset, default percent=100.
        self.climate.current[1] = fallout_count;
        let mut pressure = self.climate.pressure[1];
        pressure.accumulated += fallout_count;
        if pressure.accumulated < pressure.level {
            pressure.accumulated = 0;
        } else {
            pressure.accumulated -= pressure.level;
            if self.rand_below((self.tiles.len() as i32 + 19) / 20) < pressure.accumulated {
                let strength = self.map_wrap.width() / 10
                    + self.map_wrap.height() / 10
                    + pressure.accumulated * 5;
                self.change_climate(false, strength);
                pressure.accumulated = 0;
                pressure.level += (self.tiles.len() as i32 + 999) / 1000;
            }
        }
        self.climate.pressure[1] = pressure;
    }

    fn climate_target(&self, x: i32, y: i32, warming: bool) -> Option<Terrain> {
        let tile = self.tile(x, y);
        let wet = tile.river
            || self.map_wrap.eight_way_neighbors(x, y).any(|(nx, ny)| {
                let adjacent = self.tile(nx, ny);
                adjacent.terrain.is_water() || adjacent.river
            });
        let spec = tile.terrain.engine_spec()?;
        let (preferred_result, fallback_result) = match (warming, wet) {
            (true, true) => (spec.warmer_wetter_result, spec.warmer_drier_result),
            (true, false) => (spec.warmer_drier_result, spec.warmer_wetter_result),
            (false, true) => (spec.cooler_wetter_result, spec.cooler_drier_result),
            (false, false) => (spec.cooler_drier_result, spec.cooler_wetter_result),
        };
        // As in climate_change(), a missing preferred terrain result means
        // this terrain is not changed for its current moisture class; only a
        // present result rejected by local geometry permits trying fallback.
        let preferred = preferred_result.and_then(EngineTerrain::civ3_terrain)?;
        if self.climate_change_allowed(x, y, preferred) {
            return Some(preferred);
        }
        let fallback = fallback_result.and_then(EngineTerrain::civ3_terrain)?;
        self.climate_change_allowed(x, y, fallback)
            .then_some(fallback)
    }

    /// Climate changes use terrain-control parameters, while worker
    /// transforms keep the separate CivCraft legality helper in terrain_work.
    fn climate_change_allowed(&self, x: i32, y: i32, target: Terrain) -> bool {
        let Some(source) = self.tile(x, y).terrain.engine_spec() else {
            return false;
        };
        let Some(target) = target.engine_spec() else {
            return false;
        };
        if self.city_at(x, y).is_some() && target.has_flag(TerrainFlag::NoCities) {
            return false;
        }

        let adjacent: Vec<_> = self.map_wrap.eight_way_neighbors(x, y).collect();
        // CivCraft uses eight directional slots. can_reclaim_ocean() counts
        // absent/off-map slots as non-ocean, so the denominator includes bounded-Y slots too.
        const DIRECTION_SLOTS: i32 = crate::sim::topology::EIGHT_WAY_DIRS.len() as i32;
        let adjacent_ocean = adjacent
            .iter()
            .filter(|&&(nx, ny)| {
                self.tile(nx, ny)
                    .terrain
                    .engine_spec()
                    .is_some_and(|spec| spec.oceanic)
            })
            .count() as i32;

        use crate::rules::terrain_catalog::{
            FREEZE_REQUIREMENT, LAND_CHANNEL_REQUIREMENT, OCEAN_RECLAIM_REQUIREMENT,
            THAW_REQUIREMENT,
        };
        if source.oceanic && !target.oceanic {
            // can_reclaim_ocean(): the percentage becomes a slot count.
            let land_slots = DIRECTION_SLOTS - adjacent_ocean;
            if land_slots < OCEAN_RECLAIM_REQUIREMENT.slots_required(DIRECTION_SLOTS) {
                return false;
            }
        } else if !source.oceanic && target.oceanic {
            // Deviation kept from the original port: Freeciv's
            // can_channel_land() compares a percentage of the adjacent tiles,
            // but this passes the raw ocean-neighbour count (0-8), so the
            // C2C3 value 10 can never be met and land never channels. Only
            // Glacier's warmer/wetter Lake result reaches this branch; global
            // warming uses `global_warming_target` and no cooler result is
            // oceanic, so no live climate change is affected.
            if !LAND_CHANNEL_REQUIREMENT.admits(adjacent_ocean) {
                return false;
            }
        }

        let source_frozen = source.has_flag(TerrainFlag::Frozen);
        let target_frozen = target.has_flag(TerrainFlag::Frozen);
        let frozen_neighbors = adjacent
            .iter()
            .filter(|&&(nx, ny)| {
                self.tile(nx, ny)
                    .terrain
                    .engine_spec()
                    .is_some_and(|spec| spec.has_flag(TerrainFlag::Frozen))
            })
            .count() as i32;
        // Same deviation as the channel check: Freeciv's can_thaw_terrain()
        // and can_freeze_terrain() use percentages, these use the count. C2C3
        // sets both thresholds to 0, which every value admits either way.
        if source_frozen && !target_frozen {
            if !THAW_REQUIREMENT.admits(100 - frozen_neighbors) {
                return false;
            }
        } else if !source_frozen && target_frozen && !FREEZE_REQUIREMENT.admits(frozen_neighbors) {
            return false;
        }
        true
    }

    /// Global warming changed a tile of our own land: `GLOBALWARMING`.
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

    pub(in crate::sim) fn change_climate(&mut self, warming: bool, mut strength: i32) {
        let viewer = self.viewer();
        // Our own land that warming changed, as Civ III tells of it.
        let mut ours = Vec::new();
        let mut used = vec![false; self.tiles.len()];
        for _ in 0..self.tiles.len() {
            if strength == 0 {
                break;
            }
            let (index, x, y) = loop {
                let x = self.rand_below(self.map_wrap.width());
                let y = self.rand_below(self.map_wrap.height());
                let index = self.map_wrap.index(x, y);
                if !used[index] {
                    break (index, x, y);
                }
            };
            used[index] = true;
            let target = if warming {
                Self::global_warming_target(self.tiles[index].terrain)
            } else {
                self.climate_target(x, y, false)
            };
            if let Some(target) = target {
                let before = self.tiles[index].terrain;
                if before != target {
                    if warming && self.tiles[index].owner == Some(viewer) {
                        ours.push(((x, y), before, target));
                    }
                    self.alter_terrain(x, y, target);
                }
                strength -= 1;
            }
        }
        self.add_event(if warming {
            "Global warming has occurred."
        } else {
            "Nuclear winter has occurred."
        });
        // GLOBALWARMING_FOREST_JUNGLE is not used: its words carry a stray
        // quotation mark, and a forest's change reads as well this way.
        for (at, from, to) in ours {
            self.report_warmed_tile(at, from, to);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_disaster_priority_uses_last_update_counts_until_the_next_update() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.climate.current = [6, 2];
        game.climate.pressure = [
            ClimatePressure {
                accumulated: 3,
                level: 5,
            },
            ClimatePressure {
                accumulated: 1,
                level: 4,
            },
        ];
        for tile in &mut game.tiles {
            tile.pollution = false;
            tile.fallout = false;
        }
        // Removing contamination during a worker phase does not alter the
        // environmental snapshot already supplied to that phase's advisor.
        assert_eq!(game.worker_climate_urgency(Contamination::Pollution), 103);
        assert_eq!(game.worker_climate_urgency(Contamination::Fallout), 51);
        game.update_climate();
        assert_eq!(game.climate.current, [0, 0]);
        assert_eq!(game.worker_climate_urgency(Contamination::Pollution), 0);
        assert_eq!(game.worker_climate_urgency(Contamination::Fallout), 0);
    }

    #[test]
    fn climate_obeys_moisture_and_checks_the_fallback_only_when_blocked() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
            let tile = game.tile_mut(nx, ny);
            tile.terrain = Terrain::Plains;
            tile.river = false;
        }
        let tile = game.tile_mut(x, y);
        tile.terrain = Terrain::Grassland;
        tile.river = false;
        assert_eq!(game.climate_target(x, y, false), Some(Terrain::Tundra));
        game.tile_mut(x, y).river = true;
        assert_eq!(game.climate_target(x, y, false), Some(Terrain::Marsh));
        game.tile_mut(x, y).river = false;
        let (diagonal_x, diagonal_y) = game.map_wrap.eight_way_neighbor(x, y, 1).unwrap();
        game.tile_mut(diagonal_x, diagonal_y).terrain = Terrain::Coast;
        assert_eq!(game.climate_target(x, y, false), Some(Terrain::Marsh));
        game.tile_mut(diagonal_x, diagonal_y).terrain = Terrain::Plains;
        game.tile_mut(x, y).terrain = Terrain::Glacier;
        assert_eq!(game.climate_target(x, y, true), Some(Terrain::Tundra));
        game.tile_mut(diagonal_x, diagonal_y).terrain = Terrain::Coast;
        game.tile_mut(x, y).terrain = Terrain::Jungle;
        assert_eq!(game.climate_target(x, y, false), None);
    }

    #[test]
    fn climate_uses_selected_terrain_results_for_civ_iii_sea_and_ocean() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
            let tile = game.tile_mut(nx, ny);
            tile.terrain = Terrain::Plains;
            tile.river = false;
        }
        let water_neighbor = game.map_wrap.eight_way_neighbor(x, y, 0).unwrap();
        game.tile_mut(water_neighbor.0, water_neighbor.1).terrain = Terrain::Coast;
        game.tile_mut(x, y).terrain = Terrain::Sea;
        assert_eq!(game.climate_target(x, y, false), Some(Terrain::Glacier));

        // Civ III Ocean maps to C2C3 Deep Ocean, whose cooler results are both
        // "no". The previous terrain match incorrectly cooled Deep Ocean.
        game.tile_mut(x, y).terrain = Terrain::Ocean;
        assert_eq!(game.climate_target(x, y, false), None);
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn climate_uses_ruleset_land_channel_requirement_instead_of_worker_thresholds() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        for (nx, ny) in game.map_wrap.eight_way_neighbors(x, y) {
            let tile = game.tile_mut(nx, ny);
            tile.terrain = Terrain::Plains;
            tile.river = false;
        }
        let wet_neighbor = game.map_wrap.eight_way_neighbor(x, y, 0).unwrap();
        game.tile_mut(wet_neighbor.0, wet_neighbor.1).terrain = Terrain::Coast;
        game.tile_mut(x, y).terrain = Terrain::Glacier;

        // C2C3 sets land_channel_requirement=10. Freeciv reads it as a
        // percentage, but climate_change_allowed() compares it with the raw
        // count of ocean neighbours, of which a tile has at most eight
        // (EIGHT_WAY_DIRS). The warmer/wetter Lake result is therefore
        // rejected and the declared warmer/drier Tundra result is tried as
        // the fallback. This pins the current behavior; see AD-2.
        assert_eq!(game.climate_target(x, y, true), Some(Terrain::Tundra));
    }

    #[test]
    fn ocean_reclaim_counts_polar_slots_as_land_with_civ_iii_denominator() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (12, 0);
        let adjacent: Vec<_> = game.map_wrap.eight_way_neighbors(x, y).collect();
        assert_eq!(adjacent.len(), 5, "three bounded-Y directions are absent");
        for (nx, ny) in adjacent {
            game.tile_mut(nx, ny).terrain = Terrain::Sea;
        }
        game.tile_mut(x, y).terrain = Terrain::Sea;

        // With eight slots, the three missing polar neighbors satisfy the
        // 30% land requirement. A six-slot Freeciv denominator would reject
        // the same neighborhood (only one of its six slots is non-ocean).
        assert!(game.climate_change_allowed(x, y, Terrain::Grassland));
    }

    #[test]
    fn global_warming_names_each_change_to_our_own_land() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let viewer = game.viewer();
        for tile in &mut game.tiles {
            tile.terrain = Terrain::Plains;
            tile.owner = Some(viewer);
        }
        let last = game.last_notification_id();
        game.change_climate(true, 3);
        assert_eq!(
            game.script_tags_since(last),
            ["GLOBALWARMING", "GLOBALWARMING", "GLOBALWARMING"]
        );
        for tile in &mut game.tiles {
            tile.owner = None;
        }
        let last = game.last_notification_id();
        game.change_climate(true, 3);
        assert!(game.script_tags_since(last).is_empty());
    }

    #[test]
    fn global_warming_uses_civ_iii_threshold_sustained_turns_and_terrain_degradation() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for tile in &mut game.tiles {
            tile.pollution = false;
            tile.fallout = false;
        }
        assert_eq!(Simulation::global_warming_threshold(1), 8);
        assert_eq!(Simulation::global_warming_threshold(2), 10);
        assert_eq!(Simulation::global_warming_threshold(3), 12);

        // Below threshold (7 < 8) never triggers warming.
        for tile in game.tiles.iter_mut().take(7) {
            tile.pollution = true;
        }
        for _ in 0..5 {
            game.update_climate();
        }
        assert_eq!(game.climate.pressure()[0].level, 1);
        assert_eq!(game.climate.pressure()[0].accumulated, 0);

        // Meet bout 1 threshold (8 polluted tiles) for 2 turns, then drop below
        // threshold -> sustained counter resets without triggering warming.
        game.tiles[7].pollution = true;
        game.update_climate();
        game.update_climate();
        assert_eq!(game.climate.pressure()[0].accumulated, 2);
        assert_eq!(game.climate.pressure()[0].level, 1);

        game.tiles[7].pollution = false;
        game.update_climate();
        assert_eq!(game.climate.pressure()[0].accumulated, 0);
        assert_eq!(game.climate.pressure()[0].level, 1);

        // Sustain 8 polluted tiles for 3 consecutive turns -> triggers bout 1
        // and advances threshold to bout 2 (10 tiles).
        game.tiles[7].pollution = true;
        for _ in 0..GLOBAL_WARMING_SUSTAINED_TURNS {
            game.update_climate();
        }
        assert_eq!(game.climate.pressure()[0].level, 2);
        assert_eq!(game.climate.pressure()[0].accumulated, 0);
        assert!(
            game.events
                .iter()
                .any(|event| event == "Global warming has occurred.")
        );

        // Bout 2 requires 10 polluted tiles; 9 polluted tiles does not advance.
        game.tiles[8].pollution = true;
        for _ in 0..GLOBAL_WARMING_SUSTAINED_TURNS {
            game.update_climate();
        }
        assert_eq!(game.climate.pressure()[0].level, 2);
        assert_eq!(game.climate.pressure()[0].accumulated, 0);

        // 10 polluted tiles for 3 turns triggers bout 2 -> advances to bout 3.
        game.tiles[9].pollution = true;
        for _ in 0..GLOBAL_WARMING_SUSTAINED_TURNS {
            game.update_climate();
        }
        assert_eq!(game.climate.pressure()[0].level, 3);

        // Verify Civ III terrain degradation mapping.
        assert_eq!(
            Simulation::global_warming_target(Terrain::Forest),
            Some(Terrain::Grassland)
        );
        assert_eq!(
            Simulation::global_warming_target(Terrain::Jungle),
            Some(Terrain::Grassland)
        );
        assert_eq!(
            Simulation::global_warming_target(Terrain::Grassland),
            Some(Terrain::Plains)
        );
        assert_eq!(
            Simulation::global_warming_target(Terrain::GrasslandShield),
            Some(Terrain::Plains)
        );
        assert_eq!(
            Simulation::global_warming_target(Terrain::Plains),
            Some(Terrain::Desert)
        );
        assert_eq!(Simulation::global_warming_target(Terrain::Desert), None);
    }
}
