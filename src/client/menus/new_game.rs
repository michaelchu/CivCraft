//! Civ III's "Choose Your World" and "Player Setup" screens, shown before a
//! campaign starts.

use super::asset_error::AssetResult;
use super::assets::AssetContext;
use super::font::draw_text;
use super::leader_clips::LeaderFace;
use super::new_game_art::NewGameArt;
use super::presentation::screen_sounds::setup_sound;
use super::ui::{INK, SCREEN_SIZE, measure_cached, screen_origin};
use super::{EffectsPlayer, MusicPlayer, Preferences};
use crate::mapgen::{
    Climate, Landform, MapGenerator, MapSize, OceanCoverage, Temperature, WorldAge, WorldSettings,
};
use crate::rules::civilizations;
use crate::rules::game_rules::{Aggression, Barbarians, Difficulty, GameRules};
use crate::rules::seating::RosterChoice;
use crate::sim::Attitude;
use crate::world_setup::WorldSetup;
use macroquad::prelude::*;

const FADED: Color = Color { a: 0.4, ..INK };

const SIZES: [(MapSize, &str); 5] = [
    (MapSize::Tiny, "Tiny"),
    (MapSize::Small, "Small"),
    (MapSize::Standard, "Standard"),
    (MapSize::Large, "Large"),
    (MapSize::Huge, "Huge"),
];
// Orders below follow the columns and rows of the Civ III preview sheets.
const WATER: [(OceanCoverage, &str); 3] = [
    (OceanCoverage::Percent80, "80% Water"),
    (OceanCoverage::Percent70, "70% Water"),
    (OceanCoverage::Percent60, "60% Water"),
];
const LANDFORMS: [(Landform, &str); 3] = [
    (Landform::Pangaea, "Pangaea"),
    (Landform::Continents, "Continents"),
    (Landform::Archipelago, "Archipelago"),
];
const CLIMATES: [(Climate, &str); 3] = [
    (Climate::Arid, "Arid"),
    (Climate::Normal, "Normal"),
    (Climate::Wet, "Wet"),
];
const TEMPERATURES: [(Temperature, &str); 3] = [
    (Temperature::Warm, "Warm"),
    (Temperature::Temperate, "Temperate"),
    (Temperature::Cool, "Cool"),
];
const AGES: [(WorldAge, &str); 3] = [
    (WorldAge::Billion3, "3 Billion Years"),
    (WorldAge::Billion4, "4 Billion Years"),
    (WorldAge::Billion5, "5 Billion Years"),
];
/// Civilizations as Civ III lists them: two columns, read down each.
const CIVS: [(&str, &str); 31] = [
    ("rome", "Rome"),
    ("greece", "Greece"),
    ("germany", "Germany"),
    ("china", "China"),
    ("japan", "Japan"),
    ("india", "India"),
    ("aztecs", "Aztecs"),
    ("iroquois", "Iroquois"),
    ("mongols", "Mongols"),
    ("scandinavia", "Scandinavia"),
    ("celts", "Celts"),
    ("carthage", "Carthage"),
    ("sumeria", "Sumeria"),
    ("netherlands", "Netherlands"),
    ("byzantines", "Byzantines"),
    ("maya", "Maya"),
    ("egypt", "Egypt"),
    ("babylon", "Babylon"),
    ("russia", "Russia"),
    ("america", "America"),
    ("france", "France"),
    ("persia", "Persia"),
    ("zululand", "Zululand"),
    ("england", "England"),
    ("spain", "Spain"),
    ("ottomans", "Ottomans"),
    ("arabia", "Arabia"),
    ("korea", "Korea"),
    ("hittites", "Hittites"),
    ("portugal", "Portugal"),
    ("inca", "Inca"),
];
const CHOSEN_INK: Color = Color::new(0.07, 0.42, 0.62, 1.0);
const VICTORIES: [&str; 5] = [
    "Allow Space Race Victory",
    "Allow Cultural Victory",
    "Allow Conquest Victory",
    "Allow Domination Victory",
    "Allow Diplomatic Victory",
];
const SETTING_TITLES: [&str; 3] = ["Climate", "Temperature", "Age"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    World,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::client) enum Action {
    Size(Option<usize>),
    /// A thumbnail index counting across the three water groups.
    Land(Option<usize>),
    /// Climate, temperature or age, then the choice within it.
    Setting(usize, Option<usize>),
    Civ(Option<&'static str>),
    OpenRival(usize),
    PickRival(Option<&'static str>),
    AllRandom,
    /// `None` is random.
    Barbarians(Option<Barbarians>),
    ToggleVictory(usize),
    ToggleConversions,
    DefaultRules,
    Aggression(Aggression),
    Difficulty(Difficulty),
    CloseList,
    Accept,
    Cancel,
}

/// What the player has picked; `None` means "random".
#[derive(Debug)]
struct Setup {
    page: Page,
    size: Option<usize>,
    land: Option<usize>,
    settings: [Option<usize>; 3],
    human: Option<&'static str>,
    /// The chosen leader's face, by civilization id.
    face: LeaderFace<&'static str>,
    rivals: [Option<&'static str>; 15],
    open_rival: Option<usize>,
    /// `rules.barbarians` is used unless the player asked for random.
    rules: GameRules,
    random_barbarians: bool,
    /// Resolves the random choices, and becomes the world seed.
    seed: u64,
}

enum Outcome {
    Continue,
    Start,
    Quit,
}

impl Setup {
    fn new(seed: u64) -> Self {
        Self {
            page: Page::World,
            size: Some(1),
            land: Some(4),
            settings: [Some(1); 3],
            human: Some("rome"),
            face: LeaderFace::default(),
            rivals: [None; 15],
            open_rival: None,
            rules: GameRules::default(),
            random_barbarians: false,
            seed,
        }
    }

    /// A choice, or the one the seed picks for this setting.
    fn resolved(&self, choice: Option<usize>, setting: u64, count: u64) -> usize {
        choice.unwrap_or_else(|| {
            let mixed = (self.seed ^ setting).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            ((mixed >> 32) % count) as usize
        })
    }

    fn map_size(&self) -> MapSize {
        SIZES[self.resolved(self.size, 1, 5)].0
    }

    fn world(&self) -> WorldSetup {
        let land = self.resolved(self.land, 2, 9);
        let mut world = WorldSetup::default_for(self.map_size());
        world.settings.ocean_coverage = WATER[land / 3].0;
        world.settings.landform = LANDFORMS[land % 3].0;
        world.settings.climate = CLIMATES[self.resolved(self.settings[0], 3, 3)].0;
        world.settings.temperature = TEMPERATURES[self.resolved(self.settings[1], 4, 3)].0;
        world.settings.age = AGES[self.resolved(self.settings[2], 5, 3)].0;
        world
    }

    fn chosen(&self) -> NewGame {
        NewGame {
            world: self.world(),
            roster: self.roster(),
            rules: self.game_rules(),
            seed: self.seed,
        }
    }

    fn rival_count(&self) -> usize {
        self.map_size().civilization_count() - 1
    }

    fn roster(&self) -> RosterChoice {
        RosterChoice {
            human: self.human,
            rivals: self.rivals[..self.rival_count()].to_vec(),
        }
    }

    fn game_rules(&self) -> GameRules {
        let mut rules = self.rules;
        if self.random_barbarians {
            rules.barbarians = Barbarians::ALL[self.resolved(None, 6, 5)];
        }
        rules
    }

    fn victory(&mut self, index: usize) -> &mut bool {
        let victories = &mut self.rules.victories;
        match index {
            0 => &mut victories.space_race,
            1 => &mut victories.culture,
            2 => &mut victories.conquest,
            3 => &mut victories.domination,
            _ => &mut victories.diplomatic,
        }
    }

    fn apply(&mut self, action: Action) -> Outcome {
        match action {
            Action::Size(size) => self.size = size,
            Action::Land(land) => self.land = land,
            Action::Setting(setting, value) => self.settings[setting] = value,
            Action::Civ(id) => {
                self.human = id;
                if id.is_none() {
                    // Whoever is picked next arrives afresh.
                    self.face = LeaderFace::default();
                }
                for rival in &mut self.rivals {
                    if id.is_some() && *rival == id {
                        *rival = None;
                    }
                }
            }
            Action::OpenRival(seat) => self.open_rival = Some(seat),
            Action::PickRival(id) => {
                if let Some(seat) = self.open_rival.take() {
                    // A seat hidden by a smaller world may still hold it.
                    for rival in &mut self.rivals {
                        if id.is_some() && *rival == id {
                            *rival = None;
                        }
                    }
                    self.rivals[seat] = id;
                }
            }
            Action::CloseList => self.open_rival = None,
            Action::AllRandom => self.rivals = [None; 15],
            Action::Barbarians(level) => {
                self.random_barbarians = level.is_none();
                self.rules.barbarians = level.unwrap_or_default();
            }
            Action::ToggleVictory(index) => {
                let allowed = self.victory(index);
                *allowed = !*allowed;
            }
            Action::ToggleConversions => {
                self.rules.cultural_conversions = !self.rules.cultural_conversions;
            }
            Action::DefaultRules => {
                let defaults = GameRules::default();
                self.rules.victories = defaults.victories;
                self.rules.cultural_conversions = defaults.cultural_conversions;
            }
            Action::Aggression(level) => self.rules.aggression = level,
            Action::Difficulty(level) => self.rules.difficulty = level,
            Action::Accept => match self.page {
                Page::World => self.page = Page::Player,
                Page::Player => return Outcome::Start,
            },
            Action::Cancel => {
                if self.open_rival.take().is_none() {
                    match self.page {
                        Page::World => return Outcome::Quit,
                        Page::Player => self.page = Page::World,
                    }
                }
            }
        }
        Outcome::Continue
    }

    /// Whether another seat already holds `id`.
    fn taken(&self, id: &str, seat: usize) -> bool {
        self.human == Some(id)
            || self.rivals[..self.rival_count()]
                .iter()
                .enumerate()
                .any(|(other, rival)| other != seat && *rival == Some(id))
    }
}

/// The choices that start a campaign.
pub(crate) struct NewGame {
    pub(crate) world: WorldSetup,
    pub(crate) roster: RosterChoice,
    pub(crate) rules: GameRules,
    pub(crate) seed: u64,
}

/// `NewGame` as the file holds it.
#[derive(serde::Serialize, serde::Deserialize)]
struct Remembered {
    /// A name this version does not know means the default generator.
    #[serde(default)]
    generator: String,
    size: MapSize,
    settings: WorldSettings,
    human: Option<String>,
    rivals: Vec<Option<String>>,
    rules: GameRules,
    seed: u64,
}

impl NewGame {
    /// Uses the generator named on the command line, if there is one.
    pub(crate) fn with_generator(mut self, generator: Option<MapGenerator>) -> Self {
        self.world.generator = generator.unwrap_or(self.world.generator);
        self
    }

    pub(crate) fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let id = |id: &Option<&str>| id.map(str::to_owned);
        let bytes = serde_json::to_vec(&Remembered {
            generator: self.world.generator.name().to_owned(),
            size: self.world.size,
            settings: self.world.settings,
            human: id(&self.roster.human),
            rivals: self.roster.rivals.iter().map(id).collect(),
            rules: self.rules,
            seed: self.seed,
        })
        .map_err(|error| error.to_string())?;
        std::fs::write(path, bytes).map_err(|error| error.to_string())
    }

    /// `None` when no world has been remembered or the file cannot be read.
    pub(crate) fn load(path: &std::path::Path) -> Option<Self> {
        let kept: Remembered = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        let id = |id: Option<String>| {
            id.and_then(|id| civilizations::by_id(&id))
                .map(|civ| civ.id.as_str())
        };
        Some(Self {
            world: WorldSetup {
                generator: kept.generator.parse().unwrap_or_default(),
                size: kept.size,
                settings: kept.settings,
                specified: false,
            },
            roster: RosterChoice {
                human: id(kept.human),
                rivals: kept.rivals.into_iter().map(id).collect(),
            },
            rules: kept.rules,
            seed: kept.seed,
        })
    }
}

/// A game with the setup screens' defaults, without showing them.
pub(in crate::client) fn quick_start(seed: u64) -> NewGame {
    Setup::new(seed).chosen()
}

/// Runs the setup screens until the player starts a game; `None` means quit.
pub(crate) async fn choose_new_game(
    context: &AssetContext,
    seed: u64,
    music: &mut MusicPlayer,
    sounds: &mut EffectsPlayer,
    preferences: &Preferences,
) -> AssetResult<Option<NewGame>> {
    let art = NewGameArt::load(&context.media)?;
    let mut setup = Setup::new(seed);
    loop {
        music.update_menu(preferences.music());
        let controls = draw(&setup, &art);
        let mut action = None;
        if is_mouse_button_pressed(MouseButton::Left) {
            let mouse = Vec2::from(mouse_position());
            // Later controls are drawn on top, so they win.
            action = controls
                .iter()
                .rev()
                .find(|(rect, _)| rect.contains(mouse))
                .map(|&(_, action)| action);
        }
        if is_key_pressed(KeyCode::Escape) {
            action = Some(Action::Cancel);
        } else if is_key_pressed(KeyCode::Enter) {
            action = Some(Action::Accept);
        }
        if let Some(sound) = action.as_ref().and_then(setup_sound) {
            sounds.play(sound);
        }
        let (muted, volume) = preferences.effects();
        sounds.update([], muted, volume);
        match action.map(|action| setup.apply(action)) {
            Some(Outcome::Start) => {
                // Ends the frame, so the confirming input does not reach the game.
                next_frame().await;
                return Ok(Some(setup.chosen()));
            }
            Some(Outcome::Quit) => return Ok(None),
            _ => next_frame().await,
        }
    }
}

type Controls = Vec<(Rect, Action)>;

/// Draws one frame and returns its controls.
struct Canvas<'a> {
    origin: Vec2,
    mouse: Vec2,
    art: &'a NewGameArt,
    controls: Controls,
}

impl Canvas<'_> {
    fn image(&self, texture: &Texture2D, source: Rect, x: f32, y: f32) {
        draw_texture_ex(
            texture,
            self.origin.x + x,
            self.origin.y + y,
            WHITE,
            DrawTextureParams {
                source: Some(source),
                ..Default::default()
            },
        );
    }

    fn full(&self, texture: &Texture2D, x: f32, y: f32) {
        draw_texture(texture, self.origin.x + x, self.origin.y + y, WHITE);
    }

    fn text(&self, text: &str, x: f32, y: f32, size: u16, color: Color) {
        let at = self.origin + vec2(x, y);
        draw_text(text, at.x, at.y, f32::from(size), color);
    }

    fn centred(&self, text: &str, x: f32, y: f32, size: u16) {
        let width = measure_cached(text, size).width;
        self.text(text, (x - width * 0.5).round(), y, size, INK);
    }

    fn control(&mut self, x: f32, y: f32, w: f32, h: f32, action: Action) -> bool {
        let rect = Rect::new(x, y, w, h).offset(self.origin);
        self.controls.push((rect, action));
        rect.contains(self.mouse)
    }

    /// A round Civ III button, centred on `at`.
    fn button(&self, at: Vec2, chosen: bool, hover: bool) {
        let column = if chosen {
            2.0
        } else if hover {
            1.0
        } else {
            0.0
        };
        let source = Rect::new(1.0 + 21.0 * column, 1.0, 20.0, 20.0);
        self.image(&self.art.radios, source, at.x - 10.0, at.y - 10.0);
    }

    /// A round button with its label after it.
    fn radio(&mut self, label: &str, x: f32, y: f32, w: f32, chosen: bool, action: Action) {
        let hover = self.control(x, y, w, 20.0, action);
        self.button(vec2(x + 10.0, y + 10.0), chosen, hover);
        let color = if chosen { CHOSEN_INK } else { INK };
        self.text(label, x + 24.0, y + 15.0, 15, color);
    }

    /// The civilization lists put each label before its button.
    fn civ_choice(&mut self, index: usize, label: &str, chosen: bool, action: Option<Action>) {
        let right = [220.0, 356.0][index / 16];
        let y = 128.0 + 20.0 * (index % 16) as f32;
        let hover =
            action.is_some_and(|action| self.control(right - 125.0, y - 10.0, 135.0, 20.0, action));
        let color = match action {
            None => FADED,
            Some(_) if chosen => CHOSEN_INK,
            Some(_) => INK,
        };
        let width = measure_cached(label, 15).width;
        self.text(label, (right - 14.0 - width).round(), y + 5.0, 15, color);
        self.button(vec2(right, y), chosen, hover);
    }

    /// One of the rules' check boxes with its label.
    fn check(&mut self, label: &str, at: Vec2, on: bool, action: Action) {
        let hover = self.control(at.x, at.y, 220.0, 18.0, action);
        let column = if on {
            2.0
        } else if hover {
            1.0
        } else {
            0.0
        };
        let source = Rect::new(1.0 + 16.0 * column, 1.0, 15.0, 15.0);
        self.image(&self.art.checks, source, at.x, at.y + 1.0);
        let color = if on { CHOSEN_INK } else { INK };
        self.text(label, at.x + 21.0, at.y + 14.0, 15, color);
    }

    /// The round O and X buttons in the bottom right corner.
    fn ok_cancel(&mut self, ok: Vec2, cancel: Vec2) {
        for (at, left, width, action) in [
            (ok, 1.0, 19.0, Action::Accept),
            (cancel, 21.0, 15.0, Action::Cancel),
        ] {
            let hover = self.control(at.x, at.y, width, 19.0, action);
            let state = if hover && is_mouse_button_down(MouseButton::Left) {
                72.0
            } else if hover {
                36.0
            } else {
                0.0
            };
            let source = Rect::new(left + state, 1.0, width, 19.0);
            self.image(&self.art.ok_cancel, source, at.x, at.y);
        }
    }
}

fn draw(setup: &Setup, art: &NewGameArt) -> Controls {
    let mut canvas = Canvas {
        origin: screen_origin(),
        mouse: Vec2::from(mouse_position()),
        art,
        controls: Vec::new(),
    };
    clear_background(Color::from_rgba(23, 19, 13, 255));
    match setup.page {
        Page::World => draw_world(&mut canvas, setup),
        Page::Player => draw_player(&mut canvas, setup),
    }
    canvas.controls
}

fn draw_world(canvas: &mut Canvas, setup: &Setup) {
    let art = canvas.art;
    canvas.full(&art.world_screen, 0.0, 0.0);
    canvas.centred("CHOOSE YOUR WORLD", 212.0, 43.0, 24);

    canvas.centred("WORLD SIZE", 195.0, 119.0, 16);
    for (index, (_, name)) in SIZES.iter().enumerate() {
        let chosen = setup.size == Some(index);
        let y = 132.0 + 20.0 * index as f32;
        canvas.radio(name, 145.0, y, 110.0, chosen, Action::Size(Some(index)));
    }
    let random = setup.size.is_none();
    canvas.radio("Random", 145.0, 232.0, 110.0, random, Action::Size(None));

    canvas.centred("BARBARIANS", 823.0, 119.0, 16);
    for (index, level) in Barbarians::ALL.into_iter().enumerate() {
        let chosen = !setup.random_barbarians && setup.rules.barbarians == level;
        let y = 132.0 + 20.0 * index as f32;
        let action = Action::Barbarians(Some(level));
        canvas.radio(level.name(), 761.0, y, 135.0, chosen, action);
    }
    let random = setup.random_barbarians;
    canvas.radio(
        "Random",
        761.0,
        232.0,
        135.0,
        random,
        Action::Barbarians(None),
    );

    // The large preview shows the chosen landform, or the middle one.
    let shown = setup.land.unwrap_or(4);
    let source = Rect::new(
        1.0 + 301.0 * (shown % 3) as f32,
        1.0 + 275.0 * (shown / 3) as f32,
        300.0,
        200.0,
    );
    canvas.image(&art.land, source, 361.0, 84.0);
    let caption = match setup.land {
        Some(land) => format!("{}, {}", LANDFORMS[land % 3].1, WATER[land / 3].1),
        None => "Random Landform".to_owned(),
    };
    canvas.centred(&caption, 511.0, 278.0, 16);

    for index in 0..9 {
        let x = 150.0 + 81.0 * index as f32;
        let hover = canvas.control(x, 290.0, 75.0, 50.0, Action::Land(Some(index)));
        let sheet = if setup.land == Some(index) {
            &art.land_thumbs.chosen
        } else if hover {
            &art.land_thumbs.hover
        } else {
            &art.land_thumbs.normal
        };
        let source = Rect::new(1.0 + 76.0 * index as f32, 1.0, 75.0, 50.0);
        canvas.image(sheet, source, x, 290.0);
    }
    for (group, (_, name)) in WATER.iter().enumerate() {
        canvas.centred(name, 268.0 + 243.5 * group as f32, 360.0, 15);
    }
    let random = setup.land.is_none();
    canvas.radio("Random", 473.0, 366.0, 90.0, random, Action::Land(None));

    for (setting, sheet) in art.settings.iter().enumerate() {
        let left = 55.0 + 306.0 * setting as f32;
        let choice = setup.settings[setting];
        let shown = choice.unwrap_or(1);
        let source = Rect::new(1.0 + 301.0 * shown as f32, 1.0, 300.0, 200.0);
        canvas.image(sheet, source, left, 390.0);
        let caption = match choice {
            Some(value) => match setting {
                0 => format!("{} Climate", CLIMATES[value].1),
                1 => TEMPERATURES[value].1.to_owned(),
                _ => AGES[value].1.to_owned(),
            },
            None => "Random".to_owned(),
        };
        canvas.centred(&caption, left + 150.0, 584.0, 16);
        for value in 0..3 {
            let x = left + 30.0 + 81.0 * value as f32;
            let action = Action::Setting(setting, Some(value));
            let hover = canvas.control(x, 596.0, 75.0, 50.0, action);
            let column = 1.0 + 76.0 * value as f32;
            // The variant sheets stack the three settings in rows.
            let row = [1.0, 124.0, 281.0][setting];
            let (texture, y) = if choice == Some(value) {
                (&art.setting_chosen, row)
            } else if hover {
                (&art.setting_hover, row)
            } else {
                (sheet, 339.0)
            };
            canvas.image(texture, Rect::new(column, y, 75.0, 50.0), x, 596.0);
        }
        canvas.centred(SETTING_TITLES[setting], left + 149.0, 666.0, 15);
        let action = Action::Setting(setting, None);
        canvas.radio(
            "Random",
            left + 111.0,
            672.0,
            90.0,
            choice.is_none(),
            action,
        );
    }

    canvas.ok_cancel(vec2(959.0, 728.0), vec2(990.0, 728.0));
}

/// The civilization on one line of the lists; the last line is "random".
fn listed(index: usize) -> (Option<&'static str>, &'static str) {
    CIVS.get(index)
        .map_or((None, "Random"), |&(id, label)| (Some(id), label))
}

fn short_name(id: Option<&str>) -> &'static str {
    CIVS.iter()
        .find(|(civ, _)| Some(*civ) == id)
        .map_or("Random", |&(_, label)| label)
}

fn draw_player(canvas: &mut Canvas, setup: &Setup) {
    let art = canvas.art;
    let chosen = setup.human.and_then(civilizations::by_id);
    // The portrait sits behind the see-through window in the background.
    let at = vec2(414.0, 25.0);
    let drawn = setup.human.is_some_and(|id| {
        // The game opens in the ancient era, with a leader pleased to be picked.
        let shown = setup
            .face
            .advance(id, Attitude::Gracious, get_frame_time(), get_time());
        art.leaders.draw(id, 0, shown, canvas.origin + at)
    });
    if !drawn {
        canvas.full(&art.random_leader, at.x, at.y);
    }
    canvas.full(&art.player_screen, 0.0, 0.0);
    canvas.centred("PLAYER SETUP", 214.0, 50.0, 24);
    canvas.centred("YOUR CIVILIZATION", 210.0, 95.0, 16);

    for index in 0..=CIVS.len() {
        let (id, label) = listed(index);
        canvas.civ_choice(index, label, setup.human == id, Some(Action::Civ(id)));
    }

    let description = match chosen {
        Some(civ) => format!(
            "{} of the {} ({})",
            civ.leader,
            civ.noun,
            civ.traits.join(", ")
        ),
        None => "A random leader".to_owned(),
    };
    let lines = wrap(&description, 16, 180.0);
    let top = 332.0 - 10.0 * lines.len().saturating_sub(1) as f32;
    for (row, line) in lines.iter().enumerate() {
        canvas.centred(line, 512.0, top + 20.0 * row as f32, 16);
    }

    canvas.centred("YOUR RIVALS", 792.0, 95.0, 16);
    let count = setup.rival_count();
    // Civ III spaces seven drop-downs widely; larger worlds pack them closer.
    let pitch = (308.0 / count as f32).floor().min(45.0);
    let height = (pitch - 1.0).min(21.0);
    for (seat, rival) in setup.rivals.iter().enumerate().take(count) {
        let y = 120.0 + pitch * seat as f32;
        let hover = canvas.control(662.0, y, 272.0, height, Action::OpenRival(seat));
        let at = canvas.origin + vec2(662.0, y);
        let fill = if hover {
            Color::from_rgba(222, 212, 180, 255)
        } else {
            Color::from_rgba(202, 193, 164, 255)
        };
        draw_rectangle(at.x, at.y, 272.0, height, fill);
        draw_rectangle_lines(at.x, at.y, 272.0, height, 2.0, FADED);
        let middle = y + height * 0.5;
        canvas.centred(short_name(*rival), 788.0, middle + 5.0, 15);
        // Civ III's arrow: a pale triangle in a dark box.
        draw_rectangle(at.x + 252.0, at.y + 1.0, 19.0, height - 2.0, INK);
        let tip = canvas.origin + vec2(923.5, middle + 4.0);
        let pale = Color::from_rgba(244, 236, 212, 255);
        draw_triangle(tip + vec2(-6.0, -8.0), tip + vec2(6.0, -8.0), tip, pale);
    }
    let all_random = setup.rivals[..count].iter().all(Option::is_none);
    let hover = canvas.control(737.0, 435.0, 130.0, 20.0, Action::AllRandom);
    canvas.button(vec2(747.0, 445.0), all_random, hover);
    let color = if all_random { CHOSEN_INK } else { INK };
    canvas.text("All Random", 773.0, 450.0, 15, color);

    draw_rules(canvas, setup);

    canvas.ok_cancel(vec2(958.0, 724.0), vec2(989.0, 724.0));

    if let Some(seat) = setup.open_rival {
        draw_rival_list(canvas, setup, seat);
    }
}

/// Victory switches, AI aggression and difficulty, across the lower half.
fn draw_rules(canvas: &mut Canvas, setup: &Setup) {
    canvas.centred("RULES", 125.0, 488.0, 15);
    let victories = setup.rules.victories;
    let conversions = setup.rules.cultural_conversions;
    let is_default = victories == Default::default() && conversions;
    let hover = canvas.control(307.0, 473.0, 130.0, 20.0, Action::DefaultRules);
    canvas.button(vec2(317.0, 483.0), is_default, hover);
    let color = if is_default { CHOSEN_INK } else { INK };
    canvas.text("Default Rules", 332.0, 488.0, 14, color);

    let allowed = [
        victories.space_race,
        victories.culture,
        victories.conquest,
        victories.domination,
        victories.diplomatic,
    ];
    for (index, (label, on)) in VICTORIES.into_iter().zip(allowed).enumerate() {
        let y = 512.0 + 24.0 * index as f32;
        canvas.check(label, vec2(82.0, y), on, Action::ToggleVictory(index));
    }
    let label = "Allow Cultural Conversions";
    let at = vec2(307.0, 512.0);
    canvas.check(label, at, conversions, Action::ToggleConversions);

    canvas.centred("AI AGGRESSION", 863.0, 488.0, 15);
    for (index, level) in Aggression::ALL.into_iter().enumerate() {
        let y = 512.0 + 22.0 * index as f32;
        let chosen = setup.rules.aggression == level;
        canvas.radio(
            level.name(),
            786.0,
            y,
            160.0,
            chosen,
            Action::Aggression(level),
        );
    }

    canvas.centred("DIFFICULTY", 143.0, 662.0, 15);
    for (index, level) in Difficulty::ALL.into_iter().enumerate() {
        let x = 137.0 + 107.0 * index as f32;
        let chosen = setup.rules.difficulty == level;
        let hover = canvas.control(x - 50.0, 686.0, 100.0, 58.0, Action::Difficulty(level));
        canvas.centred(level.name(), x, 702.0, 15);
        match level {
            Difficulty::Chieftain => canvas.centred("(Easiest)", x, 717.0, 12),
            Difficulty::Sid => canvas.centred("(Hardest)", x, 717.0, 12),
            _ => {}
        }
        canvas.button(vec2(x, 732.0), chosen, hover);
    }
}

/// The open drop-down, laid over the civilization list.
fn draw_rival_list(canvas: &mut Canvas, setup: &Setup, seat: usize) {
    // Nothing underneath can be clicked while the list is open.
    canvas.controls.clear();
    canvas.control(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y, Action::CloseList);
    let at = canvas.origin + vec2(70.0, 80.0);
    draw_rectangle(
        at.x,
        at.y,
        322.0,
        378.0,
        Color::from_rgba(250, 238, 207, 255),
    );
    draw_rectangle_lines(at.x, at.y, 322.0, 378.0, 2.0, INK);
    canvas.centred(&format!("RIVAL {}", seat + 1), 231.0, 104.0, 16);
    for index in 0..=CIVS.len() {
        let (id, label) = listed(index);
        let free = id.is_none_or(|id| !setup.taken(id, seat));
        let action = free.then_some(Action::PickRival(id));
        canvas.civ_choice(index, label, setup.rivals[seat] == id, action);
    }
}

/// Greedy line breaking.
fn wrap(text: &str, size: u16, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if measure_cached(&format!("{line} {word}"), size).width <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_world_comes_back_as_it_was_chosen() {
        let path = std::env::temp_dir().join(format!("civcraft-world-{}", std::process::id()));
        assert!(NewGame::load(&path).is_none());
        let mut chosen = quick_start(7);
        chosen.roster.rivals[0] = chosen.roster.human;
        chosen.rules.victories = Default::default();
        chosen.save(&path).unwrap();
        let mut stored: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(stored["generator"], "genesis");
        // Older files name a retired generator, or none.
        stored["generator"] = "Fractal".into();
        std::fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
        let kept = NewGame::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(format!("{:?}", kept.world), format!("{:?}", chosen.world));
        assert_eq!(format!("{:?}", kept.roster), format!("{:?}", chosen.roster));
        assert_eq!((kept.rules, kept.seed), (chosen.rules, chosen.seed));
    }

    #[test]
    fn the_generator_on_the_command_line_is_used_and_remembered() {
        let path = std::env::temp_dir().join(format!("civcraft-civ3-{}", std::process::id()));
        let chosen = quick_start(7).with_generator(Some(MapGenerator::Civ3));
        chosen.save(&path).unwrap();
        let kept = NewGame::load(&path).unwrap().with_generator(None);
        assert_eq!(kept.world.generator, MapGenerator::Civ3);
        let mut stored: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        stored.as_object_mut().unwrap().remove("generator");
        std::fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
        let kept = NewGame::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(kept.world.generator, MapGenerator::Genesis);
    }

    #[test]
    fn choices_become_world_settings_and_a_roster() {
        let mut setup = Setup::new(3);
        setup.apply(Action::Size(Some(0)));
        setup.apply(Action::Land(Some(2)));
        setup.apply(Action::Setting(2, Some(0)));
        setup.apply(Action::OpenRival(1));
        setup.apply(Action::PickRival(Some("japan")));
        let world = setup.world();
        assert_eq!(world.size, MapSize::Tiny);
        assert_eq!(world.settings.landform, Landform::Archipelago);
        assert_eq!(world.settings.ocean_coverage, OceanCoverage::Percent80);
        assert_eq!(world.settings.age, WorldAge::Billion3);
        assert_eq!(setup.roster().rivals, [None, Some("japan"), None]);

        // Taking a rival's civilization frees the rival's seat.
        setup.apply(Action::Civ(Some("japan")));
        assert_eq!(setup.roster().rivals, [None; 3]);
    }

    #[test]
    fn rule_choices_reach_the_game_rules() {
        let mut setup = Setup::new(3);
        assert_eq!(setup.game_rules(), GameRules::default());
        setup.apply(Action::Difficulty(Difficulty::Sid));
        setup.apply(Action::ToggleVictory(2));
        setup.apply(Action::Barbarians(Some(Barbarians::Raging)));
        let rules = setup.game_rules();
        assert_eq!(rules.difficulty, Difficulty::Sid);
        assert_eq!(rules.barbarians, Barbarians::Raging);
        assert!(!rules.victories.conquest);
        setup.apply(Action::ToggleConversions);
        assert!(!setup.game_rules().cultural_conversions);
        setup.apply(Action::DefaultRules);
        assert!(setup.game_rules().cultural_conversions);
        assert!(setup.game_rules().victories.conquest);
    }

    #[test]
    fn the_list_names_every_civilization_once() {
        let listed: std::collections::HashSet<_> = CIVS.iter().map(|&(id, _)| id).collect();
        assert_eq!(listed.len(), civilizations::all().len());
        assert!(listed.iter().all(|id| civilizations::by_id(id).is_some()));
    }

    #[test]
    fn a_leader_picked_again_after_random_starts_neutral() {
        let mut setup = Setup::new(3);
        let look =
            |setup: &Setup, elapsed| setup.face.advance("rome", Attitude::Gracious, elapsed, 0.0);
        let neutral = look(&setup, 0.0);
        assert!(look(&setup, 10.0) < neutral);
        setup.apply(Action::Civ(None));
        setup.apply(Action::Civ(Some("rome")));
        assert_eq!(look(&setup, 0.0), neutral);
    }

    #[test]
    fn cancel_steps_back_before_quitting() {
        let mut setup = Setup::new(3);
        assert!(matches!(setup.apply(Action::Accept), Outcome::Continue));
        setup.apply(Action::OpenRival(0));
        setup.apply(Action::Cancel);
        assert_eq!(setup.page, Page::Player);
        setup.apply(Action::Cancel);
        assert_eq!(setup.page, Page::World);
        assert!(matches!(setup.apply(Action::Cancel), Outcome::Quit));
    }

    #[test]
    fn picking_a_rival_clears_it_from_hidden_seats() {
        let mut setup = Setup::new(1);
        setup.rivals[10] = Some("japan");
        setup.apply(Action::OpenRival(0));
        setup.apply(Action::PickRival(Some("japan")));
        assert_eq!(setup.rivals[0], Some("japan"));
        assert_eq!(setup.rivals[10], None);
    }
}
