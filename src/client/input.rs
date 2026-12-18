//! Keyboard and pointer input handling for the active game screen.

use super::{
    AppRequest, Command, Game, HUMAN, KeyCode, LeftMapPress, MAP_W, MenuPage, MouseButton, Overlay,
    Rect, StackMenu, TILE_H, TILE_W, TargetingMode, UiAction, Vec2, WorkKind, ZOOMED_IN,
    ZOOMED_OUT, diamond_projection, is_key_down, is_key_pressed, is_mouse_button_down,
    is_mouse_button_pressed, is_mouse_button_released, map_view, mouse_position, mouse_wheel,
    native_to_map, preferences_screen, screen_height, screen_width, ui_pointer, vec2,
};
use crate::sim::{Base, UnitActionView, UnitId};

/// Modifier requirement for a keyboard binding.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyMod {
    Any,
    Plain,
    Shift,
    Ctrl,
    CtrlShift,
}

impl KeyMod {
    const fn matches(self, ctrl: bool, shift: bool) -> bool {
        match self {
            Self::Any => true,
            Self::Plain => !ctrl && !shift,
            Self::Shift => !ctrl && shift,
            Self::Ctrl => ctrl && !shift,
            Self::CtrlShift => ctrl && shift,
        }
    }
}

struct UnitViewBinding {
    mods: KeyMod,
    key: KeyCode,
    action: fn(&UnitActionView) -> Option<UiAction>,
}

fn base_work(view: &UnitActionView, wanted: fn(Base) -> bool) -> Option<UiAction> {
    view.base_work
        .iter()
        .copied()
        .find(|&base| wanted(base))
        .map(|base| UiAction::TerrainWork(WorkKind::BuildBase(base)))
}

const UNIT_VIEW_BINDINGS: &[UnitViewBinding] = &[
    UnitViewBinding {
        mods: KeyMod::Ctrl,
        key: KeyCode::F,
        action: |v| base_work(v, Base::has_fortress),
    },
    UnitViewBinding {
        mods: KeyMod::Ctrl,
        key: KeyCode::T,
        action: |v| base_work(v, |b| b == Base::RadarTower),
    },
    UnitViewBinding {
        mods: KeyMod::Ctrl,
        key: KeyCode::O,
        action: |v| base_work(v, |b| b == Base::Outpost),
    },
    UnitViewBinding {
        mods: KeyMod::CtrlShift,
        key: KeyCode::A,
        action: |v| base_work(v, |b| b == Base::Airfield),
    },
    UnitViewBinding {
        mods: KeyMod::Ctrl,
        key: KeyCode::H,
        action: |v| {
            v.cities
                .iter()
                .find(|city| city.can_complete_production)
                .map(|city| UiAction::CompleteProduction(city.id))
        },
    },
    UnitViewBinding {
        mods: KeyMod::Ctrl,
        key: KeyCode::R,
        action: |v| v.can_connect.then_some(UiAction::BeginConnect),
    },
    UnitViewBinding {
        mods: KeyMod::Ctrl,
        key: KeyCode::B,
        action: |v| (v.colony_action == Some(true)).then_some(UiAction::Colony),
    },
    UnitViewBinding {
        mods: KeyMod::Shift,
        key: KeyCode::C,
        action: |v| {
            (v.work_left == 0)
                .then(|| {
                    v.clean_targets
                        .first()
                        .copied()
                        .map(|target| UiAction::TerrainWork(WorkKind::Clean(target)))
                        .or_else(|| {
                            v.terrain_work
                                .contains(&WorkKind::Cultivate)
                                .then_some(UiAction::TerrainWork(WorkKind::Cultivate))
                        })
                })
                .flatten()
        },
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::U,
        action: |v| {
            v.upgrade
                .and_then(|(target, price, ok)| ok.then_some(UiAction::UpgradeUnit(target, price)))
        },
    },
    UnitViewBinding {
        mods: KeyMod::Any,
        key: KeyCode::B,
        action: |v| {
            if v.bombard {
                Some(UiAction::BeginBombard)
            } else if v.form_army {
                Some(UiAction::FormArmy)
            } else if v.colony_action == Some(true) {
                Some(UiAction::Colony)
            } else if v.found_city == Some(true) {
                Some(UiAction::FoundCity)
            } else {
                None
            }
        },
    },
    UnitViewBinding {
        mods: KeyMod::Shift,
        key: KeyCode::R,
        action: |v| {
            if v.rebase {
                Some(UiAction::BeginRebase)
            } else if v.road_action == Some(true) {
                Some(UiAction::Road)
            } else {
                None
            }
        },
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::R,
        action: |v| {
            if v.recon {
                Some(UiAction::BeginRecon)
            } else if v.road_action == Some(true) {
                Some(UiAction::Road)
            } else {
                None
            }
        },
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::I,
        action: |v| (v.irrigation_action == Some(true)).then_some(UiAction::Irrigate),
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::N,
        action: |v| {
            (v.work_left == 0 && v.terrain_work.contains(&WorkKind::Plant))
                .then_some(UiAction::TerrainWork(WorkKind::Plant))
        },
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::M,
        action: |v| (v.mine_action == Some(true)).then_some(UiAction::Mine),
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::F,
        action: |v| v.fortify.then_some(UiAction::Fortify),
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::L,
        action: |v| v.transport_action.map(|_| UiAction::BoardOrDeboard),
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::P,
        action: |v| {
            (v.work_left == 0)
                .then(|| {
                    v.pillage_targets
                        .first()
                        .copied()
                        .map(|target| UiAction::TerrainWork(WorkKind::Pillage(target)))
                })
                .flatten()
        },
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::A,
        action: |v| {
            if v.paradrop {
                Some(UiAction::BeginParadrop)
            } else if v.automate && !v.automate_explores {
                Some(UiAction::Automate)
            } else {
                None
            }
        },
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::E,
        action: |v| (v.automate && v.automate_explores).then_some(UiAction::Automate),
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::S,
        action: |v| v.air_superiority.then_some(UiAction::AirSuperiority),
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::T,
        action: |v| {
            let mut city_targets = v.cities.iter().filter(|city| city.can_airlift);
            match (
                city_targets.next(),
                city_targets.next(),
                v.airlift_airfields.as_slice(),
            ) {
                (Some(city), None, []) => Some(UiAction::Airlift(city.id)),
                (None, None, [((x, y), _)]) => Some(UiAction::AirliftToAirfield(*x, *y)),
                _ => None,
            }
        },
    },
    UnitViewBinding {
        mods: KeyMod::Plain,
        key: KeyCode::D,
        action: |v| v.can_disband.then_some(UiAction::Disband(None)),
    },
];

/// Mouse-drag and press state carried between frames on the map.
#[derive(Default)]
pub(super) struct PointerState {
    pub(super) dragging: bool,
    pub(super) drag_last: Vec2,
    pub(super) left_press: Option<LeftMapPress>,
    pub(super) goto_drag_unit: Option<UnitId>,
    /// When a held Shift+arrow next pans the map again; none while no arrow is held.
    pub(super) pan_repeat_at: Option<f64>,
    /// Whether a left press that began on the minimap is still being held, dragging the view.
    pub(super) minimap_drag: bool,
}

/// How long a held Shift+arrow waits before it starts repeating, and the gap between repeats.
const PAN_REPEAT_DELAY: f64 = 0.35;
const PAN_REPEAT_INTERVAL: f64 = 0.08;

/// Whether the camera pans this frame. A fresh press pans at once and a held
/// key repeats after a short delay; releasing the key resets the timer.
fn pan_due(repeat_at: &mut Option<f64>, now: f64, pressed: bool, held: bool) -> bool {
    if pressed {
        *repeat_at = Some(now + PAN_REPEAT_DELAY);
        return true;
    }
    match *repeat_at {
        Some(at) if held && now >= at => {
            *repeat_at = Some(now + PAN_REPEAT_INTERVAL);
            true
        }
        Some(_) if held => false,
        _ => {
            *repeat_at = None;
            false
        }
    }
}

impl PointerState {
    /// Dragging with the middle button pans `camera`; true when it moved and
    /// needs keeping inside the map.
    fn pan(&mut self, mouse: Vec2, camera: &mut super::game_state::MapCamera) -> bool {
        let mut moved = false;
        if is_mouse_button_pressed(MouseButton::Middle) {
            self.dragging = true;
            self.drag_last = mouse;
        }
        if self.dragging && is_mouse_button_down(MouseButton::Middle) {
            let delta = mouse - self.drag_last;
            let a = delta.x / (TILE_W * 0.5 * camera.zoom);
            let b = delta.y / (TILE_H * 0.5 * camera.zoom);
            camera.position.x -= (a + b) * 0.5;
            camera.position.y -= (b - a) * 0.5;
            moved = true;
            self.drag_last = mouse;
        }
        if is_mouse_button_released(MouseButton::Middle) {
            self.dragging = false;
        }
        moved
    }

    /// Follows a left press: arms a goto drag once the pointer has moved off
    /// the pressed unit, and on release hands back the press and the dragged unit.
    fn release_left_press(&mut self, mouse: Vec2) -> Option<(LeftMapPress, Option<UnitId>)> {
        let press = self.left_press.as_ref()?;
        if is_mouse_button_down(MouseButton::Left)
            && press.unit_id.is_some()
            && (mouse - press.screen).length() > 8.0
        {
            self.goto_drag_unit = press.unit_id;
        }
        if !is_mouse_button_released(MouseButton::Left) {
            return None;
        }
        let press = self.left_press.take()?;
        Some((press, self.goto_drag_unit.take()))
    }
}

/// Civ III ends the turn on Shift+Enter at any time, and on Enter or Space
/// when no unit or city is awaiting input.
fn end_turn_hotkey(enter: bool, space: bool, shift: bool, control: bool, turn_ready: bool) -> bool {
    if control {
        return false;
    }
    (enter && (shift || turn_ready)) || (space && !shift && turn_ready)
}

impl Game {
    pub(crate) fn handle_keyboard(&mut self) {
        if self.turn_busy() {
            return;
        }
        if self.controls_locked() {
            if is_key_pressed(KeyCode::Escape) {
                self.skip_events();
            } else if is_key_pressed(KeyCode::Space) {
                self.skip_event();
            }
            return;
        }
        if self.handle_screen_keys() {
            return;
        }
        let shift_down = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if self.handle_unit_hotkeys(shift_down) {
            return;
        }
        if shift_down && self.pan_camera_with_arrows() {
            return;
        }
        if !shift_down {
            self.play.pointer.pan_repeat_at = None;
        }
        if let (Some(id), Some(direction)) =
            (self.play.selection.active_unit(), Self::direction_key())
        {
            self.move_selected(Command::MoveByDirection(id, direction), id);
        }
    }

    /// Keys for dialogs, overlays and global shortcuts. Returns true when the
    /// key press was consumed, so the map and unit keys must not see it.
    fn handle_screen_keys(&mut self) -> bool {
        // Typing a name must not set off the game's own keys.
        if self.screens.overlay == Overlay::Saves {
            let asked = self
                .shell
                .save_dialog
                .as_mut()
                .and_then(|dialog| dialog.read_keys());
            if let Some(action) = asked {
                self.perform_action(action);
            }
            return true;
        }
        if self.shell.save_dialog.is_some() {
            self.shell.save_dialog = None;
        }
        if self.screens.overlay == Overlay::Intro {
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Escape) {
                self.perform_action(UiAction::DismissIntro);
            }
            return true;
        }
        // Function keys that open a list screen; the earlier entry wins when two land together.
        const LIST_KEYS: [(KeyCode, UiAction); 7] = [
            (KeyCode::F1, UiAction::ToggleCityList),
            (KeyCode::F2, UiAction::ToggleTradeList),
            (KeyCode::F3, UiAction::ToggleUnitList),
            (KeyCode::F4, UiAction::ToggleForeignList),
            (KeyCode::F5, UiAction::ToggleCultureList),
            (KeyCode::F8, UiAction::ToggleStandings),
            (KeyCode::F11, UiAction::ToggleDemographics),
        ];
        if let Some((_, action)) = LIST_KEYS.iter().find(|(key, _)| is_key_pressed(*key)) {
            self.perform_action(action.clone());
            return true;
        }
        if is_key_pressed(KeyCode::F6) {
            self.perform_action(if self.screens.overlay == Overlay::Research {
                UiAction::CloseResearch
            } else {
                UiAction::OpenResearch
            });
            return true;
        }
        let command = [
            KeyCode::LeftControl,
            KeyCode::RightControl,
            KeyCode::LeftSuper,
            KeyCode::RightSuper,
        ]
        .into_iter()
        .any(is_key_down);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if command {
            const COMMAND_KEYS: [(bool, KeyCode, UiAction); 6] = [
                (false, KeyCode::S, UiAction::SaveGame),
                (false, KeyCode::L, UiAction::LoadGame),
                (false, KeyCode::P, UiAction::MenuPage(MenuPage::Preferences)),
                (
                    false,
                    KeyCode::M,
                    UiAction::MenuPage(MenuPage::Confirm(AppRequest::MainMenu)),
                ),
                (
                    true,
                    KeyCode::Q,
                    UiAction::MenuPage(MenuPage::Confirm(AppRequest::NewGame)),
                ),
                (
                    false,
                    KeyCode::Q,
                    UiAction::MenuPage(MenuPage::Confirm(AppRequest::Retire)),
                ),
            ];
            if let Some((_, _, action)) = COMMAND_KEYS
                .iter()
                .find(|(req_shift, key, _)| *req_shift == shift && is_key_pressed(*key))
            {
                self.perform_action(action.clone());
                return true;
            }
        }
        if is_key_pressed(KeyCode::F10)
            && self
                .sim
                .top_bar_view(HUMAN)
                .is_some_and(|view| view.spaceship_status.is_some())
        {
            self.perform_action(UiAction::ToggleSpaceship);
            return true;
        }
        if self.screens.overlay == Overlay::Menu {
            self.handle_menu_keys();
            return true;
        }
        if !command && shift {
            const SHIFT_SCREEN_KEYS: [(KeyCode, UiAction); 2] = [
                (KeyCode::D, UiAction::ToggleDiplomacy),
                (KeyCode::G, UiAction::ToggleGovernment),
            ];
            if let Some((_, action)) = SHIFT_SCREEN_KEYS
                .iter()
                .find(|(key, _)| is_key_pressed(*key))
            {
                self.perform_action(action.clone());
                return true;
            }
            if is_key_pressed(KeyCode::E) {
                if self.sim.has_espionage_rivals() {
                    self.perform_action(UiAction::ToggleEspionage);
                }
                return true;
            }
        }
        // The map stays lit behind these, but its keys must not reach it.
        let (enter, escape) = (
            is_key_pressed(KeyCode::Enter),
            is_key_pressed(KeyCode::Escape),
        );
        let step =
            i32::from(is_key_pressed(KeyCode::Down)) - i32::from(is_key_pressed(KeyCode::Up));
        match self.screens.overlay {
            Overlay::EraSplash => {
                self.era_splash_keys(enter, escape);
                return true;
            }
            Overlay::WonderSplash => {
                self.wonder_splash_keys(enter, escape);
                return true;
            }
            Overlay::EndGame => {
                self.end_game_keys(enter, escape);
                return true;
            }
            Overlay::Celebration => {
                self.celebration_keys(enter, escape);
                return true;
            }
            Overlay::AdvisorPrompt => {
                self.prompt_keys(enter, escape, step, mouse_wheel().1);
                return true;
            }
            Overlay::Confirm => {
                self.confirm_keys(enter, escape, step);
                return true;
            }
            Overlay::CityNotice => {
                self.city_notice_keys(enter, escape);
                return true;
            }
            _ => {}
        }
        if self.screens.overlay.is_council() {
            if is_key_pressed(KeyCode::Escape) {
                if self.screens.diplomacy.amount.take().is_some() || self.answering_demand() {
                    return true;
                }
                self.screens.overlay = Overlay::None;
            }
            return true;
        }
        if self.screens.overlay.hides_map() {
            if is_key_pressed(KeyCode::Enter) && self.screens.overlay == Overlay::Verdict {
                self.perform_action(UiAction::CloseVerdict);
            }
            if is_key_pressed(KeyCode::Escape) {
                // Closing it any other way would only bring it up again.
                if self.screens.overlay == Overlay::Verdict {
                    self.perform_action(UiAction::CloseVerdict);
                }
                if self.screens.overlay == Overlay::Ranking {
                    self.perform_action(UiAction::CloseRanking);
                }
                self.screens.overlay = Overlay::None;
            }
            return true;
        }
        if self.play.stack_menu.is_some() {
            if is_key_pressed(KeyCode::Escape) {
                self.play.stack_menu = None;
            }
            return true;
        }
        self.play.city_panel.pending_city_view.is_some()
    }

    /// Camera, order and terrain-work hotkeys. Returns true when the press
    /// ended the frame's input (end turn).
    fn handle_unit_hotkeys(&mut self, shift_down: bool) -> bool {
        let control = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let turn_ready =
            self.play.selection.active_unit().is_none() && self.play.selection.city.is_none();
        if end_turn_hotkey(
            is_key_pressed(KeyCode::Enter),
            is_key_pressed(KeyCode::Space),
            shift_down,
            control,
            turn_ready,
        ) {
            self.perform_action(UiAction::EndTurn);
            return true;
        }
        if shift_down
            && !control
            && is_key_pressed(KeyCode::U)
            && let Some(unit) = self.play.selection.active_unit()
        {
            self.ask_to_upgrade_all(unit);
            return true;
        }

        if let Some(view) = self.active_unit_view()
            && let Some(action) = UNIT_VIEW_BINDINGS.iter().find_map(|binding| {
                (binding.mods.matches(control, shift_down) && is_key_pressed(binding.key))
                    .then(|| (binding.action)(&view))
                    .flatten()
            })
        {
            self.perform_action(action);
            return false;
        }
        if control {
            return false;
        }

        const UNIT_ACTIONS: [(KeyCode, UiAction); 5] = [
            (KeyCode::Tab, UiAction::Wait),
            (KeyCode::J, UiAction::SelectStack(false)),
            (KeyCode::Y, UiAction::Sentry),
            (KeyCode::Space, UiAction::Skip),
            (KeyCode::W, UiAction::Wait),
        ];
        if let Some((_, action)) = UNIT_ACTIONS.iter().find(|(key, _)| is_key_pressed(*key)) {
            self.perform_action(action.clone());
        }

        if is_key_pressed(KeyCode::Z) {
            self.play.map_camera.zoom = if (self.play.map_camera.zoom - ZOOMED_OUT).abs() < 0.01 {
                ZOOMED_IN
            } else {
                ZOOMED_OUT
            };
            self.normalize_camera();
        }
        if is_key_pressed(KeyCode::Escape) {
            if self.play.city_panel.governor_draft.is_some() {
                self.perform_action(UiAction::CloseGovernor(false));
            } else if self.play.selection.city.is_some() {
                self.play.selection.city = None;
            } else {
                self.play.targeting = TargetingMode::None;
            }
        }
        if !shift_down && is_key_pressed(KeyCode::C) {
            self.perform_action(UiAction::CycleUnit(0));
        }
        if is_key_pressed(KeyCode::H)
            && let Some(capital) = self
                .sim
                .rendered_city_views()
                .into_iter()
                .find(|city| city.owner == HUMAN && city.capital)
        {
            self.focus_camera_on(capital.x, capital.y);
            self.normalize_camera();
        }
        if is_key_pressed(KeyCode::G) {
            self.perform_action(if self.play.selection.city.is_some() {
                UiAction::CityGovernorPage
            } else {
                UiAction::BeginGoto
            });
        }

        false
    }

    /// Shift+arrow scrolls the camera by one step, and keeps scrolling while held.
    fn pan_camera_with_arrows(&mut self) -> bool {
        const PANS: [(KeyCode, f32, f32); 4] = [
            (KeyCode::Up, 0.0, -1.0),
            (KeyCode::Down, 0.0, 1.0),
            (KeyCode::Left, -1.0, 0.0),
            (KeyCode::Right, 1.0, 0.0),
        ];
        let pressed = PANS.iter().find(|(key, ..)| is_key_pressed(*key));
        let held = PANS.iter().find(|(key, ..)| is_key_down(*key));
        let due = pan_due(
            &mut self.play.pointer.pan_repeat_at,
            macroquad::time::get_time(),
            pressed.is_some(),
            held.is_some(),
        );
        let Some(&(_, dx, dy)) = pressed.or(held) else {
            return false;
        };
        if !due {
            // Held between repeats: still this key's turn, so nothing else reacts to it.
            return true;
        }
        let step = self.shell.preferences.pan_step();
        self.play.map_camera.position += vec2(dx + dy, dy - dx) * step;
        self.normalize_camera();
        true
    }

    /// The compass direction (0 north, clockwise) of a pressed arrow, number or
    /// keypad key, if any; the earlier entry wins.
    fn direction_key() -> Option<usize> {
        const DIRECTIONS: [(usize, [KeyCode; 3]); 8] = [
            (0, [KeyCode::Up, KeyCode::Key8, KeyCode::Kp8]),
            (4, [KeyCode::Down, KeyCode::Key2, KeyCode::Kp2]),
            (6, [KeyCode::Left, KeyCode::Key4, KeyCode::Kp4]),
            (2, [KeyCode::Right, KeyCode::Key6, KeyCode::Kp6]),
            (7, [KeyCode::Key7, KeyCode::Kp7, KeyCode::Key7]),
            (3, [KeyCode::Key3, KeyCode::Kp3, KeyCode::Key3]),
            (1, [KeyCode::Key9, KeyCode::Kp9, KeyCode::Key9]),
            (5, [KeyCode::Key1, KeyCode::Kp1, KeyCode::Key1]),
        ];
        DIRECTIONS
            .iter()
            .find(|(_, keys)| keys.iter().any(|key| is_key_pressed(*key)))
            .map(|(direction, _)| *direction)
    }

    pub(super) fn viewport_rect() -> Rect {
        Rect::new(0.0, 0.0, screen_width(), screen_height())
    }

    pub(super) fn minimap_tile_origin(&self, rect: Rect, x: i32, y: i32) -> Vec2 {
        let scale = self.minimap_scale(rect);
        vec2(
            rect.x + (2 * x + y.rem_euclid(2)) as f32 * scale.x,
            rect.y + y as f32 * scale.y,
        )
    }

    pub(super) fn focus_camera_on(&mut self, native_x: i32, native_y: i32) {
        let (map_x, map_y) = native_to_map(native_x, native_y);
        self.play.map_camera.position = vec2(map_x as f32, map_y as f32);
        self.play.map_camera.glide = None;
    }

    pub(super) fn camera_overview_position(&self) -> Vec2 {
        vec2(
            (self.play.map_camera.position.x - self.play.map_camera.position.y + MAP_W as f32)
                .rem_euclid(2.0 * self.sim.map_wrap().width() as f32),
            self.play.map_camera.position.x + self.play.map_camera.position.y - MAP_W as f32,
        )
    }

    pub(super) fn normalize_camera(&mut self) {
        let position = self.camera_overview_position();
        let y = map_view::normalize_camera_y(
            self.sim.map_wrap(),
            position.y,
            Self::viewport_rect().h,
            self.play.map_camera.zoom,
        );
        let map_x = (position.x + y) * 0.5;
        self.play.map_camera.position = vec2(map_x, y + MAP_W as f32 - map_x);
    }

    pub(super) fn screen_to_world(&self, point: Vec2) -> Option<(i32, i32)> {
        diamond_projection::screen_to_world(
            point,
            Self::viewport_rect(),
            self.play.map_camera.position,
            self.play.map_camera.zoom,
            self.sim.map_wrap(),
        )
    }

    pub(super) fn world_screen_position(&self, x: i32, y: i32) -> Vec2 {
        diamond_projection::world_screen_position(
            self.sim.map_wrap(),
            Self::viewport_rect(),
            self.camera_overview_position(),
            self.play.map_camera.zoom,
            x,
            y,
        )
    }

    pub(crate) fn ui_action_at(point: Vec2, buttons: &[(Rect, UiAction)]) -> Option<UiAction> {
        buttons
            .iter()
            .rev()
            .find(|(rect, action)| {
                rect.contains(point)
                    && (!matches!(action, UiAction::WorkCityTile(..))
                        || super::city_map::tile_hit(*rect, point))
            })
            .map(|(_, action)| action.clone())
    }

    pub(crate) fn handle_mouse(&mut self, buttons: &[(Rect, UiAction)]) {
        self.hear_pointer(ui_pointer(), buttons);
        if self.turn_busy() {
            if is_mouse_button_pressed(MouseButton::Left) {
                let pointer = ui_pointer();
                if let Some(action) = Self::ui_action_at(pointer, buttons) {
                    self.click(action, true);
                }
            }
            return;
        }
        if self.controls_locked() {
            if is_mouse_button_pressed(MouseButton::Left) {
                match Self::ui_action_at(ui_pointer(), buttons) {
                    Some(action) if action.stays_usable() => self.click(action, true),
                    _ => self.skip_event(),
                }
            }
            return;
        }
        if self.play.city_panel.pending_city_view.is_some() {
            return;
        }
        if self.screens.overlay == Overlay::Research {
            self.handle_research_mouse(buttons);
            return;
        }
        let mouse = vec2(mouse_position().0, mouse_position().1);

        if self.screens.overlay == Overlay::Menu
            && is_mouse_button_down(MouseButton::Left)
            && let Some(action) = Self::ui_action_at(mouse, buttons)
            && matches!(
                action,
                UiAction::Preference(preferences_screen::Change::SetVolume(..))
            )
        {
            self.click(action, is_mouse_button_pressed(MouseButton::Left));
            return;
        }

        self.scroll_stack_menu();

        if self.screens.overlay != Overlay::None {
            self.handle_overlay_mouse(mouse, buttons);
            return;
        }

        self.hover_build_menu(mouse, buttons);

        if self.play.stack_menu.is_some() && is_mouse_button_pressed(MouseButton::Left) {
            self.click_stack_menu(mouse, buttons);
            return;
        }

        if self.play.stack_menu.is_some() && is_mouse_button_pressed(MouseButton::Middle) {
            self.play.stack_menu = None;
        }

        if is_mouse_button_pressed(MouseButton::Right)
            && self.handle_map_right_click(mouse, buttons)
        {
            return;
        }

        if self.play.selection.city.is_some() {
            self.scroll_production_panel();
            if is_mouse_button_pressed(MouseButton::Left)
                && let Some(action) = Self::ui_action_at(mouse, buttons)
            {
                self.click(action, true);
            }
            return;
        }

        if self.play.pointer.pan(mouse, &mut self.play.map_camera) {
            self.normalize_camera();
        }

        if self.drag_on_minimap(mouse) {
            return;
        }

        if self.finish_left_press(mouse, buttons) {
            return;
        }

        if is_mouse_button_pressed(MouseButton::Left) {
            self.handle_map_left_click(mouse, buttons);
        }
    }

    /// The mouse wheel scrolls an open stack menu, or the submenu under it.
    fn scroll_stack_menu(&mut self) {
        if self.scroll_build_menu() {
            return;
        }
        if let Some(menu) = &mut self.play.stack_menu {
            let (_, wheel) = mouse_wheel();
            if wheel < 0.0 {
                menu.scroll_offset = menu.scroll_offset.saturating_add(1);
            } else if wheel > 0.0 {
                menu.scroll_offset = menu.scroll_offset.saturating_sub(1);
            }
        }
    }

    /// Clicks, drags and wheel scrolling on a full-screen overlay.
    fn handle_overlay_mouse(&mut self, mouse: Vec2, buttons: &[(Rect, UiAction)]) {
        let pressed = is_mouse_button_pressed(MouseButton::Left);
        // Holding the button down on a rate slider keeps following the pointer.
        let dragging_slider = matches!(self.screens.overlay, Overlay::Government | Overlay::Cities)
            && is_mouse_button_down(MouseButton::Left);
        match self.screens.overlay {
            Overlay::Cities => self.scroll_city_list(),
            Overlay::Culture => self.scroll_culture_list(),
            Overlay::Trade => self.scroll_trade_list(),
            Overlay::Units => self.scroll_unit_list(),
            _ => {}
        }
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if self.screens.overlay == Overlay::Foreign
            && shift
            && let Some(UiAction::ForeignClick(owner)) = Self::ui_action_at(mouse, buttons)
        {
            if pressed {
                self.click(UiAction::PickForeignLeader(owner), true);
            } else if is_mouse_button_pressed(MouseButton::Right) {
                self.click(UiAction::SwapForeignSeat(owner), true);
            }
            return;
        }
        if (pressed || dragging_slider)
            && let Some(action) = Self::ui_action_at(mouse, buttons)
            && (pressed || action.follows_held_pointer())
        {
            self.click(action, pressed);
        }
    }

    /// A left click while the stack menu is open: pick an entry or close it.
    fn click_stack_menu(&mut self, mouse: Vec2, buttons: &[(Rect, UiAction)]) {
        match Self::ui_action_at(mouse, buttons) {
            Some(
                action @ (UiAction::SelectUnit(_)
                | UiAction::SelectUnitStack(_)
                | UiAction::SelectSameUnitType(_)
                | UiAction::ShowCityInfo(_)
                | UiAction::AbandonCity(_)
                | UiAction::OpenBuildMenu
                | UiAction::ChangeProduction(..)
                | UiAction::ShowTerrainInfo
                | UiAction::WakeUnit(_)
                | UiAction::FortifyUnits(_)),
            ) => self.click(action, true),
            _ => self.play.stack_menu = None,
        }
    }

    /// Whether the pointer is over open map, not a panel, the minimap or a button.
    fn over_open_map(&self, mouse: Vec2, buttons: &[(Rect, UiAction)]) -> bool {
        Self::viewport_rect().contains(mouse)
            && !self.minimap_rect().contains(mouse)
            && !self.context_rect().contains(mouse)
            && Self::ui_action_at(mouse, buttons).is_none()
    }

    /// A right click cancels any press or drag and may open the map menu.
    /// Returns true when it opened one.
    fn handle_map_right_click(&mut self, mouse: Vec2, buttons: &[(Rect, UiAction)]) -> bool {
        self.play.pointer.left_press = None;
        self.play.pointer.goto_drag_unit = None;
        self.play.pointer.dragging = false;
        self.play.stack_menu = None;
        if self.play.targeting != TargetingMode::None
            || self.play.selection.city.is_some()
            || !self.over_open_map(mouse, buttons)
        {
            return false;
        }
        let Some((x, y)) = self.screen_to_world(mouse) else {
            return false;
        };
        let city_id = self.sim.human_city_at_view(x, y);
        let units = if city_id.is_some() {
            self.garrison_unit_ids_at(x, y)
        } else {
            self.sim.visible_unit_ids_at_view(x, y)
        };
        // An unexplored empty tile has nothing to offer.
        if units.is_empty() && self.sim.tile_info_view(x, y).is_none() {
            return false;
        }
        self.play.stack_menu = Some(StackMenu {
            position: mouse,
            tile: (x, y),
            terrain_info: false,
            units,
            city_id,
            scroll_offset: 0,
            builds: None,
            left_builds: None,
        });
        true
    }

    /// Track a left press on the map: start a goto drag, and on release either
    /// order the dragged unit or select the pressed tile. Returns true when the
    /// button was released.
    fn finish_left_press(&mut self, mouse: Vec2, buttons: &[(Rect, UiAction)]) -> bool {
        let Some((press, dragged)) = self.play.pointer.release_left_press(mouse) else {
            return false;
        };
        let Some(unit_id) = dragged else {
            self.select_at(press.tile.0, press.tile.1);
            return true;
        };
        if self.over_open_map(mouse, buttons)
            && let Some((x, y)) = self.screen_to_world(mouse)
        {
            if !self.play.selection.units().contains(&unit_id) {
                self.set_unit_selection(vec![unit_id], Some(unit_id));
            }
            if self.move_selected_to(x, y, unit_id)
                // Spending its last move may already have moved the focus on.
                && self.play.selection.active_unit() == Some(unit_id)
            {
                self.select_next_unit();
            }
        }
        true
    }

    /// Centres the map on the tile under `mouse` on the minimap; a pointer past
    /// its edge counts as on the edge, so a drag that strays keeps following.
    fn focus_minimap_at(&mut self, mouse: Vec2) {
        let minimap = self.minimap_rect();
        let mouse = vec2(
            mouse.x.clamp(minimap.x, minimap.x + minimap.w - 1.0),
            mouse.y.clamp(minimap.y, minimap.y + minimap.h - 1.0),
        );
        let scale = self.minimap_scale(minimap);
        let natural_x = ((mouse.x - minimap.x) / scale.x).floor() as i32;
        let native_y = (((mouse.y - minimap.y) / scale.y).floor() as i32)
            .min(self.sim.map_wrap().height() - 1);
        let native_x = (natural_x - native_y.rem_euclid(2)).div_euclid(2);
        self.focus_camera_on(native_x.rem_euclid(self.sim.map_wrap().width()), native_y);
    }

    /// Keeps the view following the pointer while a press that began on the
    /// minimap is held. True while the drag owns the mouse.
    fn drag_on_minimap(&mut self, mouse: Vec2) -> bool {
        if !self.play.pointer.minimap_drag {
            return false;
        }
        if !is_mouse_button_down(MouseButton::Left) {
            self.play.pointer.minimap_drag = false;
            return false;
        }
        self.focus_minimap_at(mouse);
        true
    }

    /// A left press on a button, the minimap or the map (in its targeting mode).
    fn handle_map_left_click(&mut self, mouse: Vec2, buttons: &[(Rect, UiAction)]) {
        if let Some(action) = Self::ui_action_at(mouse, buttons) {
            self.click(action, true);
            return;
        }
        if self.play.selection.city.is_some() {
            return;
        }
        if self.minimap_rect().contains(mouse) {
            self.play.pointer.minimap_drag = true;
            self.play_sound(super::GameSound::MiniMap);
            self.focus_minimap_at(mouse);
            return;
        }
        if !Self::viewport_rect().contains(mouse) {
            return;
        }
        let Some((x, y)) = self.screen_to_world(mouse) else {
            return;
        };
        if self.play.targeting == TargetingMode::None
            && !self.context_rect().contains(mouse)
            && let Some(owner) = self.screens.espionage.badge_owner_at(mouse)
        {
            self.perform_action(UiAction::OpenEspionageFor(owner));
            return;
        }
        self.click_map_tile(mouse, x, y);
    }

    /// A left press on tile (x, y): begin a press, or finish the active targeting mode.
    pub(super) fn click_map_tile(&mut self, mouse: Vec2, x: i32, y: i32) {
        match self.play.targeting {
            TargetingMode::None => {
                let stack = self.sim.human_units_at_view(x, y);
                let unit_id = stack
                    .iter()
                    .find(|unit| Some(unit.id) == self.play.selection.active_unit())
                    .or_else(|| {
                        (self.sim.human_city_at_view(x, y).is_none())
                            .then(|| stack.first())
                            .flatten()
                    })
                    .map(|unit| unit.id);
                self.play.pointer.left_press = Some(LeftMapPress {
                    screen: mouse,
                    tile: (x, y),
                    unit_id,
                });
            }
            TargetingMode::Paradrop => self.perform_action(UiAction::ParadropTo(x, y)),
            TargetingMode::NuclearStrike => self.perform_action(UiAction::NuclearStrikeTo(x, y)),
            TargetingMode::Connect => self.perform_action(UiAction::ConnectTo(x, y)),
            TargetingMode::Patrol => self.perform_action(UiAction::PatrolTo(x, y)),
            TargetingMode::CaptureUnits => self.perform_action(UiAction::CaptureUnitsTo(x, y)),
            TargetingMode::Bombard { .. } => self.perform_action(UiAction::BombardTo(x, y)),
            TargetingMode::Rebase => self.perform_action(UiAction::RebaseTo(x, y)),
            TargetingMode::Recon => self.perform_action(UiAction::ReconTo(x, y)),
            TargetingMode::Goto => {
                if let Some(id) = self.play.selection.active_unit()
                    && self.move_selected_to(x, y, id)
                    // Spending its last move may already have moved the focus on.
                    && self.play.selection.active_unit() == Some(id)
                {
                    self.select_next_unit();
                }
                self.play.targeting = TargetingMode::None;
            }
        }
    }

    fn move_selected_to(&mut self, x: i32, y: i32, active_id: UnitId) -> bool {
        let command = if self.play.selection.units().len() > 1 {
            Command::GoToGroup(self.play.selection.units().to_vec(), x, y)
        } else {
            Command::GoTo(active_id, x, y)
        };
        self.move_selected(command, active_id)
    }

    pub(crate) fn select_at(&mut self, x: i32, y: i32) {
        let clicked_selected_unit = self
            .play
            .selection
            .active_unit()
            .and_then(|unit_id| self.sim.unit_position_view(unit_id))
            == Some((x, y));
        if !clicked_selected_unit {
            self.play.selection.wait_active();
        }

        let city_id = self.sim.human_city_at_view(x, y);
        let stack = if city_id.is_some() {
            self.garrison_unit_ids_at(x, y)
        } else {
            self.sim
                .human_units_at_view(x, y)
                .into_iter()
                .map(|unit| unit.id)
                .collect()
        };
        let current = stack
            .iter()
            .position(|id| Some(*id) == self.play.selection.active_unit());
        let next = current
            .and_then(|index| stack.get(index + 1))
            .or_else(|| stack.first());
        if let Some(unit_id) = next {
            self.play.selection.waiting.remove(unit_id);
            self.play.selection.skipped.remove(unit_id);
            self.play.action_page = 0;
            self.set_unit_selection(vec![*unit_id], Some(*unit_id));
            self.play.selection.city = None;
            return;
        }
        if let Some(city_id) = city_id {
            self.show_city_info(city_id);
            return;
        }
        if self.play.selection.wait_active() {
            self.set_unit_selection(Vec::new(), None);
        }
    }

    fn garrison_unit_ids_at(&self, x: i32, y: i32) -> Vec<UnitId> {
        self.sim
            .human_units_at_view(x, y)
            .into_iter()
            .filter(|unit| !unit.transported)
            .map(|unit| unit.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{PAN_REPEAT_DELAY, PAN_REPEAT_INTERVAL, pan_due};

    #[test]
    fn a_press_pans_at_once_and_a_held_key_repeats_after_the_delay() {
        let mut at = None;
        assert!(pan_due(&mut at, 10.0, true, true));
        // Held but still inside the initial delay.
        assert!(!pan_due(
            &mut at,
            10.0 + PAN_REPEAT_DELAY * 0.5,
            false,
            true
        ));
        // Past the delay it pans, then waits one interval between repeats.
        let first = 10.0 + PAN_REPEAT_DELAY;
        assert!(pan_due(&mut at, first, false, true));
        assert!(!pan_due(
            &mut at,
            first + PAN_REPEAT_INTERVAL * 0.5,
            false,
            true
        ));
        assert!(pan_due(&mut at, first + PAN_REPEAT_INTERVAL, false, true));
    }

    #[test]
    fn releasing_the_key_stops_the_repeat_and_resets_the_delay() {
        let mut at = None;
        assert!(pan_due(&mut at, 0.0, true, true));
        assert!(!pan_due(&mut at, 1.0, false, false));
        assert_eq!(at, None);
        // A key held again without a fresh press does not pan on its own.
        assert!(!pan_due(&mut at, 2.0, false, true));
    }

    #[test]
    fn unit_hotkeys_ignore_actions_the_unit_cannot_perform() {
        let sim = crate::sim::ClientSimulation::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let settler = sim
            .selectable_unit_ids_view()
            .find(|&id| sim.unit_kind_view(id) == Some(crate::sim::UnitKind::Settler))
            .unwrap();
        let view = sim.unit_action_view(settler).unwrap();
        for (ctrl, shift, key) in [
            (false, false, super::KeyCode::R),
            (false, true, super::KeyCode::R),
            (false, false, super::KeyCode::I),
            (false, false, super::KeyCode::M),
            (false, false, super::KeyCode::N),
            (false, false, super::KeyCode::L),
            (false, false, super::KeyCode::P),
            (false, true, super::KeyCode::C),
            (true, false, super::KeyCode::R),
            (true, false, super::KeyCode::B),
        ] {
            let matched = super::UNIT_VIEW_BINDINGS.iter().find_map(|binding| {
                (binding.mods.matches(ctrl, shift) && binding.key == key)
                    .then(|| (binding.action)(&view))
                    .flatten()
            });
            assert!(matched.is_none(), "unexpected action for {key:?}");
        }

        let worker = sim
            .selectable_unit_ids_view()
            .find(|&id| sim.unit_kind_view(id) == Some(crate::sim::UnitKind::Worker))
            .unwrap();
        let worker_view = sim.unit_action_view(worker).unwrap();
        let b_action = super::UNIT_VIEW_BINDINGS.iter().find_map(|binding| {
            (binding.mods.matches(false, false) && binding.key == super::KeyCode::B)
                .then(|| (binding.action)(&worker_view))
                .flatten()
        });
        assert!(b_action.is_none());
    }

    #[test]
    fn end_turn_hotkey_matches_civ3_rules() {
        // Shift+Enter ends the turn even when a unit is still active.
        assert!(super::end_turn_hotkey(true, false, true, false, false));
        assert!(super::end_turn_hotkey(true, false, true, false, true));
        // Unmodified Enter or Space ends the turn only when no unit/city is waiting.
        assert!(!super::end_turn_hotkey(true, false, false, false, false));
        assert!(!super::end_turn_hotkey(false, true, false, false, false));
        assert!(super::end_turn_hotkey(true, false, false, false, true));
        assert!(super::end_turn_hotkey(false, true, false, false, true));
        // Control or Shift+Space does not end the turn.
        assert!(!super::end_turn_hotkey(true, false, true, true, true));
        assert!(!super::end_turn_hotkey(true, false, false, true, true));
        assert!(!super::end_turn_hotkey(false, true, true, false, true));
    }
}
