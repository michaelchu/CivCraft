//! A barbarian who takes a city sacks it and does not keep it, as Civ III's
//! barbarians do (`0x56f729`). The barbarian is gone afterwards and the city
//! stays with its owner.

use crate::sim::{Building, Simulation, UnitId, lifecycle, notifications};

/// What a sack takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Loss {
    /// A building that defends the city.
    Defense(Building),
    /// The work in progress.
    Production,
    /// A citizen of the owner's nationality.
    Population,
    /// A share of the treasury.
    Gold,
}

/// The buildings with a `defence_bonus`, both 50: on a tie the original takes
/// the lower number.
const DEFENSES: [Building; 2] = [Building::CITY_WALLS, Building::CIVIL_DEFENSE];
/// The largest city whose defenses are destroyed first (a town).
const TOWN_SIZE: i32 = 6;
/// Work worth destroying before the people.
const MUCH_WORK: i32 = 10;

impl Simulation {
    /// The barbarian `unit_id` has walked into the empty city at `city_index`.
    pub(in crate::sim) fn barbarians_sack_city(&mut self, unit_id: UnitId, city_index: usize) {
        let owner = self.cities[city_index].owner;
        let city_id = self.cities[city_index].id;
        let city_name = self.cities[city_index].name.clone();
        let cities_held = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .count()
            .max(1) as i32;
        let gold = self.players[owner].gold.max(0);
        let city = &self.cities[city_index];
        let defense = (city.size <= TOWN_SIZE)
            .then(|| {
                DEFENSES.into_iter().find(|&building| {
                    city.has_building(building) && !self.building_is_obsolete(city, building, None)
                })
            })
            .flatten();
        // The first that applies.
        let loss = if let Some(building) = defense {
            Some(Loss::Defense(building))
        } else if city.shields > MUCH_WORK {
            Some(Loss::Production)
        } else if city.size > 1 && city.domestic_citizens() > 1 {
            Some(Loss::Population)
        } else if gold > 0 {
            Some(Loss::Gold)
        } else {
            (city.shields > 0).then_some(Loss::Production)
        };
        let tribe = self.village_tribe();
        let mut line = None;
        match loss {
            Some(Loss::Defense(building)) => {
                let city = &mut self.cities[city_index];
                city.buildings.retain(|&standing| standing != building);
                city.forget_culture_building(building);
                let walls = building.data().name.to_owned();
                line = Some((
                    format!(
                        "{city_name} has been attacked by {tribe}s! They have destroyed the {walls}!"
                    ),
                    "BARBARIAN_DESTROY_WALLS",
                    vec![
                        ("$CITY1", city_name.clone()),
                        ("$BARBARIAN2", tribe.clone()),
                        ("$WALLS3", walls),
                    ],
                ));
            }
            Some(Loss::Production) => {
                let work = self.cities[city_index].production.name().to_owned();
                self.cities[city_index].shields = 0;
                line = Some((
                    format!(
                        "{city_name} has been pillaged by the {tribe}s! Our work on {work} has been destroyed!"
                    ),
                    "BARBARIAN_CAPTURE_CITY_PRODUCTION",
                    vec![
                        ("$CITY0", city_name.clone()),
                        ("$BARBARIAN1", tribe.clone()),
                        ("$IMPROVEMENT_WONDER_OR_UNIT2", work),
                    ],
                ));
            }
            Some(Loss::Population) => {
                self.reduce_city_population_of(city_index, Some(owner));
                line = Some((
                    format!(
                        "{city_name} has been pillaged by the {tribe} tribe! Some of our people were lost!"
                    ),
                    "BARBARIAN_CAPTURE_CITY_POPULATION",
                    vec![
                        ("$CITY0", city_name.clone()),
                        ("$BARBARIAN1", tribe.clone()),
                    ],
                ));
            }
            Some(Loss::Gold) => {
                let loot = (gold / cities_held).max(1);
                self.players[owner].gold -= loot;
                line = Some((
                    format!(
                        "{city_name} was ransacked by {tribe} tribe! They have carried away {loot} gold! We must build our military!"
                    ),
                    "BARBARIAN_CAPTURE_CITY_GOLD",
                    vec![
                        ("$CITY0", city_name.clone()),
                        ("$BARBARIAN1", tribe.clone()),
                        ("$NUM0", loot.to_string()),
                    ],
                ));
            }
            None => {}
        }
        // The barbarian has had what it came for.
        self.remove_units_with_cargo_because(vec![unit_id], lifecycle::UnitRemoval::Expended);
        self.ai.advisor_cache.memos().clear_connected_resources();
        if self.is_viewer(owner) {
            let (text, tag, values) = line.unwrap_or_else(|| {
                (
                    format!("{city_name} was ransacked by barbarians, who found nothing to take."),
                    "",
                    Vec::new(),
                )
            });
            self.add_contextual_notification(
                text,
                notifications::NotificationCategory::City,
                notifications::NotificationPriority::Important,
                Some(city_id),
                None,
            );
            if !tag.is_empty() {
                self.in_script_words(tag, &values);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sim::{BARBARIANS, Building, HUMAN, Simulation, UnitKind};

    /// Our city at (10, 20) with `size`, `shields` and `gold`, and a
    /// barbarian standing in it.
    fn sacked(size: i32, shields: i32, gold: i32) -> (Simulation, Vec<String>) {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        game.cities[0].size = size;
        game.cities[0].shields = shields;
        game.players[HUMAN].gold = gold;
        let barbarian = game.spawn_unit(BARBARIANS, UnitKind::Warrior, 10, 20);
        game.capture_city_if_needed(barbarian, 10, 20);
        let tags = game
            .notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
            .collect();
        (game, tags)
    }

    #[test]
    fn the_city_stays_ours_and_the_barbarian_is_gone() {
        let (game, _) = sacked(3, 20, 100);
        assert_eq!(game.cities.len(), 1);
        assert_eq!(game.cities[0].owner, HUMAN);
        assert!(game.units.iter().all(|unit| unit.owner != BARBARIANS));
    }

    #[test]
    fn it_takes_the_work_in_progress_when_that_is_all_there_is() {
        let (game, tags) = sacked(1, 30, 0);
        assert_eq!(tags, ["BARBARIAN_CAPTURE_CITY_PRODUCTION"]);
        assert_eq!(game.cities[0].shields, 0);
        assert_eq!(game.cities[0].size, 1);
    }

    #[test]
    fn it_takes_a_citizen_when_that_is_all_there_is() {
        let (game, tags) = sacked(3, 0, 0);
        assert_eq!(tags, ["BARBARIAN_CAPTURE_CITY_POPULATION"]);
        assert_eq!(game.cities[0].size, 2);
    }

    #[test]
    fn it_takes_a_share_of_the_treasury_when_that_is_all_there_is() {
        let (game, tags) = sacked(1, 0, 100);
        assert_eq!(tags, ["BARBARIAN_CAPTURE_CITY_GOLD"]);
        // One city holds the whole treasury's share.
        assert_eq!(game.players[HUMAN].gold, 0);
        let text = &game.notifications.last().unwrap().text;
        assert!(text.contains("carried away 100 gold"), "{text}");
    }

    /// The worked examples, each with everything the later losses would take.
    #[test]
    fn it_takes_the_first_loss_that_applies() {
        let sack = |size: i32, shields: i32, gold: i32, buildings: &[Building]| {
            let (mut game, _) = sacked(1, 0, 0);
            game.cities[0].size = size;
            game.cities[0].shields = shields;
            game.players[HUMAN].gold = gold;
            game.cities[0].buildings = buildings.to_vec();
            game.cities[0].retain_existing_culture_buildings();
            for &building in buildings {
                game.cities[0].record_culture_building(building, HUMAN, game.year);
            }
            for x in [20, 30, 40] {
                game.create_city(HUMAN, x, 20);
            }
            let barbarian = game.spawn_unit(BARBARIANS, UnitKind::Warrior, 10, 20);
            game.capture_city_if_needed(barbarian, 10, 20);
            let city = &game.cities[0];
            assert_eq!(
                city.culture_buildings
                    .iter()
                    .map(|age| age.building)
                    .collect::<Vec<_>>(),
                city.buildings
            );
            (
                city.buildings.len(),
                city.shields,
                city.size,
                game.players[HUMAN].gold,
            )
        };
        let walls = [Building::CITY_WALLS, Building::CIVIL_DEFENSE];
        assert_eq!(sack(5, 40, 100, &walls), (1, 40, 5, 100));
        assert_eq!(sack(7, 40, 100, &walls), (2, 0, 7, 100), "not a town");
        assert_eq!(sack(5, 30, 100, &[]), (0, 0, 5, 100));
        assert_eq!(sack(5, 8, 100, &[]), (0, 8, 4, 100));
        assert_eq!(sack(1, 0, 100, &[]), (0, 0, 1, 75));
        assert_eq!(sack(1, 0, 3, &[]), (0, 0, 1, 2));
        assert_eq!(sack(1, 8, 0, &[]), (0, 0, 1, 0));
    }

    #[test]
    fn a_size_one_city_with_nothing_to_take_is_not_destroyed() {
        let (game, tags) = sacked(1, 0, 0);
        assert!(tags.is_empty());
        assert_eq!(game.cities.len(), 1);
        assert_eq!(game.cities[0].owner, HUMAN);
    }

    #[test]
    fn a_rival_civilization_still_takes_the_city() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        game.cities[0].size = 3;
        game.sign_pact(HUMAN, 1, crate::sim::Pact::War);
        let invader = game.spawn_unit(1, UnitKind::Warrior, 10, 20);
        game.capture_city_if_needed(invader, 10, 20);
        assert_eq!(game.cities[0].owner, 1);
    }
}
