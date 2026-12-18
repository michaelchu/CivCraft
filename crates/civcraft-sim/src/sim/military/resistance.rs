//! Civ III resistance: citizens of a captured city who refuse to work until
//! the garrison puts them down or their civilization makes peace.

use crate::rules::native::{CultureOpinion, resistance_modifier};
use crate::sim::{BARBARIANS, City, Simulation, Unit, UnitKind, notifications};

impl City {
    /// Resisting citizens by nationality. Never more of a nationality than the
    /// city still has.
    pub(in crate::sim) fn resister_cohorts(&self) -> impl Iterator<Item = (usize, i32)> + '_ {
        self.resisters.iter().map(|&(nation, count)| {
            let living = self
                .foreign_citizens
                .iter()
                .find(|&&(foreign, _)| foreign == nation)
                .map_or(0, |&(_, living)| living);
            (nation, count.min(living))
        })
    }

    pub(crate) fn resisting(&self) -> i32 {
        let resisting: i32 = self.resister_cohorts().map(|(_, count)| count).sum();
        resisting.min(self.size)
    }
}

impl Simulation {
    /// The units that hold `city` down, or keep it from going over to another
    /// nation (`0x4b4d70`): its owner's land units with any attack or defense,
    /// whatever their strength. An Army counts once more than it has members.
    pub(in crate::sim) fn garrison(&self, city: &City) -> i32 {
        let on_tile = |unit: &&Unit| {
            unit.owner == city.owner
                && (unit.x, unit.y) == (city.x, city.y)
                && unit.kind.unit_class().is_ground()
        };
        self.units
            .iter()
            .filter(on_tile)
            .filter(|unit| {
                let stats = unit.kind.stats();
                if unit.kind == UnitKind::Army {
                    self.units
                        .iter()
                        .any(|member| member.transport == Some(unit.id))
                } else {
                    stats.attack > 0 || stats.defense > 0
                }
            })
            .count() as i32
    }

    /// How citizens of `nation` see `captor`, and what the two governments add.
    fn resistance_against(&self, captor: usize, nation: usize) -> (CultureOpinion, i32) {
        let government = |owner: usize| self.players[owner].government.index();
        (
            CultureOpinion::of(
                self.civilization_culture(captor),
                self.civilization_culture(nation),
            ),
            resistance_modifier(government(captor), government(nation)),
        )
    }

    /// Rolls each foreign citizen of a newly captured city whose nation still
    /// has a city and is at war with the captor (`0x4c2700`).
    pub(in crate::sim) fn start_resistance(&mut self, city_index: usize) {
        let owner = self.cities[city_index].owner;
        if owner == BARBARIANS {
            return;
        }
        let mut resisters = Vec::new();
        for (nation, count) in self.cities[city_index].foreign_citizens.clone() {
            if !self.at_war(owner, nation) || !self.cities.iter().any(|city| city.owner == nation) {
                continue;
            }
            let (opinion, modifier) = self.resistance_against(owner, nation);
            let chance = opinion.resists + modifier;
            let resisting = (0..count).filter(|_| self.rand_below(100) < chance).count() as i32;
            if resisting > 0 {
                resisters.push((nation, resisting));
            }
        }
        let city = &mut self.cities[city_index];
        city.resisters = resisters;
        let free = city.size - city.resisting();
        // Keep as many existing specialist jobs as the active workforce allows.
        let mut available = free.max(0);
        for index in [4, 3, 1, 0, 2] {
            if let Some(count) = city.specialist_count_mut(index) {
                *count = (*count).min(available);
                available -= *count;
            }
        }
        let workers = city.tile_workers() as usize;
        city.worked_tiles.truncate(workers);
        let (resisting, name) = (city.resisting(), city.name.clone());
        if resisting > 0 && self.is_viewer(owner) {
            let noun = if resisting == 1 {
                "resister"
            } else {
                "resisters"
            };
            self.add_event(format!(
                "{name} has {resisting} {noun}. We should garrison it with strong units to quell the resistance."
            ));
            self.in_script_words(
                "RESISTERS",
                &[("$NUM0", resisting.to_string()), ("$CITY1", name)],
            );
        }
    }

    /// A turn of resistance: peace ends it, and each unit of the garrison has
    /// one try at putting down one resister (`0x4b2d40`). The citizens of a nation
    /// without a city give in to any unit.
    pub(in crate::sim) fn quell_resistance(&mut self, city_index: usize) {
        let city = &self.cities[city_index];
        let before = city.resisting();
        if before == 0 {
            self.cities[city_index].resisters.clear();
            return;
        }
        let garrison = self.garrison(city);
        let (id, owner, at, name) = (city.id, city.owner, (city.x, city.y), city.name.clone());
        let mut resisters: Vec<_> = city
            .resister_cohorts()
            .filter(|&(nation, count)| count > 0 && self.at_war(owner, nation))
            .collect();
        for _ in 0..garrison {
            let Some(cohort) = resisters.first_mut() else {
                break;
            };
            let nation = cohort.0;
            let (opinion, modifier) = self.resistance_against(owner, nation);
            let holds_out = self.cities.iter().any(|city| city.owner == nation)
                && self.rand_below(100) < opinion.keeps_resisting + modifier;
            if !holds_out {
                cohort.1 -= 1;
                if cohort.1 == 0 {
                    resisters.remove(0);
                }
            }
        }
        self.cities[city_index].resisters = resisters;
        let left = self.cities[city_index].resisting();
        if left == before {
            return;
        }
        self.arrange_city_event_workers(id);
        if !self.is_viewer(owner) {
            return;
        }
        let text = if left == 0 {
            format!("The resistance in {name} has ended.")
        } else {
            format!(
                "Our troops quelled {} of the resisters in {name}.",
                before - left
            )
        };
        self.add_contextual_notification(
            text,
            notifications::NotificationCategory::City,
            notifications::NotificationPriority::Important,
            Some(id),
            None,
        );
        if left == 0 {
            self.in_script_words("RESISTANCEENDS", &[("$CITY0", name)]);
            self.caption_last_notice_at(at.0, at.1);
        } else {
            self.in_script_words(
                "RESISTANCEQUELLED",
                &[("$NUM0", (before - left).to_string())],
            );
            self.caption_last_notice_at(at.0, at.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;
    use crate::sim::{Building, Pact, Production};

    /// A size-`size` rival city just captured by us, with no units left in it.
    fn captured(size: i32) -> (Simulation, usize) {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(1, 10, 24);
        game.create_city(1, 20, 24);
        game.create_city(HUMAN, 30, 24);
        game.cities[1].size = size;
        let id = game.cities[1].id;
        game.sign_pact(HUMAN, 1, Pact::War);
        let attacker = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        game.capture_city_if_needed(attacker, 20, 24);
        game.units.clear();
        let index = game.city_index_by_id(id).unwrap();
        (game, index)
    }

    #[test]
    fn some_citizens_of_a_captured_city_resist_and_do_not_work() {
        let (game, index) = captured(20);
        let city = &game.cities[index];
        let resisting = city.resisting();
        assert!(resisting > 0 && resisting < city.size, "{resisting}");
        assert_eq!(
            city.tile_workers() + city.total_specialists(),
            city.size - resisting
        );
        assert_eq!(city.worked_tiles.len() as i32, city.tile_workers());
    }

    #[test]
    fn the_garrison_puts_resisters_down_and_an_empty_city_does_not() {
        let (mut game, index) = captured(20);
        let before = game.cities[index].resisting();
        game.quell_resistance(index);
        assert_eq!(game.cities[index].resisting(), before);
        for _ in 0..200 {
            game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        }
        game.quell_resistance(index);
        assert_eq!(game.cities[index].resisting(), 0);
        assert!(
            game.notifications
                .iter()
                .any(|notice| notice.text.contains("resistance"))
        );
        let tags = game.script_tags_since(0);
        assert_eq!(tags.iter().filter(|tag| **tag == "RESISTERS").count(), 1);
        assert_eq!(tags.last(), Some(&"RESISTANCEENDS"));
    }

    #[test]
    fn peace_ends_the_resistance() {
        let (mut game, index) = captured(20);
        game.sign_pact(HUMAN, 1, Pact::Peace);
        game.quell_resistance(index);
        assert_eq!(game.cities[index].resisting(), 0);
    }

    #[test]
    fn a_resisting_city_cannot_hurry_and_gives_no_defence_bonus() {
        let (mut game, index) = captured(20);
        game.turn += 1;
        game.cities[index].bought_production = false;
        game.cities[index].production = Production::Unit(UnitKind::Worker);
        game.cities[index].buildings.push(Building::CITY_WALLS);
        game.cities[index].size = 6;
        game.cities[index].foreign_citizens = vec![(1, 4)];
        game.cities[index].resisters = vec![(1, 2)];
        let attacker = UnitKind::Warrior;
        assert_eq!(game.pop_rush_cost(&game.cities[index]), None);
        assert_eq!(game.rush_cost(&game.cities[index]), None);
        assert_eq!(game.defend_bonus_against(HUMAN, attacker, 20, 24, None), 0);
        game.cities[index].resisters.clear();
        assert!(game.pop_rush_cost(&game.cities[index]).is_some());
        game.players[HUMAN].government = crate::Government::MONARCHY;
        assert!(game.rush_cost(&game.cities[index]).is_some());
        assert!(game.defend_bonus_against(HUMAN, attacker, 20, 24, None) > 0);
    }

    #[test]
    fn only_citizens_of_a_living_enemy_resist() {
        let (mut game, index) = captured(20);
        let start = |game: &mut Simulation| {
            game.cities[index].resisters.clear();
            game.start_resistance(index);
            game.cities[index].resisting()
        };
        assert!(start(&mut game) > 0);
        let mut peace = game.clone();
        peace.sign_pact(HUMAN, 1, Pact::Peace);
        assert_eq!(start(&mut peace), 0);
        game.cities[0].owner = 2;
        assert_eq!(start(&mut game), 0, "nation 1 has no city left");
    }

    /// The share of 2,000 rolls that resist, under our culture and theirs.
    fn rolled(prepare: impl Fn(&mut Simulation)) -> (i32, i32) {
        let (mut game, index) = captured(20);
        game.players[HUMAN].history = 1_000;
        game.players[1].history = 1_000;
        prepare(&mut game);
        game.cities[index].size = 2_000;
        game.cities[index].foreign_citizens = vec![(1, 2_000)];
        game.start_resistance(index);
        let started = game.cities[index].resisting();
        game.cities[index].resisters = vec![(1, 2_000)];
        for _ in 0..500 {
            game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        }
        game.quell_resistance(index);
        (started / 20, (2_000 - game.cities[index].resisting()) / 5)
    }

    #[test]
    fn culture_and_government_decide_who_resists_and_gives_in() {
        // Equal culture, both in Despotism: 60% resist, and a unit succeeds
        // in half its tries.
        let (started, quelled) = rolled(|_| {});
        assert!((56..=64).contains(&started), "{started}");
        assert!((42..=58).contains(&quelled), "{quelled}");
        // Three times their culture: 40% and 70%.
        let (started, quelled) = rolled(|game| game.players[HUMAN].history = 3_000);
        assert!((36..=44).contains(&started), "{started}");
        assert!((62..=78).contains(&quelled), "{quelled}");
        // Fascism over Communism: ten points fewer, 50% and 60%.
        let (started, quelled) = rolled(|game| {
            game.players[HUMAN].government = crate::Government::FASCISM;
            game.players[1].government = crate::Government::COMMUNISM;
        });
        assert!((46..=54).contains(&started), "{started}");
        assert!((52..=68).contains(&quelled), "{quelled}");
    }

    #[test]
    fn the_garrison_counts_armed_land_units_and_an_army_with_its_members() {
        let (mut game, index) = captured(4);
        let count = |game: &Simulation| game.garrison(&game.cities[index]);
        assert_eq!(count(&game), 0);
        game.spawn_unit(HUMAN, UnitKind::Worker, 20, 24);
        game.spawn_unit(HUMAN, UnitKind::Galley, 20, 24);
        let army = game.spawn_unit(HUMAN, UnitKind::Army, 20, 24);
        assert_eq!(count(&game), 0, "a worker, a ship and an empty Army");
        let wounded = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
        game.units
            .iter_mut()
            .find(|unit| unit.id == wounded)
            .unwrap()
            .hp = 1;
        assert_eq!(count(&game), 1);
        for _ in 0..3 {
            let member = game.spawn_unit(HUMAN, UnitKind::Warrior, 20, 24);
            game.units
                .iter_mut()
                .find(|unit| unit.id == member)
                .unwrap()
                .transport = Some(army);
        }
        assert_eq!(count(&game), 5);
    }

    #[test]
    fn resistance_survives_a_save() {
        let (mut game, index) = captured(20);
        let resisters = game.cities[index].resisters.clone();
        game.reconcile_city_workers();
        let path = std::env::temp_dir().join(format!("civcraft-resist-{}", std::process::id()));
        game.save_campaign(&path).unwrap();
        let loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.cities[index].resisters, resisters);
    }
}
