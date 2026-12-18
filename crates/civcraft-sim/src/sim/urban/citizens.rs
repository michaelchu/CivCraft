//! Citizen nationality counts and population changes.

use crate::rules::native::assimilation_chance;
use crate::sim::{CitizenAge, City, Simulation};

impl City {
    /// New citizens start as entertainers until workers are reassigned.
    pub(in crate::sim) fn add_population(&mut self, count: i32, nationality: usize) {
        self.size += count;
        *self.entertainers_mut() += count;
        self.add_citizen_nationality(nationality, count);
        debug_assert!(self.domestic_citizens() >= 0);
    }

    pub(crate) fn domestic_citizens(&self) -> i32 {
        self.size
            - self
                .foreign_citizens
                .iter()
                .map(|&(_, count)| count)
                .sum::<i32>()
    }

    pub(in crate::sim) fn add_citizen_nationality(&mut self, nationality: usize, count: i32) {
        if nationality == self.owner || count == 0 {
            return;
        }
        match self
            .foreign_citizens
            .binary_search_by_key(&nationality, |&(nation, _)| nation)
        {
            Ok(index) => self.foreign_citizens[index].1 += count,
            Err(index) => self.foreign_citizens.insert(index, (nationality, count)),
        }
    }

    /// Preserve each nationality cohort when city ownership changes. The new
    /// owner's existing cohort becomes domestic; the former owner's domestic
    /// residents become a foreign cohort. Everyone foreign to the new owner
    /// starts counting the turns under it from `turn`.
    pub(in crate::sim) fn transfer_citizens(&mut self, new_owner: usize, turn: i32) {
        let old_owner = self.owner;
        let domestic = self.domestic_citizens();
        self.record_citizen_ages(self.size, turn);
        for age in &mut self.citizen_ages {
            age.taken = (age.nation != new_owner).then_some(turn);
        }
        self.owner = new_owner;
        self.resisters.clear();
        self.foreign_citizens
            .retain(|&(nation, _)| nation != new_owner);
        self.add_citizen_nationality(old_owner, domestic);
    }

    /// Brings `citizen_ages` in line with the nationalities of the city's
    /// `total` citizens: whoever is new was born on `turn`.
    pub(in crate::sim) fn record_citizen_ages(&mut self, total: i32, turn: i32) {
        let foreign: i32 = self.foreign_citizens.iter().map(|&(_, count)| count).sum();
        let living: Vec<_> = std::iter::once((self.owner, total - foreign))
            .chain(self.foreign_citizens.iter().copied())
            .collect();
        self.citizen_ages.retain(|age| {
            living
                .iter()
                .any(|&(nation, count)| nation == age.nation && count > 0)
        });
        for (nation, count) in living {
            let known: i32 = self
                .citizen_ages
                .iter()
                .filter(|age| age.nation == nation)
                .map(|age| age.count)
                .sum();
            let mut missing = known - count;
            for age in self.citizen_ages.iter_mut().rev() {
                if missing > 0 && age.nation == nation {
                    let gone = missing.min(age.count);
                    age.count -= gone;
                    missing -= gone;
                }
            }
            if missing < 0 {
                self.add_citizen_age(CitizenAge {
                    nation,
                    born: turn,
                    taken: None,
                    count: -missing,
                });
            }
        }
        self.citizen_ages.retain(|age| age.count > 0);
    }

    fn add_citizen_age(&mut self, added: CitizenAge) {
        match self.citizen_ages.iter_mut().find(|age| {
            (age.nation, age.born, age.taken) == (added.nation, added.born, added.taken)
        }) {
            Some(age) => age.count += added.count,
            None => self.citizen_ages.push(added),
        }
    }

    /// Takes one foreign citizen off the nationality count.
    fn forget_foreign_citizen(&mut self, nation: usize) {
        if let Ok(index) = self
            .foreign_citizens
            .binary_search_by_key(&nation, |&(nation, _)| nation)
        {
            self.foreign_citizens[index].1 -= 1;
            if self.foreign_citizens[index].1 == 0 {
                self.foreign_citizens.remove(index);
            }
        }
    }
}

impl Simulation {
    /// Civ III assimilation (`0x4b30d0`): each foreign citizen rolls alone once
    /// it has lived under the new owner for longer than before, does not resist,
    /// and belongs to a nation with less culture than the owner's. Foreigners
    /// who joined the city never change.
    pub(in crate::sim) fn assimilate_citizens(&mut self, city_index: usize) {
        let turn = self.turn;
        let city = &mut self.cities[city_index];
        city.record_citizen_ages(city.size, turn);
        if city.foreign_citizens.is_empty() {
            return;
        }
        let owner = city.owner;
        let mut resisters: Vec<_> = city.resister_cohorts().collect();
        let mut eligible: Vec<_> = city
            .citizen_ages
            .iter()
            .copied()
            .filter(|age| age.nation != owner)
            .filter_map(|mut age| {
                let taken = age.taken?;
                // Only citizens the city was taken with can resist.
                if let Some(resisting) = resisters.iter_mut().find(|row| row.0 == age.nation) {
                    let idle = resisting.1.min(age.count);
                    resisting.1 -= idle;
                    age.count -= idle;
                }
                (turn - taken > taken - age.born && age.count > 0).then_some(age)
            })
            .collect();
        if eligible.is_empty() {
            return;
        }
        let ours = self.civilization_culture(owner);
        eligible.retain(|age| ours > self.civilization_culture(age.nation));
        let chance = assimilation_chance(self.players[owner].government.index());
        for age in eligible {
            let converted = (0..age.count)
                .filter(|_| self.rand_below(100) < chance)
                .count() as i32;
            if converted == 0 {
                continue;
            }
            let city = &mut self.cities[city_index];
            for _ in 0..converted {
                city.forget_foreign_citizen(age.nation);
            }
            if let Some(known) = city.citizen_ages.iter_mut().find(|known| {
                (known.nation, known.born, known.taken) == (age.nation, age.born, age.taken)
            }) {
                known.count -= converted;
            }
            city.add_citizen_age(CitizenAge {
                nation: owner,
                born: age.born,
                taken: None,
                count: converted,
            });
            city.citizen_ages.retain(|age| age.count > 0);
        }
    }

    /// Adjust the food box for a population loss outside growth or production.
    /// The caller still has to settle the nationality of the departing citizens.
    pub(super) fn shrink_and_adjust_food(&mut self, index: usize, loss: i32) {
        let size_before = self.cities[index].size;
        debug_assert!(loss > 0 && loss < size_before);
        self.cities[index].size -= loss;
        self.cities[index].food = self.food_after_shrinking(&self.cities[index], size_before);
    }

    /// Remove random citizens and return the most common nationality lost.
    pub(in crate::sim) fn apply_population_loss(&mut self, index: usize, loss: i32) -> usize {
        self.shrink_and_adjust_food(index, loss);
        self.settle_population_loss(index, loss)
    }

    /// Settles the jobs and nationalities of citizens a city that has just shrunk by `loss` lost: each
    /// is a random one, of any nationality (`0x4c18a0`). Returns the nationality
    /// most of them had.
    pub(in crate::sim) fn settle_population_loss(&mut self, index: usize, loss: i32) -> usize {
        let mut lost = Vec::<(usize, i32)>::new();
        for left in (0..loss).rev() {
            let nation = self.remove_random_citizen(index, left + 1, None);
            match lost.iter_mut().find(|row| row.0 == nation) {
                Some(row) => row.1 += 1,
                None => lost.push((nation, 1)),
            }
        }
        debug_assert!(self.cities[index].domestic_citizens() >= 0);
        lost.into_iter()
            .rev()
            .max_by_key(|&(_, count)| count)
            .map_or(self.cities[index].owner, |(nation, _)| nation)
    }

    /// Removes one random citizen, of nationality `only` if given, from the
    /// records of a city that still has to lose `loss`. Returns its nationality.
    pub(in crate::sim) fn remove_random_citizen(
        &mut self,
        index: usize,
        loss: i32,
        only: Option<usize>,
    ) -> usize {
        let turn = self.turn;
        let city = &mut self.cities[index];
        city.record_citizen_ages(city.size + loss, turn);
        // Steam 0x4c18a0 draws from the entire roster, including when a
        // nationality is requested. A miss advances cyclically without rerolling.
        let population = city.size + loss;
        let start = self.rand_below(population) as usize;
        let city = &mut self.cities[index];
        let mut resisters: Vec<_> = city.resister_cohorts().collect();
        let mut roster = Vec::with_capacity(population as usize);
        let mut active = 0;
        for (cohort, age) in city.citizen_ages.iter().enumerate() {
            let mut resistance = resisters.iter_mut().find(|row| row.0 == age.nation);
            for _ in 0..age.count {
                let job = match resistance.as_deref_mut() {
                    Some((_, left)) if *left > 0 => {
                        *left -= 1;
                        None
                    }
                    _ => {
                        active += 1;
                        Some(active - 1)
                    }
                };
                roster.push((cohort, job));
            }
        }
        let &(position, job) = roster[start..]
            .iter()
            .chain(&roster[..start])
            .find(|&&(i, _)| only.is_none_or(|nation| city.citizen_ages[i].nation == nation))
            .expect("requested nationality must be present");
        let nation = city.citizen_ages[position].nation;
        if let Some(slot) = job {
            city.release_job(slot);
        }
        city.citizen_ages[position].count -= 1;
        city.citizen_ages.retain(|age| age.count > 0);
        if nation != city.owner {
            city.forget_foreign_citizen(nation);
        }
        if job.is_none() {
            for row in &mut city.resisters {
                row.1 -= i32::from(row.0 == nation);
            }
            city.resisters.retain(|&(_, count)| count > 0);
        }
        nation
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    #[test]
    fn capture_preserves_foreign_nationality_cohorts() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(1, 10, 20);
        let city = &mut game.cities[0];
        city.size = 4;
        city.add_citizen_nationality(HUMAN, 1);

        city.transfer_citizens(HUMAN, 1);

        assert_eq!(city.owner, HUMAN);
        assert_eq!(city.foreign_citizens, [(1, 3)]);
        assert_eq!(city.domestic_citizens(), 1);
        assert_eq!(
            city.domestic_citizens() + city.foreign_citizens.iter().map(|&(_, n)| n).sum::<i32>(),
            city.size
        );
    }

    /// Five citizens born on turn 100 in a city of nation 1 that we take on
    /// turn 150, and our culture above theirs.
    fn taken_city(government: crate::Government) -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(1, 10, 20);
        game.create_city(1, 20, 20);
        game.cities[0].size = 5;
        game.cities[0].record_citizen_ages(5, 100);
        game.cities[0].transfer_citizens(HUMAN, 150);
        game.players[HUMAN].government = government;
        game.players[HUMAN].history = 1_000;
        game
    }

    fn foreigners_after(game: &Simulation, turn: i32) -> i32 {
        let mut total = 0;
        for seed in 1..=400 {
            let mut game = game.clone();
            game.set_random_seed(seed);
            game.turn = turn;
            game.assimilate_citizens(0);
            total += game.cities[0].size - game.cities[0].domestic_citizens();
        }
        total
    }

    #[test]
    fn citizens_assimilate_once_foreign_for_longer_than_not() {
        // The worked example: born on turn 100, taken on 150, first roll on 201.
        let game = taken_city(crate::Government::DEMOCRACY);
        assert_eq!(foreigners_after(&game, 200), 2_000);
        let changed = 2_000 - foreigners_after(&game, 201);
        // 4% each: 80 of 2,000 expected.
        assert!((55..=105).contains(&changed), "{changed}");
        let despotism = taken_city(crate::Government::DESPOTISM);
        let changed = 2_000 - foreigners_after(&despotism, 201);
        assert!((8..=35).contains(&changed), "{changed}");
    }

    #[test]
    fn a_stronger_culture_resistance_or_joining_by_choice_prevents_assimilation() {
        let mut stronger = taken_city(crate::Government::DEMOCRACY);
        stronger.players[1].history = 1_000;
        assert_eq!(foreigners_after(&stronger, 300), 2_000, "equal culture");

        let mut resisting = taken_city(crate::Government::DEMOCRACY);
        resisting.cities[0].resisters = vec![(1, 5)];
        assert_eq!(foreigners_after(&resisting, 300), 2_000);

        let mut joined = taken_city(crate::Government::DEMOCRACY);
        joined.cities[0].foreign_citizens.clear();
        joined.cities[0].citizen_ages.clear();
        joined.cities[0].add_citizen_nationality(1, 5);
        assert_eq!(foreigners_after(&joined, 1_000), 2_000);
    }

    #[test]
    fn a_lost_citizen_is_a_random_one() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        game.cities[0].size = 4;
        game.cities[0].foreign_citizens = vec![(1, 1)];
        let foreign = (1..=1_000)
            .filter(|&seed| {
                let mut game = game.clone();
                game.set_random_seed(seed);
                game.cities[0].size -= 1;
                game.settle_population_loss(0, 1) == 1
            })
            .count();
        assert!((200..=300).contains(&foreign), "{foreign} of 1,000");
    }

    #[test]
    fn multi_citizen_loss_in_an_all_foreign_city_keeps_cohorts_in_sync() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].size = 4;
        game.cities[0].foreign_citizens = vec![(1, 2), (2, 2)];

        game.apply_population_loss(0, 3);

        assert_eq!(game.cities[0].size, 1);
        assert_eq!(game.cities[0].domestic_citizens(), 0);
    }

    #[test]
    fn population_loss_updates_foreign_cohort_counts() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].size = 4;
        game.cities[0].foreign_citizens = vec![(1, 2), (2, 1)];
        game.set_random_seed(42);

        game.cities[0].size -= 1;
        let lost = game.settle_population_loss(0, 1);

        let foreign: i32 = game.cities[0]
            .foreign_citizens
            .iter()
            .map(|&(_, n)| n)
            .sum();
        assert_eq!(foreign, if lost == HUMAN { 3 } else { 2 });
        assert_eq!(
            game.cities[0].domestic_citizens()
                + game.cities[0]
                    .foreign_citizens
                    .iter()
                    .map(|&(_, n)| n)
                    .sum::<i32>(),
            game.cities[0].size
        );
    }

    #[test]
    fn targeted_loss_wraps_without_another_draw() {
        let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
        game.create_city(HUMAN, 10, 20);
        let city = &mut game.cities[0];
        city.size = 3;
        city.foreign_citizens = vec![(1, 2)];
        city.citizen_ages.clear();
        city.worked_tiles = vec![(9, 19)];
        city.specialists = [0, 1, 1];
        let seed = (1..100)
            .find(|&seed| {
                game.set_random_seed(seed);
                game.rand_below(3) == 2
            })
            .unwrap();
        game.set_random_seed(seed);
        let mut expected = game.clone();
        expected.rand_below(3);
        game.shrink_and_adjust_food(0, 1);
        assert_eq!(game.remove_random_citizen(0, 1, Some(HUMAN)), HUMAN);
        assert!(game.cities[0].worked_tiles.is_empty());
        assert_eq!(game.cities[0].specialists, [0, 1, 1]);
        assert_eq!(game.rand_below(10000), expected.rand_below(10000));
    }

    #[test]
    fn losing_a_resister_keeps_the_engineer() {
        let mut game = Simulation::flat_world(crate::sim::Terrain::Grassland);
        game.create_city(HUMAN, 10, 20);
        let city = &mut game.cities[0];
        city.size = 2;
        city.foreign_citizens = vec![(1, 1)];
        city.resisters = vec![(1, 1)];
        city.worked_tiles.clear();
        city.extra_specialists = [0, 1];
        game.shrink_and_adjust_food(0, 1);
        game.remove_random_citizen(0, 1, Some(1));
        assert!(game.cities[0].resisters.is_empty());
        assert_eq!(game.cities[0].extra_specialists, [0, 1]);
    }
}
