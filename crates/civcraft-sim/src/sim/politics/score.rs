//! Civilization score and ranking calculations.

use crate::sim::{BARBARIANS, Simulation, percent_of};

pub(in crate::sim) const TURN_LIMIT: i32 = 540;
/// Percent of the world's land and of its people that dominates it.
pub(in crate::sim) const DOMINATION_PERCENT: i64 = 70;

fn counted_territory(terrain: crate::sim::Terrain) -> bool {
    !terrain.is_water() || terrain == crate::sim::Terrain::Coast
}

fn citizen_points(size: i32, happy: i32, unhappy: i32, resisters: i32) -> (i64, i64) {
    let pleased = happy.clamp(0, size);
    (
        2 * i64::from(pleased),
        i64::from((size - pleased - unhappy - resisters).max(0)),
    )
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct NationScore {
    pub(in crate::sim) units_built: i32,
    pub(in crate::sim) units_killed: i32,
    /// Was Freeciv's achievements, never awarded any more; kept so that the
    /// positional save layout stays frozen.
    pub(in crate::sim) retired_achievements: std::collections::BTreeSet<String>,
    /// Freeciv refreshes score.culture, literacy and the cached score inputs
    /// at begin_turn, then reads them after the player phase. Keep those
    /// boundary values across saves made mid-turn.
    pub(in crate::sim) score_culture: i64,
    pub(in crate::sim) score_literacy: i32,
    /// Points scored on every turn so far, summed by `ScorePart`.
    pub(in crate::sim) totals: [i64; 4],
    /// One record for each turn scored, oldest first.
    pub history: Vec<HistoryRecord>,
}

/// A nation's standing on one turn, for the histograph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HistoryRecord {
    pub year: i32,
    pub score: i32,
    pub power: i32,
}

impl Simulation {
    /// Rebuild the subset of Freeciv's begin-turn score cache consumed by
    /// culture victory.
    pub(in crate::sim) fn refresh_score_snapshot(&mut self) {
        for owner in 0..self.players.len() {
            let culture = self.civilization_culture(owner);
            let literacy = self.literacy_score(owner);
            self.nation_scores[owner].score_culture = culture;
            self.nation_scores[owner].score_literacy = literacy;
        }
    }

    /// Port of common/achievements.c::get_literacy over the inputs built by
    /// server/score.c::calc_civ_score.
    pub(in crate::sim) fn literacy_score(&self, owner: usize) -> i32 {
        if owner == BARBARIANS {
            // calc_civ_score initializes these fields, then returns early for
            // barbarian players.
            return 0;
        }
        let mut population = 0;
        let mut literate = 0;
        for city in self.cities_owned_by(owner) {
            let city_population = city.size * (city.size + 1) * 5;
            population += city_population;
            let bonus = self.science_building_bonus(city).clamp(0, 100);
            literate += percent_of(city_population, bonus);
        }
        match population {
            0 => 0,
            1..=9999 => literate * 100 / population,
            _ => literate / (population / 100),
        }
    }

    /// What `owner` scores this turn, as Civ III counts it: happy citizens
    /// twice, content citizens and specialists once, territory and future technology, all
    /// multiplied by the difficulty level.
    pub(in crate::sim) fn turn_score_parts(&self, owner: usize) -> [i64; 4] {
        let (mut happy, mut others) = (0, 0);
        for city in self.cities_owned_by(owner) {
            let luxury = self.city_forecast(city).luxury;
            // Resisters have no mood. The third feelings count is anger, not resistance.
            let (cheerful, unhappy, _) = self.city_feelings(city, luxury);
            let (pleased, content) = citizen_points(city.size, cheerful, unhappy, city.resisting());
            happy += pleased;
            others += content;
        }
        let territory = self
            .tiles
            .iter()
            .filter(|tile| tile.owner == Some(owner) && counted_territory(tile.terrain))
            .count() as i64;
        let future = i64::from(self.players[owner].future_techs);
        let level = self.game_rules.difficulty as i64 + 1;
        [happy, others, territory, future].map(|part| part * level)
    }

    /// Soldiers, people and land, as one number.
    pub(in crate::sim) fn nation_power(&self, owner: usize) -> i32 {
        let army: i32 = self
            .units
            .iter()
            .filter(|unit| unit.owner == owner)
            .map(|unit| {
                let stats = unit.kind.stats();
                stats.attack + stats.defense
            })
            .sum();
        let people: i32 = self.cities_owned_by(owner).map(|city| city.size).sum();
        let land = self
            .tiles
            .iter()
            .filter(|tile| tile.owner == Some(owner))
            .count() as i32;
        army + people + land
    }

    /// Adds this turn to every nation's running score and history.
    pub(in crate::sim) fn record_turn_score(&mut self) {
        let year = self.year;
        for owner in 0..self.players.len() {
            if owner == BARBARIANS {
                continue;
            }
            let alive = self.player_alive(owner);
            let parts = self.turn_score_parts(owner);
            let power = if alive { self.nation_power(owner) } else { 0 };
            let record = HistoryRecord {
                year,
                score: i32::try_from(parts.iter().sum::<i64>()).unwrap_or(i32::MAX),
                power,
            };
            let nation = &mut self.nation_scores[owner];
            for (total, part) in nation.totals.iter_mut().zip(parts) {
                *total += part;
            }
            nation.history.push(record);
        }
    }

    /// The average of each part over the turns scored so far.
    pub(crate) fn score_parts(&self, owner: usize) -> [f64; 4] {
        let nation = &self.nation_scores[owner];
        match nation.history.len() {
            0 => self.turn_score_parts(owner).map(|part| part as f64),
            turns => nation.totals.map(|total| total as f64 / turns as f64),
        }
    }

    // 0x4fa0d1 and 0x4fa370 add the same one-time award for either winner.
    // Derive it from the verdict so saves and per-turn history stay unchanged.
    fn early_victory_bonus(&self, owner: usize) -> i32 {
        use crate::sim::VictoryKind::{Conquest, Culture, Diplomatic, Domination, Space};
        if self.civilization_count < 2
            || !matches!(self.game_result(),
            Some((Conquest | Culture | Diplomatic | Domination | Space, Some(winner))) if winner == owner)
        {
            return 0;
        }
        // The first playable turn has zero elapsed years.
        let years = (self.turn.max(1)..=TURN_LIMIT)
            .map(crate::sim::model::years_for_turn)
            .sum::<i32>();
        years * (self.game_rules.difficulty as i32 + 1)
    }

    fn score_average(&self, owner: usize) -> f64 {
        self.base_average(owner) + f64::from(self.early_victory_bonus(owner))
    }

    fn base_average(&self, owner: usize) -> f64 {
        let nation = &self.nation_scores[owner];
        if nation.history.is_empty() {
            return self.turn_score_parts(owner).iter().sum::<i64>() as f64;
        }
        nation.totals.iter().sum::<i64>() as f64 / nation.history.len() as f64
    }

    pub(crate) fn civilization_score(&self, owner: usize) -> i32 {
        self.score_average(owner) as i32
    }

    /// The title history gives `owner`, from 1 to 14.
    pub fn historical_title(&self, owner: usize) -> usize {
        title_for(self.civilization_score(owner))
    }

    pub(crate) fn score_standings(&self) -> Vec<(usize, i32)> {
        let mut scores: Vec<_> = (0..self.players.len())
            .filter(|&owner| {
                owner != BARBARIANS && (owner < self.civilization_count || owner > BARBARIANS)
            })
            .map(|owner| (owner, self.score_average(owner)))
            .collect();
        scores.sort_by(|&(a, left), &(b, right)| {
            self.player_alive(b)
                .cmp(&self.player_alive(a))
                .then_with(|| right.total_cmp(&left))
        });
        scores
            .into_iter()
            .map(|(owner, score)| (owner, score as i32))
            .collect()
    }

    /// Each nation's percent of the world's land and of its people.
    pub(crate) fn world_shares(&self, owner: usize) -> (i64, i64) {
        let land = self
            .tiles
            .iter()
            .filter(|tile| counted_territory(tile.terrain));
        let (held, total) = land.fold((0, 0), |(held, total), tile| {
            (held + i64::from(tile.owner == Some(owner)), total + 1)
        });
        let people = |owned: Option<usize>| -> i64 {
            self.cities
                .iter()
                .filter(|city| owned.is_none_or(|owner| city.owner == owner))
                .map(|city| i64::from(city.size))
                .sum()
        };
        (
            held * 100 / total.max(1),
            people(Some(owner)) * 100 / people(None).max(1),
        )
    }

    pub(in crate::sim) fn check_domination_victory(&mut self) -> bool {
        if !self.victory_enabled(crate::rules::engine_rules::VictoryCondition::Domination) {
            return false;
        }
        let winner = (0..self.players.len())
            .filter(|&owner| owner != BARBARIANS && self.player_alive(owner))
            .find(|&owner| {
                let (land, people) = self.world_shares(owner);
                land >= DOMINATION_PERCENT && people >= DOMINATION_PERCENT
            });
        if let Some(winner) = winner {
            self.finish_game(
                crate::sim::VictoryKind::Domination,
                Some(winner),
                format!("{} wins a domination victory.", self.players[winner].name),
            );
        }
        winner.is_some()
    }

    pub(in crate::sim) fn check_turn_limit(&mut self) -> bool {
        if self.turn > TURN_LIMIT {
            let (winner, score) = self.score_standings()[0];
            self.finish_game(
                crate::sim::VictoryKind::Score,
                Some(winner),
                format!(
                    "Turn limit reached. {} leads with {score} points.",
                    self.players[winner].name
                ),
            );
            return true;
        }
        if self.turn == TURN_LIMIT {
            self.add_event("The game will end after this turn.");
        }
        false
    }
}

/// Conquests 0x596f6d and 0x597632 index fourteen titles at 250-point intervals.
fn title_for(score: i32) -> usize {
    1 + (score / 250).clamp(0, 13) as usize
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_title_rises_with_the_score_from_the_lowest_of_fourteen_to_the_highest() {
        assert_eq!(super::title_for(0), 1);
        assert_eq!(super::title_for(249), 1);
        assert_eq!(super::title_for(250), 2);
        assert_eq!(super::title_for(3249), 13);
        assert_eq!(super::title_for(3250), 14);
        assert_eq!(super::title_for(i32::MAX), 14);
    }

    use super::*;
    use crate::sim::{Building, HUMAN};

    #[test]
    fn early_winners_alone_receive_the_remaining_years_once() {
        use crate::sim::VictoryKind::*;
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.game_rules.difficulty = crate::rules::game_rules::Difficulty::Regent;
        game.turn = 441; // 1950, with one hundred years left.
        game.record_turn_score();
        game.record_turn_score();
        game.nation_scores[1].totals = [117, 0, 0, 0];
        assert_eq!(game.score_average(1), 58.5);
        for kind in [
            Conquest,
            Culture,
            Diplomatic,
            Domination,
            Space,
            Score,
            Retired,
            Elimination,
        ] {
            game.game_over = None;
            game.finish_game(kind, Some(1), String::new());
            let expected = if matches!(kind, Score | Retired | Elimination) {
                58.5
            } else {
                358.5
            };
            assert_eq!(game.score_average(1), expected);
            assert_eq!(game.score_average(1), expected);
            assert_eq!(game.early_victory_bonus(HUMAN), 0);
        }
        game.game_over = None;
        game.finish_game(Space, Some(HUMAN), String::new());
        game.turn = 341;
        assert_eq!(game.early_victory_bonus(HUMAN), 900);
        game.civilization_count = 1;
        assert_eq!(game.early_victory_bonus(HUMAN), 0);
    }

    #[test]
    fn score_is_the_average_of_every_turns_points() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].size = 3;
        let first: i64 = game.turn_score_parts(HUMAN).iter().sum();
        // Regent counts three times over.
        assert_eq!(first % 3, 0);
        game.record_turn_score();
        game.cities[0].size = 5;
        game.players[HUMAN].future_techs = 2;
        let second: i64 = game.turn_score_parts(HUMAN).iter().sum();
        assert!(second > first);
        game.record_turn_score();
        assert_eq!(
            i64::from(game.civilization_score(HUMAN)),
            (first + second) / 2
        );
        assert_eq!(game.score_parts(HUMAN)[3], 3.0);
        assert_eq!(game.nation_scores[HUMAN].history.len(), 2);
    }

    #[test]
    fn happy_people_and_coast_count_but_unhappy_people_and_deep_water_do_not() {
        use crate::sim::Terrain;
        let (happy, others) = citizen_points(6, 2, 1, 1);
        assert_eq!((happy + others + 10 + 2 + 1) * 3, 57);
        assert!(counted_territory(Terrain::Coast));
        assert!(!counted_territory(Terrain::Sea));
        assert!(!counted_territory(Terrain::Ocean));
    }

    #[test]
    fn turn_score_counts_specialists_once_and_resisters_never() {
        let mut game = Simulation::empty_grassland_world();
        game.game_rules.difficulty = crate::rules::game_rules::Difficulty::Regent;
        game.create_city(HUMAN, 10, 20);
        let city = &mut game.cities[0];
        city.size = 2;
        city.specialists = [0, 0, 1];
        city.foreign_citizens = vec![(1, 1)];
        city.resisters = vec![(1, 1)];

        let [happy, others, _, _] = game.turn_score_parts(HUMAN);
        assert_eq!((happy, others), (0, 3));
    }

    #[test]
    fn standings_preserve_fractional_leads() {
        let mut game = Simulation::empty_grassland_world();
        game.create_city(HUMAN, 10, 20);
        game.create_city(1, 30, 20);
        game.record_turn_score();
        game.record_turn_score();
        game.nation_scores[HUMAN].totals = [116, 0, 0, 0];
        game.nation_scores[1].totals = [117, 0, 0, 0];
        assert_eq!(game.score_standings()[0], (1, 58));
    }

    #[test]
    fn domination_needs_both_the_land_and_the_people() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        game.create_city(HUMAN, 10, 20);
        game.create_city(1, 30, 20);
        game.cities[0].size = 9;
        game.cities[1].size = 1;
        for tile in &mut game.tiles {
            tile.owner = None;
        }
        assert!(!game.check_domination_victory(), "people alone");
        for tile in &mut game.tiles {
            tile.owner = Some(HUMAN);
        }
        game.cities[1].size = 9;
        assert!(!game.check_domination_victory(), "land alone");
        game.cities[0].size = 69;
        game.cities[1].size = 31;
        assert!(!game.check_domination_victory());
        game.cities[0].size = 70;
        game.cities[1].size = 30;
        assert!(game.check_domination_victory());
        assert!(game.game_over().unwrap().contains("domination"));
    }

    #[test]
    fn begin_turn_snapshot_holds_culture_and_literacy_until_next_refresh() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(HUMAN, 10, 20);
        game.cities[0].size = 20;
        game.cities[0].history = 2_000;
        game.cities[0]
            .buildings
            .extend([Building::LIBRARY, Building::UNIVERSITY]);

        game.refresh_score_snapshot();
        let culture = game.nation_scores[HUMAN].score_culture;
        assert_eq!(game.nation_scores[HUMAN].score_literacy, 100);
        assert_eq!(culture, game.civilization_culture(HUMAN));

        game.players[HUMAN].history += 500;
        game.cities[0]
            .buildings
            .retain(|building| *building != Building::LIBRARY && *building != Building::UNIVERSITY);
        assert_ne!(game.civilization_culture(HUMAN), culture);
        assert_eq!(game.nation_scores[HUMAN].score_culture, culture);
        assert_eq!(game.nation_scores[HUMAN].score_literacy, 100);

        game.refresh_score_snapshot();
        assert_eq!(
            game.nation_scores[HUMAN].score_culture,
            game.civilization_culture(HUMAN)
        );
        assert_eq!(game.nation_scores[HUMAN].score_literacy, 0);
    }

    #[test]
    fn score_ending_follows_the_540th_completed_turn() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.turn = 539;

        game.simulate_turn();
        assert_eq!(game.turn(), 540);
        assert!(game.game_over().is_none());

        game.simulate_turn();
        assert!(game.game_over().unwrap().starts_with("Turn limit reached."));
    }
}
