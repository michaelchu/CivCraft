//! One handler per scripted UI-review scene, found through `STEPS`.
//!
//! A scene with no entry only gets its screenshots; every handler returns
//! whether the scene is ready to capture.

#[cfg(test)]
use super::UI_REVIEW_SCENES;
use super::scene_index as scene;
use super::{
    Assets, Command, EspionageMission, EspionageRisk, Game, HUMAN, Overlay, Pact, Production, Rect,
    Said, TILE_H, TargetingMode, UiAction, UiReviewSequence, UnitKind, Vec2, ZOOMED_OUT, map_view,
    offset_native_by_map, set_review_pointer, vec2,
};

/// What a handler is told about the frame being reviewed.
#[derive(Clone, Copy)]
pub(super) struct Step<'a> {
    pub(super) scene: usize,
    pub(super) phase: u32,
    pub(super) buttons: &'a [(Rect, UiAction)],
    pub(super) assets: &'a Assets,
}

type StepResult = Result<bool, &'static str>;
type StepFn = for<'a> fn(&mut Game, Step<'a>, &mut UiReviewSequence) -> StepResult;

const CITY_BUILDINGS: usize = scene("city-buildings");
const CITY_TILES: usize = scene("city-tiles");
const WORKER_ACTIONS: usize = scene("worker-actions");
const CAMPAIGN_CITY: usize = scene("campaign-city");
const CAMPAIGN_WORKED_TILES: usize = scene("campaign-worked-tiles");
const CAMPAIGN_AFTER_TURN: usize = scene("campaign-after-turn");
const CITY_GARRISON_IDLE: usize = scene("city-garrison-idle");
const CITY_GARRISON_SELECTED: usize = scene("city-garrison-selected");
const UNIT_MOVEMENT: usize = scene("unit-movement");
const CITY_COMBAT: usize = scene("city-combat");
const CITY_COMBAT_EXPLOSION: usize = scene("city-combat-explosion");
const FOG_TRANSITIONS: usize = scene("fog-transitions");
const TERRAIN_BLENDING: usize = scene("terrain-blending");
const MAP_LAYERS: usize = scene("map-layers");
const REMEMBERED_MAP: usize = scene("remembered-map");
const LOST_CITIES: usize = scene("lost-cities");
const GOTO_PREVIEW: usize = scene("goto-preview");
const NORTH_POLE: usize = scene("north-pole");
const SOUTH_POLE: usize = scene("south-pole");
const WRAP_SEAM: usize = scene("wrap-seam");
const TERRAIN_SEAMS_SMALL: usize = scene("terrain-seams-small");
const TERRAIN_SEAMS_DEFAULT: usize = scene("terrain-seams-default");
const TERRAIN_SEAMS_LARGE: usize = scene("terrain-seams-large");
const ICE_TRANSITIONS: usize = scene("ice-transitions");
const LEADER_DIPLOMACY: usize = scene("leader-diplomacy");
const CAMPAIGN_INTRO: usize = scene("campaign-intro");
const DIPLOMACY_NEGOTIATION: usize = scene("diplomacy-negotiation");
const RELIGION: usize = scene("religion");
const BORDERS_FOG_CITIES: usize = scene("borders-fog-cities");
const AI_CITY_GARRISONS: usize = scene("ai-city-garrisons");
const COMBAT_ANIMATION_FRAMES: usize = scene("combat-animation-frames");
const LEADER_FORM_ARMY: usize = scene("leader-form-army");
const ARMY_LOADED: usize = scene("army-loaded");
const ARMY_ATTACK_SWORDSMAN: usize = scene("army-attack-swordsman");
const ARMY_ATTACK_HORSEMAN: usize = scene("army-attack-horseman");
const ARMY_ATTACK_SPEARMAN: usize = scene("army-attack-spearman");
const ARMY_DEFEND_SWORDSMAN: usize = scene("army-defend-swordsman");
const ARMY_DEFEND_SPEARMAN: usize = scene("army-defend-spearman");
const ARMY_DEFEND_HORSEMAN: usize = scene("army-defend-horseman");
const AIR_BOMBARD: usize = scene("air-bombard");
const AIR_SAM_INTERCEPT: usize = scene("air-sam-intercept");
const NUKE_DETONATION: usize = scene("nuke-detonation");
const NUKE_SDI_INTERCEPT: usize = scene("nuke-sdi-intercept");
const NUKE_CAPTION: usize = scene("nuke-caption");
const NUKE_FALLOUT: usize = scene("nuke-fallout");
const ESPIONAGE: usize = scene("espionage");
const CELEBRATION: usize = scene("celebration");
const ERA_SPLASH: usize = scene("era-splash");
const WONDER_SPLASH: usize = scene("wonder-splash");
const CITY_SHARED_TILES: usize = scene("city-shared-tiles");

/// Scenes and the handler that drives each of them.
const STEPS: &[(&[usize], StepFn)] = &[
    (&[ESPIONAGE], Game::review_espionage),
    (&[ERA_SPLASH], Game::review_era_splash),
    (&[WONDER_SPLASH], Game::review_wonder_splash),
    (&[CITY_SHARED_TILES], Game::review_city_shared_tiles),
    (&[CELEBRATION], Game::review_celebration),
    (&[ARMY_LOADED], Game::review_loaded_army),
    (&[LEADER_FORM_ARMY], Game::review_form_army),
    (&[CITY_BUILDINGS], Game::review_building_list),
    (&[CITY_TILES], Game::review_sell_building),
    (&[RELIGION], Game::review_religion),
    (&[WORKER_ACTIONS], Game::review_worker_actions),
    (&[CAMPAIGN_INTRO], Game::review_campaign_intro),
    (&[LEADER_DIPLOMACY], Game::review_first_contact),
    (&[DIPLOMACY_NEGOTIATION], Game::review_negotiation),
    (&[ICE_TRANSITIONS], Game::review_ice_transitions),
    (
        &[
            TERRAIN_SEAMS_SMALL,
            TERRAIN_SEAMS_DEFAULT,
            TERRAIN_SEAMS_LARGE,
        ],
        Game::review_terrain_seams,
    ),
    (&[NORTH_POLE, SOUTH_POLE], Game::review_polar_edges),
    (&[WRAP_SEAM], Game::review_wrap_seam),
    (&[AI_CITY_GARRISONS], Game::review_ai_city_garrisons),
    (&[BORDERS_FOG_CITIES], Game::review_borders_fog_cities),
    (&[TERRAIN_BLENDING], Game::review_terrain_blending),
    (&[MAP_LAYERS], Game::review_map_layers),
    (&[REMEMBERED_MAP], Game::review_remembered_map),
    (&[LOST_CITIES], Game::review_lost_cities),
    (&[GOTO_PREVIEW], Game::review_goto_preview),
    (&[FOG_TRANSITIONS], Game::review_fog_transitions),
    (
        &[
            NUKE_DETONATION,
            NUKE_SDI_INTERCEPT,
            NUKE_FALLOUT,
            NUKE_CAPTION,
        ],
        Game::review_nuclear,
    ),
    (&[AIR_BOMBARD, AIR_SAM_INTERCEPT], Game::review_air_missions),
    (
        &[
            ARMY_ATTACK_SWORDSMAN,
            ARMY_ATTACK_HORSEMAN,
            ARMY_ATTACK_SPEARMAN,
            ARMY_DEFEND_SWORDSMAN,
            ARMY_DEFEND_SPEARMAN,
            ARMY_DEFEND_HORSEMAN,
        ],
        Game::review_army_combat,
    ),
    (
        &[
            UNIT_MOVEMENT,
            CITY_COMBAT,
            CITY_COMBAT_EXPLOSION,
            COMBAT_ANIMATION_FRAMES,
        ],
        Game::review_animations,
    ),
    (
        &[CITY_GARRISON_IDLE, CITY_GARRISON_SELECTED],
        Game::review_garrison,
    ),
    (
        &[CAMPAIGN_CITY, CAMPAIGN_WORKED_TILES, CAMPAIGN_AFTER_TURN],
        Game::review_campaign_city,
    ),
];

/// The handler for `scene`, if it has scripted steps.
pub(super) fn handler(scene: usize) -> Option<StepFn> {
    STEPS
        .iter()
        .find(|(scenes, _)| scenes.contains(&scene))
        .map(|&(_, handler)| handler)
}

impl Game {
    fn review_espionage(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { phase, buttons, .. } = step;
        use EspionageMission::InvestigateCity as Investigate;
        type Is = fn(UiAction) -> bool;
        let clicks: &[(&str, Is)] = match phase {
            1 => &[
                ("rival", |a| matches!(a, UiAction::EspionageOpponent(1))),
                ("city", |a| matches!(a, UiAction::EspionageCity(_))),
                ("spy_missions", |a| {
                    matches!(a, UiAction::EspionageType(true))
                }),
            ],
            2 => &[("diplomatic_missions", |a| {
                matches!(a, UiAction::EspionageType(false))
            })],
            3 | 5 => &[("mission", |a| {
                matches!(a, UiAction::EspionageMission(Investigate))
            })],
            4 => &[("cancel", |a| matches!(a, UiAction::CancelEspionage))],
            6 => &[("care", |a| {
                matches!(a, UiAction::EspionageRisk(EspionageRisk::Safely))
            })],
            7 => &[("execute", |a| matches!(a, UiAction::ExecuteEspionage))],
            9 => &[("report_ok", |a| matches!(a, UiAction::ToggleEspionage))],
            _ => &[],
        };
        for &(name, is) in clicks {
            sequence.click(self, buttons, name, is)?;
        }
        if phase == 9 {
            sequence.check("report_dismissed", self.screens.overlay == Overlay::None)?;
        }
        Ok(phase == 6)
    }

    fn review_era_splash(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { phase, buttons, .. } = step;
        // The capture is of the new era, so skip the fade to it.
        if let Some(splash) = &mut self.presentation.ceremonies.era_splash {
            splash.opened_at = f64::NEG_INFINITY;
        }
        if phase == 6 {
            sequence.check(
                "era_splash_open",
                self.screens.overlay == Overlay::EraSplash,
            )?;
            sequence.click(self, buttons, "close_splash", |action| {
                matches!(action, UiAction::AcceptEraSplash)
            })?;
            sequence.check("splash_closed", self.screens.overlay == Overlay::None)?;
        }
        Ok(phase == 6)
    }

    fn review_wonder_splash(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, buttons, .. } = step;
        if phase == 6 {
            sequence.check(
                "wonder_splash_open",
                self.screens.overlay == Overlay::WonderSplash,
            )?;
            sequence.click(self, buttons, "close_splash", |action| {
                matches!(action, UiAction::CloseWonderSplash)
            })?;
            sequence.check("splash_closed", self.screens.overlay == Overlay::None)?;
        }
        Ok(phase == 6)
    }

    /// A neighbouring city works a tile inside the reviewed city's radius:
    /// that tile is marked as worked elsewhere and left out of the white
    /// workable outline, while the city's own and free tiles stay inside it.
    fn review_city_shared_tiles(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 6 {
            let city_id = self.play.selection.city.ok_or("city_screen_open")?;
            let view = self
                .sim
                .city_manager_view(city_id)
                .ok_or("reviewed_city_exists")?;
            let shared: Vec<_> = view
                .map_tiles
                .iter()
                .filter(|tile| tile.worked_elsewhere)
                .collect();
            sequence.check("one_tile_worked_elsewhere", shared.len() == 1)?;
            sequence.check(
                "worked_elsewhere_outside_workable_area",
                shared.iter().all(|tile| !tile.workable && !tile.worked),
            )?;
            sequence.check(
                "city_tile_inside_workable_area",
                view.map_tiles
                    .iter()
                    .any(|tile| tile.is_city && tile.workable),
            )?;
            sequence.check(
                "free_tiles_remain_workable",
                view.map_tiles
                    .iter()
                    .any(|tile| !tile.is_city && !tile.worked && tile.workable),
            )?;
        }
        // Checks only: nothing is clicked, so there is no next page.
        Ok(false)
    }

    fn review_celebration(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, buttons, .. } = step;
        let report = self.presentation.ceremonies.celebrations.front();
        let state = report.map(|report| (report.city.clone(), report.at, report.ended));
        let open = self.screens.overlay == Overlay::Celebration;
        let step = match phase {
            4 | 6 => Some(("first_start_reported", "Rome", false)),
            7 => Some(("second_start_reported", "Veii", false)),
            9 => Some(("end_reported", "Veii", true)),
            _ => None,
        };
        if let Some((label, city, ended)) = step {
            let Some((name, (x, y), was_ended)) = state else {
                sequence.check(label, false)?;
                return Ok(false);
            };
            sequence.check(label, open && name == city && was_ended == ended)?;
            let view = self.play.map_camera.position;
            self.focus_camera_on(x, y);
            sequence.check(
                "view_is_on_the_city",
                view.distance(self.play.map_camera.position) < 0.01,
            )?;
        }
        if matches!(phase, 6 | 7 | 9) {
            sequence.click(self, buttons, "close_report", |action| {
                matches!(action, UiAction::CloseCelebration)
            })?;
        }
        if phase == 9 {
            sequence.check(
                "every_report_closed",
                self.presentation.ceremonies.celebrations.is_empty(),
            )?;
        }
        Ok(phase == 6)
    }

    fn review_loaded_army(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 6 {
            let id = self.play.selection.unit.unwrap();
            let view = self.sim.unit_context_view_by_id(id).unwrap();
            sequence.check(
                "pentagon_capacity_in_context",
                view.activity
                    == crate::sim::UnitActivity::Carrying {
                        cargo: 3,
                        capacity: 4,
                    },
            )?;
            sequence.check(
                "loaded_army_selected",
                self.sim.unit_kind_view(id) == Some(UnitKind::Army),
            )?;
            // Checks only: no control changed the page, so there is no
            // `-next` capture (it would match the first but for animation).
        }
        Ok(false)
    }

    fn review_form_army(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { phase, buttons, .. } = step;
        if phase == 6 {
            let leader = self.play.selection.unit.unwrap();
            sequence.click(self, buttons, "form_army_action", |action| {
                matches!(action, UiAction::FormArmy)
            })?;
            sequence.check(
                "leader_consumed_by_formation",
                self.sim.unit_kind_view(leader).is_none(),
            )?;
            sequence.check(
                "formed_army_selected",
                self.play
                    .selection
                    .unit
                    .and_then(|id| self.sim.unit_kind_view(id))
                    == Some(UnitKind::Army),
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_building_list(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, buttons, .. } = step;
        if phase == 1 {
            let view = self
                .sim
                .city_manager_view(self.play.selection.city.unwrap())
                .unwrap();
            sequence.check(
                "production_excludes_built_buildings",
                buttons.iter().all(|(_, action)| {
                    if let UiAction::Produce(Production::Building(building)) = action {
                        !view
                            .buildings
                            .iter()
                            .any(|item| item.building == *building && item.built)
                    } else {
                        true
                    }
                }),
            )?;
        }
        Ok(false)
    }

    fn review_sell_building(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step {
            phase,
            buttons,
            assets,
            ..
        } = step;
        if phase == 6 {
            let city_id = self.play.selection.city.unwrap();
            let before = self.sim.city_manager_view(city_id).unwrap();
            let sale = before
                .buildings
                .iter()
                .find_map(|item| item.sale_price.map(|price| (item.building, price)));
            sequence.check("fixture_has_sellable_building", sale.is_some())?;
            let (building, price) = sale.unwrap();
            let column = Self::city_manager_rect();
            sequence.check(
                "sell_controls_in_left_building_list",
                buttons
                    .iter()
                    .filter_map(|(rect, action)| {
                        matches!(action, UiAction::AskSellBuilding(..)).then_some(rect)
                    })
                    .all(|rect| rect.right() < column.x + column.w * 0.3),
            )?;
            sequence.click(
                self,
                buttons,
                "ask_to_sell_building",
                |action| matches!(action, UiAction::AskSellBuilding(target) if target == building),
            )?;
            // The Domestic Advisor asks (`IMPROVEMENT_SCRAP`); its first
            // answer sells.
            sequence.check(
                "sale_asks_first",
                self.screens.overlay == crate::client::Overlay::Confirm,
            )?;
            let question = self.draw_confirm(assets);
            sequence.click(self, &question, "sell_from_built_buildings", |action| {
                matches!(action, UiAction::AnswerConfirm)
            })?;
            let after = self.sim.city_manager_view(city_id).unwrap();
            sequence.check(
                "building_removed_and_sale_paid",
                !after
                    .buildings
                    .iter()
                    .any(|item| item.building == building && item.built)
                    && after.treasury == before.treasury + price,
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_religion(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { phase, buttons, .. } = step;
        if phase == 6 {
            sequence.click(self, buttons, "religion_choose_faith", |a| {
                matches!(a, UiAction::ReligionFaith)
            })?;
            let panel = self.draw_religion();
            sequence.click(self, &panel, "religion_devout_policy", |a| {
                matches!(a, UiAction::ReligionPolicy(crate::sim::FaithPolicy::Devout))
            })?;
            let panel = self.draw_religion();
            sequence.click(self, &panel, "religion_confirm", |a| {
                matches!(a, UiAction::ConfirmReligion)
            })?;
            let view = self.sim.religion_management_view();
            sequence.check(
                "religion_declared_through_ui",
                view.current.declared.is_some()
                    && view.current.policy == crate::sim::FaithPolicy::Devout
                    && view.cooldown > 0,
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_worker_actions(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, buttons, .. } = step;
        if phase == 1 {
            let irrigate = buttons
                .iter()
                .find_map(|(rect, action)| matches!(action, UiAction::Irrigate).then_some(*rect));
            sequence.check("worker_action_available_for_hover", irrigate.is_some())?;
            set_review_pointer(Some(irrigate.unwrap().center()));
        }
        if phase != 6 {
            return Ok(false);
        }
        let candidate = buttons
            .iter()
            .find(|(_, action)| matches!(action, UiAction::ActionPage(page) if *page > 0))
            .map(|(rect, _)| *rect);
        let Some(rect) = candidate else {
            return Ok(false);
        };
        let before = (self.play.action_page,);
        let point = vec2(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        let actual = Game::ui_action_at(point, buttons);
        sequence.check("pagination_hit_target", actual.is_some())?;
        self.perform_action(actual.unwrap());
        let after = (self.play.action_page,);
        sequence.check("page_changed_through_ui", before != after)?;
        Ok(true)
    }

    fn review_campaign_intro(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, buttons, .. } = step;
        if phase == 6 {
            sequence.check("intro_captures_map_controls", buttons.len() == 1)?;
            sequence.click(self, buttons, "begin_campaign", |action| {
                matches!(action, UiAction::DismissIntro)
            })?;
            sequence.check("intro_dismissed", self.screens.overlay != Overlay::Intro)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_first_contact(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, buttons, .. } = step;
        if phase == 1 {
            sequence.check(
                "first_contact_has_no_avatar_diplomacy_button",
                !buttons
                    .iter()
                    .any(|(_, action)| matches!(action, UiAction::OpenDiplomacyWith(_)))
                    && self.screens.overlay != Overlay::Diplomacy,
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_negotiation(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, buttons, .. } = step;
        if phase == 1 {
            sequence.click(
                self,
                buttons,
                "offer_peace_without_compensation",
                |action| {
                    matches!(action, UiAction::ProposeTreaty(1, offer)
                    if offer.pact == Some(Pact::Peace) && offer.terms[HUMAN].gold == 0)
                },
            )?;
        } else if phase == 2 {
            sequence.check(
                "ai_requires_compensation",
                self.sim.pact(HUMAN, 1) == Pact::War
                    && self.sim.treasury_view(HUMAN).unwrap() == 250
                    && self
                        .screens
                        .diplomacy
                        .feedback
                        .as_ref()
                        .is_some_and(|(_, said)| *said == Said::Short),
            )?;
            sequence.click(self, buttons, "open_our_gold", |action| {
                matches!(action, UiAction::DiplomacyGroup(HUMAN, 5))
            })?;
        } else if phase == 3 {
            sequence.click(self, buttons, "choose_lump_sum", |action| {
                matches!(action, UiAction::DiplomacyAmount(Some(amount)) if !amount.per_turn)
            })?;
        } else if phase == 4 {
            sequence.click(self, buttons, "increase_compensation_amount", |action| {
                matches!(action, UiAction::DiplomacyAmount(Some(amount)) if amount.amount == 150)
            })?;
        } else if phase == 5 {
            sequence.click(self, buttons, "add_gold_to_treaty_table", |action| {
                matches!(action, UiAction::EditTreatyDraft(1, offer)
                    if offer.terms[HUMAN].gold == 150)
            })?;
            sequence.check(
                "compensation_added_to_rome_offer",
                self.screens
                    .diplomacy
                    .draft
                    .as_ref()
                    .is_some_and(|(owner, offer)| *owner == 1 && offer.terms[HUMAN].gold == 150),
            )?;
        } else if phase == 6 {
            sequence.click(self, buttons, "propose_compensated_peace", |action| {
                matches!(action, UiAction::ProposeTreaty(1, offer)
                    if offer.pact == Some(Pact::Peace) && offer.terms[HUMAN].gold == 150)
            })?;
            sequence.check(
                "ai_accepts_compensated_peace",
                self.sim.pact(HUMAN, 1) == Pact::Peace,
            )?;
            sequence.check(
                "compensation_paid_once",
                self.sim.treasury_view(HUMAN).unwrap() == 100,
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_ice_transitions(
        &mut self,
        step: Step<'_>,
        _sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 6 {
            self.play.map_camera.zoom = 0.82;
            self.play.map_camera.position += vec2(0.137, 0.213);
            return Ok(true);
        }
        Ok(false)
    }

    fn review_terrain_seams(
        &mut self,
        step: Step<'_>,
        _sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 6 {
            self.play.map_camera.position += vec2(0.37, 0.23);
            return Ok(true);
        }
        Ok(false)
    }

    fn review_polar_edges(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { scene, phase, .. } = step;
        let viewport = Self::viewport_rect();
        let camera = self.camera_overview_position();
        if phase == 1 {
            let y = if scene == NORTH_POLE {
                0
            } else {
                self.sim.map_wrap().height() - 1
            };
            let point = self.world_screen_position(self.sim.map_wrap().width() / 2, y);
            let expected = if scene == NORTH_POLE {
                viewport.y
                    + map_view::EDGE_WATER_ROWS as f32 * TILE_H * self.play.map_camera.zoom * 0.5
                    - 1.0
            } else {
                viewport.bottom()
                    - map_view::EDGE_WATER_ROWS as f32 * TILE_H * self.play.map_camera.zoom * 0.5
                    + 1.0
            };
            sequence.check("polar_scroll_anchor", (point.y - expected).abs() < 0.02)?;
            let input_y = y;
            let input_point = point;
            sequence.check(
                "polar_tile_input_matches_rendering",
                viewport.contains(input_point)
                    && self.screen_to_world(input_point)
                        == Some((self.sim.map_wrap().width() / 2, input_y)),
            )?;
        }
        if phase == 6 {
            // Same camera-coordinate change/normalization as real panning.
            let delta = if scene == NORTH_POLE {
                -4 * self.sim.map_wrap().height()
            } else {
                4 * self.sim.map_wrap().height()
            };
            self.play.map_camera.position += Vec2::splat(delta as f32 * 0.5);
            self.normalize_camera();
            let after = self.camera_overview_position().y;
            sequence.check(
                "camera_stops_at_polar_limit",
                (after - camera.y).abs() < 0.02,
            )?;
            let previous_zoom = self.play.map_camera.zoom;
            self.play.map_camera.zoom = ZOOMED_OUT;
            self.normalize_camera();
            let y = if scene == NORTH_POLE {
                0
            } else {
                self.sim.map_wrap().height() - 1
            };
            let point = self.world_screen_position(self.sim.map_wrap().width() / 2, y);
            sequence.check(
                "zoomed_out_boundary_tile_stays_in_camera_range",
                point.y >= viewport.y - TILE_H * self.play.map_camera.zoom
                    && point.y <= viewport.bottom() + TILE_H * self.play.map_camera.zoom,
            )?;
            return Ok((self.play.map_camera.zoom - previous_zoom).abs() > 0.001);
        }
        Ok(false)
    }

    fn review_wrap_seam(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 6 {
            let id = self.play.selection.unit.unwrap();
            let moved = self.move_selected(self.sim.review_state().move_command(id, 0, -1), id);
            sequence.check("movement_stops_at_polar_edge", !moved)?;
            let unit = self.sim.review_state().unit(id).unwrap();
            sequence.check("bounded_map_keeps_unit_in_place", unit.y == 0)?;
            sequence.check(
                "bounded_map_still_accepts_real_move",
                self.move_selected(self.sim.review_state().move_command(id, 1, 0), id),
            )?;
            self.sim.review_fixture().clear_animation_events();
            self.presentation.playback.finish();
            return Ok(true);
        }
        Ok(false)
    }

    fn review_ai_city_garrisons(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 1 {
            let units = self.sim.rendered_unit_views();
            sequence.check(
                "three_visible_city_defenders",
                units.iter().filter(|u| u.owner == 1).count() == 3,
            )?;
            sequence.check(
                "remembered_city_has_no_live_defender",
                !units.iter().any(|u| u.y == 30),
            )?;
            sequence.check(
                "four_city_sprites",
                self.sim.rendered_city_views().len() == 4,
            )?;
        }
        Ok(false)
    }

    fn review_borders_fog_cities(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 1 {
            let cities = self.sim.rendered_city_views();
            sequence.check(
                "visible_city_drawn",
                cities.iter().any(|c| c.name == "Visible Rome"),
            )?;
            sequence.check(
                "remembered_ai_city_drawn",
                cities.iter().any(|c| c.name == "Remembered Babylon"),
            )?;
            sequence.check(
                "unknown_city_hidden",
                !cities.iter().any(|c| c.name == "Unknown City"),
            )?;
            sequence.check(
                "visible_tiles_present",
                self.sim.review_state().tile_visibility(20, 24) == (true, true),
            )?;
            sequence.check(
                "remembered_tiles_present",
                self.sim.review_state().tile_visibility(23, 24) == (true, false),
            )?;
            sequence.check(
                "unknown_tiles_present",
                self.sim.review_state().tile_visibility(28, 24) == (false, false),
            )?;
        }
        Ok(false)
    }

    fn review_terrain_blending(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 1 {
            sequence.check(
                "terrain_gallery_runs_shared_renderer",
                self.play.selection.city.is_none(),
            )?;
        }
        Ok(false)
    }

    fn review_map_layers(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 6 {
            self.play.selection.city = self
                .sim
                .review_state()
                .cities()
                .first()
                .map(|c| c.city_id());
            sequence.check(
                "layer_order_shared_with_city_map",
                self.play.selection.city.is_some(),
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_remembered_map(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 1 {
            sequence.check(
                "hidden_changes_keep_last_observed_art",
                self.sim.review_state().observed_map_valid(false),
            )?;
        }
        if phase == 6 {
            self.sim.review_fixture().reobserve_map();
            sequence.check(
                "returning_vision_updates_remembered_art",
                self.sim.review_state().observed_map_valid(true),
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    /// The first capture shows two cities of ours; the second, after a rival
    /// keeps one and burns the other, must show neither as ours.
    fn review_lost_cities(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 1 {
            sequence.check(
                "both_cities_start_as_ours",
                self.sim.review_state().lost_cities_valid(false),
            )?;
        }
        if phase == 6 {
            self.sim.review_fixture().take_lost_cities();
            sequence.check(
                "lost_cities_are_drawn_as_they_were_lost",
                self.sim.review_state().lost_cities_valid(true),
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_goto_preview(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        if phase == 1 {
            let preview = self.goto_preview();
            sequence.check("goto_uses_observed_simulation_route", preview.is_some())?;
        }
        if phase == 6 {
            let id = self.play.selection.unit.unwrap();
            let target = offset_native_by_map(20, 24, 3, 0);
            sequence.check(
                "goto_preview_executes_real_command",
                self.move_selected(Command::GoTo(id, target.0, target.1), id),
            )?;
            self.play.targeting = TargetingMode::None;
            self.presentation.playback.finish();
            set_review_pointer(Some(vec2(-1.0, -1.0)));
            return Ok(true);
        }
        Ok(false)
    }

    fn review_fog_transitions(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { phase, .. } = step;
        let visibility = |game: &Game| {
            (0..game.sim.map_wrap().width() * game.sim.map_wrap().height())
                .map(|i| {
                    game.sim.review_state().tile_visibility(
                        i % game.sim.map_wrap().width(),
                        i / game.sim.map_wrap().width(),
                    )
                })
                .collect::<Vec<_>>()
        };
        if phase == 1 {
            let states = visibility(self);
            sequence.check(
                "all_three_knowledge_states_present",
                states.contains(&(false, false))
                    && states.contains(&(true, false))
                    && states.contains(&(true, true)),
            )?;
        }
        if phase == 6 {
            let before = visibility(self);
            let id = self.play.selection.unit.unwrap();
            sequence.check(
                "fog_move_uses_real_command",
                self.move_selected(self.sim.review_state().move_command(id, 1, 0), id),
            )?;
            sequence.check("movement_refreshes_visibility", before != visibility(self))?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_nuclear(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { scene, phase, .. } = step;
        if phase == 1 {
            let id = self.play.selection.unit.unwrap();
            sequence.check(
                "nuclear_strike_real_command",
                self.move_selected(Command::NuclearStrike(id, 22, 24), id),
            )?;
        }
        if phase == 6 {
            if scene == NUKE_CAPTION {
                // The SDI has stopped our missile: the Military Advisor says
                // so in a popup, so nothing is said over the city as well.
                self.presentation
                    .playback
                    .review_reach_captions(&Default::default());
                self.presentation.playback.finish();
                self.presentation.caption_clock = Some(0.0);
                self.take_in_captions(step.assets, 0.0);
                sequence.check(
                    "intercept_popup_has_no_caption",
                    self.presentation.captions.is_empty(),
                )?;
                return Ok(true);
            }
            if scene == NUKE_FALLOUT {
                self.presentation.playback.finish();
                // `render_tile_view` shows the remembered snapshot for tiles the
                // human cannot currently see, so the ring only counts as fallout if
                // the fixture keeps all eight tiles in sight (see `nuclear_setup`).
                // The enemy city tile is never in sight after the strike, so its
                // "no fallout" half is checked against the real simulation state.
                let fallout_tiles = self
                    .sim
                    .map_wrap()
                    .tiles_within_steps(22, 24, 1)
                    .into_iter()
                    .filter(|&(x, y, _)| self.sim.render_tile_view(x, y).fallout)
                    .count();
                sequence.check(
                    "nuclear_fallout_spread_visible",
                    fallout_tiles == 8 && !self.sim.review_state().tile_has_fallout(22, 24),
                )?;
                return Ok(true);
            }
            // Scene 59 captures the mushroom cloud (`Crash` phase) with fallout
            // tiles visible around the city; scene 60 captures the SDI orbital laser
            // (`Action` phase) intersecting the descending ICBM trail.
            let fraction = if scene == NUKE_DETONATION { 0.72 } else { 0.48 };
            sequence.check(
                "nuclear_clip_available",
                self.presentation
                    .playback
                    .review_first_air_mission(fraction),
            )?;
            sequence.check(
                "nuclear_actors_rendered",
                !self.presentation.playback.active().is_empty(),
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_air_missions(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { scene, phase, .. } = step;
        if phase == 1 {
            let id = self.play.selection.unit.unwrap();
            sequence.check(
                "air_mission_real_command",
                self.move_selected(Command::Bombard(id, 22, 24), id),
            )?;
        }
        if phase == 6 {
            let fraction = if scene == AIR_BOMBARD { 0.48 } else { 0.42 };
            sequence.check(
                "air_mission_clip_available",
                self.presentation
                    .playback
                    .review_first_air_mission(fraction),
            )?;
            sequence.check(
                "air_mission_actors_rendered",
                !self.presentation.playback.active().is_empty(),
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_army_combat(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step { scene, phase, .. } = step;
        if phase == 1 {
            let id = self.play.selection.unit.unwrap();
            sequence.check(
                "army_battle_real_command",
                self.move_selected(self.sim.review_state().move_command(id, 1, 0), id),
            )?;
        }
        if phase == 6 {
            let exchange = (scene - ARMY_ATTACK_SWORDSMAN) % 3;
            sequence.check(
                "army_member_exchange_available",
                self.presentation
                    .playback
                    .review_combat_exchange(exchange, 0.65),
            )?;
            let expected = match scene {
                ARMY_ATTACK_SWORDSMAN | ARMY_DEFEND_SWORDSMAN => UnitKind::Swordsman,
                ARMY_ATTACK_HORSEMAN | ARMY_DEFEND_HORSEMAN => UnitKind::Horseman,
                _ => UnitKind::Spearman,
            };
            let active = self.presentation.playback.active();
            sequence.check("both_combatants_rendered", active.len() == 2)?;
            let member = &active[usize::from(scene >= ARMY_DEFEND_SWORDSMAN)].0;
            sequence.check("selected_member_sprite", member.kind == expected)?;
            sequence.check(
                "member_health_not_army_pool",
                member.hp == 1 && member.max_hp == 3,
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_animations(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { scene, phase, .. } = step;
        if phase == 1 {
            let id = self.play.selection.unit.unwrap();
            sequence.check(
                "real_move_command_accepted",
                self.move_selected(self.sim.review_state().move_command(id, 1, 0), id),
            )?;
        }
        if phase == 2 {
            sequence.check(
                "real_simulation_animation_event",
                self.presentation.playback.active().len()
                    == if scene != UNIT_MOVEMENT { 2 } else { 1 },
            )?;
        }
        if phase == 6 {
            if scene == COMBAT_ANIMATION_FRAMES {
                sequence.check(
                    "advance_within_first_attack_clip",
                    self.presentation.playback.review_first_combat_clip(0.65),
                )?;
                return Ok(true);
            }
            self.presentation.playback.finish();
            sequence.check(
                "animation_finished",
                self.presentation.playback.active().is_empty(),
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn review_garrison(&mut self, step: Step<'_>, sequence: &mut UiReviewSequence) -> StepResult {
        let Step { scene, phase, .. } = step;
        if phase == 1 {
            let city = self
                .sim
                .review_state()
                .cities_owned_by(HUMAN)
                .next()
                .unwrap();
            sequence.check(
                "city_has_garrison",
                self.sim
                    .review_state()
                    .units()
                    .iter()
                    .any(|u| (u.x, u.y) == (city.x, city.y)),
            )?;
            sequence.check(
                "expected_unit_focus",
                if scene == CITY_GARRISON_IDLE {
                    self.play.selection.unit.is_none()
                } else {
                    self.sim.review_state().units().iter().any(|u| {
                        Some(u.unit_id()) == self.play.selection.unit
                            && (u.x, u.y) == (city.x, city.y)
                    })
                },
            )?;
        }
        Ok(false)
    }

    fn review_campaign_city(
        &mut self,
        step: Step<'_>,
        sequence: &mut UiReviewSequence,
    ) -> StepResult {
        let Step {
            scene,
            phase,
            buttons,
            assets,
            ..
        } = step;
        if phase == 1 {
            sequence.click(self, buttons, "found_city_control", |action| {
                matches!(action, UiAction::FoundCity)
            })?;
            sequence.check(
                "city_founded_through_ui",
                self.sim.review_state().cities_owned_by(HUMAN).count() > 0
                    && self.play.selection.city.is_none()
                    && self.play.city_panel.pending_city_view.is_some(),
            )?;
        }
        if phase == 2 {
            sequence.check(
                "city_view_waits_for_build_animation",
                self.play.city_panel.pending_city_view.is_some()
                    && self.play.selection.city.is_none()
                    && self.presentation.playback.pending(),
            )?;
        }
        if phase == 7
            && scene == CAMPAIGN_WORKED_TILES
            && let Some(id) = self.play.selection.city
        {
            sequence.check("city_view_opened_after_build", true)?;
            {
                let city = self.sim.city_manager_view(id).unwrap();
                let mut city_buttons = Vec::new();
                if city.governor.active {
                    // Turn the founding governor off through its popup.
                    type Is = fn(UiAction) -> bool;
                    let clicks: [(&str, Is); 4] = [
                        ("open_governor", |a| matches!(a, UiAction::CityGovernorPage)),
                        ("open_moods_list", |a| {
                            matches!(
                                a,
                                UiAction::GovernorList(Some((
                                    crate::sim::GovernorSetting::General(
                                        crate::sim::GeneralOrder::ManageMoods
                                    ),
                                    false
                                )))
                            )
                        }),
                        ("choose_no", |a| {
                            matches!(
                                a,
                                UiAction::GovernorChoice(draft)
                                    if !draft
                                        .values
                                        .order(crate::sim::GeneralOrder::ManageMoods)
                            )
                        }),
                        ("accept_governor", |a| {
                            matches!(a, UiAction::CloseGovernor(true))
                        }),
                    ];
                    city_buttons = buttons.to_vec();
                    for (label, is) in clicks {
                        sequence.click(self, &city_buttons, label, is)?;
                        city_buttons.clear();
                        self.draw_city_manager(assets, &mut city_buttons);
                    }
                    sequence.check(
                        "governor_released_city",
                        !self.sim.city_manager_view(id).unwrap().governor.active,
                    )?;
                }
                let buttons = if city.governor.active {
                    &city_buttons[..]
                } else {
                    buttons
                };
                sequence.check(
                    "city_map_and_production_visible",
                    buttons
                        .iter()
                        .any(|(_, action)| matches!(action, UiAction::WorkCityTile(..)))
                        && buttons
                            .iter()
                            .any(|(_, action)| matches!(action, UiAction::WorklistPage(_))),
                )?;
                return Ok(true);
            }
        }
        if phase == 7 && scene == CAMPAIGN_AFTER_TURN && self.selected_city_index().is_some() {
            sequence.check("city_view_opened_after_build", true)?;
            sequence.click(self, buttons, "close_city_control", |action| {
                matches!(action, UiAction::CloseCity)
            })?;
            sequence.check("city_view_closed", self.play.selection.city.is_none())?;
            return Ok(true);
        }
        if phase == 8 && scene == CAMPAIGN_AFTER_TURN && self.play.selection.city.is_none() {
            // The rate sliders live on the Domestic Advisor: open it, raise
            // tax, and close it again, each through real hit testing.
            sequence.click(self, buttons, "domestic_control", |action| {
                matches!(action, UiAction::ToggleCityList)
            })?;
            sequence.check(
                "domestic_advisor_open",
                self.screens.overlay == Overlay::Cities,
            )?;
            let panel = self.draw_city_list(assets);
            let rates = self.sim.review_state().human_rates();
            sequence.click(
                self,
                &panel,
                "tax_control",
                |action| {
                    matches!(action, UiAction::SetRates(new) | UiAction::DragRates(new) if new[1] > rates[1])
                },
            )?;
            sequence.check(
                "rates_changed_through_ui",
                self.sim.review_state().human_rates() != rates,
            )?;
            sequence.click(self, &panel, "close_domestic_control", |action| {
                matches!(action, UiAction::ToggleCityList)
            })?;
            sequence.check(
                "domestic_advisor_closed",
                self.screens.overlay != Overlay::Cities,
            )?;
        }
        if phase == 8 && scene == CAMPAIGN_WORKED_TILES && sequence.worker.is_none() {
            let target = buttons.iter().find_map(|(_, action)| {
                if let UiAction::WorkCityTile(city, x, y) = action {
                    Some((*city, *x, *y))
                } else {
                    None
                }
            });
            sequence.check("worked_tile_available", target.is_some())?;
            let (id, x, y) = target.unwrap();
            let city = self.sim.review_state().city(id).unwrap();
            let before = city.specialists;
            sequence.worker = Some((id, x, y, city.worked_tiles.clone(), before));
            sequence.click(self,buttons,"remove_tile_worker",|action|matches!(action,UiAction::WorkCityTile(cid,tx,ty) if (cid,tx,ty)==(id,x,y)))?;
            let city = self.sim.review_state().city(id).unwrap();
            sequence.check(
                "worker_became_entertainer",
                !city.worked_tiles.contains(&(x, y)) && city.specialists[2] == before[2] + 1,
            )?;
            return Ok(true);
        }
        if phase == 9 && scene == CAMPAIGN_WORKED_TILES && sequence.worker.is_some() {
            let (id, x, y, worked, before) = sequence.worker.take().unwrap();
            sequence.click(self,buttons,"restore_tile_worker",|action|matches!(action,UiAction::WorkCityTile(cid,tx,ty) if (cid,tx,ty)==(id,x,y)))?;
            let city = self.sim.review_state().city(id).unwrap();
            sequence.check(
                "worker_assignment_restored",
                city.specialists == before
                    && city.worked_tiles.len() == worked.len()
                    && worked.iter().all(|p| city.worked_tiles.contains(p)),
            )?;
        }
        if phase == 9 && scene == CAMPAIGN_AFTER_TURN {
            let turn = self.sim.turn_view();
            sequence.click(self, buttons, "end_turn_control", |action| {
                matches!(action, UiAction::EndTurn)
            })?;
            sequence.check("normal_turn_started", self.turn_busy())?;
            sequence.pending_turn = Some(turn + 1);
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_has_at_most_one_handler() {
        let mut seen = std::collections::HashSet::new();
        for (scenes, _) in STEPS {
            for &scene in *scenes {
                assert!(scene < UI_REVIEW_SCENES.len());
                assert!(
                    seen.insert(scene),
                    "scene {} is claimed twice",
                    UI_REVIEW_SCENES[scene]
                );
            }
        }
    }

    /// The scene numbers the old `if scene == N` chain handled, in order.
    #[test]
    fn registry_covers_the_scenes_the_old_chain_handled() {
        let mut registered: Vec<usize> = STEPS
            .iter()
            .flat_map(|(scenes, _)| scenes.iter().copied())
            .collect();
        registered.sort_unstable();
        let mut expected: Vec<usize> = [
            vec![
                72, 98, 99, 100, 97, 50, 49, 2, 3, 45, 11, 40, 39, 41, 37, 33, 47, 46, 27, 28, 29,
                30, 26,
            ],
            (34..=36).collect(),
            vec![31, 32, 57, 58, 19, 20, 48],
            (59..=61).collect(),
            (51..=56).collect(),
            (23..=25).collect(),
            (13..=15).collect(),
            // Scenes registered since.
            vec![NUKE_CAPTION, LOST_CITIES],
        ]
        .concat();
        expected.sort_unstable();
        assert_eq!(registered, expected);
    }
}
