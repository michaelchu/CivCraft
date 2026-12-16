//! Disease from flood plains, jungle and marsh.

use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{BARBARIANS, City, Simulation, Tech, Terrain, UnitState, lifecycle};
use serde::{Deserialize, Serialize};

/// Chance per thousand each turn that one unhealthy tile worked strikes a city.
const TILE_RISK: i32 = 5;
/// Chance per thousand each turn that a unit fortified on such a tile dies.
const UNIT_RISK: i32 = 20;

/// A city of ours that disease struck and we have not yet read about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outbreak {
    pub city_id: CityId,
    pub terrain: Terrain,
}

/// Outbreaks waiting to be read, oldest first.
#[derive(Clone, Default)]
pub(in crate::sim) struct OutbreakReports {
    unread: Vec<Outbreak>,
}

impl OutbreakReports {
    pub(in crate::sim) fn restore(unread: Vec<Outbreak>) -> Self {
        Self { unread }
    }
    /// Every unread report, for saving.
    pub(in crate::sim) fn unread(&self) -> &[Outbreak] {
        &self.unread
    }
    pub(in crate::sim) fn report(&mut self, outbreak: Outbreak) {
        self.unread.push(outbreak);
    }
    /// Drops the first report equal to `shown`.
    fn dismiss(&mut self, shown: Outbreak) {
        let at = self.unread.iter().position(|other| *other == shown);
        self.unread.remove(at.expect("the outbreak is listed"));
    }
}

impl Simulation {
    /// Whether standing or working at `(x, y)` risks disease for `owner`.
    fn unhealthy(&self, owner: usize, x: i32, y: i32) -> Option<Terrain> {
        let terrain = self.tile(x, y).terrain;
        match terrain {
            Terrain::Jungle | Terrain::Marsh => Some(terrain),
            Terrain::FloodPlains if !self.has_tech(owner, Tech::SANITATION) => Some(terrain),
            _ => None,
        }
    }

    fn unhealthy_tiles<'a>(&'a self, city: &'a City) -> impl Iterator<Item = Terrain> + 'a {
        std::iter::once((city.x, city.y))
            .chain(city.worked_tiles.iter().copied())
            .filter_map(|(x, y)| self.unhealthy(city.owner, x, y))
    }

    /// This turn's chance of disease in a city, per thousand.
    pub(crate) fn city_disease_risk(&self, city: &City) -> i32 {
        if city.size <= 1 {
            return 0;
        }
        (self.unhealthy_tiles(city).count() as i32 * TILE_RISK).min(999)
    }

    pub(in crate::sim) fn check_city_disease(&mut self, city_index: usize) -> bool {
        // Disease strikes exactly two turns in a row, whatever the city works
        // now, then the normal per-tile chance resumes. Sources (no definite
        // one; owner decision 2026-12-12): Apolyton, Firaxis engineer alexman,
        // "Disease always hits twice in a row if you have enough population,
        // then back to 0.5%"; CivFanatics Conquests additions list for Marsh.
        // "Enough population" is read as: the second hit lands only while the
        // city is above size 1 (it never shrinks below 1, and size 1 is immune).
        let relapse = std::mem::take(&mut self.cities[city_index].disease_relapse);
        let terrain = if relapse {
            if self.cities[city_index].size <= 1 {
                return false;
            }
            // The tiles may no longer be worked; name what the city still has.
            self.unhealthy_tiles(&self.cities[city_index])
                .next()
                .unwrap_or(Terrain::Jungle)
        } else {
            let risk = self.city_disease_risk(&self.cities[city_index]);
            // A healthy city draws no number.
            if risk == 0 || self.rand_below(1000) >= risk {
                return false;
            }
            self.unhealthy_tiles(&self.cities[city_index])
                .next()
                .expect("a city at risk has an unhealthy tile")
        };
        let viewer = self.viewer();
        let size_before = self.cities[city_index].size;
        let city = &mut self.cities[city_index];
        city.size -= 1;
        city.disease_relapse = !relapse;
        city.remove_citizen_assignments(1, self.map_wrap);
        let city = &self.cities[city_index];
        self.cities[city_index].food = self.food_after_shrinking(city, size_before);
        let city = &self.cities[city_index];
        if city.owner == viewer {
            let (city_id, name) = (city.id, city.name.clone());
            self.add_event(format!("Disease strikes {name}."));
            self.in_script_words("SUMMARY_DISEASE", &[("$CITY0", name)]);
            let (city_x, city_y) = (self.cities[city_index].x, self.cities[city_index].y);
            self.caption_last_notice_at(city_x, city_y);
            if self.is_human_controlled(self.viewer()) {
                self.outbreaks.report(Outbreak { city_id, terrain });
            }
        }
        self.remove_citizen_nationalities(city_index, 1);
        self.rebuild_city_ownership_for_city_event(self.cities[city_index].id);
        true
    }

    /// Military units fortified in the wild may die of disease.
    pub(in crate::sim) fn check_unit_disease(&mut self, owner: usize) {
        if owner == BARBARIANS {
            return;
        }
        let exposed: Vec<UnitId> = self
            .player_units_ordered(owner)
            .filter(|unit| {
                let stats = unit.kind.stats();
                matches!(unit.state, UnitState::Fortifying | UnitState::Fortified)
                    && unit.transport.is_none()
                    && (stats.attack > 0 || stats.defense > 0)
                    && !unit.kind.is_worker()
                    && self.unhealthy(owner, unit.x, unit.y).is_some()
                    && !self
                        .cities
                        .iter()
                        .any(|city| (city.x, city.y) == (unit.x, unit.y))
            })
            .map(|unit| unit.id)
            .collect();
        let mut dead = Vec::new();
        for id in exposed {
            if self.rand_below(1000) < UNIT_RISK {
                dead.push(id);
            }
        }
        if dead.is_empty() {
            return;
        }
        if self.is_viewer(owner) {
            for &id in &dead {
                if let Some(unit) = self.unit_by_id(id) {
                    let (name, x, y) = (unit.kind.name(), unit.x, unit.y);
                    self.add_event(format!("Our {name} has died of disease."));
                    // Civ III names only the jungle's disease.
                    if self.tile(x, y).terrain == Terrain::Jungle {
                        self.in_script_words("UNITJUNGLEDISEASE", &[("$UNIT0", name.to_owned())]);
                        self.caption_last_notice_at(x, y);
                    }
                }
            }
        }
        self.remove_units_with_cargo_because(dead, lifecycle::UnitRemoval::Disease);
    }

    /// The outbreak we are being told about.
    pub fn outbreak(&self) -> Option<Outbreak> {
        if self.game_over.is_some() {
            return None;
        }
        self.outbreaks
            .unread()
            .iter()
            .copied()
            .find(|outbreak| self.city_index_by_id(outbreak.city_id).is_some())
    }

    pub(in crate::sim) fn dismiss_outbreak(&mut self) -> bool {
        let Some(shown) = self.outbreak() else {
            return false;
        };
        self.outbreaks.dismiss(shown);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::{Command, UnitKind, offset_native_by_map};

    /// A city of ours with a jungle, a flood plain and a marsh being worked.
    fn swamped(size: i32) -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(HUMAN, 20, 24);
        game.tile_mut(20, 24).terrain = Terrain::Grassland;
        let mut worked = Vec::new();
        for (dx, terrain) in [Terrain::Jungle, Terrain::FloodPlains, Terrain::Marsh]
            .into_iter()
            .enumerate()
        {
            let at = offset_native_by_map(20, 24, dx as i32 + 1, 0);
            game.tile_mut(at.0, at.1).terrain = terrain;
            worked.push(at);
        }
        game.cities[0].size = size;
        game.cities[0].specialists = [0; 3];
        game.cities[0].worked_tiles = worked;
        game
    }

    fn strike(game: &mut Simulation) {
        assert!((0..10_000).any(|_| game.check_city_disease(0)));
    }

    #[test]
    fn each_unhealthy_tile_worked_adds_half_a_percent() {
        let mut game = swamped(4);
        assert_eq!(game.city_disease_risk(&game.cities[0]), 15);
        // Sanitation cures flood plains only.
        game.players[HUMAN].known.push(Tech::SANITATION);
        assert_eq!(game.city_disease_risk(&game.cities[0]), 10);
        game.cities[0].size = 1;
        assert_eq!(game.city_disease_risk(&game.cities[0]), 0);
    }

    #[test]
    fn the_second_hit_follows_next_turn_and_only_two_strike() {
        let mut game = swamped(6);
        strike(&mut game);
        assert_eq!(game.cities[0].size, 5);
        assert!(game.cities[0].disease_relapse);
        // Even a city that no longer works the tiles is struck again.
        game.cities[0].worked_tiles.clear();
        assert_eq!(game.city_disease_risk(&game.cities[0]), 0);
        assert!(game.check_city_disease(0));
        assert_eq!(game.cities[0].size, 4);
        assert!(!game.cities[0].disease_relapse);
        // Back to the normal chance: with no unhealthy tile, nothing happens.
        for _ in 0..1_000 {
            assert!(!game.check_city_disease(0));
        }
        assert_eq!(game.cities[0].size, 4);
    }

    #[test]
    fn the_second_hit_cannot_shrink_a_city_below_size_one() {
        let mut game = swamped(2);
        strike(&mut game);
        assert_eq!(game.cities[0].size, 1);
        assert!(!game.check_city_disease(0));
        assert_eq!(game.cities[0].size, 1);
        assert!(!game.cities[0].disease_relapse);
    }

    #[test]
    fn sanitation_cures_flood_plains_and_marsh_stays_unhealthy() {
        let mut game = swamped(4);
        game.players[HUMAN].known.push(Tech::SANITATION);
        let kinds: Vec<_> = game.unhealthy_tiles(&game.cities[0]).collect();
        assert_eq!(kinds, [Terrain::Jungle, Terrain::Marsh]);
    }

    #[test]
    fn an_outbreak_kills_a_citizen_and_tells_us_until_dismissed() {
        let mut game = swamped(4);
        game.cities[0].foreign_citizens = vec![(1, 4)];
        strike(&mut game);
        assert_eq!(game.cities[0].size, 3);
        assert_eq!(game.cities[0].foreign_citizens, [(1, 3)]);
        let outbreak = game.outbreak().expect("we are told");
        assert_eq!(outbreak.city_id, game.cities[0].id);
        assert!(game.apply(Command::DismissOutbreak));
        assert!(game.outbreak().is_none());
        assert!(!game.apply(Command::DismissOutbreak));
    }

    #[test]
    fn only_military_units_fortified_in_the_wild_fall_sick() {
        let mut game = swamped(4);
        let jungle = offset_native_by_map(20, 24, 1, 0);
        let mut place = |kind, at: (i32, i32), state| {
            let id = game.spawn_unit(HUMAN, kind, at.0, at.1);
            game.units.iter_mut().find(|u| u.id == id).unwrap().state = state;
            id
        };
        let sick = place(UnitKind::Warrior, jungle, UnitState::Fortified);
        let spared = [
            place(UnitKind::Warrior, jungle, UnitState::Idle),
            place(UnitKind::Worker, jungle, UnitState::Fortified),
            place(UnitKind::Warrior, (20, 24), UnitState::Fortified),
        ];
        game.tile_mut(20, 24).terrain = Terrain::Jungle;
        for _ in 0..2_000 {
            game.check_unit_disease(HUMAN);
        }
        assert!(game.unit_by_id(sick).is_none());
        assert!(spared.iter().all(|&id| game.unit_by_id(id).is_some()));
    }
}
