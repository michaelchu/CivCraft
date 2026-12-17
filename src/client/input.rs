//! Keyboard and pointer input handling for the active game screen.

use super::{
    AppRequest, Command, Game, HUMAN, KeyCode, LeftMapPress, MAP_W, MenuPage, MouseButton, Overlay,
    Rect, StackMenu, TILE_H, TILE_W, TargetingMode, UiAction, Vec2, WorkKind, ZOOMED_IN,
    ZOOMED_OUT, diamond_projection, is_key_down, is_key_pressed, is_mouse_button_down,
    is_mouse_button_pressed, is_mouse_button_released, map_view, mouse_position, mouse_wheel,
    native_to_map, preferences_screen, screen_height, screen_width, ui_pointer, vec2,
};
use crate::sim::{Base, UnitId};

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
        if let (Some(id), Some(direction)) = (self.play.selection.unit, Self::direction_key()) {
            self.move_selected(Command::MoveByDirection(id, direction), id);
        }
    }

    /// Orders the selected Worker to build the base whose key is pressed, when
    /// it can be built here.
    fn base_order_keys(&mut self) {
        let wanted: fn(Base) -> bool = if is_key_pressed(KeyCode::F) {
            Base::has_fortress
        } else if is_key_pressed(KeyCode::T) {
            |base| base == Base::RadarTower
        } else if is_key_pressed(KeyCode::O) {
            |base| base == Base::Outpost
        } else if is_key_pressed(KeyCode::A)
            && (is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift))
        {
            |base| base == Base::Airfield
        } else {
            return;
        };
        let base = self
            .play
            .selection
            .unit
            .and_then(|id| self.sim.unit_action_view(id))
            .and_then(|view| view.base_work.iter().copied().find(|&base| wanted(base)));
        if let Some(base) = base {
            self.perform_action(UiAction::TerrainWork(WorkKind::BuildBase(base)));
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
            let action = if is_key_pressed(KeyCode::S) {
                Some(UiAction::SaveGame)
            } else if is_key_pressed(KeyCode::L) {
                Some(UiAction::LoadGame)
            } else if is_key_pressed(KeyCode::P) {
                Some(UiAction::MenuPage(MenuPage::Preferences))
            } else if shift && is_key_pressed(KeyCode::Q) {
                Some(UiAction::MenuPage(MenuPage::Confirm(AppRequest::NewGame)))
            } else if is_key_pressed(KeyCode::Q) {
                Some(UiAction::MenuPage(MenuPage::Confirm(AppRequest::Retire)))
            } else {
                None
            };
            if let Some(action) = action {
                self.perform_action(action);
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
        }
        if is_key_pressed(KeyCode::F9) {
            self.perform_action(UiAction::LoadGame);
            return true;
        }
        if self.screens.overlay == Overlay::Menu {
            self.handle_menu_keys();
            return true;
        }
        if shift && is_key_pressed(KeyCode::G) {
            self.perform_action(UiAction::ToggleGovernment);
            return true;
        }
        if shift && is_key_pressed(KeyCode::E) {
            if self.sim.has_espionage_rivals() {
                self.perform_action(UiAction::ToggleEspionage);
            }
            return true;
        }
        // The map stays lit behind these, but its keys must not reach it.
        if self.screens.overlay == Overlay::EraSplash {
            self.era_splash_keys(
                is_key_pressed(KeyCode::Enter),
                is_key_pressed(KeyCode::Escape),
            );
            return true;
        }
        if self.screens.overlay == Overlay::WonderSplash {
            self.wonder_splash_keys(
                is_key_pressed(KeyCode::Enter),
                is_key_pressed(KeyCode::Escape),
            );
            return true;
        }
        if self.screens.overlay == Overlay::EndGame {
            self.end_game_keys(
                is_key_pressed(KeyCode::Enter),
                is_key_pressed(KeyCode::Escape),
            );
            return true;
        }
        if self.screens.overlay == Overlay::Celebration {
            self.celebration_keys(
                is_key_pressed(KeyCode::Enter),
                is_key_pressed(KeyCode::Escape),
            );
            return true;
        }
        if self.screens.overlay == Overlay::AdvisorPrompt {
            let step =
                i32::from(is_key_pressed(KeyCode::Down)) - i32::from(is_key_pressed(KeyCode::Up));
            self.prompt_keys(
                is_key_pressed(KeyCode::Enter),
                is_key_pressed(KeyCode::Escape),
                step,
                mouse_wheel().1,
            );
            return true;
        }
        if self.screens.overlay == Overlay::Confirm {
            let step =
                i32::from(is_key_pressed(KeyCode::Down)) - i32::from(is_key_pressed(KeyCode::Up));
            self.confirm_keys(
                is_key_pressed(KeyCode::Enter),
                is_key_pressed(KeyCode::Escape),
                step,
            );
            return true;
        }
        if self.screens.overlay == Overlay::CityNotice {
            self.city_notice_keys(
                is_key_pressed(KeyCode::Enter),
                is_key_pressed(KeyCode::Escape),
            );
            return true;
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
        if is_key_pressed(KeyCode::Tab) {
            self.select_next_unit();
        }
        if is_key_pressed(KeyCode::Enter) && shift_down {
            self.perform_action(UiAction::EndTurn);
            return true;
        }
        if shift_down
            && is_key_pressed(KeyCode::U)
            && let Some(unit) = self.play.selection.unit
        {
            self.ask_to_upgrade_all(unit);
            return true;
        }
        if is_key_pressed(KeyCode::L) {
            self.perform_action(UiAction::BoardOrDeboard);
        }
        if is_key_pressed(KeyCode::B) {
            let view = self
                .play
                .selection
                .unit
                .and_then(|id| self.sim.unit_action_view(id));
            let bombard = view.as_ref().is_some_and(|view| view.bombard);
            // A Worker has no cities to found: B is its colony.
            let colony = view
                .as_ref()
                .is_some_and(|view| view.colony_action.is_some());
            self.perform_action(if bombard {
                UiAction::BeginBombard
            } else if colony {
                UiAction::Colony
            } else {
                UiAction::FoundCity
            });
        }
        if is_key_pressed(KeyCode::R) {
            let view = self
                .play
                .selection
                .unit
                .and_then(|id| self.sim.unit_action_view(id));
            if shift_down && view.as_ref().is_some_and(|v| v.recon) {
                self.perform_action(UiAction::BeginRecon);
            } else if view.as_ref().is_some_and(|v| v.rebase) {
                self.perform_action(UiAction::BeginRebase);
            } else {
                self.perform_action(UiAction::Road);
            }
        }
        if is_key_pressed(KeyCode::I) {
            self.perform_action(UiAction::Irrigate);
        }
        if is_key_pressed(KeyCode::H) {
            self.perform_action(UiAction::HomeCity);
        }
        for (key, kind) in [
            (KeyCode::V, WorkKind::Cultivate),
            (KeyCode::P, WorkKind::Plant),
        ] {
            if is_key_pressed(key) {
                self.perform_action(UiAction::TerrainWork(kind));
            }
        }
        if is_key_pressed(KeyCode::M) {
            self.perform_action(UiAction::Mine);
        }
        let control = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        if control {
            // Civ III's Ctrl-F builds the next fortification, Ctrl-T a Radar Tower,
            // Ctrl-O an Outpost and Ctrl-Shift-A an Airfield.
            self.base_order_keys();
        } else if is_key_pressed(KeyCode::F) {
            self.perform_action(UiAction::Fortify);
        }
        if is_key_pressed(KeyCode::A) {
            self.perform_action(UiAction::Automate);
        }
        // On the city screen, G calls the governor.
        if is_key_pressed(KeyCode::G) {
            self.perform_action(if self.play.selection.city.is_some() {
                UiAction::CityGovernorPage
            } else {
                UiAction::BeginGoto
            });
        }
        if is_key_pressed(KeyCode::Y) {
            self.perform_action(UiAction::Sentry);
        }
        if is_key_pressed(KeyCode::Space) {
            self.perform_action(UiAction::Skip);
        }
        if is_key_pressed(KeyCode::W) {
            self.perform_action(UiAction::Wait);
        }
        if is_key_pressed(KeyCode::X) {
            self.perform_action(UiAction::Automate);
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
            (7, [KeyCode::Q, KeyCode::Key7, KeyCode::Kp7]),
            (3, [KeyCode::C, KeyCode::Key3, KeyCode::Kp3]),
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
            let units = self.sim.human_units_at_view(x, y);
            units.into_iter().map(|unit| unit.id).collect()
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
            if !self.play.selection.units.contains(&unit_id) {
                self.set_unit_selection(vec![unit_id], Some(unit_id));
            }
            if self.move_selected_to(x, y, unit_id)
                // Spending its last move may already have moved the focus on.
                && self.play.selection.unit == Some(unit_id)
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
                    .find(|unit| Some(unit.id) == self.play.selection.unit)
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
                if let Some(id) = self.play.selection.unit
                    && self.move_selected_to(x, y, id)
                    // Spending its last move may already have moved the focus on.
                    && self.play.selection.unit == Some(id)
                {
                    self.select_next_unit();
                }
                self.play.targeting = TargetingMode::None;
            }
        }
    }

    fn move_selected_to(&mut self, x: i32, y: i32, active_id: UnitId) -> bool {
        let command = if self.play.selection.units.len() > 1 {
            Command::GoToGroup(self.play.selection.units.clone(), x, y)
        } else {
            Command::GoTo(active_id, x, y)
        };
        self.move_selected(command, active_id)
    }

    pub(crate) fn select_at(&mut self, x: i32, y: i32) {
        let clicked_selected_unit = self
            .play
            .selection
            .unit
            .and_then(|unit_id| self.sim.unit_position_view(unit_id))
            == Some((x, y));
        if !clicked_selected_unit && let Some(unit_id) = self.play.selection.unit.take() {
            self.play.selection.waiting.insert(unit_id);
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
            .position(|id| Some(*id) == self.play.selection.unit);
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
        if let Some(unit_id) = self.play.selection.unit.take() {
            self.play.selection.waiting.insert(unit_id);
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
}
