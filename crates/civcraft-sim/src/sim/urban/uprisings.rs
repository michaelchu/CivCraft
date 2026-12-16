//! Recurring camp activity and era-triggered barbarian uprisings.

use crate::rules::TechEra;
use crate::rules::game_rules::Barbarians;
use crate::sim::environment::camps::Camp;
use crate::sim::{BARBARIANS, Simulation, Terrain, UnitKind};

struct CampRules {
    nations: usize,
    activity: usize,
    cities: usize,
}

impl CampRules {
    fn regular_unit(&self) -> Option<UnitKind> {
        if self.activity == 0 || self.nations == 0 || self.cities < 2 * self.nations {
            None
        } else if self.cities > 4 * self.nations {
            Some(UnitKind::Horseman)
        } else {
            Some(UnitKind::Warrior)
        }
    }

    fn land_limit(&self) -> usize {
        2 * self.activity * self.nations
    }

    fn sea_limit(&self) -> usize {
        self.activity * self.nations / 2
    }
}

impl Simulation {
    fn camp_rules(&self) -> CampRules {
        CampRules {
            nations: self
                .campaign_civilizations()
                .filter(|&owner| self.player_alive(owner))
                .count(),
            activity: match self.game_rules.barbarians {
                Barbarians::None | Barbarians::Sedentary => 0,
                Barbarians::Roaming => 1,
                Barbarians::Restless => 2,
                Barbarians::Raging => 3,
            },
            cities: self.cities.len(),
        }
    }

    fn camp_locations(&self) -> Vec<(i32, i32)> {
        let mut locations: Vec<_> = self.camps.iter().map(|camp| camp.at).collect();
        locations.sort_unstable_by_key(|&(x, y)| self.map_wrap.index(x, y));
        locations
    }

    pub(in crate::sim) fn summon_barbarians(&mut self) {
        let rules = self.camp_rules();
        let Some(kind) = rules.regular_unit() else {
            return;
        };
        let mut land = 0;
        let mut sea = 0;
        for unit in self.units.iter().filter(|u| u.owner == BARBARIANS) {
            if unit.kind.is_naval() {
                sea += 1;
            } else if !unit.kind.is_aircraft() {
                land += 1;
            }
        }
        for (x, y) in self.camp_locations() {
            if land < rules.land_limit() && self.rand_below(8) == 0 {
                self.spawn_conscript(BARBARIANS, kind, x, y);
                land += 1;
            }
            if kind == UnitKind::Horseman
                && sea < rules.sea_limit()
                && self.rand_below(8) == 0
                && self.launch_camp_galley(x, y)
            {
                sea += 1;
            }
        }
        if self.camps.len() < rules.nations {
            self.try_establish_camp();
        }
    }

    fn launch_camp_galley(&mut self, x: i32, y: i32) -> bool {
        let destination = self.map_wrap.eight_way_neighbors(x, y).find(|&(nx, ny)| {
            if !self.tile(nx, ny).terrain.is_water()
                || self
                    .units
                    .iter()
                    .any(|u| u.owner != BARBARIANS && (u.x, u.y) == (nx, ny))
            {
                return false;
            }
            let oceans = self.ocean_labels();
            let body = oceans[self.map_wrap.index(nx, ny)];
            body != 0
                && oceans
                    .iter()
                    .filter(|&&region| region == body)
                    .nth(20)
                    .is_some()
        });
        let Some((nx, ny)) = destination else {
            return false;
        };
        self.spawn_conscript(BARBARIANS, UnitKind::Galley, nx, ny);
        true
    }

    fn try_establish_camp(&mut self) {
        let continents = self.continent_labels();
        let mut inhabited = std::collections::BTreeSet::new();
        for city in &self.cities {
            inhabited.insert(continents[self.map_wrap.index(city.x, city.y)]);
        }
        inhabited.retain(|&region| {
            region != 0
                && continents
                    .iter()
                    .filter(|&&land| land == region)
                    .nth(74)
                    .is_some()
        });
        if inhabited.is_empty() {
            return;
        }
        // 0x602d84–0x602e01. Civ III counts map width in half-tiles.
        let span = 2 * self.map_wrap.width() + self.map_wrap.height();
        let spacing = 2 + (span / 50).min(4);
        let border = 1 + (span / 200).min(4);
        for _ in 0..self.tiles.len() / 16 {
            let index = self.rand_below(self.tiles.len() as i32) as usize;
            let (x, y) = self.map_wrap.position(index);
            let tile = &self.tiles[index];
            if !inhabited.contains(&continents[index])
                || y == 0
                || y == self.map_wrap.height() - 1
                || tile.hut
                || matches!(tile.terrain, Terrain::Glacier | Terrain::Volcano)
                || self.city_at(x, y).is_some()
                || self.has_colony_at(x, y)
                || self
                    .camps
                    .iter()
                    .any(|camp| self.map_wrap.step_distance(x, y, camp.at.0, camp.at.1) <= spacing)
                || self.units.iter().any(|u| {
                    let stats = u.kind.stats();
                    (u.x, u.y) == (x, y)
                        || (u.owner != BARBARIANS
                            && (stats.attack > 0 || stats.defense > 0)
                            && self.map_wrap.step_distance(x, y, u.x, u.y) <= 2)
                })
                || self.tiles.iter().enumerate().any(|(near, tile)| {
                    let (nx, ny) = self.map_wrap.position(near);
                    tile.owner.is_some() && self.map_wrap.step_distance(x, y, nx, ny) <= border
                })
            {
                continue;
            }
            let tribe = self.village_tribe();
            self.camps.push(Camp { tribe, at: (x, y) });
            // 0x56bd57–0x56bd8b.
            for _ in 0..2 {
                self.spawn_conscript(BARBARIANS, UnitKind::Warrior, x, y);
            }
            break;
        }
    }

    pub(in crate::sim) fn check_barbarian_uprising(&mut self, owner: usize, previous: TechEra) {
        if self.turn <= 0 || owner == BARBARIANS {
            return;
        }
        let era = self.research_era(owner);
        if era <= previous || !self.player_alive(owner) {
            return;
        }
        let rules = self.camp_rules();
        if rules.activity == 0
            || self
                .campaign_civilizations()
                .filter(|&other| self.player_alive(other) && self.research_era(other) == era)
                .count()
                != 2
        {
            return;
        }
        for _ in self.camps.len()..rules.nations {
            self.try_establish_camp();
        }
        let camps = self.camp_locations();
        for &(x, y) in &camps {
            for _ in 0..8 * rules.activity {
                self.spawn_conscript(BARBARIANS, UnitKind::Horseman, x, y);
            }
            self.launch_camp_galley(x, y);
        }
        if camps.is_empty() {
            return;
        }
        let nearest = self
            .cities
            .iter()
            .filter(|city| self.is_viewer(city.owner))
            .min_by_key(|city| {
                camps
                    .iter()
                    .map(|&(x, y)| self.map_distance(x, y, city.x, city.y))
                    .min()
            });
        if let Some(city) = nearest {
            let city_name = city.name.clone();
            self.add_event(format!(
                "We have heard reports of a massive barbarian uprising near {city_name}!"
            ));
            self.in_script_words("SUMMARY_BARBARIAN_EXPLOSION_CITY", &[("$CITY0", city_name)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, Tech};

    #[test]
    fn eight_nations_need_sixteen_cities_and_switch_after_thirty_two() {
        let mut rules = CampRules {
            nations: 8,
            activity: 2,
            cities: 15,
        };
        assert_eq!(rules.regular_unit(), None);
        rules.cities = 16;
        assert_eq!(rules.regular_unit(), Some(UnitKind::Warrior));
        rules.cities = 32;
        assert_eq!(rules.regular_unit(), Some(UnitKind::Warrior));
        rules.cities += 1;
        assert_eq!(rules.regular_unit(), Some(UnitKind::Horseman));
        assert_eq!((rules.land_limit(), rules.sea_limit()), (32, 8));
        rules.activity = 0;
        assert_eq!(rules.regular_unit(), None);
    }

    #[test]
    fn ordinary_camp_starts_with_two_warriors_and_adds_none_at_the_global_limit() {
        let mut game = Simulation::empty_grassland_world();
        game.game_rules.barbarians = Barbarians::Roaming;
        game.turn = 3;
        game.create_city(HUMAN, 10, 20);
        game.summon_barbarians();
        assert!(game.camps.is_empty());
        game.create_city(HUMAN, 16, 20);
        game.summon_barbarians();
        assert_eq!(game.camps.len(), 1);
        let guards = |game: &Simulation| {
            game.units
                .iter()
                .filter(|u| {
                    u.owner == BARBARIANS
                        && u.kind == UnitKind::Warrior
                        && (u.x, u.y) == game.camps[0].at
                })
                .count()
        };
        assert_eq!(guards(&game), 2);
        for _ in 0..128 {
            game.summon_barbarians();
        }
        assert_eq!(guards(&game), 2);
        for unit in game.units.iter().filter(|u| u.owner == BARBARIANS) {
            assert_eq!((unit.veteran, unit.hp), (0, 2));
        }
    }

    /// 0x602d84: spacing 2 + span / 50 and border margin 1 + span / 200, both
    /// capped at four, with the span in half-tiles.
    #[test]
    fn new_camps_keep_their_distance_from_camps_borders_and_soldiers() {
        let mut game = Simulation::empty_grassland_world();
        game.create_city(HUMAN, 10, 20);
        let span = 2 * game.map_wrap.width() + game.map_wrap.height();
        let spacing = 2 + (span / 50).min(4);
        let border = 1 + (span / 200).min(4);
        let soldier = game.spawn_unit(HUMAN, UnitKind::Warrior, 30, 40);
        let at = game.unit_by_id(soldier).map(|u| (u.x, u.y)).unwrap();
        for _ in 0..400 {
            game.try_establish_camp();
        }
        assert!(game.camps.len() > 1);
        for (i, camp) in game.camps.iter().enumerate() {
            let (x, y) = camp.at;
            let steps = |(ox, oy)| game.map_wrap.step_distance(x, y, ox, oy);
            assert!(steps(at) > 2);
            assert!(
                game.camps[..i]
                    .iter()
                    .all(|other| steps(other.at) > spacing)
            );
            assert!(game.tiles.iter().enumerate().all(|(index, tile)| {
                tile.owner.is_none() || steps(game.map_wrap.position(index)) > border
            }));
        }
    }

    #[test]
    fn only_second_entrant_releases_sixteen_horsemen_per_restless_camp() {
        let mut game = Simulation::empty_grassland_world();
        game.turn = 1;
        game.game_rules.barbarians = Barbarians::Restless;
        for owner in 0..2 {
            game.create_city(owner, 10 + owner as i32 * 6, 20);
            let mut advances: Vec<_> = Tech::all()
                .filter(|t| t.era() == TechEra::Ancient && t.is_required_for_era())
                .collect();
            let last = advances.pop().unwrap();
            game.players[owner].known = advances;
            game.discover(owner, last);
            assert_eq!(game.research_era(owner), TechEra::MiddleAges);
            if owner == 0 {
                assert!(game.camps.is_empty());
            }
        }
        assert_eq!(game.camps.len(), 2);
        for unit in game.units.iter().filter(|u| u.owner == BARBARIANS) {
            assert_eq!((unit.veteran, unit.hp), (0, 2));
        }
        for camp in &game.camps {
            assert_eq!(
                game.units
                    .iter()
                    .filter(|u| u.owner == BARBARIANS
                        && u.kind == UnitKind::Horseman
                        && (u.x, u.y) == camp.at)
                    .count(),
                16
            );
        }
    }

    #[test]
    fn galley_needs_more_than_twenty_connected_water_tiles() {
        for size in [20, 21] {
            let mut game = Simulation::empty_grassland_world();
            for i in 0..size {
                game.tile_mut(11 + i % 5, 20 + i / 5).terrain = Terrain::Sea;
            }
            assert_eq!(game.launch_camp_galley(10, 20), size == 21);
            if size == 21 {
                let unit = game.units.last().unwrap();
                assert_eq!((unit.kind, unit.veteran, unit.hp), (UnitKind::Galley, 0, 2));
            }
        }
    }
}
