//! Civ III's main screen, shown when the game is started with no world named.

use super::asset_error::AssetResult;
use super::game_sounds::GameSound;
use super::main_menu::MenuArt;
use super::new_game::NewGame;
use super::presentation::screen_sounds::click_sound;
use super::saves::{Outcome, SAVE_DIR, SaveDialog, has_saves};
use super::{
    AssetContext, BLACK, Color, KeyCode, MouseButton, MusicPlayer, Preferences, Rect, Texture2D,
    UiAction, UnitSoundPlayer, Vec2, WHITE, clear_background, draw_circle, draw_text,
    is_key_pressed, is_mouse_button_down, is_mouse_button_pressed, next_frame, ui_pointer, vec2,
};
use crate::client::ui::{SCREEN_SIZE, screen_origin, sprite};

const BUTTON: f32 = 39.0;
const ROW: f32 = 42.0;
/// The middle of the first button, in the picture's blank column.
const FIRST: Vec2 = Vec2::new(208.0, 298.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    PlayLastWorld,
    NewGame,
    QuickStart,
    LoadGame,
    Conquests,
    CivContent,
    HallOfFame,
    Preferences,
    Multiplayer,
    Credits,
    Exit,
}

const ENTRIES: [(Entry, &str); 11] = [
    (Entry::PlayLastWorld, "Play Last World"),
    (Entry::NewGame, "New Game"),
    (Entry::QuickStart, "Quick Start"),
    (Entry::LoadGame, "Load Game"),
    (Entry::Conquests, "Conquests!"),
    (Entry::CivContent, "Civ-Content"),
    (Entry::HallOfFame, "Hall of Fame"),
    (Entry::Preferences, "Preferences"),
    (Entry::Multiplayer, "Multiplayer"),
    (Entry::Credits, "Credits"),
    (Entry::Exit, "Exit"),
];

/// Whether an entry does anything. The rest are greyed until they are built.
fn available(entry: Entry, has_save: bool, has_world: bool) -> bool {
    match entry {
        Entry::PlayLastWorld => has_world,
        Entry::NewGame | Entry::QuickStart | Entry::Preferences | Entry::Exit => true,
        Entry::LoadGame => has_save,
        _ => false,
    }
}

/// What the player picked; `Exit` leaves the program.
pub(crate) enum TitleChoice {
    New(NewGame),
    Load(Box<crate::sim::ClientSimulation>),
    Exit,
}

struct TitleArt {
    background: Texture2D,
    /// At rest, hovered and pressed.
    buttons: Texture2D,
}

impl TitleArt {
    fn load(context: &AssetContext) -> AssetResult<Self> {
        let texture = |name: &str| -> AssetResult<Texture2D> {
            let path = context
                .media
                .resolve(&format!("Conquests/Art/{name}.pcx"))?;
            // The title art is scaled to the window, so it is left smooth.
            Ok(Texture2D::from_image(&crate::client::ui::pcx_image(
                &path,
                &crate::client::ui::KEYS,
            )?))
        };
        Ok(Self {
            background: texture("civ3complete_TITLE_bkgrnd")?,
            buttons: texture("civ3complete_TITLE_buttons")?,
        })
    }
}

/// Draws the screen and returns the entries that can be clicked.
fn draw(
    art: &TitleArt,
    origin: Vec2,
    mouse: Vec2,
    has_save: bool,
    has_world: bool,
) -> Vec<(Rect, Entry)> {
    sprite(
        &art.background,
        Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y),
        origin,
    );
    let mut controls = Vec::new();
    for (row, (entry, label)) in ENTRIES.into_iter().enumerate() {
        let centre = origin + FIRST + vec2(0.0, ROW * row as f32);
        let hit = Rect::new(centre.x - BUTTON * 0.5, centre.y - ROW * 0.5, 205.0, ROW);
        let enabled = available(entry, has_save, has_world);
        let lit = enabled && hit.contains(mouse);
        let state = match lit {
            true if is_mouse_button_down(MouseButton::Left) => 2.0,
            true => 1.0,
            false => 0.0,
        };
        sprite(
            &art.buttons,
            Rect::new(BUTTON * state, 0.0, BUTTON, BUTTON),
            centre - vec2(19.0, 19.0),
        );
        if !enabled {
            // Shade the button alone; the picture around it matches the column.
            draw_circle(centre.x, centre.y, 14.0, Color::new(0.2, 0.22, 0.22, 0.6));
        }
        let color = match (enabled, lit) {
            (false, _) => Color::from_rgba(135, 140, 138, 255),
            (true, true) => WHITE,
            (true, false) => Color::from_rgba(220, 222, 215, 255),
        };
        draw_text(label, centre.x + 26.0, centre.y + 7.0, 22.0, color);
        if enabled {
            controls.push((hit, entry));
        }
    }
    controls
}

/// Writes the screen to `dir/title-screen.png`, for `--ui-review`. It comes
/// before any game, so it is not one of the scenes a game steps through.
#[cfg(any(test, feature = "ui-review"))]
pub(crate) async fn capture_title_screen(context: &AssetContext, dir: &str) -> Result<(), String> {
    let art = TitleArt::load(context).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    for _ in 0..10 {
        next_frame().await;
        clear_background(BLACK);
        let origin = screen_origin();
        draw(&art, origin, vec2(-1.0, -1.0), false, false);
    }
    let path = std::path::Path::new(dir).join("title-screen.png");
    crate::visual_test::capture_screen()?.export_png(path.to_str().ok_or("path is not UTF-8")?);
    Ok(())
}

/// Runs the main screen until the player starts or loads a game, or leaves.
pub(crate) async fn title_screen(
    context: &AssetContext,
    seed: u64,
    preferences: &mut Preferences,
    music: &mut MusicPlayer,
    sounds: &mut UnitSoundPlayer,
) -> AssetResult<TitleChoice> {
    let art = TitleArt::load(context)?;
    let menu = MenuArt::load(
        &context.media,
        &super::assets::UiChrome::load(&context.media)?,
    )?;
    // The list of saved games, while it is up.
    let mut loading: Option<SaveDialog> = None;
    let last_world = NewGame::load(std::path::Path::new(crate::paths::LAST_WORLD_PATH));
    let mut saves_present = has_saves();
    // What X goes back to, while the Preferences screen is up.
    let mut before = None;
    // Whether the Map Scroll Speed list is open.
    let mut speeds_open = false;
    let mut trouble = String::new();
    // The entry under the pointer, which sounds once as the pointer comes to it.
    let mut hovered: Option<Entry> = None;
    loop {
        music.update_menu(preferences.music());
        let (muted, volume) = preferences.effects();
        sounds.update([], muted, volume);
        clear_background(BLACK);
        let origin = screen_origin();
        let mouse = ui_pointer();
        let controls = draw(&art, origin, mouse, saves_present, last_world.is_some());
        if !trouble.is_empty() {
            draw_text(&trouble, origin.x + 20.0, origin.y + 758.0, 18.0, WHITE);
        }
        let clicked = is_mouse_button_pressed(MouseButton::Left);
        let escape = is_key_pressed(KeyCode::Escape);
        if let Some(dialog) = loading.as_mut() {
            let controls = dialog.draw(&menu);
            let action = dialog.read_keys().or_else(|| {
                controls
                    .into_iter()
                    .rev()
                    .find(|(rect, _)| clicked && rect.contains(mouse))
                    .map(|(_, action)| action)
            });
            if let Some(sound) = action.as_ref().and_then(click_sound) {
                sounds.play(sound);
            }
            let outcome = action.map_or(Outcome::Stay, |action| dialog.apply(action));
            next_frame().await;
            match outcome {
                Outcome::Load(simulation) => return Ok(TitleChoice::Load(simulation)),
                Outcome::Close => {
                    loading = None;
                    saves_present = has_saves();
                }
                Outcome::Stay | Outcome::Save(_) => {}
            }
            continue;
        }
        if let Some(kept) = before {
            let actions = menu.draw_preferences(*preferences, speeds_open);
            let action = actions
                .into_iter()
                .rev()
                .find(|(rect, _)| clicked && rect.contains(mouse))
                .map(|(_, action)| action);
            if let Some(sound) = action.as_ref().and_then(click_sound) {
                sounds.play(sound);
            }
            match action {
                Some(UiAction::Preference(change)) => preferences.apply(change),
                Some(UiAction::ToggleScrollSpeeds) => speeds_open = !speeds_open,
                Some(UiAction::PickScrollSpeed(change)) => {
                    preferences.apply(change);
                    speeds_open = false;
                }
                Some(UiAction::ClosePreferences(keep)) => {
                    if !keep {
                        *preferences = kept;
                    }
                    before = None;
                }
                _ if escape => {
                    *preferences = kept;
                    before = None;
                }
                _ if is_key_pressed(KeyCode::Enter) => before = None,
                _ => {}
            }
            if before.is_none() {
                speeds_open = false;
            }
            if before.is_none()
                && *preferences != kept
                && let Err(error) =
                    preferences.save(std::path::Path::new(crate::paths::PREFERENCES_PATH))
            {
                trouble = format!("Could not save preferences. {error}");
            }
            next_frame().await;
            continue;
        }
        let pointed = controls
            .iter()
            .find(|(rect, _)| rect.contains(mouse))
            .map(|&(_, entry)| entry);
        if pointed != hovered && pointed.is_some() {
            sounds.play(GameSound::Hover);
        }
        hovered = pointed;
        let picked = if escape {
            Some(Entry::Exit)
        } else {
            controls
                .into_iter()
                .find(|(rect, _)| clicked && rect.contains(mouse))
                .map(|(_, entry)| entry)
        };
        if picked.is_some() {
            sounds.play(GameSound::Button);
            let (muted, volume) = preferences.effects();
            sounds.update([], muted, volume);
        }
        // Ends the frame, so this click does not reach the next screen.
        next_frame().await;
        match picked {
            Some(Entry::PlayLastWorld) => {
                if let Some(chosen) = last_world {
                    return Ok(TitleChoice::New(chosen));
                }
            }
            // Backing out of the setup screens returns here.
            Some(Entry::NewGame) => {
                if let Some(chosen) =
                    super::new_game::choose_new_game(context, seed, music, sounds, preferences)
                        .await?
                {
                    return Ok(TitleChoice::New(chosen));
                }
                next_frame().await;
            }
            Some(Entry::QuickStart) => {
                return Ok(TitleChoice::New(super::new_game::quick_start(seed)));
            }
            Some(Entry::LoadGame) => {
                loading = Some(SaveDialog::loading(std::path::Path::new(SAVE_DIR)));
            }
            Some(Entry::Preferences) => before = Some(*preferences),
            Some(Entry::Exit) => return Ok(TitleChoice::Exit),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_built_can_be_picked() {
        let picked = |has_save, has_world| {
            ENTRIES
                .into_iter()
                .filter(|(entry, _)| available(*entry, has_save, has_world))
                .map(|(entry, _)| entry)
                .collect::<Vec<_>>()
        };
        use Entry::*;
        assert_eq!(
            picked(false, false),
            [NewGame, QuickStart, Preferences, Exit]
        );
        assert_eq!(
            picked(true, true),
            [
                PlayLastWorld,
                NewGame,
                QuickStart,
                LoadGame,
                Preferences,
                Exit
            ]
        );
    }
}
