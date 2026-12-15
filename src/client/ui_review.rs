//! Opt-in visual QA through the actual renderer, using isolated fixture games.
use super::diplomacy_screen::{DiplomacyPage, Said};
use super::{
    Assets, ClientSimulation, Command, EspionageMission, EspionageRisk, ForeignTab, Game, HUMAN,
    Image, MenuPage, Overlay, Pact, Production, Rect, StandingsPage, TILE_H, TargetingMode,
    TreatyOffer, UiAction, UnitKind, Vec2, ZOOMED_OUT, get_time, map_view, offset_native_by_map,
    screen_height, screen_width, set_review_pointer, vec2,
};
use crate::sim::CityId;
#[cfg(test)]
use crate::sim::Simulation;

type WorkerAssignmentSnapshot = (CityId, i32, i32, Vec<(i32, i32)>, [i32; 3]);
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
    "wonder-splash",
    "city-shared-tiles",
    "research-prompt",
    "research-prompt-list",
    "production-prompt",
    "audience-prompt",
    "research-advice",
    "preferences-scroll-speed",
    "population-limit-prompt",
    "advance-free-prompt",
    "advance-acquired-prompt",
    "revolution-news",
    "disorder-report",
    "village-news",
    "village-news-ancient",
    "hurry-confirm",
    "declare-war-confirm",
    "attack-confirm",
    "upgrade-confirm",
    "disband-confirm",
    "sell-confirm",
    "switch-confirm",
    "abandon-confirm",
    "terraform-confirm",
    "replace-mine-confirm",
    "governor-confirm",
    "quit-confirm",
    "retire-confirm",
    "noncombatant-refusal",
    "treaty-next-remark",
    "new-government-prompt",
    "writing-prompt",
    "luxury-news",
    "low-treasury-news",
    "trade-embargo",
    "alliance-news",
    "wonder-news",
    "wonder-change-news",
    "civ-destroyed-news",
    "lost-luxury-news",
    "resisters-news",
    "warming-news",
    "nuke-caption",
    "rival-nuke-news",
    "end-game-win",
    "end-game-loss",
    "golden-age-news",
    "colony-news",
    "iron-exhausted-news",
    "ransack-news",
    "no-diplomacy-news",
    "change-production",
    "lost-cities",
];

/// The index of `name` in `UI_REVIEW_SCENES`, checked at compile time.
const fn scene_index(name: &str) -> usize {
    let wanted = name.as_bytes();
    let mut index = 0;
    while index < UI_REVIEW_SCENES.len() {
        let candidate = UI_REVIEW_SCENES[index].as_bytes();
        if candidate.len() == wanted.len() {
            let mut at = 0;
            while at < wanted.len() && candidate[at] == wanted[at] {
                at += 1;
            }
            if at == wanted.len() {
                return index;
            }
        }
        index += 1;
    }
    panic!("unknown UI review scene")
}

/// Compile-time validated indices into `UI_REVIEW_SCENES`.
pub(crate) mod scenes {
    use super::scene_index as scene;

    pub(crate) const WORLD: usize = scene("world");
    pub(crate) const CITY_UNITS: usize = scene("city-units");
    pub(crate) const CITY_BUILDINGS: usize = scene("city-buildings");
    pub(crate) const CITY_TILES: usize = scene("city-tiles");
    pub(crate) const WORKLIST: usize = scene("worklist");
    pub(crate) const GOVERNMENT: usize = scene("government");
    pub(crate) const DIPLOMACY: usize = scene("diplomacy");
    pub(crate) const TREATY_DRAFT: usize = scene("treaty-draft");
    pub(crate) const TREATY: usize = scene("treaty");
    pub(crate) const RESEARCH: usize = scene("research");
    pub(crate) const RESEARCH_ADVICE: usize = scene("research-advice");
    pub(crate) const SPACESHIP: usize = scene("spaceship");
    pub(crate) const WORKER_ACTIONS: usize = scene("worker-actions");
    pub(crate) const TOUCHING_BORDERS: usize = scene("touching-borders");
    pub(crate) const CAMPAIGN_CITY: usize = scene("campaign-city");
    pub(crate) const CAMPAIGN_WORKED_TILES: usize = scene("campaign-worked-tiles");
    pub(crate) const CAMPAIGN_AFTER_TURN: usize = scene("campaign-after-turn");
    pub(crate) const RIVERS_SIX_DIRECTIONS: usize = scene("rivers-six-directions");
    pub(crate) const RIVERS_FOGGED: usize = scene("rivers-fogged");
    pub(crate) const RIVERS_GENERATED: usize = scene("rivers-generated");
    pub(crate) const CITY_GARRISON_IDLE: usize = scene("city-garrison-idle");
    pub(crate) const CITY_GARRISON_SELECTED: usize = scene("city-garrison-selected");
    pub(crate) const UNIT_STATUS: usize = scene("unit-status");
    pub(crate) const CITY_APPEARANCE: usize = scene("city-appearance");
    pub(crate) const UNIT_MOVEMENT: usize = scene("unit-movement");
    pub(crate) const CITY_COMBAT: usize = scene("city-combat");
    pub(crate) const CITY_COMBAT_EXPLOSION: usize = scene("city-combat-explosion");
    pub(crate) const FOG_TRANSITIONS: usize = scene("fog-transitions");
    pub(crate) const TERRAIN_BLENDING: usize = scene("terrain-blending");
    pub(crate) const MAP_LAYERS: usize = scene("map-layers");
    pub(crate) const REMEMBERED_MAP: usize = scene("remembered-map");
    pub(crate) const LOST_CITIES: usize = scene("lost-cities");
    pub(crate) const GOTO_PREVIEW: usize = scene("goto-preview");
    pub(crate) const NORTH_POLE: usize = scene("north-pole");
    pub(crate) const SOUTH_POLE: usize = scene("south-pole");
    pub(crate) const WRAP_SEAM: usize = scene("wrap-seam");
    pub(crate) const TERRAIN_SEAMS_SMALL: usize = scene("terrain-seams-small");
    pub(crate) const TERRAIN_SEAMS_DEFAULT: usize = scene("terrain-seams-default");
    pub(crate) const TERRAIN_SEAMS_LARGE: usize = scene("terrain-seams-large");
    pub(crate) const ICE_TRANSITIONS: usize = scene("ice-transitions");
    pub(crate) const FIRST_CONTACT: usize = scene("first-contact");
    pub(crate) const LEADER_DIPLOMACY: usize = scene("leader-diplomacy");
    pub(crate) const CAMPAIGN_INTRO: usize = scene("campaign-intro");
    pub(crate) const DIPLOMACY_NEGOTIATION: usize = scene("diplomacy-negotiation");
    pub(crate) const RESOURCE_SHADOWS: usize = scene("resource-shadows");
    pub(crate) const CIV3_CITY_SPRITES: usize = scene("civ3-city-sprites");
    pub(crate) const CIV3_WATER_DEPTHS: usize = scene("civ3-water-depths");
    pub(crate) const RELIGION: usize = scene("religion");
    pub(crate) const BORDERS_FOG_CITIES: usize = scene("borders-fog-cities");
    pub(crate) const AI_CITY_GARRISONS: usize = scene("ai-city-garrisons");
    pub(crate) const COMBAT_ANIMATION_FRAMES: usize = scene("combat-animation-frames");
    pub(crate) const LEADER_FORM_ARMY: usize = scene("leader-form-army");
    pub(crate) const ARMY_LOADED: usize = scene("army-loaded");
    pub(crate) const ARMY_ATTACK_SWORDSMAN: usize = scene("army-attack-swordsman");
    pub(crate) const ARMY_ATTACK_HORSEMAN: usize = scene("army-attack-horseman");
    pub(crate) const ARMY_ATTACK_SPEARMAN: usize = scene("army-attack-spearman");
    pub(crate) const ARMY_DEFEND_SWORDSMAN: usize = scene("army-defend-swordsman");
    pub(crate) const ARMY_DEFEND_SPEARMAN: usize = scene("army-defend-spearman");
    pub(crate) const ARMY_DEFEND_HORSEMAN: usize = scene("army-defend-horseman");
    pub(crate) const AIR_BOMBARD: usize = scene("air-bombard");
    pub(crate) const AIR_SAM_INTERCEPT: usize = scene("air-sam-intercept");
    pub(crate) const NUKE_DETONATION: usize = scene("nuke-detonation");
    pub(crate) const NUKE_SDI_INTERCEPT: usize = scene("nuke-sdi-intercept");
    pub(crate) const NUKE_FALLOUT: usize = scene("nuke-fallout");
    pub(crate) const TRADE_ADVISOR: usize = scene("trade-advisor");
    pub(crate) const TRADE_ADVISOR_LONG: usize = scene("trade-advisor-long");
    pub(crate) const ADVISOR_DOMESTIC: usize = scene("advisor-domestic");
    pub(crate) const ADVISOR_MILITARY: usize = scene("advisor-military");
    pub(crate) const ADVISOR_FOREIGN: usize = scene("advisor-foreign");
    pub(crate) const ADVISOR_CULTURE: usize = scene("advisor-culture");
    pub(crate) const FOREIGN_TRADES: usize = scene("foreign-trades");
    pub(crate) const FOREIGN_DETAILS: usize = scene("foreign-details");
    pub(crate) const MAIN_MENU: usize = scene("main-menu");
    pub(crate) const PREFERENCES: usize = scene("preferences");
    pub(crate) const PREFERENCES_SCROLL_SPEED: usize = scene("preferences-scroll-speed");
    pub(crate) const ESPIONAGE: usize = scene("espionage");
    pub(crate) const HISTOGRAPH: usize = scene("histograph");
    pub(crate) const HISTOGRAPH_POWER: usize = scene("histograph-power");
    pub(crate) const VICTORY_STATUS: usize = scene("victory-status");
    pub(crate) const UN_OFFER: usize = scene("un-offer");
    pub(crate) const UN_BALLOT: usize = scene("un-ballot");
    pub(crate) const UN_RESULTS: usize = scene("un-results");
    pub(crate) const DEMOGRAPHICS: usize = scene("demographics");
    pub(crate) const RANKING: usize = scene("ranking");
    pub(crate) const RANKING_LOW: usize = scene("ranking-low");
    pub(crate) const SAVE_GAME: usize = scene("save-game");
    pub(crate) const LOAD_GAME: usize = scene("load-game");
    pub(crate) const SAVED_GAME: usize = scene("saved-game");
    pub(crate) const IMPROVEMENTS: usize = scene("improvements");
    pub(crate) const DEFEAT: usize = scene("defeat");
    pub(crate) const VICTORY_DOMINATION: usize = scene("victory-domination");
    pub(crate) const VICTORY_CULTURE: usize = scene("victory-culture");
    pub(crate) const VICTORY_SPACE: usize = scene("victory-space");
    pub(crate) const SPRITE_GAPS: usize = scene("sprite-gaps");
    pub(crate) const CAPTURE_CITY: usize = scene("capture-city");
    pub(crate) const RUINS: usize = scene("ruins");
    pub(crate) const SPECIAL_UNITS: usize = scene("special-units");
    pub(crate) const OUTBREAK: usize = scene("outbreak");
    pub(crate) const CITY_GOVERNOR: usize = scene("city-governor");
    pub(crate) const CITY_GOVERNOR_PRODUCTION: usize = scene("city-governor-production");
    pub(crate) const CELEBRATION: usize = scene("celebration");
    pub(crate) const ERA_SPLASH: usize = scene("era-splash");
    pub(crate) const WONDER_SPLASH: usize = scene("wonder-splash");
    pub(crate) const CITY_SHARED_TILES: usize = scene("city-shared-tiles");
    pub(crate) const RESEARCH_PROMPT: usize = scene("research-prompt");
    pub(crate) const RESEARCH_PROMPT_LIST: usize = scene("research-prompt-list");
    pub(crate) const PRODUCTION_PROMPT: usize = scene("production-prompt");
    pub(crate) const AUDIENCE_PROMPT: usize = scene("audience-prompt");
    pub(crate) const POPULATION_LIMIT_PROMPT: usize = scene("population-limit-prompt");
    pub(crate) const ADVANCE_FREE_PROMPT: usize = scene("advance-free-prompt");
    pub(crate) const ADVANCE_ACQUIRED_PROMPT: usize = scene("advance-acquired-prompt");
    pub(crate) const REVOLUTION_NEWS: usize = scene("revolution-news");
    pub(crate) const DISORDER_REPORT: usize = scene("disorder-report");
    pub(crate) const VILLAGE_NEWS: usize = scene("village-news");
    pub(crate) const VILLAGE_NEWS_ANCIENT: usize = scene("village-news-ancient");
    pub(crate) const HURRY_CONFIRM: usize = scene("hurry-confirm");
    pub(crate) const DECLARE_WAR_CONFIRM: usize = scene("declare-war-confirm");
    pub(crate) const ATTACK_CONFIRM: usize = scene("attack-confirm");
    pub(crate) const UPGRADE_CONFIRM: usize = scene("upgrade-confirm");
    pub(crate) const DISBAND_CONFIRM: usize = scene("disband-confirm");
    pub(crate) const SELL_CONFIRM: usize = scene("sell-confirm");
    pub(crate) const SWITCH_CONFIRM: usize = scene("switch-confirm");
    pub(crate) const ABANDON_CONFIRM: usize = scene("abandon-confirm");
    pub(crate) const CHANGE_PRODUCTION: usize = scene("change-production");
    pub(crate) const TERRAFORM_CONFIRM: usize = scene("terraform-confirm");
    pub(crate) const REPLACE_MINE_CONFIRM: usize = scene("replace-mine-confirm");
    pub(crate) const GOVERNOR_CONFIRM: usize = scene("governor-confirm");
    pub(crate) const QUIT_CONFIRM: usize = scene("quit-confirm");
    pub(crate) const RETIRE_CONFIRM: usize = scene("retire-confirm");
    pub(crate) const NONCOMBATANT_REFUSAL: usize = scene("noncombatant-refusal");
    pub(crate) const TREATY_NEXT_REMARK: usize = scene("treaty-next-remark");
    pub(crate) const NEW_GOVERNMENT_PROMPT: usize = scene("new-government-prompt");
    pub(crate) const WRITING_PROMPT: usize = scene("writing-prompt");
    pub(crate) const LUXURY_NEWS: usize = scene("luxury-news");
    pub(crate) const LOW_TREASURY_NEWS: usize = scene("low-treasury-news");
    pub(crate) const TRADE_EMBARGO: usize = scene("trade-embargo");
    pub(crate) const ALLIANCE_NEWS: usize = scene("alliance-news");
    pub(crate) const WONDER_NEWS: usize = scene("wonder-news");
    pub(crate) const WONDER_CHANGE_NEWS: usize = scene("wonder-change-news");
    pub(crate) const CIV_DESTROYED_NEWS: usize = scene("civ-destroyed-news");
    pub(crate) const LOST_LUXURY_NEWS: usize = scene("lost-luxury-news");
    pub(crate) const RESISTERS_NEWS: usize = scene("resisters-news");
    pub(crate) const WARMING_NEWS: usize = scene("warming-news");
    pub(crate) const NUKE_CAPTION: usize = scene("nuke-caption");
    pub(crate) const RIVAL_NUKE_NEWS: usize = scene("rival-nuke-news");
    pub(crate) const END_GAME_WIN: usize = scene("end-game-win");
    pub(crate) const END_GAME_LOSS: usize = scene("end-game-loss");
    pub(crate) const GOLDEN_AGE_NEWS: usize = scene("golden-age-news");
    pub(crate) const COLONY_NEWS: usize = scene("colony-news");
    pub(crate) const IRON_EXHAUSTED_NEWS: usize = scene("iron-exhausted-news");
    pub(crate) const RANSACK_NEWS: usize = scene("ransack-news");
    pub(crate) const NO_DIPLOMACY_NEWS: usize = scene("no-diplomacy-news");
}
/// Cloning preserves the complete RNG and campaign state. Fixtures are built
/// once and kept immutable; every scenario receives an independent clone.
pub(crate) struct UiReviewSources {
    initial: ClientSimulation,
    fixture: ClientSimulation,
    ids: (CityId, CityId),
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
        let band_height = (TILE_H * self.play.map_camera.zoom * 2.0).min(viewport.h);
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
        let baseline = if matches!(
            scene,
            scenes::WORLD
                | scenes::CAMPAIGN_CITY
                | scenes::CAMPAIGN_WORKED_TILES
                | scenes::CAMPAIGN_AFTER_TURN
                | scenes::RIVERS_GENERATED
                | scenes::NORTH_POLE
                | scenes::SOUTH_POLE
                | scenes::CAMPAIGN_INTRO
        ) {
            &sources.initial
        } else {
            &sources.fixture
        };
        *self = Game::from_client_simulation(baseline.fork_for_review());
        set_review_pointer(Some(vec2(-1.0, -1.0)));
        self.shell.preferences.autosave = false;
        self.presentation.ceremonies.fixed_rolls = true;
        if scene == scenes::WORLD {
            self.sim.review_fixture().reveal_all_tiles();
            self.play.map_camera.zoom = ZOOMED_OUT;
            self.focus_camera_on(
                self.sim.map_wrap().width() / 2,
                self.sim.map_wrap().height() / 2,
            );
            return;
        }
        if scene == scenes::CAMPAIGN_INTRO {
            self.screens.overlay = Overlay::Intro;
            return;
        }
        if scene == scenes::CIV3_CITY_SPRITES {
            self.sim.review_fixture().city_sprites();
            self.play.map_camera.zoom = 0.78;
            self.focus_camera_on(20, 24);
            return;
        }
        if matches!(
            scene,
            scenes::WORLD
                | scenes::CAMPAIGN_CITY
                | scenes::CAMPAIGN_WORKED_TILES
                | scenes::CAMPAIGN_AFTER_TURN
        ) {
            return;
        }
        let (city, _rival) = sources.ids;
        self.set_unit_selection(Vec::new(), None);
        match scene {
            scenes::LEADER_FORM_ARMY | scenes::ARMY_LOADED => {
                let id = if scene == scenes::ARMY_LOADED {
                    self.sim.review_fixture().loaded_army()
                } else {
                    self.sim.review_fixture().leader_army()
                };
                self.select_unit_group(vec![id], Some(id));
                self.focus_camera_on(10, 24);
                self.play.map_camera.zoom = 1.25;
                return;
            }
            scenes::AI_CITY_GARRISONS => {
                self.sim.review_fixture().ai_city_garrisons();
                self.play.map_camera.zoom = 0.65;
                self.focus_camera_on(21, 25);
                return;
            }
            scenes::BORDERS_FOG_CITIES => {
                self.sim.review_fixture().borders_fog_cities();
                self.play.map_camera.zoom = 0.65;
                self.focus_camera_on(22, 24);
                return;
            }
            scenes::CITY_UNITS | scenes::CITY_BUILDINGS | scenes::CITY_TILES | scenes::WORKLIST => {
                self.play.selection.city = Some(city);
                self.play.city_panel.worklist_page = (scene == scenes::WORKLIST).then_some(0);
            }
            scenes::HURRY_CONFIRM => {
                let mut fixture = self.sim.review_fixture();
                fixture.ruler("rome", crate::sim::Government::MONARCHY);
                fixture.settled();
                // Every advance is known, so the Warrior is obsolete.
                let worker = crate::sim::Production::Unit(crate::sim::UnitKind::Worker);
                self.sim.apply(crate::sim::Command::Produce(city, worker));
                self.play.selection.city = Some(city);
                self.ask_to_rush(city);
            }
            scenes::UPGRADE_CONFIRM | scenes::DISBAND_CONFIRM => {
                let (x, y) = self
                    .sim
                    .city_manager_view(city)
                    .map_or((0, 0), |view| (view.x, view.y));
                let upgrading = scene == scenes::UPGRADE_CONFIRM;
                let unit = if upgrading {
                    self.sim.review_fixture().warrior(x, y)
                } else {
                    self.sim.review_fixture().worker(x, y)
                };
                self.set_unit_selection(vec![unit], Some(unit));
                self.focus_camera_on(x, y);
                let offer = self
                    .sim
                    .unit_action_view(unit)
                    .and_then(|view| view.upgrade);
                match offer {
                    Some((target, price, _)) if upgrading => {
                        self.perform_action(UiAction::UpgradeUnit(target, price));
                    }
                    _ => self.perform_action(UiAction::Disband(None)),
                }
            }
            scenes::SWITCH_CONFIRM => {
                self.sim.review_fixture().shields(city, 24);
                self.play.selection.city = Some(city);
                let granary = crate::sim::Production::Building(crate::client::Building::GRANARY);
                self.perform_action(crate::client::UiAction::Produce(granary));
            }
            scenes::TERRAFORM_CONFIRM | scenes::REPLACE_MINE_CONFIRM => {
                let (x, y) = (22, 22);
                let worker = self.sim.review_fixture().busy_worker(x, y);
                self.set_unit_selection(vec![worker], Some(worker));
                self.focus_camera_on(x, y);
                if scene == scenes::REPLACE_MINE_CONFIRM {
                    self.sim.apply(crate::sim::Command::StopWork(worker));
                }
                self.order_work(worker, crate::sim::WorkKind::Mine);
            }
            scenes::GOVERNOR_CONFIRM => {
                self.sim.review_fixture().governed(city);
                self.play.selection.city = Some(city);
                let tile = self.sim.city_manager_view(city).and_then(|view| {
                    view.map_tiles
                        .iter()
                        .find(|tile| tile.worked && tile.can_assign)
                        .map(|tile| (tile.x, tile.y))
                });
                if let Some((x, y)) = tile {
                    self.perform_action(crate::client::UiAction::WorkCityTile(city, x, y));
                }
            }
            scenes::QUIT_CONFIRM | scenes::RETIRE_CONFIRM => {
                let request = if scene == scenes::QUIT_CONFIRM {
                    crate::client::AppRequest::Quit
                } else {
                    crate::client::AppRequest::Retire
                };
                self.screens.overlay = Overlay::Menu;
                self.shell.menu_page = crate::client::MenuPage::Confirm(request);
            }
            scenes::CHANGE_PRODUCTION => {
                let tile = self
                    .sim
                    .city_manager_view(city)
                    .map_or((0, 0), |view| (view.x, view.y));
                self.focus_camera_on(tile.0, tile.1);
                self.play.stack_menu = Some(crate::client::StackMenu {
                    position: crate::client::vec2(560.0, 300.0),
                    tile,
                    terrain_info: false,
                    units: Vec::new(),
                    city_id: Some(city),
                    scroll_offset: 0,
                    builds: Some(0),
                    left_builds: None,
                });
            }
            scenes::ABANDON_CONFIRM => {
                let other = self.sim.review_fixture().second_city();
                if let Some(view) = self.sim.city_manager_view(other) {
                    self.focus_camera_on(view.x, view.y);
                }
                self.perform_action(crate::client::UiAction::AbandonCity(other));
            }
            scenes::SELL_CONFIRM => {
                self.play.selection.city = Some(city);
                let building = self.sim.city_manager_view(city).and_then(|view| {
                    view.buildings
                        .iter()
                        .find(|row| row.sale_price.is_some())
                        .map(|row| row.building)
                });
                if let Some(building) = building {
                    self.perform_action(crate::client::UiAction::AskSellBuilding(building));
                }
            }
            scenes::ATTACK_CONFIRM | scenes::NONCOMBATANT_REFUSAL => {
                let (unit, target) = if scene == scenes::ATTACK_CONFIRM {
                    self.sim.review_fixture().peaceful_neighbour()
                } else {
                    self.sim.review_fixture().worker_beside_an_enemy()
                };
                // News is counted from here, as in a game under way.
                self.open_advisor_prompt();
                self.set_unit_selection(vec![unit], Some(unit));
                self.focus_camera_on(target.0, target.1);
                if let Some(direction) =
                    (0..8).find(|&step| self.sim.step_target(unit, step) == Some(target))
                {
                    self.move_selected(crate::sim::Command::MoveByDirection(unit, direction), unit);
                }
            }
            scenes::DECLARE_WAR_CONFIRM => {
                self.screens.overlay = Overlay::Diplomacy;
                self.ask_to_declare_war(1);
            }
            scenes::CITY_SHARED_TILES => {
                self.sim.review_fixture().shared_city_tiles(city);
                self.play.selection.city = Some(city);
            }
            scenes::RELIGION => {
                self.sim.review_fixture().religion(city);
                self.screens.overlay = Overlay::Religion;
                self.screens.religion.choice = 0;
            }
            scenes::GOVERNMENT => self.screens.overlay = Overlay::Government,
            scenes::DIPLOMACY => self.screens.overlay = Overlay::Diplomacy,
            scenes::FIRST_CONTACT | scenes::LEADER_DIPLOMACY => {
                self.sim.review_fixture().first_contact();
            }
            scenes::DIPLOMACY_NEGOTIATION => {
                self.sim.review_fixture().compensation_negotiation(1);
                self.screens.overlay = Overlay::Diplomacy;
                let pact = self
                    .sim
                    .diplomacy_meeting_view(1, None)
                    .and_then(|view| view.next_pact);
                let offer = TreatyOffer {
                    pact,
                    ..Default::default()
                };
                self.screens.diplomacy.page = DiplomacyPage::Table;
                self.set_table(1, offer);
            }
            scenes::RESOURCE_SHADOWS => {
                self.sim.review_fixture().resource_shadows();
                self.play.map_camera.zoom = 1.15;
            }
            scenes::TREATY_DRAFT => {
                self.screens.overlay = Overlay::Diplomacy;
                self.screens.diplomacy.page = DiplomacyPage::Table;
                self.set_table(1, TreatyOffer::default());
                self.screens.diplomacy.open = [Some(5), Some(3)];
            }
            scenes::TREATY_NEXT_REMARK => {
                self.screens.overlay = Overlay::Diplomacy;
                self.screens.diplomacy.page = DiplomacyPage::Table;
                self.set_table(1, TreatyOffer::default());
                self.perform_action(UiAction::NextRemark(1));
            }
            scenes::TREATY => {
                self.screens.overlay = Overlay::Diplomacy;
                let offer = self.sim.review_fixture().offer();
                self.screens.diplomacy.page = DiplomacyPage::Table;
                self.set_table(1, offer);
            }
            scenes::TRADE_ADVISOR => {
                self.sim.review_fixture().trade(false);
                self.screens.overlay = Overlay::Trade;
            }
            scenes::TRADE_EMBARGO => {
                self.sim.review_fixture().embargo_wanted();
                self.screens.overlay = Overlay::Trade;
            }
            scenes::NEW_GOVERNMENT_PROMPT => {
                // The review player already knows the advance; ask as if
                // it were new.
                self.queue_prompt(super::advisor_prompts::Prompt::NewGovernment {
                    government: crate::sim::Government::MONARCHY,
                });
                self.open_advisor_prompt();
                return;
            }
            scenes::WRITING_PROMPT => {
                self.sim.review_fixture().contacts();
                self.queue_prompt(super::advisor_prompts::Prompt::Embassies { rival: 1 });
                self.open_advisor_prompt();
                return;
            }
            scenes::LUXURY_NEWS | scenes::LOW_TREASURY_NEWS => {
                // News is counted from here, as in a game under way.
                self.open_advisor_prompt();
                if scene == scenes::LUXURY_NEWS {
                    self.sim.review_fixture().new_luxury();
                } else {
                    self.sim.review_fixture().low_treasury();
                }
                self.open_advisor_prompt();
                return;
            }
            scenes::ALLIANCE_NEWS
            | scenes::WONDER_NEWS
            | scenes::WONDER_CHANGE_NEWS
            | scenes::CIV_DESTROYED_NEWS
            | scenes::LOST_LUXURY_NEWS
            | scenes::RESISTERS_NEWS
            | scenes::RIVAL_NUKE_NEWS
            | scenes::GOLDEN_AGE_NEWS
            | scenes::COLONY_NEWS
            | scenes::IRON_EXHAUSTED_NEWS
            | scenes::RANSACK_NEWS
            | scenes::NO_DIPLOMACY_NEWS
            | scenes::WARMING_NEWS => {
                // News is counted from here, as in a game under way.
                self.open_advisor_prompt();
                self.presentation.ceremonies.prompts.clear();
                self.screens.overlay = Overlay::None;
                match scene {
                    scenes::ALLIANCE_NEWS => self.sim.review_fixture().alliance_against_us(),
                    scenes::CIV_DESTROYED_NEWS => self.sim.review_fixture().civ_destroyed(),
                    scenes::LOST_LUXURY_NEWS => self.sim.review_fixture().lost_luxury(),
                    scenes::RESISTERS_NEWS => self.sim.review_fixture().resisters(),
                    scenes::RIVAL_NUKE_NEWS => self.sim.review_fixture().rival_nuke_shot_down(),
                    scenes::GOLDEN_AGE_NEWS => self.sim.review_fixture().golden_age_begins(),
                    scenes::COLONY_NEWS => self.sim.review_fixture().colony_overrun(),
                    scenes::IRON_EXHAUSTED_NEWS => self.sim.review_fixture().iron_exhausted(),
                    scenes::RANSACK_NEWS => self.sim.review_fixture().barbarians_ransack(),
                    scenes::NO_DIPLOMACY_NEWS => self.sim.review_fixture().envoy_refused(),
                    scenes::WARMING_NEWS => self.sim.review_fixture().warming_and_airdrop(),
                    _ => self.sim.review_fixture().rival_wonder(),
                }
                if scene == scenes::WARMING_NEWS {
                    // The captions are held still for the picture.
                    let events = self.sim.take_presentation_event_views();
                    self.presentation.playback.review_reach_captions(&events);
                    self.presentation.caption_clock = Some(0.0);
                }
                self.open_advisor_prompt();
                if scene == scenes::WONDER_CHANGE_NEWS {
                    self.answer_prompt();
                    self.open_advisor_prompt();
                }
                return;
            }
            scenes::TRADE_ADVISOR_LONG => {
                self.sim.review_fixture().trade(true);
                self.screens.overlay = Overlay::Trade;
                self.screens.lists.trade_scroll = [2, 0, 0];
            }
            scenes::ADVISOR_DOMESTIC => self.perform_action(UiAction::ToggleCityList),
            scenes::ADVISOR_MILITARY => self.perform_action(UiAction::ToggleUnitList),
            scenes::ADVISOR_FOREIGN => self.perform_action(UiAction::ToggleForeignList),
            scenes::ADVISOR_CULTURE => self.perform_action(UiAction::ToggleCultureList),
            scenes::MAIN_MENU => self.perform_action(UiAction::ToggleMenu),
            scenes::PREFERENCES => self.perform_action(UiAction::MenuPage(MenuPage::Preferences)),
            scenes::PREFERENCES_SCROLL_SPEED => {
                self.perform_action(UiAction::MenuPage(MenuPage::Preferences));
                self.perform_action(UiAction::ToggleScrollSpeeds);
            }
            scenes::FOREIGN_TRADES | scenes::FOREIGN_DETAILS => {
                self.sim.review_fixture().trade(false);
                self.perform_action(UiAction::ToggleForeignList);
                self.perform_action(UiAction::ForeignTab(if scene == scenes::FOREIGN_TRADES {
                    ForeignTab::Trades
                } else {
                    ForeignTab::Details
                }));
                self.perform_action(UiAction::PickForeignLeader(1));
                self.sim.review_fixture().embassy(1);
            }
            scenes::HISTOGRAPH | scenes::HISTOGRAPH_POWER | scenes::VICTORY_STATUS => {
                self.sim.review_fixture().history();
                self.perform_action(UiAction::ToggleStandings);
                self.perform_action(UiAction::ShowStandings(match scene {
                    scenes::HISTOGRAPH => StandingsPage::Score,
                    scenes::HISTOGRAPH_POWER => StandingsPage::Power,
                    _ => StandingsPage::Victory,
                }));
            }
            scenes::DEMOGRAPHICS => {
                self.sim.review_fixture().great_cities();
                self.perform_action(UiAction::ToggleDemographics);
            }
            scenes::DEFEAT
            | scenes::VICTORY_DOMINATION
            | scenes::VICTORY_CULTURE
            | scenes::VICTORY_SPACE => {
                use crate::sim::VictoryKind;
                let kind = match scene {
                    scenes::DEFEAT | scenes::VICTORY_DOMINATION => VictoryKind::Domination,
                    scenes::VICTORY_CULTURE => VictoryKind::Culture,
                    _ => VictoryKind::Space,
                };
                self.sim
                    .review_fixture()
                    .verdict(kind, scene != scenes::DEFEAT);
                self.screens.overlay = Overlay::Verdict;
            }
            scenes::END_GAME_WIN | scenes::END_GAME_LOSS => {
                self.sim.review_fixture().verdict(
                    crate::sim::VictoryKind::Conquest,
                    scene == scenes::END_GAME_WIN,
                );
                self.screens.overlay = Overlay::EndGame;
            }
            scenes::RANKING | scenes::RANKING_LOW => {
                self.sim.review_fixture().finished(scene == scenes::RANKING);
                self.screens.overlay = Overlay::Ranking;
                self.presentation.ceremonies.ranking_opened = get_time() - 100.0;
            }
            scenes::SAVE_GAME => {
                self.open_save_dialog();
            }
            scenes::LOAD_GAME | scenes::SAVED_GAME => {
                // A made-up folder, so the player's own saves stay out of it.
                let dir = std::env::temp_dir().join("civcraft-ui-review-saves");
                let _ = std::fs::remove_dir_all(&dir);
                let _ = std::fs::create_dir_all(&dir);
                for year in 0..13 {
                    let name = format!("Caesar of the Romans, {} BC.save", 4000 - year * 50);
                    let _ = self.sim.save_campaign(&dir.join(name));
                }
                let mut dialog = super::saves::SaveDialog::loading(&dir);
                if scene == scenes::SAVED_GAME {
                    dialog.accept();
                }
                self.shell.save_dialog = Some(dialog);
                self.screens.overlay = Overlay::Saves;
            }
            scenes::UN_OFFER | scenes::UN_BALLOT | scenes::UN_RESULTS => {
                let stage = match scene {
                    scenes::UN_OFFER => 0,
                    scenes::UN_BALLOT => 1,
                    _ => 2,
                };
                self.sim.review_fixture().election(stage);
                self.screens.overlay = Overlay::Election;
            }
            scenes::ESPIONAGE => {
                self.sim.review_fixture().trade(false);
                self.sim.review_fixture().embassy(1);
                self.perform_action(UiAction::ToggleEspionage);
            }
            scenes::RESEARCH => {
                self.screens.overlay = Overlay::Research;
                self.center_research();
            }
            scenes::RESEARCH_ADVICE => {
                // The pointer rests on Bronze Working, so the advisor speaks of it.
                self.screens.overlay = Overlay::Research;
                self.center_research();
                self.screens.research_screen.age = 0;
                if let Some(card) = (self.screens.research_tree.cards.iter())
                    .find(|card| card.tech == crate::rules::Tech::BRONZE_WORKING)
                {
                    let rect = card.fitted(0).1;
                    set_review_pointer(Some(super::ui::screen_origin() + rect.center()));
                }
            }
            scenes::SPACESHIP => {
                self.sim.review_fixture().spaceship();
                self.screens.overlay = Overlay::Spaceship;
            }
            scenes::WORKER_ACTIONS => {
                self.play.selection.unit = self
                    .sim
                    .review_state()
                    .units()
                    .iter()
                    .find(|u| u.owner == HUMAN && u.kind == UnitKind::Worker)
                    .map(|u| u.unit_id());
            }
            scenes::TOUCHING_BORDERS => {
                self.sim.review_fixture().touching_borders();
                self.play.map_camera.zoom = 1.0;
            }
            scenes::RIVERS_SIX_DIRECTIONS | scenes::RIVERS_FOGGED => {
                self.sim
                    .review_fixture()
                    .rivers(scene == scenes::RIVERS_FOGGED);
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
            }
            scenes::TERRAIN_BLENDING | scenes::MAP_LAYERS => {
                self.sim
                    .review_fixture()
                    .terrain_layers(scene == scenes::MAP_LAYERS);
                if scene == scenes::TERRAIN_BLENDING {
                    self.sim.review_fixture().terrain_biomes();
                }
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
            }
            scenes::ICE_TRANSITIONS => {
                self.sim.review_fixture().ice_transitions();
                self.play.map_camera.zoom = 1.0;
                self.focus_camera_on(20, 24);
                return;
            }
            scenes::ERA_SPLASH => {
                self.sim.review_fixture().modern_era();
                self.presentation.ceremonies.seen_era = crate::rules::TechEra::Industrial;
                return;
            }
            scenes::RESEARCH_PROMPT | scenes::RESEARCH_PROMPT_LIST => {
                self.sim.review_fixture().opening_research();
                self.ask_first_research();
                self.open_advisor_prompt();
                self.presentation.ceremonies.prompt.open = scene == scenes::RESEARCH_PROMPT_LIST;
                return;
            }
            scenes::POPULATION_LIMIT_PROMPT => {
                // The fixture city is asked about whichever cap building it
                // still lacks.
                let city = sources.ids.0;
                for building in [
                    crate::rules::Building::AQUEDUCT,
                    crate::rules::Building::HOSPITAL,
                ] {
                    self.queue_prompt(super::advisor_prompts::Prompt::PopulationLimit {
                        city,
                        building,
                    });
                }
                self.open_advisor_prompt();
                return;
            }
            scenes::PRODUCTION_PROMPT => {
                let city = sources.ids.0;
                self.queue_prompt(super::advisor_prompts::Prompt::Production {
                    city,
                    built: "Granary",
                });
                self.open_advisor_prompt();
                return;
            }
            scenes::ADVANCE_FREE_PROMPT | scenes::ADVANCE_ACQUIRED_PROMPT => {
                self.sim.review_fixture().opening_research();
                let from = if scene == scenes::ADVANCE_FREE_PROMPT {
                    Vec::new()
                } else {
                    vec![1, 2]
                };
                self.queue_prompt(super::advisor_prompts::Prompt::AdvanceGained {
                    tech: crate::rules::Tech::POTTERY,
                    from,
                });
                self.open_advisor_prompt();
                return;
            }
            scenes::REVOLUTION_NEWS => {
                self.sim.review_fixture().modern_era();
                // Older news stays quiet; the revolution is new.
                self.open_advisor_prompt();
                self.presentation.ceremonies.prompts.clear();
                self.screens.overlay = Overlay::None;
                self.sim.apply(crate::sim::Command::Revolution);
                self.open_advisor_prompt();
                return;
            }
            scenes::VILLAGE_NEWS | scenes::VILLAGE_NEWS_ANCIENT => {
                if scene == scenes::VILLAGE_NEWS_ANCIENT {
                    // The advisor's portrait follows the era.
                    self.sim.review_fixture().opening_research();
                }
                // Older news stays quiet; the village is new.
                self.open_advisor_prompt();
                self.presentation.ceremonies.prompts.clear();
                self.screens.overlay = Overlay::None;
                self.sim.review_fixture().village_gold();
                self.open_advisor_prompt();
                return;
            }
            scenes::DISORDER_REPORT => {
                let city = sources.ids.0;
                let name = self.sim.city_name_view(city).unwrap_or_default();
                self.presentation.ceremonies.city_notices.push_back(
                    super::city_notices::CityNotice {
                        words: format!("Civil disorder has broken out in {name}."),
                        mood: super::script_text::ANGRY,
                        disorder: Some((city, name)),
                    },
                );
                self.open_city_notice();
                return;
            }
            scenes::AUDIENCE_PROMPT => {
                self.sim.review_fixture().proposal_from(1);
                self.ask_audience(1);
                return;
            }
            scenes::WONDER_SPLASH => {
                let city = sources.ids.0;
                self.presentation.ceremonies.wonder_splashes.push_back(
                    super::wonder_splash::Completion {
                        city,
                        city_name: self.sim.city_name_view(city).unwrap_or_default(),
                        wonder: "Hanging Gardens",
                    },
                );
                return;
            }
            scenes::CELEBRATION => {
                self.sim.review_fixture().celebrations();
                self.play.map_camera.zoom = 1.35;
                return;
            }
            scenes::SPECIAL_UNITS => {
                self.sim.review_fixture().special_units();
                self.play.map_camera.zoom = 2.0;
                self.focus_camera_on(20, 24);
                return;
            }
            scenes::CITY_GOVERNOR => {
                self.play.selection.city = Some(sources.ids.0);
                self.perform_action(UiAction::CityGovernorPage);
                self.perform_action(UiAction::GovernorList(Some((
                    crate::sim::GovernorSetting::General(crate::sim::GeneralOrder::ManageMoods),
                    false,
                ))));
                return;
            }
            scenes::CITY_GOVERNOR_PRODUCTION => {
                self.play.selection.city = Some(sources.ids.0);
                self.perform_action(UiAction::CityGovernorPage);
                self.perform_action(UiAction::GovernorTab(true));
                self.perform_action(UiAction::GovernorList(Some((
                    crate::sim::GovernorSetting::Produce(crate::sim::ProductionKind::Artillery),
                    true,
                ))));
                return;
            }
            scenes::OUTBREAK => {
                self.sim.review_fixture().outbreak();
                self.play.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                self.screens.overlay = Overlay::Outbreak;
                self.presentation.ceremonies.outbreak_choice = 1;
                return;
            }
            scenes::CAPTURE_CITY | scenes::RUINS => {
                self.sim.review_fixture().captured_city();
                self.play.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                if scene == scenes::CAPTURE_CITY {
                    self.screens.overlay = Overlay::Capture;
                }
                return;
            }
            scenes::SPRITE_GAPS => {
                self.sim.review_fixture().sprite_gaps();
                self.play.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                return;
            }
            scenes::IMPROVEMENTS => {
                self.sim.review_fixture().improvements();
                self.play.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                return;
            }
            scenes::CIV3_WATER_DEPTHS => {
                self.sim.review_fixture().water_depth_scene();
                self.play.map_camera.zoom = 1.35;
                self.focus_camera_on(20, 24);
                return;
            }
            scenes::TERRAIN_SEAMS_SMALL
            | scenes::TERRAIN_SEAMS_DEFAULT
            | scenes::TERRAIN_SEAMS_LARGE => {
                self.sim.review_fixture().terrain_seams();
                self.play.map_camera.zoom = match scene {
                    scenes::TERRAIN_SEAMS_SMALL => 0.625,
                    scenes::TERRAIN_SEAMS_DEFAULT => 0.82,
                    _ => 1.35,
                };
                self.focus_camera_on(20, 24);
                self.play.map_camera.position += vec2(0.137, 0.213);
                return;
            }
            scenes::NORTH_POLE | scenes::SOUTH_POLE => {
                self.sim.review_fixture().reveal_all_tiles();
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(
                    self.sim.map_wrap().width() / 2,
                    if scene == scenes::NORTH_POLE {
                        0
                    } else {
                        self.sim.map_wrap().height() - 1
                    },
                );
                return;
            }
            scenes::WRAP_SEAM => {
                self.play.selection.unit = Some(self.sim.review_fixture().wrap_seam());
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(12, 0);
                return;
            }
            scenes::REMEMBERED_MAP => {
                let (_, focus) = self.sim.review_fixture().observed_map();
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(focus.0, focus.1);
                return;
            }
            scenes::LOST_CITIES => {
                self.sim.review_fixture().lost_cities();
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(20, 24);
                return;
            }
            scenes::GOTO_PREVIEW => {
                let (id, target) = self.sim.review_fixture().route_setup();
                self.play.selection.unit = Some(id);
                self.play.targeting = TargetingMode::Goto;
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
                self.focus_camera_on(20, 24);
                let point = self.world_screen_position(target.0, target.1);
                set_review_pointer(Some(point));
                return;
            }
            scenes::FOG_TRANSITIONS => {
                let unit = self.sim.review_fixture().fog();
                self.play.selection.unit = Some(unit);
                self.play.map_camera.zoom = if Self::viewport_rect().w < 760.0 {
                    0.55
                } else {
                    0.7
                };
            }
            scenes::ARMY_ATTACK_SWORDSMAN
            | scenes::ARMY_ATTACK_HORSEMAN
            | scenes::ARMY_ATTACK_SPEARMAN
            | scenes::ARMY_DEFEND_SWORDSMAN
            | scenes::ARMY_DEFEND_SPEARMAN
            | scenes::ARMY_DEFEND_HORSEMAN => {
                let attacking = matches!(
                    scene,
                    scenes::ARMY_ATTACK_SWORDSMAN
                        | scenes::ARMY_ATTACK_HORSEMAN
                        | scenes::ARMY_ATTACK_SPEARMAN
                );
                let (unit, _, _) = self.sim.review_fixture().army_combat_setup(attacking);
                self.select_unit_group(vec![unit], Some(unit));
                self.presentation.playback.review_progress = Some(0.0);
                self.play.map_camera.zoom = 1.35;
            }
            scenes::AIR_BOMBARD | scenes::AIR_SAM_INTERCEPT => {
                let (unit, target) = self
                    .sim
                    .review_fixture()
                    .air_combat_setup(scene == scenes::AIR_SAM_INTERCEPT);
                self.select_unit_group(vec![unit], Some(unit));
                self.presentation.playback.review_progress = Some(0.0);
                self.play.map_camera.zoom = 1.25;
                self.focus_camera_on((20 + target.0) / 2, target.1);
                return;
            }
            scenes::NUKE_DETONATION
            | scenes::NUKE_SDI_INTERCEPT
            | scenes::NUKE_FALLOUT
            | scenes::NUKE_CAPTION => {
                let (unit, target) = self.sim.review_fixture().nuclear_setup(matches!(
                    scene,
                    scenes::NUKE_SDI_INTERCEPT | scenes::NUKE_CAPTION
                ));
                self.select_unit_group(vec![unit], Some(unit));
                self.presentation.playback.review_progress = Some(0.0);
                self.play.map_camera.zoom = 1.15;
                self.focus_camera_on(target.0, target.1);
                return;
            }
            scenes::UNIT_MOVEMENT
            | scenes::CITY_COMBAT
            | scenes::CITY_COMBAT_EXPLOSION
            | scenes::COMBAT_ANIMATION_FRAMES => {
                let (unit, _) = self
                    .sim
                    .review_fixture()
                    .animation_setup(scene != scenes::UNIT_MOVEMENT);
                self.play.selection.unit = Some(unit);
                self.presentation.playback.review_progress =
                    Some(if scene == scenes::CITY_COMBAT_EXPLOSION {
                        0.999
                    } else if scene == scenes::COMBAT_ANIMATION_FRAMES {
                        0.0
                    } else {
                        0.5
                    });
                self.play.map_camera.zoom = 1.35;
            }
            scenes::CITY_APPEARANCE => {
                self.sim.review_fixture().city_appearance();
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
            }
            scenes::UNIT_STATUS => {
                self.sim.review_fixture().unit_status();
                self.play.map_camera.zoom = Self::ui_review_map_zoom();
            }
            scenes::CITY_GARRISON_IDLE | scenes::CITY_GARRISON_SELECTED => {
                self.play.map_camera.zoom = 1.5;
                if scene == scenes::CITY_GARRISON_SELECTED {
                    self.play.selection.unit = self
                        .sim
                        .review_state()
                        .units()
                        .iter()
                        .find(|u| u.owner == HUMAN && u.kind == UnitKind::Worker)
                        .map(|u| u.unit_id());
                }
            }
            scenes::RIVERS_GENERATED => {
                let (x, y) = self
                    .sim
                    .review_fixture()
                    .generated_river_focus()
                    .expect("generated river example");
                self.focus_camera_on(x, y);
                self.play.map_camera.zoom = 1.15;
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
                UiAction::WorkCityTile(CityId::new(1), 2, 3),
            ),
            (Rect::new(0.0, 0.0, 20.0, 20.0), UiAction::CloseCity),
        ];
        assert!(matches!(
            Game::ui_action_at(vec2(48.0, 24.0), &buttons),
            Some(UiAction::WorkCityTile(city, 2, 3)) if city == CityId::new(1)
        ));
        assert!(matches!(
            Game::ui_action_at(vec2(1.0, 1.0), &buttons),
            Some(UiAction::CloseCity)
        ));
        assert!(Game::ui_action_at(vec2(200.0, 200.0), &buttons).is_none());
    }
    #[test]
    fn one_scenario_cannot_mutate_its_baseline_or_another_scenario() {
        let initial = Simulation::new(crate::test_support::seeded_map());
        let sources = UiReviewSources::new(&ClientSimulation::from_simulation(initial.clone()));
        let mut a = Game::from_simulation(initial.clone());
        let mut b = Game::from_simulation(initial);
        a.prepare_ui_review(scenes::CAMPAIGN_AFTER_TURN, &sources);
        b.prepare_ui_review(scenes::CAMPAIGN_AFTER_TURN, &sources);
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
        let sources = UiReviewSources::new(&ClientSimulation::from_simulation(initial.clone()));
        let mut game = Game::from_simulation(initial);
        game.prepare_ui_review(scenes::WORLD, &sources);
        assert!((0..game.sim.map_wrap().height()).all(|y| {
            (0..game.sim.map_wrap().width()).all(|x| {
                let tile = game.sim.render_tile_view(x, y);
                tile.seen && tile.visible
            })
        }));
        assert_eq!(game.play.map_camera.zoom, ZOOMED_OUT);
    }
}
