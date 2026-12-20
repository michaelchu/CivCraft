//! Civ III's three buttons at the top left, and the Main Menu behind the first.

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use super::preferences_screen::{Preferences, PreferencesArt};
use super::saves::{Outcome, SAVE_DIR, SaveDialog, SaveWords};
use super::{
    BLACK, Color, Game, KeyCode, MouseButton, Overlay, Rect, Texture2D, UiAction, Vec2,
    draw_rectangle, draw_rectangle_lines, draw_text, is_key_pressed, is_mouse_button_down,
    measure_cached, screen_height, screen_width, ui_pointer, vec2,
};
use crate::client::ui::{INK, button_state, centred, popup_panel, screen_origin, sprite, wrap};
use macroquad::prelude::{DrawTextureParams, WHITE, draw_texture_ex};

/// What the menu asks of the program around the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppRequest {
    NewGame,
    Quit,
    /// Ends the game as it stands.
    Retire,
    /// Back to the title screen, once a game is over.
    MainMenu,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MenuPage {
    #[default]
    Main,
    Preferences,
    /// "Are you sure?" before the game is thrown away.
    Confirm(AppRequest),
}

pub(in crate::client) struct MenuArt {
    /// The triangle, square and circle at rest, hovered and pressed.
    buttons: Texture2D,
    parchment: Texture2D,
    orbs: Texture2D,
    /// Civ III's O and X.
    ok_cancel: Texture2D,
    preferences: PreferencesArt,
    pub(in crate::client) saves: SaveWords,
}

impl MenuArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let image = |name: &str| {
            crate::client::ui::pcx_image(
                &media.resolve(&format!("Art/{name}.pcx"))?,
                &crate::client::ui::KEYS,
            )
        };
        let texture = crate::client::ui::upload;
        let mut buttons = image("interface/menuButtons")?;
        // One mask, as tall as a row of buttons and more, serves all three.
        let mask = image("interface/menuButtonsAlpha")?;
        for row in [0, 60, 120] {
            for y in 0..30 {
                for x in 0..u32::from(buttons.width.min(mask.width)) {
                    let mut pixel = buttons.get_pixel(x, row + y);
                    pixel.a = mask.get_pixel(x, y).r;
                    buttons.set_pixel(x, row + y, pixel);
                }
            }
        }
        Ok(Self {
            saves: SaveWords::load(media)?,
            buttons: texture(&buttons),
            parchment: texture(&image("PopUpandMenuBackground")?),
            orbs: texture(&image("buttonsFINAL")?),
            ok_cancel: texture(&image("X-o_ALLstates-sprite")?),
            preferences: PreferencesArt::load(media, chrome)?,
        })
    }
}

impl MenuArt {
    /// The whole Preferences screen, with its O and X.
    pub(in crate::client) fn draw_preferences(
        &self,
        preferences: Preferences,
        speeds_open: bool,
    ) -> Vec<(Rect, UiAction)> {
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        draw_rectangle(screen.x, screen.y, screen.w, screen.h, BLACK);
        let origin = screen_origin();
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        self.preferences.draw(preferences, origin, &mut actions);
        self.ok_cancel(
            Rect::new(origin.x, origin.y, 1022.0, 763.0),
            UiAction::ClosePreferences(true),
            Some(UiAction::ClosePreferences(false)),
            &mut actions,
        );
        if speeds_open {
            self.preferences
                .draw_scroll_speeds(preferences, origin, &mut actions);
        }
        actions
    }

    /// A popup's parchment and pale edge.
    pub(in crate::client) fn frame(&self, panel: Rect) {
        // A tall popup is bigger than the art, so the parchment repeats.
        let art = self.parchment.size();
        for (at, size) in tiles(panel, art) {
            sprite(&self.parchment, Rect::new(0.0, 0.0, size.x, size.y), at);
        }
        draw_rectangle_lines(
            panel.x,
            panel.y,
            panel.w,
            panel.h,
            3.0,
            Color::from_rgba(235, 238, 225, 255),
        );
    }

    /// The round button before a choice.
    /// Civ III's scrollbar pieces.
    pub(in crate::client) fn scroll_sheet(&self) -> &Texture2D {
        &self.preferences.scroll
    }

    /// Civ III's round button; `lit` is its blue, chosen state.
    pub(in crate::client) fn orb(&self, centre: Vec2, lit: bool) {
        sprite(
            &self.orbs,
            Rect::new(if lit { 43.0 } else { 1.0 }, 1.0, 20.0, 20.0),
            centre - vec2(10.0, 10.0),
        );
    }

    /// Civ III's X, `scale` times its size, in the middle of `area`.
    pub(in crate::client) fn close_box(&self, area: Rect, scale: f32) {
        let state = button_state(area) as f32 * 36.0;
        let size = vec2(15.0, 19.0) * scale;
        let at = (area.center() - size / 2.0).floor();
        draw_texture_ex(
            &self.ok_cancel,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(21.0 + state, 1.0, 15.0, 19.0)),
                dest_size: Some(size),
                ..Default::default()
            },
        );
    }

    /// Civ III's O and X in a popup's lower right; X only if there is a way out.
    pub(in crate::client) fn ok_cancel(
        &self,
        panel: Rect,
        accept: UiAction,
        cancel: Option<UiAction>,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        for (inset, left, width, action) in
            [(62.0, 1.0, 19.0, Some(accept)), (31.0, 21.0, 15.0, cancel)]
        {
            let Some(action) = action else { continue };
            let button = Rect::new(panel.right() - inset, panel.bottom() - 32.0, width, 19.0);
            let state = button_state(button) as f32 * 36.0;
            sprite(
                &self.ok_cancel,
                Rect::new(left + state, 1.0, width, 19.0),
                button.point(),
            );
            actions.push((button, action));
        }
    }
}

/// Where to put copies of an `art`-sized picture to cover `panel`, and how
/// much of each to show.
fn tiles(panel: Rect, art: Vec2) -> impl Iterator<Item = (Vec2, Vec2)> {
    let count = (vec2(panel.w, panel.h) / art).ceil();
    (0..count.y as u32).flat_map(move |row| {
        (0..count.x as u32).map(move |column| {
            let offset = vec2(column as f32, row as f32) * art;
            let size = (vec2(panel.w, panel.h) - offset).min(art);
            (panel.point() + offset, size)
        })
    })
}

const LIT: Color = Color::new(0.1, 0.35, 0.65, 1.0);
const FAINT: Color = Color::new(0.45, 0.4, 0.33, 0.75);
const PANEL: Vec2 = Vec2::new(380.0, 320.0);
const ROW: f32 = 28.0;

impl Game {
    /// Menu, Civilopedia and Domestic Advisor. The Civilopedia is not built yet.
    pub(in crate::client) fn draw_nav_buttons(
        &self,
        art: &MenuArt,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let mouse = ui_pointer();
        for (left, width, action) in [
            (1.0, 34.0, Some(UiAction::ToggleMenu)),
            (37.0, 35.0, None),
            (74.0, 32.0, Some(UiAction::ToggleCityList)),
        ] {
            let button = Rect::new(20.0 + left, 12.0, width, 29.0);
            let hovered = action.is_some() && button.contains(mouse);
            let row = match hovered {
                true if is_mouse_button_down(MouseButton::Left) => 121.0,
                true => 61.0,
                false => 1.0,
            };
            sprite(
                &art.buttons,
                Rect::new(left, row, width, 29.0),
                button.point(),
            );
            actions.push((button, action.unwrap_or(UiAction::BlockMapClick)));
        }
    }

    pub(in crate::client) fn draw_main_menu(
        &self,
        art: &MenuArt,
        script: &crate::client::standings::StandingsArt,
    ) -> Vec<(Rect, UiAction)> {
        if self.shell.menu_page == MenuPage::Preferences {
            return art.draw_preferences(self.shell.preferences, self.shell.scroll_speeds_open);
        }
        let (panel, mut actions) = popup_panel(art, PANEL);
        let mouse = ui_pointer();
        let title = match self.shell.menu_page {
            MenuPage::Main => "Main Menu",
            MenuPage::Preferences => "",
            MenuPage::Confirm(AppRequest::NewGame) => "Start a new game?",
            MenuPage::Confirm(AppRequest::Quit) => "Quit the game?",
            MenuPage::Confirm(AppRequest::Retire) => "Are you ready to retire?",
            MenuPage::Confirm(AppRequest::MainMenu) => "Return to the main menu?",
        };
        // Quit and Retire ask in Civ III's words (`script.txt` `REALLYQUIT`,
        // `REALLYRETIRE`), which list "No" first.
        let civ3 = match self.shell.menu_page {
            MenuPage::Confirm(AppRequest::Quit) => script.popup("REALLYQUIT"),
            MenuPage::Confirm(AppRequest::Retire) => script.popup("REALLYRETIRE"),
            _ => None,
        }
        .map(|popup| {
            let answers = if popup.items.is_empty() {
                &popup.later
            } else {
                &popup.items
            };
            (popup, answers)
        })
        .filter(|(popup, answers)| !popup.caption.is_empty() && answers.len() == 2);
        let title = civ3.map_or(title, |(popup, _)| popup.caption.as_str());
        centred(title, vec2(panel.center().x, panel.y + 36.0), 28, INK);
        let words_lines = civ3
            .map(|(popup, _)| wrap(&popup.words, 18, panel.w - 64.0))
            .unwrap_or_default();
        for (index, line) in words_lines.iter().enumerate() {
            draw_text(
                line,
                panel.x + 32.0,
                panel.y + 76.0 + index as f32 * 22.0,
                18.0,
                INK,
            );
        }
        let base_y = if words_lines.is_empty() {
            panel.y + 80.0
        } else {
            (panel.y + 80.0).max(panel.y + 76.0 + words_lines.len() as f32 * 22.0 + 16.0 - ROW)
        };

        let mut entry = |row: usize, label: &str, shortcut: &str, action: Option<UiAction>| {
            let at = vec2(panel.x + 44.0, base_y + row as f32 * ROW);
            let hit = Rect::new(at.x - 12.0, at.y - 13.0, panel.w - 70.0, 26.0);
            let lit = action.is_some() && hit.contains(mouse);
            art.orb(at, lit);
            let color = match &action {
                None => FAINT,
                Some(_) if lit => LIT,
                Some(_) => INK,
            };
            let x = at.x + 16.0;
            draw_text(label, x, at.y + 6.0, 20.0, color);
            if !shortcut.is_empty() {
                let end = x + measure_cached(label, 20).width + 8.0;
                draw_text(shortcut, end, at.y + 6.0, 18.0, color);
            }
            if let Some(action) = action {
                actions.push((hit, action));
            }
        };
        let page = |page| Some(UiAction::MenuPage(page));
        match self.shell.menu_page {
            MenuPage::Main => {
                entry(0, "Load Game", "(Ctrl-L)", Some(UiAction::LoadGame));
                entry(
                    1,
                    "New Game",
                    "(Ctrl-Shift-Q)",
                    page(MenuPage::Confirm(AppRequest::NewGame)),
                );
                entry(2, "Preferences", "(Ctrl-P)", page(MenuPage::Preferences));
                entry(
                    3,
                    "Retire",
                    "(Ctrl-Q)",
                    page(MenuPage::Confirm(AppRequest::Retire)),
                );
                entry(4, "Save Game", "(Ctrl-S)", Some(UiAction::SaveGame));
                entry(
                    5,
                    "Quit Game",
                    "(ESC)",
                    page(MenuPage::Confirm(AppRequest::Quit)),
                );
            }
            MenuPage::Confirm(request) => {
                if let Some((_, answers)) = civ3 {
                    entry(1, &answers[0], "(ESC)", page(MenuPage::Main));
                    entry(
                        2,
                        &answers[1],
                        "(Enter)",
                        Some(UiAction::Confirmed(request)),
                    );
                } else {
                    entry(1, "Yes", "(Enter)", Some(UiAction::Confirmed(request)));
                    entry(2, "No", "(ESC)", page(MenuPage::Main));
                }
            }
            // Drawn as its own screen, above.
            MenuPage::Preferences => {}
        }

        // O accepts what the page asks; X closes the menu.
        let accept = match self.shell.menu_page {
            MenuPage::Main | MenuPage::Preferences => UiAction::ToggleMenu,
            MenuPage::Confirm(request) => UiAction::Confirmed(request),
        };
        art.ok_cancel(panel, accept, Some(UiAction::ToggleMenu), &mut actions);
        actions
    }

    pub(in crate::client) fn open_save_dialog(&mut self) {
        let summary = self.sim.save_summary();
        let offered = format!(
            "{} of the {}, {}",
            summary.leader, summary.noun, summary.date
        );
        let dir = std::path::Path::new(SAVE_DIR);
        self.shell.save_dialog = Some(SaveDialog::saving(dir, offered));
        self.screens.overlay = Overlay::Saves;
    }

    pub(in crate::client) fn open_load_dialog(&mut self) {
        let dir = std::path::Path::new(SAVE_DIR);
        self.shell.save_dialog = Some(SaveDialog::loading(dir));
        self.screens.overlay = Overlay::Saves;
    }

    /// Carries out what the save or load popup asks.
    pub(in crate::client) fn use_save_dialog(&mut self, action: UiAction) {
        let Some(dialog) = self.shell.save_dialog.as_mut() else {
            return;
        };
        let outcome = dialog.apply(action);
        if matches!(outcome, Outcome::Stay) {
            return;
        }
        self.shell.save_dialog = None;
        self.screens.overlay.close(Overlay::Saves);
        match outcome {
            Outcome::Save(path) => {
                let saved =
                    std::fs::create_dir_all(SAVE_DIR).and_then(|()| self.sim.save_campaign(&path));
                match saved {
                    Ok(()) => self.notify("Campaign saved."),
                    Err(error) => self.notify_important(format!("Save failed. {error}")),
                }
            }
            // Keeps this session's settings.
            Outcome::Load(simulation) => {
                self.replace_campaign(Self::from_client_simulation(*simulation));
                self.notify("Campaign loaded.");
            }
            Outcome::Stay | Outcome::Close => {}
        }
    }

    pub(crate) fn replace_campaign(&mut self, next: Self) {
        let preferences = self.shell.preferences;
        *self = next;
        self.shell.preferences = preferences;
    }

    /// Keys while the menu is open.
    pub(in crate::client) fn handle_menu_keys(&mut self) {
        let (escape, enter) = (
            is_key_pressed(KeyCode::Escape),
            is_key_pressed(KeyCode::Enter),
        );
        let action = match (self.shell.menu_page, escape, enter) {
            (MenuPage::Preferences, true, _) => Some(UiAction::ClosePreferences(false)),
            (MenuPage::Preferences, false, true) => Some(UiAction::ClosePreferences(true)),
            (MenuPage::Main, true, _) => {
                Some(UiAction::MenuPage(MenuPage::Confirm(AppRequest::Quit)))
            }
            (MenuPage::Confirm(_), true, _) => Some(UiAction::MenuPage(MenuPage::Main)),
            (MenuPage::Confirm(request), false, true) => Some(UiAction::Confirmed(request)),
            _ => None,
        };
        if let Some(action) = action {
            self.perform_action(action);
        }
    }
}

/// The Cultural and Science advisors' way into screens Civ III does not have.
pub(in crate::client) fn draw_screen_link(
    label: &str,
    at: Vec2,
    action: UiAction,
    actions: &mut Vec<(Rect, UiAction)>,
) {
    let button = Rect::new(at.x, at.y, 170.0, 28.0);
    let fill = if button.contains(ui_pointer()) {
        Color::from_rgba(240, 226, 170, 255)
    } else {
        Color::from_rgba(222, 232, 160, 255)
    };
    draw_rectangle(button.x, button.y, button.w, button.h, fill);
    centred(label, button.center() + vec2(0.0, 5.0), 15, INK);
    actions.push((button, action));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_the_game_asks_first() {
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.perform_action(UiAction::DismissIntro);
        game.perform_action(UiAction::ToggleMenu);
        assert_eq!(game.shell.menu_page, MenuPage::Main);
        game.perform_action(UiAction::MenuPage(MenuPage::Confirm(AppRequest::Quit)));
        assert_eq!(game.shell.app_request, None);
        game.perform_action(UiAction::Confirmed(AppRequest::Quit));
        assert_eq!(game.shell.app_request, Some(AppRequest::Quit));
        assert_eq!(game.screens.overlay, Overlay::None);
    }

    #[test]
    fn retiring_asks_first_and_then_ends_the_game() {
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.perform_action(UiAction::DismissIntro);
        game.perform_action(UiAction::ToggleMenu);
        game.perform_action(UiAction::MenuPage(MenuPage::Confirm(AppRequest::Retire)));
        assert!(!game.sim.is_over());
        game.perform_action(UiAction::Confirmed(AppRequest::Retire));
        assert!(game.sim.is_over());
        assert_eq!(game.shell.app_request, None);
        assert_eq!(game.screens.overlay, Overlay::None);
    }

    #[test]
    fn x_on_preferences_undoes_what_o_would_keep() {
        use super::super::preferences_screen::Change;
        let mut game = Game::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.perform_action(UiAction::DismissIntro);
        for (keep, expected) in [(false, false), (true, true)] {
            game.perform_action(UiAction::MenuPage(MenuPage::Preferences));
            game.perform_action(UiAction::Preference(Change::ToggleAutosave));
            game.perform_action(UiAction::ClosePreferences(keep));
            assert_eq!(game.shell.preferences.autosave, expected);
            assert_eq!(game.screens.overlay, Overlay::None);
        }
    }

    #[test]
    fn parchment_repeats_without_reaching_past_its_art() {
        let covered: Vec<_> = tiles(Rect::new(10.0, 20.0, 300.0, 250.0), vec2(400.0, 100.0))
            .map(|(at, size)| (at.y, size.x, size.y))
            .collect();
        assert_eq!(
            covered,
            [
                (20.0, 300.0, 100.0),
                (120.0, 300.0, 100.0),
                (220.0, 300.0, 50.0)
            ]
        );
    }
}
