//! Volcanic eruptions as in Conquests (`0x4fd670`, ENV-02). Three in four smoke
//! for a few turns first, then lava strikes up to three adjacent tiles.

use crate::sim::{Simulation, Terrain, VisualEvent, lifecycle};
use std::collections::BTreeMap;

/// A volcano erupts about once in this many game years.
const ERUPTION_PERIOD_YEARS: i32 = 5_000;
/// Each neighbour's chance of being struck, and the chance beside a tile that
/// this eruption has already struck (`0x4fd94a`, `0x4fd9f4`).
const LAVA_PERCENT: i32 = 15;
const SPREADING_LAVA_PERCENT: i32 = 25;
/// Lava stops after this many neighbours (`0x4fda63`).
const MOST_STRUCK: usize = 3;

/// Active volcanoes, with the turns left before each erupts. One that gives no
/// warning is stored with none left and erupts at the next check.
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
        self.smoking.get(&at).is_some_and(|&turns| turns > 0)
    }
    #[cfg(test)]
    pub(in crate::sim) fn warn(&mut self, at: (i32, i32), turns: i32) {
        self.smoking.insert(at, turns);
    }
}

impl Simulation {
    pub(in crate::sim) fn check_volcanoes(&mut self) {
        // 0x4fd6f6–0x4fd717: a single year is left to the next check.
        let years = match self.years_this_turn() {
            1 if self.turn % 2 != 0 => return,
            1 => 2,
            years => years.min(50),
        };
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
                    // 0x4fdaca: smoke for 4, 3 or 2 turns, or none at all.
                    let turns = match self.rand_below(4) {
                        3 => 0,
                        roll => 4 - roll,
                    };
                    self.volcanoes.smoking.insert((x, y), turns);
                    if turns > 0 && self.viewer_sees_at(x, y) {
                        self.add_event("A volcano has begun to smoke.".to_owned());
                        self.in_script_words("VLC_ACTIVE", &[]);
                    }
                }
            }
        }
    }

    pub(in crate::sim) fn erupt(&mut self, x: i32, y: i32) {
        self.volcanoes.smoking.remove(&(x, y));
        let mut struck = vec![(x, y)];
        // Clockwise from the northeast, as 0x5f66a0 numbers the first ring.
        for direction in (1..=8).map(|step| step % 8) {
            if struck.len() > MOST_STRUCK {
                break;
            }
            let Some(at) = self.map_wrap.eight_way_neighbor(x, y, direction) else {
                continue;
            };
            let spreading = struck[1..]
                .iter()
                .any(|&(sx, sy)| self.map_wrap.step_distance(at.0, at.1, sx, sy) == 1);
            let percent = if spreading {
                SPREADING_LAVA_PERCENT
            } else {
                LAVA_PERCENT
            };
            if self.rand_below(100) < percent {
                struck.push(at);
            }
        }
        let mut human_struck = false;
        let mut units = Vec::new();
        for (tx, ty) in struck {
            if self.tile(tx, ty).terrain.is_water() {
                continue;
            }
            human_struck |= self.tile(tx, ty).owner == Some(self.viewer());
            if let Some(city) = self.city_at(tx, ty) {
                let (id, owner, size, name) = (city.id, city.owner, city.size, city.name.clone());
                human_struck |= self.is_viewer(owner);
                let seen = self.is_viewer(owner) || self.viewer_sees_at(tx, ty);
                self.remove_city_because(id, lifecycle::CityRemoval::Disaster, None);
                self.leave_ruins((tx, ty), size);
                if seen {
                    self.add_event(format!("{name} is torched by the volcanic eruption!"));
                    self.in_script_words("VLC_KILLS_CITY", &[("$CITY0", name)]);
                }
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
        self.refresh_visibility();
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
        let sim = erupt_onto(&sim, at, around[0]);
        for (id, (x, y)) in units {
            let struck = sim.tile(x, y).pollution;
            assert_eq!(sim.tile(x, y).road, !struck);
            assert_eq!(sim.unit_by_id(id).is_none(), struck);
        }
    }

    /// Runs eruptions until one strikes `at`, each from the same start.
    fn erupt_onto(sim: &Simulation, volcano: (i32, i32), at: (i32, i32)) -> Simulation {
        let mut rolls = sim.clone();
        (0..1_000)
            .find_map(|_| {
                rolls.rand_below(100);
                let mut trial = sim.clone();
                trial.random = rolls.random.clone();
                trial.erupt(volcano.0, volcano.1);
                trial.tile(at.0, at.1).pollution.then_some(trial)
            })
            .expect("lava reaches the tile")
    }

    #[test]
    fn lava_razes_a_city_of_any_size() {
        let (mut sim, at, around) = volcano();
        let (x, y) = around[0];
        sim.create_city(HUMAN, x, y);
        sim.cities[0].size = 12;
        let guard = sim.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
        let after = erupt_onto(&sim, at, (x, y));
        assert!(after.cities.is_empty());
        assert!(after.unit_by_id(guard).is_none());
        assert!(after.ruins_at(x, y).is_some());
    }

    /// 15% each, 25% beside a struck tile, three at most: 1.31 on average.
    #[test]
    fn an_eruption_strikes_up_to_three_neighbours_and_always_its_own_tile() {
        let (mut sim, at, around) = volcano();
        let mut total = 0;
        for _ in 0..2_000 {
            for &(x, y) in around.iter().chain([&at]) {
                sim.tile_mut(x, y).pollution = false;
            }
            sim.erupt(at.0, at.1);
            assert!(sim.tile(at.0, at.1).pollution);
            let struck = around.iter().filter(|&&(x, y)| sim.tile(x, y).pollution);
            let struck = struck.count();
            assert!(struck <= 3);
            total += struck;
        }
        assert!((2_450..=2_790).contains(&total), "{total}");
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
        assert!(sim.tile(at.0, at.1).pollution);
    }
}
