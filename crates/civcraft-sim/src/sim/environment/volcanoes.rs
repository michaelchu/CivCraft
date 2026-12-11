//! Civ III volcanic eruptions, a recorded owner exception to the Freeciv model.
//! A volcano usually smokes for a few turns, then erupts: lava strikes some of
//! the adjacent land tiles, leaving pollution.

use crate::sim::{Simulation, Terrain, VisualEvent, lifecycle};
use std::collections::BTreeMap;

/// A volcano erupts about once in this many game years.
const ERUPTION_PERIOD_YEARS: i32 = 5_000;
/// How often smoke gives warning, and for how many turns (this or one more).
const WARNING_PERCENT: i32 = 80;
const WARNING_TURNS: i32 = 2;
/// Each adjacent land tile's chance of being struck. One always is.
const LAVA_PERCENT: i32 = 50;
/// The share of its citizens a struck city loses, never its last one.
const CITY_LOSS_DIVISOR: i32 = 3;

/// Volcanoes giving warning, with the turns left before each erupts.
#[derive(Clone, Default)]
pub(in crate::sim) struct VolcanoState {
    smoking: BTreeMap<(i32, i32), i32>,
}

impl VolcanoState {
    pub(in crate::sim) fn restore(smoking: BTreeMap<(i32, i32), i32>) -> Self {
        Self { smoking }
    }
    /// Every warning, for saving.
    pub(in crate::sim) fn warnings(&self) -> &BTreeMap<(i32, i32), i32> {
        &self.smoking
    }
    pub(in crate::sim) fn is_smoking(&self, at: (i32, i32)) -> bool {
        self.smoking.contains_key(&at)
    }
    #[cfg(test)]
    pub(in crate::sim) fn warn(&mut self, at: (i32, i32), turns: i32) {
        self.smoking.insert(at, turns);
    }
}

impl Simulation {
    pub(in crate::sim) fn check_volcanoes(&mut self) {
        let years = self.years_this_turn();
        for y in 0..self.map_wrap.height() {
            for x in 0..self.map_wrap.width() {
                if self.tile(x, y).terrain != Terrain::Volcano {
                    continue;
                }
                if let Some(turns) = self.volcanoes.smoking.get_mut(&(x, y)) {
                    *turns -= 1;
                    if *turns <= 0 {
                        self.erupt(x, y);
                    }
                } else if self.rand_below(ERUPTION_PERIOD_YEARS) < years {
                    if self.rand_below(100) < WARNING_PERCENT {
                        let turns = WARNING_TURNS + self.rand_below(2);
                        self.volcanoes.smoking.insert((x, y), turns);
                        if self.viewer_sees_at(x, y) {
                            self.add_event("A volcano has begun to smoke.".to_owned());
                        }
                    } else {
                        self.erupt(x, y);
                    }
                }
            }
        }
    }

    pub(in crate::sim) fn erupt(&mut self, x: i32, y: i32) {
        self.volcanoes.smoking.remove(&(x, y));
        let land: Vec<(i32, i32)> = self
            .map_wrap
            .tiles_within_steps(x, y, 1)
            .into_iter()
            .map(|(tx, ty, _)| (tx, ty))
            .filter(|&(tx, ty)| (tx, ty) != (x, y) && !self.tile(tx, ty).terrain.is_water())
            .collect();
        let mut struck: Vec<(i32, i32)> = land
            .iter()
            .copied()
            .filter(|_| self.rand_below(100) < LAVA_PERCENT)
            .collect();
        if struck.is_empty() && !land.is_empty() {
            struck.push(land[self.rand_below(land.len() as i32) as usize]);
        }
        let mut human_struck = false;
        let mut units = Vec::new();
        for (tx, ty) in struck {
            human_struck |= self.tile(tx, ty).owner == Some(self.viewer());
            if let Some((id, owner, size)) = self
                .city_at(tx, ty)
                .map(|city| (city.id, city.owner, city.size))
            {
                human_struck |= self.is_viewer(owner);
                let loss = (size / CITY_LOSS_DIVISOR).max(1).min(size - 1);
                self.reduce_city_by(id, loss);
                continue;
            }
            for unit in self.tile_units_ordered(tx, ty) {
                human_struck |= self.is_viewer(unit.owner);
                units.push(unit.id);
            }
            self.strip_improvements(tx, ty);
            self.tile_mut(tx, ty).pollution = true;
        }
        if !units.is_empty() {
            self.remove_units_with_cargo_because(units, lifecycle::UnitRemoval::Eruption);
        }
        if human_struck || self.viewer_sees_at(x, y) {
            self.add_event("A volcano has erupted!".to_owned());
        }
        self.publish_visual_event(VisualEvent::Eruption { x, y });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::UnitKind;

    fn volcano() -> (Simulation, (i32, i32), Vec<(i32, i32)>) {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        let at = (20, 24);
        let around: Vec<_> = sim
            .map_wrap
            .tiles_within_steps(at.0, at.1, 1)
            .into_iter()
            .map(|(x, y, _)| (x, y))
            .filter(|&tile| tile != at)
            .collect();
        for &(x, y) in &around {
            let tile = sim.tile_mut(x, y);
            tile.terrain = Terrain::Grassland;
            tile.road = true;
            tile.pollution = false;
        }
        sim.tile_mut(at.0, at.1).terrain = Terrain::Volcano;
        (sim, at, around)
    }

    #[test]
    fn lava_pollutes_wrecks_and_kills_only_on_the_tiles_it_strikes() {
        let (mut sim, at, around) = volcano();
        let units: Vec<_> = around
            .iter()
            .map(|&(x, y)| (sim.spawn_unit(HUMAN, UnitKind::Warrior, x, y), (x, y)))
            .collect();
        sim.erupt(at.0, at.1);
        assert!(around.iter().any(|&(x, y)| sim.tile(x, y).pollution));
        for (id, (x, y)) in units {
            let struck = sim.tile(x, y).pollution;
            assert_eq!(sim.tile(x, y).road, !struck);
            assert_eq!(sim.unit_by_id(id).is_none(), struck);
        }
    }

    #[test]
    fn a_struck_city_loses_people_but_survives() {
        let (mut sim, at, around) = volcano();
        // Water everywhere else, so the lava has to take the city.
        for &(x, y) in &around[1..] {
            sim.tile_mut(x, y).terrain = Terrain::Coast;
        }
        let (x, y) = around[0];
        sim.create_city(HUMAN, x, y);
        sim.cities[0].size = 6;
        sim.erupt(at.0, at.1);
        assert_eq!(sim.cities[0].size, 4);
        assert!(!sim.tile(x, y).pollution);
        sim.cities[0].size = 1;
        sim.erupt(at.0, at.1);
        assert_eq!(sim.cities[0].size, 1);
    }

    #[test]
    fn a_smoking_volcano_erupts_when_its_warning_runs_out() {
        let (mut sim, at, around) = volcano();
        sim.volcanoes.warn(at, 2);
        sim.check_volcanoes();
        assert_eq!(sim.volcanoes.warnings().get(&at), Some(&1));
        assert!(!around.iter().any(|&(x, y)| sim.tile(x, y).pollution));
        sim.check_volcanoes();
        assert!(!sim.volcanoes.is_smoking(at));
        assert!(around.iter().any(|&(x, y)| sim.tile(x, y).pollution));
    }
}
