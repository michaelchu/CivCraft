//! Opt-in visual QA through the actual renderer, using isolated fixture games.
use super::diplomacy_screen::{DiplomacyPage, Said};
use super::{
    Assets, ClientSimulation, Command, EspionageMission, EspionageRisk, ForeignTab, Game, HUMAN,
    Image, MenuPage, Overlay, Pact, Production, Rect, StandingsPage, TILE_H, TargetingMode,
    TreatyOffer, UiAction, UnitKind, Vec2, ZOOMED_OUT, get_time, map_view, offset_native_by_map,
    screen_height, screen_width, set_review_pointer, vec2,
};
#[cfg(test)]
use crate::sim::Simulation;

type WorkerAssignmentSnapshot = (u32, i32, i32, Vec<(i32, i32)>, [i32; 3]);
pub(crate) const UI_REVIEW_SCENES: &[&str] = &[
    "world",
    "city-units",
    "city-buildings",
    "city-tiles",
    "worklist",
    "government",
    "diplomacy",
    "treaty-draft",
    "treaty",
    "research",
    "spaceship",
    "worker-actions",
    "touching-borders",
    "campaign-city",
    "campaign-worked-tiles",
    "campaign-after-turn",
    "rivers-six-directions",
    "rivers-fogged",
    "rivers-generated",
    "city-garrison-idle",
    "city-garrison-selected",
    "unit-status",
    "city-appearance",
    "unit-movement",
    "city-combat",
    "city-combat-explosion",
    "fog-transitions",
    "terrain-blending",
    "map-layers",
    "remembered-map",
    "goto-preview",
    "north-pole",
    "south-pole",
    "wrap-seam",
    "terrain-seams-small",
    "terrain-seams-default",
    "terrain-seams-large",
    "ice-transitions",
    "first-contact",
    "leader-diplomacy",
    "campaign-intro",
    "diplomacy-negotiation",
    "resource-shadows",
    "civ3-city-sprites",
    "civ3-water-depths",
    "religion",
    "borders-fog-cities",
    "ai-city-garrisons",
    "combat-animation-frames",
    "leader-form-army",
    "army-loaded",
    "army-attack-swordsman",
    "army-attack-horseman",
    "army-attack-spearman",
    "army-defend-swordsman",
    "army-defend-spearman",
    "army-defend-horseman",
    "air-bombard",
    "air-sam-intercept",
    "nuke-detonation",
    "nuke-sdi-intercept",
    "nuke-fallout",
    "trade-advisor",
    "trade-advisor-long",
    "advisor-domestic",
    "advisor-military",
    "advisor-foreign",
    "advisor-culture",
    "foreign-trades",
    "foreign-details",
    "main-menu",
    "preferences",
    "espionage",
    "histograph",
    "histograph-power",
    "victory-status",
    "un-offer",
    "un-ballot",
    "un-results",
    "demographics",
    "ranking",
    "ranking-low",
    "save-game",
    "load-game",
    "saved-game",
    "improvements",
    "defeat",
    "victory-domination",
    "victory-culture",
    "victory-space",
    "sprite-gaps",
    "capture-city",
    "ruins",
    "special-units",
    "outbreak",
    "city-governor",
    "city-governor-production",
    "celebration",
    "era-splash",
];
/// Cloning preserves the complete RNG and campaign state. Fixtures are built
/// once and kept immutable; every scenario receives an independent clone.
pub(crate) struct UiReviewSources {
    initial: ClientSimulation,
    fixture: ClientSimulation,
    ids: (u32, u32),
}
impl UiReviewSources {
    pub(crate) fn new(initial: &ClientSimulation) -> Self {
        let mut fixture = initial.fork_for_review();
        let ids = fixture.review_fixture().fixture();
        Self {
            initial: initial.fork_for_review(),
            fixture,
            ids,
        }
    }
}

impl Game {
    pub(crate) fn border_cache_stats(&self, assets: &Assets) -> (u64, u64, usize) {
        assets.art_tileset.territory_cache_stats()
    }

    pub(crate) fn ui_review_polar_edge_has_no_black_gaps(
        &self,
        image: &Image,
        north: bool,
    ) -> bool {
        let viewport = Self::viewport_rect();
        let scale_x = image.width as f32 / screen_width().max(1.0);
        let scale_y = image.height as f32 / screen_height().max(1.0);
        let (left, right) = if north { (0.55, 0.90) } else { (0.35, 0.70) };
        let band_height = (TILE_H * self.map_camera.zoom * 2.0).min(viewport.h);
        let (top, bottom) = if north {
            (
                viewport.y,
                (viewport.y + band_height).min(viewport.bottom()),
            )
        } else {
            (
                (viewport.bottom() - band_height).max(viewport.y),
                viewport.bottom(),
            )
        };
        let x_start = (left * screen_width() * scale_x).floor().max(0.0) as usize;
        let x_end = (right * screen_width() * scale_x)
            .ceil()
            .min(f32::from(image.width)) as usize;
        let y_start = (top * scale_y).floor().max(0.0) as usize;
        let y_end = (bottom * scale_y).ceil().min(f32::from(image.height)) as usize;
        let channels = image.bytes.len() / (usize::from(image.width) * usize::from(image.height));
        if channels < 3 || x_start >= x_end || y_start >= y_end {
            return false;
        }

        let mut dark_pixels = 0usize;
        let mut total_pixels = 0usize;
        for y in y_start..y_end {
            for x in x_start..x_end {
                let framebuffer_y = usize::from(image.height) - 1 - y;
                let offset = (framebuffer_y * usize::from(image.width) + x) * channels;
                let pixel = &image.bytes[offset..offset + 3];
                dark_pixels += usize::from(pixel.iter().all(|channel| *channel < 12));
                total_pixels += 1;
            }
        }
        dark_pixels * 1000 < total_pixels
    }

    fn ui_review_map_zoom() -> f32 {
        if Self::viewport_rect().w < 760.0 {
            0.625
        } else {
            1.0
        }
    }

    pub(crate) fn prepare_ui_review(&mut self, scene: usize, sources: &UiReviewSources) {
        let baseline = if matches!(scene, 0 | 13..=15 | 18 | 31 | 32 | 40) {
            &sources.initial
        } else {
            &sources.fixture
        };
        *self = Game::from_client_simulation(baseline.fork_for_review());
        set_review_pointer(Some(vec2(-1.0, -1.0)));
        self.preferences.autosave = false;
        if scene == 0 {
            self.sim.review_fixture().reveal_all_tiles();
            self.map_camera.zoom = ZOOMED_OUT;
            self.focus_camera_on(
                self.sim.map_wrap().width() / 2,
                self.sim.map_wrap().height() / 2,
            );
            return;
        }
        if scene == 40 {
            self.overlay = Overlay::Intro;
            return;
        }
        if scene == 43 {
            self.sim.review_fixture().city_sprites();
            self.map_camera.zoom = 0.78;
            self.focus_camera_on(20, 24);
            return;
        }
        if matches!(scene, 0 | 13..=15) {
            return;
        }
        let (city, _rival) = sources.ids;
        self.set_unit_selection(Vec::new(), None);
        match scene {
            49 | 50 => {
                let id = if scene == 50 {
                    self.sim.review_fixture().loaded_army()
                } else {
                    self.sim.review_fixture().leader_army()
                };
                self.select_unit_group(vec![id], Some(id));
                self.focus_camera_on(10, 24);
                self.map_camera.zoom = 1.25;
                return;
            }
            47 => {
                self.sim.review_fixture().ai_city_garrisons();
                self.map_camera.zoom = 0.65;
                self.focus_camera_on(21, 25);
                return;
            }
            46 => {
                self.sim.review_fixture().borders_fog_cities();
                self.map_camera.zoom = 0.65;
                self.focus_camera_on(22, 24);
                return;
            }
            1..=4 => {
                self.selection.city = Some(city);
                self.city_panel.worklist_page = (scene == 4).then_some(0);
            }
            45 => {
                self.sim.review_fixture().religion(city);
                self.overlay = Overlay::Religion;
                self.religion.choice = 0;
            }
            5 => self.overlay = Overlay::Government,
            6 => self.overlay = Overlay::Diplomacy,
            38 => {
                self.sim.review_fixture().first_contact();
            }
            39 => {
                self.sim.review_fixture().first_contact();
            }
            41 => {
                self.sim.review_fixture().compensation_negotiation(1);
                self.overlay = Overlay::Diplomacy;
                let pact = self
                    .sim
                    .diplomacy_meeting_view(1, None)
                    .and_then(|view| view.next_pact);
                let offer = TreatyOffer {
                    pact,
                    ..Default::default()
                };
                self.diplomacy.page = DiplomacyPage::Table;
                self.set_table(1, offer);
            }
            42 => {
                self.sim.review_fixture().resource_shadows();
                self.map_camera.zoom = 1.15;
            }
            7 => {
                self.overlay = Overlay::Diplomacy;
                self.diplomacy.page = DiplomacyPage::Table;
                self.set_table(1, TreatyOffer::default());
                self.diplomacy.open = [Some(5), Some(3)];
            }
            8 => {
                self.overlay = Overlay::Diplomacy;
                let offer = self.sim.review_fixture().offer();
                self.diplomacy.page = DiplomacyPage::Table;
                self.set_table(1, offer);
            }
            62 => {
                self.sim.review_fixture().trade(false);
                self.overlay = Overlay::Trade;
            }
            63 => {
                self.sim.review_fixture().trade(true);
                self.overlay = Overlay::Trade;
                self.lists.trade_scroll = [2, 0, 0];
            }
            64 => self.perform_action(UiAction::ToggleCityList),
            65 => self.perform_action(UiAction::ToggleUnitList),
            66 => self.perform_action(UiAction::ToggleForeignList),
            67 => self.perform_action(UiAction::ToggleCultureList),
            70 => self.perform_action(UiAction::ToggleMenu),
            71 => self.perform_action(UiAction::MenuPage(MenuPage::Preferences)),
            68 | 69 => {
                self.sim.review_fixture().trade(false);
                self.perform_action(UiAction::ToggleForeignList);
                self.perform_action(UiAction::ForeignTab(if scene == 68 {
                    ForeignTab::Trades
                } else {
                    ForeignTab::Details
                }));
                self.perform_action(UiAction::PickForeignLeader(1));
                self.sim.review_fixture().embassy(1);
            }
            73..=75 => {
                self.sim.review_fixture().history();
                self.perform_action(UiAction::ToggleStandings);
                self.perform_action(UiAction::ShowStandings(match scene {
                    73 => StandingsPage::Score,
                    74 => StandingsPage::Power,
                    _ => StandingsPage::Victory,
                }));
            }
            79 => {
                self.sim.review_fixture().great_cities();
                self.perform_action(UiAction::ToggleDemographics);
            }
            86..=89 => {
                use crate::sim::VictoryKind;
                let kind = match scene {
                    86 | 87 => VictoryKind::Domination,
                    88 => VictoryKind::Culture,
                    _ => VictoryKind::Space,
                };
                self.sim.review_fixture().verdict(kind, scene != 86);
                self.overlay = Overlay::Verdict;
            }
            80 | 81 => {
                self.sim.review_fixture().finished(scene == 80);
                self.overlay = Overlay::Ranking;
                self.ceremonies.ranking_opened = get_time() - 100.0;
            }
            82 => {
                self.open_save_dialog();
            }
            83 | 84 => {
                // A made-up folder, so the player's own saves stay out of it.
                let dir = std::env::temp_dir().join("civcraft-ui-review-saves");
                let _ = std::fs::remove_dir_all(&dir);
                let _ = std::fs::create_dir_all(&dir);
                for year in 0..13 {
                    let name = format!("Caesar of the Romans, {} BC.save", 4000 - year * 50);
                    let _ = self.sim.save_campaign(&dir.join(name));
                }
                let mut dialog = super::saves::SaveDialog::loading(&dir);
                if scene == 84 {
                    dialog.accept();
                }
                self.save_dialog = Some(dialog);
                self.overlay = Overlay::Saves;
            }
            76..=78 => {
                self.sim.review_fixture().election(scene - 76);
                self.overlay = Overlay::Election;
            }
            72 => {
                self.sim.review_fixture().trade(false);
                self.sim.review_fixture().embassy(1);
                self.perform_action(UiAction::ToggleEspionage);
            }
            9 => {
                self.overlay = Overlay::Research;
                self.center_research();
            }
            10 => {
                self.sim.review_fixture().spaceship();
                self.overlay = Overlay::Spaceship;
            }
            11 => {
                self.selection.unit = self
                    .sim
                    .review_state()
                    .units()
                    .iter()
                    .find(|u| u.owner == HUMAN && u.kind == UnitKind::Worker)
                    .map(|u| u.id);
            }
            12 => {
                self.sim.review_fixture().touching_borders();
                self.map_camera.zoom = 1.0;
            }
            16 | 17 => {
                self.sim.review_fixture().rivers(scene == 17);
                self.map_camera.zoom = Self::ui_review_map_zoom();
            }
            27 | 28 => {
                self.sim.review_fixture().terrain_layers(scene == 28);
                if scene == 27 {
                    self.sim.review_fixture().terrain_biomes();
                }
                self.map_camera.zoom = Self::ui_review_map_zoom();
            }
            37 => {
                self.sim.review_fixture().ice_transitions();
                self.map_camera.zoom = 1.0;
                self.focus_camera_on(20, 24);
                return;
            }
            98 => {
                self.sim.review_fixture().modern_era();
                self.ceremonies.seen_era = crate::rules::TechEra::Industrial;
                return;
            }
            97 => {
                self.sim.review_fixture().celebrations();
                self.map_camera.zoom = 1.35;
                return;
            }
            93 => {
                self.sim.review_fixture().special_units();
                self.map_camera.zoom = 2.0;
                self.focus_camera_on(20, 24);
                return;
            }
            95 => {
                self.selection.city = Some(sources.ids.0);
                self.perform_action(UiAction::CityGovernorPage);
                self.perform_action(UiAction::GovernorList(Some((0, false))));
                return;
            }
            96 => {
                self.selection.city = Some(sources.ids.0);
                self.perform_action(UiAction::CityGovernorPage);
                self.perform_action(UiAction::GovernorTab(true));
                self.perform_action(UiAction::GovernorList(Some((9, true))));
                return;
            }
            94 => {
                self.sim.review_fixture().outbreak();
                self.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                self.overlay = Overlay::Outbreak;
                self.ceremonies.outbreak_choice = 1;
                return;
            }
            91 | 92 => {
                self.sim.review_fixture().captured_city();
                self.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                if scene == 91 {
                    self.overlay = Overlay::Capture;
                }
                return;
            }
            90 => {
                self.sim.review_fixture().sprite_gaps();
                self.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                return;
            }
            85 => {
                self.sim.review_fixture().improvements();
                self.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                return;
            }
            44 => {
                self.sim.review_fixture().water_depth_scene();
                self.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                return;
            }
            34..=36 => {
                self.sim.review_fixture().terrain_seams();
                self.map_camera.zoom = [0.625, 0.82, 1.35][scene - 34];
                self.focus_camera_on(20, 24);
                self.map_camera.position += vec2(0.137, 0.213);
                return;
            }
            31 | 32 => {
                self.sim.review_fixture().reveal_all_tiles();
                self.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(
                    self.sim.map_wrap().width() / 2,
                    if scene == 31 {
                        0
                    } else {
                        self.sim.map_wrap().height() - 1
                    },
                );
                return;
            }
            33 => {
                self.selection.unit = Some(self.sim.review_fixture().wrap_seam());
                self.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(12, 0);
                return;
            }
            29 => {
                let (_, focus) = self.sim.review_fixture().observed_map();
                self.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(focus.0, focus.1);
                return;
            }
            30 => {
                let (id, target) = self.sim.review_fixture().route_setup();
                self.selection.unit = Some(id);
                self.targeting = TargetingMode::Goto;
                self.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(20, 24);
                let point = self.world_screen_position(target.0, target.1);
                set_review_pointer(Some(point));
                return;
            }
            26 => {
                let unit = self.sim.review_fixture().fog();
                self.selection.unit = Some(unit);
                self.map_camera.zoom = if Self::viewport_rect().w < 760.0 {
                    0.55
                } else {
                    0.7
                };
            }
            51..=56 => {
                let (unit, _, _) = self.sim.review_fixture().army_combat_setup(scene <= 53);
                self.select_unit_group(vec![unit], Some(unit));
                self.playback.review_progress = Some(0.0);
                self.map_camera.zoom = 1.35;
            }
            57 | 58 => {
                let (unit, target) = self.sim.review_fixture().air_combat_setup(scene == 58);
                self.select_unit_group(vec![unit], Some(unit));
                self.playback.review_progress = Some(0.0);
                self.map_camera.zoom = 1.25;
                self.focus_camera_on((20 + target.0) / 2, target.1);
                return;
            }
            59..=61 => {
                let (unit, target) = self.sim.review_fixture().nuclear_setup(scene == 60);
                self.select_unit_group(vec![unit], Some(unit));
                self.playback.review_progress = Some(0.0);
                self.map_camera.zoom = 1.15;
                self.focus_camera_on(target.0, target.1);
                return;
            }
            23..=25 | 48 => {
                let (unit, _) = self.sim.review_fixture().animation_setup(scene != 23);
                self.selection.unit = Some(unit);
                self.playback.review_progress = Some(if scene == 25 {
                    0.999
                } else if scene == 48 {
                    0.0
                } else {
                    0.5
                });
                self.map_camera.zoom = 1.35;
            }
            22 => {
                self.sim.review_fixture().city_appearance();
                self.map_camera.zoom = Self::ui_review_map_zoom();
            }
            21 => {
                self.sim.review_fixture().unit_status();
                self.map_camera.zoom = Self::ui_review_map_zoom();
            }
            19 | 20 => {
                self.map_camera.zoom = 1.5;
                if scene == 20 {
                    self.selection.unit = self
                        .sim
                        .review_state()
                        .units()
                        .iter()
                        .find(|u| u.owner == HUMAN && u.kind == UnitKind::Worker)
                        .map(|u| u.id);
                }
            }
            18 => {
                let (x, y) = self
                    .sim
                    .review_fixture()
                    .generated_river_focus()
                    .expect("generated river example");
                self.focus_camera_on(x, y);
                self.map_camera.zoom = 1.15;
                return;
            }
            _ => {}
        }
        self.sim.review_fixture().record_knowledge();
        self.focus_camera_on(20, 24);
    }
}

mod steps;

#[derive(Default)]
pub(crate) struct UiReviewSequence {
    pub(crate) checks: Vec<(&'static str, bool)>,
    worker: Option<WorkerAssignmentSnapshot>,
    pub(crate) pending_turn: Option<i32>,
}
impl UiReviewSequence {
    fn check(&mut self, label: &'static str, passed: bool) -> Result<(), &'static str> {
        self.checks.push((label, passed));
        if passed { Ok(()) } else { Err(label) }
    }
    fn click(
        &mut self,
        game: &mut Game,
        buttons: &[(Rect, UiAction)],
        label: &'static str,
        wanted: impl Fn(UiAction) -> bool,
    ) -> Result<(), &'static str> {
        let rect = buttons
            .iter()
            .find(|(_, action)| wanted((*action).clone()))
            .map(|(rect, _)| *rect);
        self.check(label, rect.is_some())?;
        let rect = rect.unwrap();
        let point = vec2(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        let actual = Game::ui_action_at(point, buttons).filter(|action| wanted(action.clone()));
        self.check("click_reaches_requested_control", actual.is_some())?;
        game.perform_action(actual.unwrap());
        Ok(())
    }
}
impl Game {
    /// Drives controls through the same hit testing and dispatch as real clicks.
    /// Staged scenes exercise pagination; campaign scenes use no state overrides.
    pub(crate) fn step_ui_review(
        &mut self,
        scene: usize,
        phase: u32,
        buttons: &[(Rect, UiAction)],
        assets: &Assets,
        sequence: &mut UiReviewSequence,
    ) -> Result<bool, &'static str> {
        let step = steps::Step {
            scene,
            phase,
            buttons,
            assets,
        };
        match steps::handler(scene) {
            Some(handler) => handler(self, step, sequence),
            None => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scripted_hit_testing_uses_the_actual_diamond() {
        let buttons = [
            (
                Rect::new(0.0, 0.0, 96.0, 48.0),
                UiAction::WorkCityTile(1, 2, 3),
            ),
            (Rect::new(0.0, 0.0, 20.0, 20.0), UiAction::CloseCity),
        ];
        assert!(matches!(
            Game::ui_action_at(vec2(48.0, 24.0), &buttons),
            Some(UiAction::WorkCityTile(1, 2, 3))
        ));
        assert!(matches!(
            Game::ui_action_at(vec2(1.0, 1.0), &buttons),
            Some(UiAction::CloseCity)
        ));
        assert!(Game::ui_action_at(vec2(200.0, 200.0), &buttons).is_none());
    }
    #[test]
    fn one_scenario_cannot_mutate_its_baseline_or_another_scenario() {
        let initial = Simulation::new(crate::mapgen::generate(42));
        let sources = UiReviewSources::new(&ClientSimulation::new(initial.clone()));
        let mut a = Game::from_simulation(initial.clone());
        let mut b = Game::from_simulation(initial);
        a.prepare_ui_review(15, &sources);
        b.prepare_ui_review(15, &sources);
        a.perform_action(UiAction::FoundCity);
        assert!(
            a.sim
                .review_simulation()
                .cities()
                .iter()
                .any(|c| c.owner == HUMAN)
        );
        assert!(
            !b.sim
                .review_simulation()
                .cities()
                .iter()
                .any(|c| c.owner == HUMAN)
        );
        assert!(
            !sources
                .initial
                .review_state()
                .cities()
                .iter()
                .any(|c| c.owner == HUMAN)
        );
    }

    #[test]
    fn world_review_reveals_and_fits_the_generated_map() {
        let initial = Simulation::new(crate::mapgen::generate_with_wrap(
            42,
            crate::world::topology::MapWrap::X,
        ));
        let sources = UiReviewSources::new(&ClientSimulation::new(initial.clone()));
        let mut game = Game::from_simulation(initial);
        game.prepare_ui_review(0, &sources);
        assert!((0..game.sim.map_wrap().height()).all(|y| {
            (0..game.sim.map_wrap().width()).all(|x| {
                game.sim.review_simulation().tile(x, y).seen
                    && game.sim.review_simulation().tile(x, y).visible
            })
        }));
        assert_eq!(game.map_camera.zoom, ZOOMED_OUT);
    }
}
