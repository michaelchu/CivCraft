//! Disease from flood plains, jungle and marsh.

use crate::sim::CityId;
use crate::sim::UnitId;
use crate::sim::{
    BARBARIANS, City, DiseaseSource, Simulation, Tech, Terrain, UnitState, lifecycle,
};
use serde::{Deserialize, Serialize};

/// One unhealthy tile worked strikes a city with (size + 1) chances in this
/// many each turn: 768 less BIQ TERR disease strength 50 × 512 / 100
/// (`0x4bb848`, ENV-04).
const TILE_ODDS: i32 = 512;
/// A city that has lost two citizens stays sick with (size + 1) chances in
/// this many (`0x4bb636`).
const RELAPSE_ODDS: i32 = 128;
/// A unit fortified on such a tile dies with one chance in this many each turn
/// (`0x5d6951`).
const UNIT_ODDS: i32 = 1_000;

impl DiseaseSource {
    fn terrain(self) -> Terrain {
        match self {
            Self::Jungle => Terrain::Jungle,
            Self::Marsh => Terrain::Marsh,
            Self::FloodPlains => Terrain::FloodPlains,
        }
    }
}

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
    fn unhealthy(&self, owner: usize, x: i32, y: i32) -> Option<DiseaseSource> {
        let terrain = self.tile(x, y).terrain;
        match terrain {
            Terrain::Jungle => Some(DiseaseSource::Jungle),
            Terrain::Marsh => Some(DiseaseSource::Marsh),
            Terrain::FloodPlains if !self.has_tech(owner, Tech::SANITATION) => {
                Some(DiseaseSource::FloodPlains)
            }
            _ => None,
        }
    }

    fn unhealthy_tiles<'a>(&'a self, city: &'a City) -> impl Iterator<Item = DiseaseSource> + 'a {
        std::iter::once((city.x, city.y))
            .chain(city.worked_tiles.iter().copied())
            .filter_map(|(x, y)| self.unhealthy(city.owner, x, y))
    }

    /// Risk of a new outbreak from worked tiles per thousand, excluding relapses.
    pub(crate) fn city_disease_exposure(&self, city: &City) -> i32 {
        if city.size <= 1 {
            return 0;
        }
        let healthy = self
            .unhealthy_tiles(city)
            .fold(1_000_000_i64, |healthy, _| {
                healthy * i64::from((TILE_ODDS - city.size - 1).max(0)) / i64::from(TILE_ODDS)
            });
        ((1_000_000 - healthy) / 1_000).min(999) as i32
    }

    pub(in crate::sim) fn check_city_disease(&mut self, city_index: usize) -> bool {
        // 0x4bb590: the first loss is followed by another next turn, whatever
        // the city works now, and then by more while the sickness lasts.
        let relapse = self.cities[city_index].disease_relapse.take();
        let source = if let Some(source) = relapse {
            let city = &self.cities[city_index];
            // The loss comes before this roll, but never takes the last citizen.
            let size = (city.size - 1).max(1);
            let lost = city.size > 1;
            let lingers = self.rand_below(RELAPSE_ODDS) <= size;
            self.cities[city_index].disease_relapse = lingers.then_some(source);
            if !lost {
                return false;
            }
            source
        } else {
            let city = &self.cities[city_index];
            let size = city.size;
            if size <= 1 {
                return false;
            }
            let tiles: Vec<_> = self.unhealthy_tiles(city).collect();
            let Some(source) = tiles
                .into_iter()
                .find(|_| self.rand_below(TILE_ODDS) <= size)
            else {
                return false;
            };
            self.cities[city_index].disease_relapse = Some(source);
            source
        };
        let viewer = self.viewer();
        let nation = self.apply_population_loss(city_index, 1);
        let city = &self.cities[city_index];
        if city.owner == viewer {
            let (city_id, name) = (city.id, city.name.clone());
            self.add_event(format!("Disease strikes {name}."));
            self.in_script_words("SUMMARY_DISEASE", &[("$CITY0", name)]);
            let (city_x, city_y) = (self.cities[city_index].x, self.cities[city_index].y);
            self.caption_last_notice_at(city_x, city_y);
            if self.is_human_controlled(self.viewer()) {
                self.outbreaks.report(Outbreak {
                    city_id,
                    terrain: source.terrain(),
                });
            }
        }
        self.diplomacy
            .remember_dead_of(nation, self.cities[city_index].owner);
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
            if self.rand_below(UNIT_ODDS) == 0 {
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

    /// Size 6 with two tiles: 7/512 each, 2.7% a turn.
    #[test]
    fn each_unhealthy_tile_adds_a_chance_that_grows_with_the_city() {
        let mut game = swamped(6);
        assert_eq!(game.city_disease_exposure(&game.cities[0]), 40);
        // Sanitation cures flood plains only.
        game.players[HUMAN].known.push(Tech::SANITATION);
        assert_eq!(game.city_disease_exposure(&game.cities[0]), 27);
        game.cities[0].size = 1;
        assert_eq!(game.city_disease_exposure(&game.cities[0]), 0);
    }

    #[test]
    fn a_second_citizen_dies_next_turn_and_the_sickness_may_linger() {
        let mut lingered = 0;
        let mut game = swamped(6);
        for _ in 0..4_000 {
            game.cities[0].size = 6;
            game.cities[0].disease_relapse = Some(DiseaseSource::Marsh);
            // Even a city that no longer works the tiles is struck again.
            game.cities[0].worked_tiles.clear();
            assert!(game.check_city_disease(0));
            assert_eq!(game.cities[0].size, 5);
            lingered += i32::from(game.cities[0].disease_relapse.is_some());
        }
        // 6 in 128 at size 5.
        assert!((140..=235).contains(&lingered), "{lingered}");
        game.cities[0].disease_relapse = None;
        assert!((0..1_000).all(|_| !game.check_city_disease(0)));
    }

    #[test]
    fn relapse_reports_the_original_terrain_after_worked_tiles_change() {
        let mut game = swamped(6);
        let flood_plain = game.cities[0].worked_tiles[1];
        game.cities[0].worked_tiles = vec![flood_plain];
        strike(&mut game);
        assert_eq!(game.outbreak().unwrap().terrain, Terrain::FloodPlains);
        assert!(game.dismiss_outbreak());
        game.cities[0].worked_tiles.clear();
        assert_eq!(game.city_disease_exposure(&game.cities[0]), 0);
        assert!(game.check_city_disease(0));
        assert_eq!(game.outbreak().unwrap().terrain, Terrain::FloodPlains);
    }

    #[test]
    fn the_second_hit_cannot_shrink_a_city_below_size_one() {
        let mut game = swamped(2);
        strike(&mut game);
        assert_eq!(game.cities[0].size, 1);
        assert!(!game.check_city_disease(0));
        assert_eq!(game.cities[0].size, 1);
    }

    #[test]
    fn sanitation_cures_flood_plains_and_marsh_stays_unhealthy() {
        let mut game = swamped(4);
        game.players[HUMAN].known.push(Tech::SANITATION);
        let kinds: Vec<_> = game.unhealthy_tiles(&game.cities[0]).collect();
        assert_eq!(kinds, [DiseaseSource::Jungle, DiseaseSource::Marsh]);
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
        for _ in 0..20_000 {
            game.check_unit_disease(HUMAN);
        }
        assert!(game.unit_by_id(sick).is_none());
        assert!(spared.iter().all(|&id| game.unit_by_id(id).is_some()));
    }
}
