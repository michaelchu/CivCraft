//! What a city loses when it changes hands: gold, buildings and a citizen.

use crate::rules::{Building, Genus};
use crate::sim::{City, Simulation};

/// One ordinary building in this many falls with the city.
const BUILDING_LOSS: i32 = 4;

/// Below this much culture of its owner, a size 1 city of its owner's people
/// is destroyed by its captor (culture level 1, `0x5705d0`).
const SURVIVING_CULTURE: i32 = 10;

/// The gold a captor takes from a treasury of `gold` for one of `cities`
/// cities (`0x5703a1`): a city's even share, three quarters of it for size 7 to
/// 12 and half for a smaller city, or everything with the last city.
fn captured_gold(gold: i32, cities: i32, size: i32) -> i32 {
    let gold = gold.max(0);
    if cities <= 1 {
        return gold;
    }
    let share = gold / cities;
    match size {
        ..=6 => share / 2,
        7..=12 => share * 3 / 4,
        _ => share,
    }
}

impl City {
    /// Whether `captor` has citizens of its own nationality here.
    pub(in crate::sim) fn has_citizens_of(&self, captor: usize) -> bool {
        self.foreign_citizens
            .iter()
            .any(|&(nation, count)| nation == captor && count > 0)
    }

    /// Whether the city falls to `captor` without losing a citizen
    /// (`0x57037a`).
    pub(in crate::sim) fn welcomes(&self, captor: usize) -> bool {
        self.has_citizens_of(captor) || self.culture_of(captor) > 0
    }

    /// Whether capture by `captor` destroys the city instead.
    pub(in crate::sim) fn falls_with_its_citizen(&self, captor: usize) -> bool {
        self.size <= 1
            && !self.welcomes(captor)
            && self.foreign_citizens.is_empty()
            && self.history < SURVIVING_CULTURE
    }
}

impl Simulation {
    /// What the captor of `city` takes from its owner's treasury.
    pub(in crate::sim) fn city_loot(&self, city: &City) -> i32 {
        let cities = self
            .cities
            .iter()
            .filter(|other| other.owner == city.owner)
            .count() as i32;
        captured_gold(self.players[city.owner].gold, cities, city.size)
    }

    /// Takes away the buildings that do not survive a change of owner: small
    /// wonders and ordinary buildings with culture always, and, when `ravaged`,
    /// one in four of the others. Great wonders, Aqueducts and Hospitals always
    /// stay (`0x570d20`).
    pub(in crate::sim) fn lose_buildings_with_city(&mut self, city_index: usize, ravaged: bool) {
        let mut buildings = std::mem::take(&mut self.cities[city_index].buildings);
        buildings.sort_by_key(|building| building.0);
        buildings.retain(|&building| match building.data().genus {
            Genus::GreatWonder => true,
            Genus::SmallWonder => false,
            _ if building.data().culture_per_turn > 0 => false,
            _ if matches!(building, Building::AQUEDUCT | Building::HOSPITAL) => true,
            _ => !ravaged || self.rand_below(BUILDING_LOSS) != 0,
        });
        let city = &mut self.cities[city_index];
        city.buildings = buildings;
        city.retain_existing_culture_buildings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, Pact, UnitKind};

    #[test]
    fn a_captor_takes_a_share_of_the_treasury_by_size() {
        // The worked examples.
        assert_eq!(
            [5, 8, 14].map(|size| captured_gold(900, 9, size)),
            [50, 75, 100]
        );
        assert_eq!(
            [6, 12, 13].map(|size| captured_gold(1_000, 8, size)),
            [62, 93, 125]
        );
        assert_eq!(captured_gold(900, 1, 5), 900, "the last city");
        assert_eq!(captured_gold(-50, 3, 5), 0);
    }

    /// Our army's capture of nation 1's city of `size`, prepared by `prepare`.
    /// Nation 1 keeps another city.
    fn captured(size: i32, prepare: impl Fn(&mut City)) -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(1, 10, 24);
        game.create_city(1, 20, 24);
        game.create_city(HUMAN, 30, 24);
        game.players[1].gold = 900;
        game.players[HUMAN].gold = 0;
        game.cities[1].size = size;
        prepare(&mut game.cities[1]);
        game.sign_pact(HUMAN, 1, Pact::War);
        let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        game.capture_city_if_needed(attacker, 20, 24);
        game
    }

    fn at_the_site(game: &Simulation) -> Option<&City> {
        game.cities.iter().find(|city| (city.x, city.y) == (20, 24))
    }

    #[test]
    fn a_small_city_falls_with_its_only_citizen() {
        let game = captured(1, |_| {});
        assert!(at_the_site(&game).is_none());
        assert_eq!(game.players[HUMAN].gold, 225, "it still pays");
    }

    #[test]
    fn a_small_city_survives_with_culture_a_foreigner_or_our_own_past() {
        for prepare in [
            (|city: &mut City| city.history = 10) as fn(&mut City),
            |city| city.foreign_citizens = vec![(2, 1)],
            |city| city.former_culture = vec![(HUMAN, 1)],
        ] {
            let game = captured(1, prepare);
            let city = at_the_site(&game).unwrap();
            assert_eq!((city.owner, city.size), (HUMAN, 1));
        }
    }

    #[test]
    fn a_city_loses_a_citizen_unless_it_knows_its_captor() {
        assert_eq!(at_the_site(&captured(4, |_| {})).unwrap().size, 3);
        let known = captured(4, |city| city.foreign_citizens = vec![(HUMAN, 1)]);
        assert_eq!(at_the_site(&known).unwrap().size, 4);
        let remembered = captured(4, |city| city.former_culture = vec![(HUMAN, 1)]);
        assert_eq!(at_the_site(&remembered).unwrap().size, 4);
    }

    #[test]
    fn a_quarter_of_the_plain_buildings_fall_and_the_right_ones_stay() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 20, 24);
        let mut walls_lost = 0;
        for _ in 0..1_000 {
            game.cities[0].buildings = vec![
                Building::AQUEDUCT,
                Building::HOSPITAL,
                Building::PYRAMIDS,
                Building::CITY_WALLS,
                Building::TEMPLE,
                Building::PALACE,
            ];
            game.lose_buildings_with_city(0, true);
            let city = &game.cities[0];
            walls_lost += i32::from(!city.has_building(Building::CITY_WALLS));
            for kept in [Building::AQUEDUCT, Building::HOSPITAL, Building::PYRAMIDS] {
                assert!(city.has_building(kept));
            }
            assert!(!city.has_building(Building::TEMPLE));
            assert!(!city.has_building(Building::PALACE));
        }
        assert!((200..=300).contains(&walls_lost), "{walls_lost} of 1,000");
        game.cities[0].buildings = vec![Building::CITY_WALLS, Building::LIBRARY];
        game.lose_buildings_with_city(0, false);
        assert_eq!(game.cities[0].buildings, [Building::CITY_WALLS]);
    }
}
