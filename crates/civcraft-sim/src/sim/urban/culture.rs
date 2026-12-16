//! Core Civ III Conquests culture and victory rules with CivCraft border integration.

use crate::rules::engine_rules::EffectKind;
use crate::rules::game_rules::Civ3WorldSize;
use crate::rules::{Building, Genus};
use crate::sim::CityId;
use crate::sim::action_rules::SimulationRequirementContext;
use crate::sim::{BARBARIANS, City, CultureBuildingAge, Simulation};

fn apply_culture_percent(value: i64, percent: i64) -> i64 {
    value.saturating_mul(100_i64.saturating_add(percent)) / 100
}

pub(in crate::sim) const CULTURE_VICTORY_CITY_POINTS: i64 = 20_000;
#[cfg(test)]
const CULTURE_VICTORY_STANDARD_EMPIRE_POINTS: i64 = 100_000;
const CULTURE_BUILDING_AGE_BONUS_YEARS: i32 = 1_000;
const CULTURE_BORDER_THRESHOLDS: [i64; 4] = [10, 100, 1_000, 10_000];

/// How a change in a city's culture must refresh territory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum BorderRefresh {
    /// Nothing changes: no radius change and no contest to reorder.
    None,
    /// The culture gain passed a rival's culture next to a shared border.
    Contest,
    /// The border radius changed.
    Expansion,
}

/// Return the city's border radius from its cumulative culture. Culture is the
/// only source of border growth: a new city claims the 3×3 square (radius 1),
/// and each threshold extends every side one tile outward as a "fat X" (see
/// `MapWrap::border_shape_contains`).
pub(crate) fn city_culture_border_radius(culture: i64) -> i32 {
    let tiers = CULTURE_BORDER_THRESHOLDS
        .iter()
        .filter(|threshold| culture >= **threshold)
        .count();
    1 + tiers as i32
}

pub(crate) fn next_city_culture_border_threshold(culture: i64) -> Option<i64> {
    CULTURE_BORDER_THRESHOLDS
        .into_iter()
        .find(|threshold| culture < *threshold)
}

fn empire_cultural_victory_winner(
    cultures: impl IntoIterator<Item = (usize, i64)>,
    target: i64,
) -> Option<usize> {
    let mut best = None;
    let mut best_value = -1_i64;
    let mut second_value = -1_i64;
    for (owner, culture) in cultures {
        if culture > best_value {
            second_value = best_value;
            best = Some(owner);
            best_value = culture;
        } else if culture > second_value {
            second_value = culture;
        }
    }
    best.filter(|_| best_value >= target && best_value >= second_value.saturating_mul(2))
}

/// Civ III's target for a whole empire: that of the world size closest to the
/// map's tile count.
fn empire_culture_target(map_area: usize) -> i64 {
    Civ3WorldSize::closest_to_area(map_area).empire_culture_target
}

impl Simulation {
    /// Current local city culture, including stored accumulation and active
    /// CivCraft culture modifiers.
    pub fn city_culture_score(&self, city: &City) -> i64 {
        i64::from(city.history).saturating_add(apply_culture_percent(
            self.city_effect(city, EffectKind::Performance),
            self.city_effect(city, EffectKind::CulturePct),
        ))
    }

    /// Current civilization culture. City histories are credited to the current
    /// city owner, while culture retained from lost cities is national history.
    pub fn civilization_culture(&self, owner: usize) -> i64 {
        if owner >= self.players.len() {
            return 0;
        }
        let player_context = SimulationRequirementContext::for_player_at(self, owner, None);
        let national_performance = player_context.effect(EffectKind::NationalPerformance);
        let culture_percent = player_context.effect(EffectKind::CulturePct);
        let cities = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .map(|city| self.city_culture_score(city))
            .fold(0_i64, i64::saturating_add);
        i64::from(self.players[owner].history)
            .saturating_add(apply_culture_percent(national_performance, culture_percent))
            .saturating_add(cities)
    }

    pub(in crate::sim) fn culture_building_history(&self, city: &City, building: Building) -> i64 {
        let age = city
            .culture_buildings
            .iter()
            .find(|record| record.building == building)
            .copied()
            .unwrap_or(CultureBuildingAge {
                building,
                builder: city.owner,
                active_since_year: self.year,
            });
        if age.builder != city.owner {
            return 0;
        }
        let mut rate = i64::from(building.data().culture_per_turn);
        if self.year.saturating_sub(age.active_since_year) >= CULTURE_BUILDING_AGE_BONUS_YEARS {
            rate = rate.saturating_mul(2);
        }
        apply_culture_percent(rate, self.city_effect(city, EffectKind::CulturePct))
    }

    pub fn city_culture_per_turn(&self, city: &City) -> i64 {
        let building_culture =
            if city.owner < self.players.len() && self.players[city.owner].mobilized {
                // Civ III halves building culture while the nation is mobilized.
                city.buildings
                    .iter()
                    .filter(|building| building.data().genus != Genus::Special)
                    .map(|&building| self.culture_building_history(city, building) / 2)
                    .fold(0_i64, i64::saturating_add)
            } else {
                city.buildings
                    .iter()
                    .filter(|building| building.data().genus != Genus::Special)
                    .map(|&building| self.culture_building_history(city, building))
                    .fold(0_i64, i64::saturating_add)
            };
        building_culture.saturating_add(i64::from(self.religion.religion_culture(city)))
    }

    pub(in crate::sim) fn city_border_radius(&self, city: &City) -> i32 {
        city_culture_border_radius(self.city_culture_score(city))
    }

    /// Apply Civ III city culture after activity, production, and growth, and
    /// report which border refresh the change requires.
    pub(in crate::sim) fn record_city_history(&mut self, city_index: usize) -> BorderRefresh {
        let city = &self.cities[city_index];
        let history = i64::from(city.history);
        let before = self.city_culture_score(city);
        let gain = self.city_culture_per_turn(city);
        self.cities[city_index].history =
            i32::try_from(history.saturating_add(gain).max(0)).unwrap_or(i32::MAX);
        let city = &self.cities[city_index];
        let after = self.city_culture_score(city);
        let (was, now) = (
            city_culture_border_radius(before),
            city_culture_border_radius(after),
        );
        if was != now {
            self.announce_border_change(city_index, now > was);
            BorderRefresh::Expansion
        } else if self.culture_change_decides_contest(city, before, after) {
            BorderRefresh::Contest
        } else {
            BorderRefresh::None
        }
    }

    /// Tells the viewer that one of its cities' borders grew with its culture
    /// (`CULTUREBORDERVERBOSE`, among the turn's messages) or shrank
    /// (`CULTUREBORDEROVER`, the Cultural Advisor's word).
    fn announce_border_change(&mut self, city_index: usize, grew: bool) {
        let city = &self.cities[city_index];
        if !self.is_viewer(city.owner) {
            return;
        }
        let name = city.name.clone();
        if grew {
            self.add_event(format!(
                "The borders of {name} expand because of its high culture!"
            ));
            self.in_script_words("CULTUREBORDERVERBOSE", &[("$CITY1", name)]);
        } else {
            self.add_event("Our borders have shrunk due to declining culture.".to_owned());
            self.in_script_words("CULTUREBORDEROVER", &[]);
        }
    }

    /// Rebuild borders after a city's culture changed. An expansion arranges
    /// the city's workers over its new tiles, as when it is founded. A contest
    /// refresh only moves a contested tile, so it keeps every worker and
    /// specialist assignment that is still legal.
    pub(in crate::sim) fn refresh_borders_for_culture(
        &mut self,
        city_id: CityId,
        refresh: BorderRefresh,
    ) {
        match refresh {
            BorderRefresh::Expansion => self.rebuild_city_ownership_for_city_event(city_id),
            BorderRefresh::Contest => self.rebuild_city_ownership(),
            BorderRefresh::None => {}
        }
    }

    /// Exact culture breaks ties between equally distant cities: more culture
    /// wins, then the older city. A change matters only when it flips this
    /// city's priority against a rival of another owner whose border can reach
    /// this one. Overlap with the same owner never changes who owns a tile, and
    /// a gain that leaves every such comparison as it was cannot move a tile.
    fn culture_change_decides_contest(&self, city: &City, before: i64, after: i64) -> bool {
        if before == after {
            return false;
        }
        let radius = city_culture_border_radius(after);
        self.cities.iter().any(|other| {
            let other_score = self.city_culture_score(other);
            if other.owner == city.owner
                || self
                    .map_wrap
                    .step_distance(city.x, city.y, other.x, other.y)
                    > radius + city_culture_border_radius(other_score)
            {
                return false;
            }
            let rival = (-other_score, other.id);
            let wins_before = (-before, city.id) < rival;
            let wins_after = (-after, city.id) < rival;
            wins_before != wins_after
        })
    }

    /// Apply Freeciv national history at the end of national turn activities.
    pub(in crate::sim) fn record_player_history(&mut self, owner: usize) {
        if owner >= self.players.len() {
            return;
        }
        let history = i64::from(self.players[owner].history);
        let gain = apply_culture_percent(
            self.player_effect(owner, EffectKind::NationalHistory),
            self.player_effect(owner, EffectKind::CulturePct),
        );
        self.players[owner].history =
            i32::try_from(history.saturating_add(gain).max(0)).unwrap_or(i32::MAX);
    }

    pub(in crate::sim) fn preserve_city_culture_on_transfer(
        &mut self,
        city_index: usize,
        new_owner: usize,
    ) {
        let old_owner = self.cities[city_index].owner;
        if old_owner == new_owner {
            return;
        }
        let history = self.cities[city_index].history.max(0);
        self.players[old_owner].history = self.players[old_owner].history.saturating_add(history);
        let year = self.year;
        let city = &mut self.cities[city_index];
        city.history = 0;
        // Captured cultural buildings produce nothing for the occupier. Their
        // original builder resumes culture on recapture, but loses the age bonus.
        for record in &mut city.culture_buildings {
            if record.builder == new_owner {
                record.active_since_year = year;
            }
        }
        city.retain_existing_culture_buildings();
    }

    pub(in crate::sim) fn preserve_city_culture_on_destruction(&mut self, city: &City) {
        let history = city.history.max(0);
        self.players[city.owner].history = self.players[city.owner].history.saturating_add(history);
    }

    pub fn culture_empire_target(&self) -> i64 {
        empire_culture_target(self.tiles.len())
    }

    /// Civ III checks both a legendary city and a leading cultural empire.
    pub(in crate::sim) fn check_cultural_victory(&mut self) {
        if self.game_over.is_some()
            || !self.victory_enabled(crate::rules::engine_rules::VictoryCondition::Culture)
        {
            return;
        }

        let alive: Vec<_> = (0..self.players.len())
            .filter(|&owner| owner != BARBARIANS && self.player_alive(owner))
            .collect();
        for &owner in &alive {
            if self.cities.iter().any(|city| {
                city.owner == owner && self.city_culture_score(city) >= CULTURE_VICTORY_CITY_POINTS
            }) {
                self.finish_game(
                    crate::sim::VictoryKind::Culture,
                    Some(owner),
                    format!(
                        "{} wins a cultural victory with a legendary city.",
                        self.players[owner].name
                    ),
                );
                return;
            }
        }

        let cultures: Vec<_> = alive
            .into_iter()
            .map(|owner| (owner, self.civilization_culture(owner)))
            .collect();
        let target = self.culture_empire_target();
        if let Some(winner) = empire_cultural_victory_winner(cultures, target) {
            self.finish_game(
                crate::sim::VictoryKind::Culture,
                Some(winner),
                format!(
                    "{} wins a cultural victory through cultural dominance.",
                    self.players[winner].name
                ),
            );
        }
    }
}

impl Simulation {
    #[cfg(any(test, feature = "scenarios"))]
    /// Set a city's accumulated culture for a scripted scenario. Borders update
    /// at the next culture milestone, as for ordinary accumulation.
    pub(in crate::sim) fn stage_city_culture(&mut self, city_id: CityId, history: i32) {
        if let Some(index) = self.city_index_by_id(city_id) {
            self.cities[index].history = history.max(0);
        }
    }

    pub fn city_history(&self, id: CityId) -> Option<i32> {
        self.city_by_id(id).map(|city| city.history)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Building;

    #[test]
    fn only_our_borders_growing_or_shrinking_is_news() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.cities.clear();
        let ours = game.create_city(crate::sim::HUMAN, 10, 20);
        let theirs = game.create_city(1, 20, 20);
        let (ours, theirs) = (
            game.city_index_by_id(ours).unwrap(),
            game.city_index_by_id(theirs).unwrap(),
        );
        let last = game.last_notification_id();
        game.announce_border_change(theirs, true);
        game.announce_border_change(ours, true);
        game.announce_border_change(ours, false);
        assert_eq!(
            game.script_tags_since(last),
            ["CULTUREBORDERVERBOSE", "CULTUREBORDEROVER"]
        );
    }

    #[test]
    fn city_history_uses_selected_building_effects_and_city_culture_score() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.create_city(0, 10, 20);
        let index = 0;
        assert!(game.cities[index].has_building(Building::PALACE));
        assert_eq!(game.cities[index].history, 0);

        game.record_city_history(index);

        assert_eq!(game.cities[index].history, 1);
        assert_eq!(game.city_culture_score(&game.cities[index]), 1);
        assert_eq!(game.civilization_culture(0), 1);
    }

    #[test]
    fn national_history_uses_selected_ruleset_and_is_saved_on_player() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        assert_eq!(game.players[0].history, 0);

        game.record_player_history(0);

        // C2C3 has no National_History effects in its selected effects file.
        assert_eq!(game.players[0].history, 0);
    }

    #[test]
    fn culture_victory_thresholds_are_core_campaign_rules() {
        let game = Simulation::new(crate::test_support::seeded_map());
        assert!(game.victory_enabled(crate::rules::engine_rules::VictoryCondition::Culture));
        assert_eq!(CULTURE_VICTORY_CITY_POINTS, 20_000);
        assert_eq!(CULTURE_VICTORY_STANDARD_EMPIRE_POINTS, 100_000);
    }

    #[test]
    fn ai_culture_leader_wins_at_the_normal_turn_boundary() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        let city_id = game.create_city(1, 10, 20);
        let city = game
            .cities
            .iter_mut()
            .find(|city| city.id == city_id)
            .unwrap();
        city.history = CULTURE_VICTORY_CITY_POINTS as i32;
        game.refresh_score_snapshot();
        let winner = game.players[1].name.clone();

        game.simulate_turn();

        assert_eq!(
            game.game_over(),
            Some(format!("{winner} wins a cultural victory with a legendary city.").as_str())
        );
    }

    /// Mirrors Freeciv behavior.
    #[test]
    fn culture_percent_uses_reference_integer_truncation() {
        assert_eq!(apply_culture_percent(5, 50), 7);
        assert_eq!(apply_culture_percent(5, -50), 2);
        assert_eq!(apply_culture_percent(0, 100), 0);
    }

    #[test]
    fn city_culture_unlocks_border_tiers_at_civ_iii_thresholds() {
        assert_eq!(city_culture_border_radius(0), 1);
        assert_eq!(city_culture_border_radius(9), 1);
        assert_eq!(city_culture_border_radius(10), 2);
        assert_eq!(city_culture_border_radius(100), 3);
        assert_eq!(city_culture_border_radius(1_000), 4);
        assert_eq!(city_culture_border_radius(10_000), 5);
        assert_eq!(next_city_culture_border_threshold(10), Some(100));
        assert_eq!(next_city_culture_border_threshold(10_000), None);
    }

    #[test]
    fn empire_culture_target_follows_the_map_size() {
        assert_eq!(empire_culture_target(30 * 60), 60_000);
        assert_eq!(empire_culture_target(40 * 80), 80_000);
        assert_eq!(empire_culture_target(50 * 100), 100_000);
        assert_eq!(empire_culture_target(65 * 130), 130_000);
        assert_eq!(empire_culture_target(80 * 160), 160_000);
        assert_eq!(empire_culture_target(200 * 200), 160_000);
        assert_eq!(empire_culture_target(36 * 48), 60_000);
    }

    #[test]
    fn empire_culture_victory_requires_twice_the_runner_up() {
        let target = CULTURE_VICTORY_STANDARD_EMPIRE_POINTS;
        assert_eq!(
            empire_cultural_victory_winner([(0, target - 1), (1, 0)], target),
            None
        );
        assert_eq!(
            empire_cultural_victory_winner([(0, target), (1, target / 2)], target),
            Some(0)
        );
        assert_eq!(
            empire_cultural_victory_winner([(0, target), (1, target / 2 + 1)], target),
            None
        );
    }

    #[test]
    fn culture_victory_ties_never_select_a_winner() {
        assert_eq!(
            empire_cultural_victory_winner(
                [
                    (0, CULTURE_VICTORY_STANDARD_EMPIRE_POINTS),
                    (1, CULTURE_VICTORY_STANDARD_EMPIRE_POINTS)
                ],
                CULTURE_VICTORY_STANDARD_EMPIRE_POINTS
            ),
            None
        );
    }
}
