//! Civ III resistance: citizens of a captured city who refuse to work until
//! the garrison puts them down or their civilization makes peace.

use crate::sim::{BARBARIANS, City, Simulation, notifications};

/// The chance that a citizen resists, by their civilization's culture against
/// the captor's.
fn resist_chance(theirs: i64, ours: i64) -> i32 {
    if theirs > 0 && theirs >= ours.saturating_mul(2) {
        75
    } else if ours > 0 && theirs.saturating_mul(2) <= ours {
        25
    } else {
        50
    }
}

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
    /// Rolls each foreign citizen of a newly captured city.
    pub(in crate::sim) fn start_resistance(&mut self, city_index: usize) {
        let owner = self.cities[city_index].owner;
        if owner == BARBARIANS {
            return;
        }
        let ours = self.civilization_culture(owner);
        let mut resisters = Vec::new();
        for (nation, count) in self.cities[city_index].foreign_citizens.clone() {
            let chance = resist_chance(self.civilization_culture(nation), ours);
            let resisting = (0..count).filter(|_| self.rand_below(100) < chance).count() as i32;
            if resisting > 0 {
                resisters.push((nation, resisting));
            }
        }
        let city = &mut self.cities[city_index];
        city.resisters = resisters;
        let free = city.size - city.resisting();
        let excess = city.total_specialists() - free;
        city.remove_specialists(excess.max(0));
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

    /// A turn of resistance: peace ends it, and each military unit in the city
    /// may put down one resister.
    pub(in crate::sim) fn quell_resistance(&mut self, city_index: usize) {
        let city = &self.cities[city_index];
        let before = city.resisting();
        if before == 0 {
            self.cities[city_index].resisters.clear();
            return;
        }
        let (id, owner, at, name) = (city.id, city.owner, (city.x, city.y), city.name.clone());
        let mut resisters: Vec<_> = city
            .resister_cohorts()
            .filter(|&(nation, count)| count > 0 && self.at_war(owner, nation))
            .collect();
        let chances: Vec<_> = self
            .units
            .iter()
            .filter(|unit| {
                unit.owner == owner && !unit.kind.is_civilian() && (unit.x, unit.y) == at
            })
            .map(|unit| {
                let stats = unit.kind.stats();
                ((stats.attack + stats.defense) * 10).min(90)
            })
            .collect();
        for chance in chances {
            let Some(cohort) = resisters.first_mut() else {
                break;
            };
            if self.rand_below(100) < chance {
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
    use crate::sim::{Building, Pact, Production, UnitKind};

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
    fn a_strong_culture_resists_more() {
        assert_eq!(resist_chance(100, 100), 50);
        assert_eq!(resist_chance(200, 100), 75);
        assert_eq!(resist_chance(50, 100), 25);
        assert_eq!(resist_chance(0, 0), 50);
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
