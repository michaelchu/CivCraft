//! City mood: Civ III's two totals of happy and content faces.

use super::{Building, City, EffectKind, Government, Simulation, ruleset};
use crate::sim::UnitId;
use crate::sim::{CityId, VisualEvent, notifications};

/// What moves the mood of a city's citizens, before its luxury spending.
/// Civ III keeps two signed totals (`0x4c4660`): content faces from
/// buildings, wonders and military police, and happy faces from everything
/// else, with what angers the citizens counted against them.
#[derive(Clone, Copy)]
pub(super) struct CityMoodProfile {
    size: i32,
    resisting: i32,
    base_content: i32,
    happy_cost: i32,
    celebrate_size_limit: i32,
    /// Content faces of buildings, wonders, religion and military police.
    content_faces: i32,
    /// Happy faces of luxury resources and war happiness, less war weariness
    /// and citizens whose nation is at war with the city's owner.
    happy_faces: i32,
    /// Happy faces lost to propaganda, the draft and forced labor.
    anger: i32,
}

impl CityMoodProfile {
    /// Happy and unhappy citizens with `luxury` commerce spent (`0x4c4828`).
    fn feelings(self, specialists_total: i32, luxury: i32) -> (i32, i32) {
        // Resisters and specialists take no mood, and no place among the
        // citizens born content (`0x4c5130`).
        let laborers = self.size - (specialists_total + self.resisting).clamp(0, self.size);
        let born_content = self.base_content.clamp(0, laborers);

        // Content faces and lost happy faces cancel one for one.
        let faces = luxury.max(0) / self.happy_cost + self.happy_faces - self.anger;
        let cancelled = self.content_faces.min(-faces).max(0);
        let faces = faces + cancelled;
        let calmed = (self.content_faces - cancelled).min(laborers - born_content);
        let content = born_content + calmed;
        let unhappy = laborers - content;
        if faces < 0 {
            // Nobody is happy yet, so only content citizens can be lost.
            return (0, unhappy + (-faces).min(content));
        }
        // Content citizens become happy first; then two faces lift an unhappy
        // citizen to happy, and one left over to content.
        let pleased = faces.min(content);
        let left = faces - pleased;
        let happy = pleased + (left / 2).min(unhappy);
        let unhappy = (unhappy - (left + 1) / 2).max(0);
        (happy, unhappy)
    }

    /// Whether the city riots, and whether it celebrates.
    pub(super) fn mood(self, specialists_total: i32, luxury: i32) -> (bool, bool) {
        let (happy, unhappy) = self.feelings(specialists_total, luxury);
        let working = self.size - (specialists_total + self.resisting).clamp(0, self.size);
        let content = working - happy - unhappy;
        (
            happy < unhappy,
            self.size >= self.celebrate_size_limit
                && unhappy == 0
                && self.resisting == 0
                && happy > content,
        )
    }
}

impl Simulation {
    pub(crate) fn city_in_disorder(&self, city: &City, luxury: i32) -> bool {
        self.city_mood(city, luxury).0
    }

    pub(in crate::sim) fn city_mood(&self, city: &City, luxury: i32) -> (bool, bool) {
        self.city_mood_profile(city)
            .mood(city.total_specialists(), luxury)
    }

    /// Counts a turn of We Love the King Day, announcing its start and end.
    pub(in crate::sim) fn record_celebration(&mut self, city_index: usize, celebrating: bool) {
        let id = self.cities[city_index].id;
        if celebrating {
            if self.city_records.extend_rapture(id) == 1 {
                self.announce_celebration(city_index, false);
            }
        } else if self.city_records.end_rapture(id) {
            self.announce_celebration(city_index, true);
        }
    }

    fn announce_celebration(&mut self, city_index: usize, ended: bool) {
        let city = &self.cities[city_index];
        if !self.is_viewer(city.owner) {
            return;
        }
        let (id, x, y, name) = (city.id, city.x, city.y, city.name.clone());
        self.publish_visual_event(VisualEvent::Celebration {
            x,
            y,
            city: name.clone(),
            ended,
        });
        let text = if ended {
            format!("We Love the King Day has ended in {name}.")
        } else {
            format!("{name} celebrates We Love the King Day.")
        };
        self.add_contextual_notification(
            text,
            notifications::NotificationCategory::City,
            notifications::NotificationPriority::Important,
            Some(id),
            None,
        );
    }

    /// Happy, unhappy and angry citizens; Civ III has no angry ones.
    pub(in crate::sim) fn city_feelings(&self, city: &City, luxury: i32) -> (i32, i32, i32) {
        let (happy, unhappy) = self
            .city_mood_profile(city)
            .feelings(city.total_specialists(), luxury);
        (happy, unhappy, 0)
    }

    /// The same without military police or temporary anger.
    pub(in crate::sim) fn city_feelings_after_effects(
        &self,
        city: &City,
        luxury: i32,
    ) -> (i32, i32, i32) {
        let mut profile = self.city_mood_profile_with_content(
            city,
            false,
            self.religion.religion_content(city),
            self.players[city.owner].government,
        );
        profile.anger = 0;
        let (happy, unhappy) = profile.feelings(city.total_specialists(), luxury);
        (happy, unhappy, 0)
    }

    /// Freeciv's `get_entertainers` counts specialists whose luxury output
    /// reaches the selected ruleset's happy cost.
    pub(in crate::sim) fn city_entertainer_count(&self, city: &City) -> i32 {
        let government = self.players[city.owner].government;
        let happy_cost = ruleset::CityEconomySettings::campaign().happy_cost;
        [(0, "Scientist"), (1, "Taxman"), (2, "Elvis")]
            .into_iter()
            .filter_map(|(index, specialist)| {
                let luxury = self.city_rule_effect(
                    city,
                    EffectKind::SpecialistOutput,
                    None,
                    Some("Luxury"),
                    Some(specialist),
                    false,
                    government,
                    None,
                );
                (luxury >= happy_cost).then_some(city.specialists[index])
            })
            .sum()
    }

    /// The units keeping order in a city, each with the citizens it calms:
    /// the strongest first, up to the government's limit. None do while a
    /// citizen resists (`0x4c46b5`).
    fn military_police(&self, city: &City, government: Government) -> Vec<(UnitId, i32)> {
        let limit = self.city_rule_effect(
            city,
            EffectKind::MartialLawMax,
            None,
            None,
            None,
            false,
            government,
            None,
        );
        if limit <= 0 || city.resisting() > 0 {
            return Vec::new();
        }
        let mut police: Vec<_> = self
            .tile_units_ordered(city.x, city.y)
            .filter(|unit| unit.owner == city.owner && unit.kind.keeps_order())
            .map(|unit| {
                let value = self.city_rule_effect_for_unit(
                    city,
                    unit,
                    EffectKind::MartialLawByUnit,
                    government,
                );
                (unit.id, value)
            })
            .filter(|(_, value)| *value > 0)
            .collect();
        police.sort_by_key(|(_, value)| std::cmp::Reverse(*value));
        police.truncate(limit as usize);
        police
    }

    /// Total citizens calmed by military police without allocating on common limits.
    fn military_police_total(&self, city: &City, government: Government) -> i32 {
        let limit = self.city_rule_effect(
            city,
            EffectKind::MartialLawMax,
            None,
            None,
            None,
            false,
            government,
            None,
        );
        if limit <= 0 || city.resisting() > 0 {
            return 0;
        }
        let limit = limit as usize;
        if limit <= 8 {
            let mut top = [0_i32; 8];
            let mut count = 0_usize;
            for unit in self
                .tile_units_ordered(city.x, city.y)
                .filter(|unit| unit.owner == city.owner && unit.kind.keeps_order())
            {
                let value = self.city_rule_effect_for_unit(
                    city,
                    unit,
                    EffectKind::MartialLawByUnit,
                    government,
                );
                if value <= 0 {
                    continue;
                }
                if count < limit {
                    top[count] = value;
                    count += 1;
                    let mut i = count - 1;
                    while i > 0 && top[i] > top[i - 1] {
                        top.swap(i, i - 1);
                        i -= 1;
                    }
                } else if value > top[limit - 1] {
                    top[limit - 1] = value;
                    let mut i = limit - 1;
                    while i > 0 && top[i] > top[i - 1] {
                        top.swap(i, i - 1);
                        i -= 1;
                    }
                }
            }
            return top[..count].iter().sum();
        }
        self.military_police(city, government)
            .iter()
            .map(|(_, value)| value)
            .sum()
    }

    /// The units to mark as military police on the city screen.
    pub(in crate::sim) fn city_police(&self, city_id: CityId) -> Vec<UnitId> {
        let Some(city) = self.cities.iter().find(|city| city.id == city_id) else {
            return Vec::new();
        };
        self.military_police(city, self.players[city.owner].government)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    /// Read-only counterfactual through the complete mood calculation: the
    /// unhappy citizens, and whether they riot.
    pub(in crate::sim) fn city_mood_with_religious_content(
        &self,
        city: &City,
        luxury: i32,
        content: i32,
    ) -> (i32, bool) {
        let (happy, unhappy) = self
            .city_mood_profile_with_content(
                city,
                true,
                content,
                self.players[city.owner].government,
            )
            .feelings(city.total_specialists(), luxury);
        (unhappy, happy < unhappy)
    }

    pub(super) fn city_mood_profile(&self, city: &City) -> CityMoodProfile {
        self.city_mood_profile_with_content(
            city,
            true,
            self.religion.religion_content(city),
            self.players[city.owner].government,
        )
    }

    pub(in crate::sim) fn city_disorder_under(
        &self,
        city: &City,
        luxury: i32,
        government: Government,
    ) -> bool {
        self.city_mood_profile_with_content(
            city,
            true,
            self.religion.religion_content(city),
            government,
        )
        .mood(city.total_specialists(), luxury)
        .0
    }

    fn city_mood_profile_with_content(
        &self,
        city: &City,
        martial_enabled: bool,
        religious_content: i32,
        government: Government,
    ) -> CityMoodProfile {
        let effect = |kind: EffectKind| {
            self.city_rule_effect(city, kind, None, None, None, false, government, None)
        };
        let settings = ruleset::CityEconomySettings::campaign();
        let profiler = self.trace.profiler();
        let _effect_profile = profiler.scope("city_mood.effect_stage");
        let base_content = self.city_base_content(city, government);
        let luxury_faces = self.city_luxury_faces(city);
        let content_faces = (effect(EffectKind::MakeContent) + religious_content).max(0);
        drop(_effect_profile);

        let _martial_profile = profiler.scope("city_mood.martial_law");
        let martial_total = if martial_enabled {
            self.military_police_total(city, government).min(city.size)
        } else {
            0
        };
        drop(_martial_profile);

        let _war_profile = profiler.scope("city_mood.war");
        let happy_faces = luxury_faces + self.city_war_happiness(city)
            - self.city_war_weariness_under(city, government)
            - self.city_enemy_citizens(city);
        drop(_war_profile);

        CityMoodProfile {
            size: city.size,
            resisting: city.resisting(),
            base_content,
            happy_cost: settings.happy_cost.max(1),
            celebrate_size_limit: settings.celebrate_size_limit,
            content_faces: content_faces + martial_total,
            happy_faces,
            anger: self.temporarily_unhappy(city),
        }
    }

    /// Citizens lifted by the different luxuries on the city's trade network.
    fn city_luxury_faces(&self, city: &City) -> i32 {
        let luxuries = self
            .connected_resources(city)
            .iter()
            .filter(|resource| resource.is_luxury())
            .count();
        luxury_faces(luxuries as i32, city.has_building(Building::MARKETPLACE))
    }

    pub(super) fn city_base_content(&self, city: &City, _government: Government) -> i32 {
        if self.is_computer_controlled(city.owner) {
            2
        } else {
            (2 + self.game_rules.difficulty.handicaps().human_content).max(0)
        }
    }
}

/// A Marketplace raises the worth of every second further luxury by one, giving
/// 1, 2, 4, 6, 9, 12, 16 and 20 citizens for one through eight.
pub(in crate::sim) fn luxury_faces(luxuries: i32, marketplace: bool) -> i32 {
    if marketplace {
        (1..=luxuries).map(|nth| (nth + 1) / 2).sum()
    } else {
        luxuries
    }
}

#[cfg(test)]
mod luxury_tests;

#[cfg(test)]
mod order_tests;

#[cfg(test)]
mod celebration_tests {
    use super::*;
    use crate::sim::{Command, HUMAN, VisualEvent};
    use crate::world::{Terrain, TerrainBase};

    fn city_of(size: i32) -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.create_city(HUMAN, 20, 24);
        game.cities[0].size = size;
        game
    }

    fn celebrates(game: &Simulation) -> bool {
        game.city_mood(&game.cities[0], 100).1
    }

    #[test]
    fn a_happy_city_celebrates_from_size_six() {
        assert!(!celebrates(&city_of(5)));
        assert!(celebrates(&city_of(6)));
    }

    #[test]
    fn a_tie_is_not_a_celebration() {
        let profile = CityMoodProfile {
            size: 6,
            resisting: 0,
            base_content: 6,
            happy_cost: 1,
            celebrate_size_limit: 6,
            content_faces: 0,
            happy_faces: 0,
            anger: 0,
        };
        assert_eq!(profile.mood(0, 3), (false, false));
        assert_eq!(profile.mood(0, 4), (false, true));
    }

    #[test]
    fn a_resisting_city_does_not_celebrate() {
        let mut game = city_of(8);
        game.cities[0].foreign_citizens = vec![(1, 2)];
        game.cities[0].resisters = vec![(1, 1)];
        assert!(!celebrates(&game));
    }

    #[test]
    fn a_starving_city_does_not_celebrate() {
        let game = city_of(6);
        let forecast = |food| {
            game.city_forecast_from_outputs_at_rates(&game.cities[0], (food, 0, 200), [0, 0, 100])
        };
        assert!(forecast(100).happy);
        assert!(!forecast(0).happy);
    }

    #[test]
    fn the_celebration_is_announced_once_when_it_starts() {
        let mut game = city_of(6);
        game.enable_visual_events();
        let notices = |game: &Simulation| {
            game.notifications
                .iter()
                .filter(|notice| notice.text.contains("celebrates We Love"))
                .count()
        };
        game.record_celebration(0, true);
        game.record_celebration(0, true);
        assert_eq!(notices(&game), 1);
        assert_eq!(game.take_visual_events().len(), 1);
        game.record_celebration(0, false);
        game.record_celebration(0, true);
        assert_eq!(notices(&game), 2);
    }
    #[test]
    fn the_celebration_is_shown_over_its_own_city() {
        let mut game = city_of(6);
        game.create_city(HUMAN, 30, 24);
        game.enable_visual_events();
        game.record_celebration(1, true);
        let name = game.cities[1].name.clone();
        assert!(matches!(
            game.take_visual_events().front(),
            Some(VisualEvent::Celebration { x: 30, y: 24, city, ended: false }) if *city == name
        ));
        let view = |game: &Simulation| game.rendered_city_override_view(&game.cities[1]);
        assert!(view(&game).celebrating);

        game.record_celebration(1, false);
        assert!(!view(&game).celebrating);
        assert!(matches!(
            game.take_visual_events().front(),
            Some(VisualEvent::Celebration { ended: true, .. })
        ));
        game.record_celebration(1, false);
        assert!(game.take_visual_events().is_empty());
    }
    #[test]
    fn a_rival_celebrates_without_telling_us() {
        let mut game = city_of(6);
        game.create_city(1, 30, 24);
        game.cities[1].size = 6;
        game.enable_visual_events();
        let before = game.notifications.len();
        game.record_celebration(1, true);
        assert!(
            !game
                .rendered_city_override_view(&game.cities[1])
                .celebrating
        );
        game.record_celebration(1, false);
        assert!(game.take_visual_events().is_empty());
        assert_eq!(game.notifications.len(), before);
    }

    /// Whole turns, so that the end of turn has to do the reporting.
    #[test]
    fn real_turns_start_and_end_a_celebration() {
        let mut game = city_of(6);
        // A rival far away keeps the game from being won.
        game.create_city(1, 50, 40);
        game.players[HUMAN].government = Government::REPUBLIC;
        let city = &mut game.cities[0];
        city.buildings
            .extend([Building::TEMPLE, Building::CATHEDRAL, Building::COLOSSEUM]);
        let (x, y) = (city.x, city.y);
        for dy in -3..=3 {
            for dx in -3..=3 {
                if let Some((x, y)) = game.map_wrap.offset(x, y, dx, dy) {
                    let tile = game.tile_mut(x, y);
                    tile.terrain = Terrain::Grassland;
                    tile.base_terrain = TerrainBase::Grassland;
                    tile.irrigation = true;
                    tile.road = true;
                }
            }
        }
        game.cities[0].food = 15;
        game.players[HUMAN].rates = [40, 0, 60];
        game.reconcile_city_workers();
        game.enable_visual_events();
        let reports = |game: &mut Simulation| -> Vec<bool> {
            game.take_visual_events()
                .into_iter()
                .filter_map(|event| match event {
                    VisualEvent::Celebration { ended, .. } => Some(ended),
                    _ => None,
                })
                .collect()
        };
        let mut seen = Vec::new();
        for _ in 0..4 {
            assert!(game.apply(Command::EndTurn));
            seen.extend(reports(&mut game));
        }
        assert_eq!(seen, [false], "one start over several happy turns");

        game.cities[0].size = 5;
        assert!(game.apply(Command::EndTurn));
        assert_eq!(reports(&mut game), [true]);
    }

    #[test]
    fn conquests_difficulty_content_luxury_cost_and_wltkd_rules() {
        use crate::rules::game_rules::Difficulty;
        let expected = [
            (Difficulty::Chieftain, 4),
            (Difficulty::Warlord, 3),
            (Difficulty::Regent, 2),
            (Difficulty::Monarch, 2),
            (Difficulty::Emperor, 1),
            (Difficulty::Demigod, 1),
            (Difficulty::Deity, 1),
            (Difficulty::Sid, 1),
        ];
        for (diff, content) in expected {
            let mut game = city_of(6);
            game.game_rules.difficulty = diff;
            assert_eq!(
                game.city_base_content(&game.cities[0], Government::DESPOTISM),
                content
            );
        }

        // happy_cost = 1: 1 luxury commerce makes 1 content citizen happy.
        let game = city_of(2);
        assert_eq!(game.city_feelings(&game.cities[0], 1), (1, 0, 0));

        // WLTKD requires happy > content among working citizens (specialists excluded).
        let mut wltkd = city_of(7);
        wltkd.cities[0].buildings.push(Building::COLOSSEUM);
        wltkd.cities[0].specialists = [0, 0, 1];
        wltkd.cities[0].buildings.push(Building::TEMPLE);
        // Size 7 with 1 specialist = 6 working citizens: 2 content, 4 unhappy.
        // Temple (+1 content) + Colosseum (+2 content) leave 5 content and 1 unhappy.
        // 5 luxury make the 5 content happy; the sixth makes the last one content (WLTKD).
        assert!(wltkd.city_mood(&wltkd.cities[0], 6).1);
        assert!(!wltkd.city_mood(&wltkd.cities[0], 5).1);
    }
}
