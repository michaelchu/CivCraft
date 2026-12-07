//! Civ III's main screen, shown when the game is started with no world named.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::sprite;
use super::main_menu::{MenuArt, draw_sound_settings};
use super::new_game::NewGame;
use super::*;

const SIZE: Vec2 = Vec2::new(1024.0, 768.0);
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
fn available(entry: Entry, has_save: bool) -> bool {
    match entry {
        Entry::NewGame | Entry::QuickStart | Entry::Preferences | Entry::Exit => true,
        Entry::LoadGame => has_save,
        _ => false,
    }
}

/// The sound choices, which carry into the game.
#[derive(Clone, Copy)]
pub(crate) struct Sound {
    pub(crate) music_muted: bool,
    pub(crate) music_volume: u8,
    pub(crate) sfx_muted: bool,
    pub(crate) sfx_volume: u8,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            music_muted: false,
            music_volume: 50,
            sfx_muted: false,
            sfx_volume: 50,
        }
    }
}

/// What the player picked; `Exit` leaves the program.
pub(crate) enum TitleChoice {
    New(NewGame),
    Load(Box<crate::sim::Simulation>),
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
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            let image = super::tileset::decode_pcx(&bytes, &[254, 255])
                .map_err(|error| AssetError::decode(&path, error))?;
            Ok(Texture2D::from_image(&image))
        };
        Ok(Self {
            background: texture("civ3complete_TITLE_bkgrnd")?,
            buttons: texture("civ3complete_TITLE_buttons")?,
        })
    }
}

/// Draws the screen and returns the entries that can be clicked.
fn draw(art: &TitleArt, origin: Vec2, mouse: Vec2, has_save: bool) -> Vec<(Rect, Entry)> {
    sprite(&art.background, Rect::new(0.0, 0.0, SIZE.x, SIZE.y), origin);
    let mut controls = Vec::new();
    for (row, (entry, label)) in ENTRIES.into_iter().enumerate() {
        let centre = origin + FIRST + vec2(0.0, ROW * row as f32);
        let hit = Rect::new(centre.x - BUTTON * 0.5, centre.y - ROW * 0.5, 205.0, ROW);
        let enabled = available(entry, has_save);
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
pub(crate) async fn capture_title_screen(context: &AssetContext, dir: &str) -> Result<(), String> {
    let art = TitleArt::load(context).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    for _ in 0..10 {
        next_frame().await;
        clear_background(BLACK);
        let origin = ((vec2(screen_width(), screen_height()) - SIZE) * 0.5).floor();
        draw(&art, origin, vec2(-1.0, -1.0), false);
    }
    let path = std::path::Path::new(dir).join("title-screen.png");
    crate::visual_test::capture_screen()?.export_png(path.to_str().ok_or("path is not UTF-8")?);
    Ok(())
}

/// Runs the main screen until the player starts or loads a game, or leaves.
pub(crate) async fn title_screen(
    context: &AssetContext,
    seed: u64,
    sound: &mut Sound,
) -> AssetResult<TitleChoice> {
    let art = TitleArt::load(context)?;
    let menu = MenuArt::load(&context.media)?;
    let save = std::path::Path::new(crate::QUICKSAVE_PATH);
    let mut preferences = false;
    let mut trouble = String::new();
    loop {
        clear_background(BLACK);
        let origin = ((vec2(screen_width(), screen_height()) - SIZE) * 0.5).floor();
        let mouse = ui_pointer();
        let controls = draw(&art, origin, mouse, save.is_file());
        if !trouble.is_empty() {
            draw_text(&trouble, origin.x + 20.0, origin.y + 758.0, 18.0, WHITE);
        }
        let panel = Rect::new(origin.x + 322.0, origin.y + 300.0, 380.0, 320.0);
        let mut actions = Vec::new();
        if preferences {
            menu.frame(panel);
            draw_text("Preferences", panel.x + 32.0, panel.y + 40.0, 28.0, BLACK);
            draw_sound_settings(*sound, panel, &mut actions);
            menu.ok_cancel(panel, UiAction::ToggleMenu, None, &mut actions);
        }
        let clicked = is_mouse_button_pressed(MouseButton::Left);
        let escape = is_key_pressed(KeyCode::Escape);
        if preferences {
            let action = actions
                .into_iter()
                .rev()
                .find(|(rect, _)| clicked && rect.contains(mouse))
                .map(|(_, action)| action);
            match action {
                Some(UiAction::ToggleMusicMute) => sound.music_muted = !sound.music_muted,
                Some(UiAction::SetMusicVolume(volume)) => sound.music_volume = volume,
                Some(UiAction::ToggleSfxMute) => sound.sfx_muted = !sound.sfx_muted,
                Some(UiAction::SetSfxVolume(volume)) => sound.sfx_volume = volume,
                Some(UiAction::ToggleMenu) => preferences = false,
                _ => {}
            }
            preferences &= !escape;
            next_frame().await;
            continue;
        }
        let picked = if escape {
            Some(Entry::Exit)
        } else {
            controls
                .into_iter()
                .find(|(rect, _)| clicked && rect.contains(mouse))
                .map(|(_, entry)| entry)
        };
        // Ends the frame, so this click does not reach the next screen.
        next_frame().await;
        match picked {
            // Backing out of the setup screens returns here.
            Some(Entry::NewGame) => {
                if let Some(chosen) = super::new_game::choose_new_game(context, seed).await? {
                    return Ok(TitleChoice::New(chosen));
                }
                next_frame().await;
            }
            Some(Entry::QuickStart) => {
                return Ok(TitleChoice::New(super::new_game::quick_start(seed)));
            }
            Some(Entry::LoadGame) => match crate::sim::Simulation::load_campaign(save) {
                Ok(simulation) => return Ok(TitleChoice::Load(Box::new(simulation))),
                Err(error) => trouble = format!("Load failed. {error}"),
            },
            Some(Entry::Preferences) => preferences = true,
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
        let picked = |has_save| {
            ENTRIES
                .into_iter()
                .filter(|(entry, _)| available(*entry, has_save))
                .map(|(entry, _)| entry)
                .collect::<Vec<_>>()
        };
        use Entry::*;
        assert_eq!(picked(false), [NewGame, QuickStart, Preferences, Exit]);
        assert_eq!(
            picked(true),
            [NewGame, QuickStart, LoadGame, Preferences, Exit]
        );
    }
}
