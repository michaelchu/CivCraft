//! City mood uses C2C3 effects and the common Freeciv citizen conversion order.

use super::{Building, City, EffectKind, Government, HUMAN, Simulation, ruleset};
use crate::sim::{VisualEvent, notifications};

#[derive(Clone, Copy)]
struct CitizenFeelingCounts {
    happy: i32,
    content: i32,
    unhappy: i32,
    angry: i32,
}

#[derive(Clone, Copy)]
struct CitizenFeelingStages {
    effect: CitizenFeelingCounts,
    martial: CitizenFeelingCounts,
    final_stage: CitizenFeelingCounts,
}

impl CitizenFeelingCounts {
    fn tuple(self) -> (i32, i32, i32) {
        (self.happy, self.unhappy, self.angry)
    }
}

impl Simulation {
    pub(crate) fn city_in_disorder(&self, city: &City, luxury: i32) -> bool {
        self.city_mood(city, luxury).0
    }

    pub(in crate::sim) fn city_mood(&self, city: &City, luxury: i32) -> (bool, bool) {
        let (happy, unhappy, angry) = self.city_feelings(city, luxury);
        (
            happy < unhappy + 2 * angry,
            city.size >= ruleset::CityEconomySettings::campaign().celebrate_size_limit
                && unhappy == 0
                && angry == 0
                && city.resisting() == 0
                && happy >= (city.size + 1) / 2,
        )
    }

    /// Counts a turn of We Love the King Day, announcing its start and end.
    pub(in crate::sim) fn record_celebration(&mut self, index: usize, celebrating: bool) {
        let id = self.cities[index].id;
        if celebrating {
            let turns = self.city_rapture.entry(id).or_default();
            *turns = turns.wrapping_add(1);
            if *turns == 1 {
                self.announce_celebration(index, false);
            }
        } else if self.city_rapture.remove(&id).is_some() {
            self.announce_celebration(index, true);
        }
    }

    fn announce_celebration(&mut self, index: usize, ended: bool) {
        let city = &self.cities[index];
        if city.owner != HUMAN {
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

    pub(in crate::sim) fn city_feelings(&self, city: &City, luxury: i32) -> (i32, i32, i32) {
        let (happy, unhappy, angry) = self
            .city_feelings_stages(city, luxury, true)
            .final_stage
            .tuple();
        (happy, unhappy + self.temporarily_unhappy(city), angry)
    }

    pub(in crate::sim) fn city_feelings_after_effects(
        &self,
        city: &City,
        luxury: i32,
    ) -> (i32, i32, i32) {
        self.city_feelings_stages(city, luxury, false)
            .final_stage
            .tuple()
    }

    /// Minimum unhappiness recorded from FEELING_EFFECT through FEELING_FINAL.
    /// C2C3 defines no Enemy_Citizen_Unhappy_Pct effect, so its nationality
    /// stage leaves these counts unchanged.
    pub(in crate::sim) fn city_min_unhappy_after_effect_stage(
        &self,
        city: &City,
        luxury: i32,
    ) -> i32 {
        let stages = self.city_feelings_stages(city, luxury, true);
        stages
            .effect
            .unhappy
            .min(stages.martial.unhappy)
            .min(stages.final_stage.unhappy)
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
    /// the strongest first, up to the government's limit.
    fn military_police(&self, city: &City, government: Government) -> Vec<(u32, i32)> {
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
        let mut police: Vec<_> = self
            .units
            .iter()
            .filter(|unit| {
                unit.owner == city.owner
                    && !unit.kind.is_civilian()
                    && (unit.x, unit.y) == (city.x, city.y)
            })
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
        police.truncate(limit.max(0) as usize);
        police
    }

    /// The units to mark as military police on the city screen.
    pub(in crate::sim) fn city_police(&self, city_id: u32) -> Vec<u32> {
        let Some(city) = self.cities.iter().find(|city| city.id == city_id) else {
            return Vec::new();
        };
        self.military_police(city, self.players[city.owner].government)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    fn city_feelings_stages(
        &self,
        city: &City,
        luxury: i32,
        martial_enabled: bool,
    ) -> CitizenFeelingStages {
        self.city_feelings_with_content(city, luxury, martial_enabled, self.religion_content(city))
    }

    /// Read-only counterfactual through the complete native mood pipeline.
    pub(in crate::sim) fn city_mood_with_religious_content(
        &self,
        city: &City,
        luxury: i32,
        content: i32,
    ) -> (i32, bool) {
        let feelings = self
            .city_feelings_with_content(city, luxury, true, content)
            .final_stage;
        let unrest = feelings.unhappy + 2 * feelings.angry + self.temporarily_unhappy(city);
        (unrest, feelings.happy < unrest)
    }

    fn city_feelings_with_content(
        &self,
        city: &City,
        luxury: i32,
        martial_enabled: bool,
        religious_content: i32,
    ) -> CitizenFeelingStages {
        let government = self.players[city.owner].government;
        let effect = |kind: EffectKind| {
            self.city_rule_effect(city, kind, None, None, None, false, government, None)
        };
        let profiler = self.trace.profiler();
        let _profile = profiler.scope("city_mood.effect_stage");
        let effect_stage = self.city_feelings_effect_stage(city, luxury, religious_content);
        drop(_profile);
        let CitizenFeelingCounts {
            mut happy,
            mut content,
            mut unhappy,
            mut angry,
        } = effect_stage;

        // C2C3 martial law applies to non-civilian units physically present
        // in the city. Each unit's effect is evaluated through its own type.
        let _profile = profiler.scope("city_mood.martial_law");
        if martial_enabled {
            let mut martial = self
                .military_police(city, government)
                .iter()
                .map(|(_, value)| value)
                .sum::<i32>()
                .min(city.size);
            while martial > 0 && angry > 0 {
                angry -= 1;
                unhappy += 1;
                martial -= 1;
            }
            while martial > 0 && unhappy > 0 {
                unhappy -= 1;
                content += 1;
                martial -= 1;
            }
        }
        drop(_profile);

        // city.c:citizen_happy_units applies unit unrest after martial law.
        // The conversion also runs when martial law is disabled by government.
        let _profile = profiler.scope("city_mood.unit_upkeep");
        let mut unit_unhappiness = self.city_unit_happiness(city);
        while unit_unhappiness > 0 && content > 0 {
            content -= 1;
            unhappy += 1;
            unit_unhappiness -= 1;
        }
        while unit_unhappiness > 1 && happy > 0 {
            happy -= 1;
            unhappy += 1;
            unit_unhappiness -= 2;
        }
        while unit_unhappiness > 0 && happy > 0 {
            happy -= 1;
            content += 1;
            unit_unhappiness -= 1;
        }
        drop(_profile);
        let martial_stage = CitizenFeelingCounts {
            happy,
            content,
            unhappy,
            angry,
        };
        // Make_Happy precedes No_Unhappy and Force_Content in the final mood
        // stage; these effects are data-driven and also cover wonders.
        let _profile = profiler.scope("city_mood.final_effects");
        let mut happy_faces = effect(EffectKind::MakeHappy).max(0);
        while happy_faces > 0 && content > 0 {
            content -= 1;
            happy += 1;
            happy_faces -= 1;
        }
        while happy_faces > 1 && unhappy > 0 {
            unhappy -= 1;
            happy += 1;
            happy_faces -= 2;
        }
        if effect(EffectKind::NoUnhappy) > 0 {
            unhappy = 0;
            angry = 0;
        } else {
            let mut force_faces = happy_faces + effect(EffectKind::ForceContent).max(0);
            while force_faces > 0 && angry > 0 {
                angry -= 1;
                unhappy += 1;
                force_faces -= 1;
            }
            while force_faces > 0 && unhappy > 0 {
                unhappy -= 1;
                force_faces -= 1;
            }
        }
        // War weariness is a Civ III mood penalty that luxury and content
        // effects do not offset; only No_Unhappy (Shakespeare's Theater) does.
        if effect(EffectKind::NoUnhappy) <= 0 {
            let mut weary = self.city_war_weariness(city);
            while weary > 0 && content > 0 {
                content -= 1;
                unhappy += 1;
                weary -= 1;
            }
            while weary > 1 && happy > 0 {
                happy -= 1;
                unhappy += 1;
                weary -= 2;
            }
            while weary > 0 && happy > 0 {
                happy -= 1;
                content += 1;
                weary -= 1;
            }
        }
        drop(_profile);

        CitizenFeelingStages {
            effect: effect_stage,
            martial: martial_stage,
            final_stage: CitizenFeelingCounts {
                happy,
                content,
                unhappy,
                angry,
            },
        }
    }

    fn city_feelings_effect_stage(
        &self,
        city: &City,
        luxury: i32,
        religious_content: i32,
    ) -> CitizenFeelingCounts {
        let government = self.players[city.owner].government;
        let effect = |kind: EffectKind| {
            self.city_rule_effect(city, kind, None, None, None, false, government, None)
        };
        let base = self.city_base_content(city, government);
        // Resisters, like specialists, take no mood of their own.
        let specialists =
            (city.specialists.iter().sum::<i32>() + city.resisting()).clamp(0, city.size);
        let mut content = (base.min(city.size).max(0) - specialists).max(0);
        let mut angry = (-base).clamp(0, city.size - specialists);
        let mut unhappy = (city.size - specialists - content - angry).max(0);
        let mut happy = 0;

        // city.c:citizen_luxury_happy converts angry, content, unhappy->happy,
        // then one remaining luxury can make an unhappy citizen content.
        let happy_cost = ruleset::CityEconomySettings::campaign().happy_cost.max(1);
        // Civ III: connected luxuries work like free luxury spending.
        let mut remaining_luxury = luxury.max(0) + self.city_luxury_faces(city) * happy_cost;
        while remaining_luxury >= happy_cost && angry > 0 {
            angry -= 1;
            unhappy += 1;
            remaining_luxury -= happy_cost;
        }
        while remaining_luxury >= happy_cost && content > 0 {
            content -= 1;
            happy += 1;
            remaining_luxury -= happy_cost;
        }
        while remaining_luxury >= 2 * happy_cost && unhappy > 0 {
            unhappy -= 1;
            happy += 1;
            remaining_luxury -= 2 * happy_cost;
        }
        if remaining_luxury >= happy_cost && unhappy > 0 {
            unhappy -= 1;
            content += 1;
        }

        // Make_Content effects first calm angry citizens, then contentify
        // unhappy citizens, matching city.c:citizen_content_buildings.
        let mut content_faces = (effect(EffectKind::MakeContent) + religious_content).max(0);
        while content_faces > 0 && angry > 0 {
            angry -= 1;
            unhappy += 1;
            content_faces -= 1;
        }
        while content_faces > 0 && unhappy > 0 {
            unhappy -= 1;
            content += 1;
            content_faces -= 1;
        }

        CitizenFeelingCounts {
            happy,
            content,
            unhappy,
            angry,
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

    pub(super) fn city_base_content(&self, city: &City, government: Government) -> i32 {
        let difficulty = if self.players[city.owner].ai {
            0
        } else {
            self.game_rules.difficulty.handicaps().human_content
        };
        difficulty + self.government_base_content(city, government)
    }

    fn government_base_content(&self, city: &City, government: Government) -> i32 {
        let effect = |kind: EffectKind| {
            self.city_rule_effect(city, kind, None, None, None, false, government, None)
        };
        let city_count = self
            .cities
            .iter()
            .filter(|other| other.owner == city.owner)
            .count() as i32;
        let base = effect(EffectKind::CityUnhappySize);
        let empire_base = effect(EffectKind::EmpireSizeBase);
        let empire_step = effect(EffectKind::EmpireSizeStep);
        if empire_base + empire_step <= 0 || city_count <= empire_base {
            return base;
        }
        base - 1
            - if empire_step > 0 {
                (city_count - empire_base - 1) / empire_step
            } else {
                0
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
#[path = "luxury_tests.rs"]
mod luxury_tests;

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
        game.players[HUMAN].rates = [40, 0, 60];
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
}
