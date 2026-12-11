//! A barbarian who takes a city sacks it and does not keep it, as Civ III's
//! barbarians do (players' tests on CivFanatics: pillaged and ransacked,
//! never captured). The barbarian is gone afterwards and the city stays with
//! its owner. Which loss the owner suffers, and how much gold goes, is not
//! documented; see AGENTS.md for ours.

use crate::sim::{Simulation, UnitId, lifecycle, notifications};

/// What a sack takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Loss {
    /// The work in progress.
    Production,
    /// A citizen.
    Population,
    /// A share of the treasury.
    Gold,
}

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
        let mut options = Vec::new();
        if self.cities[city_index].shields > 0 {
            options.push(Loss::Production);
        }
        if self.cities[city_index].size > 1 {
            options.push(Loss::Population);
        }
        if gold > 0 {
            options.push(Loss::Gold);
        }
        let loss =
            (!options.is_empty()).then(|| options[self.rand_below(options.len() as i32) as usize]);
        let tribe = self.village_tribe();
        let mut line = None;
        match loss {
            Some(Loss::Production) => {
                let work = self.cities[city_index].production.name().to_owned();
                self.cities[city_index].shields = 0;
                self.cities[city_index].production_before_switch = None;
                self.cities[city_index].protected_shields = 0;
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
                self.reduce_city_population(city_index);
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
    use crate::sim::{BARBARIANS, HUMAN, Simulation, UnitKind};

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
