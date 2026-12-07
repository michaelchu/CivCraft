//! Civ III's "Choose Your World" and "Player Setup" screens, shown before a
//! campaign starts.

use super::asset_error::AssetResult;
use super::assets::AssetContext;
use super::font::draw_text;
use super::new_game_art::NewGameArt;
use super::ui::measure_cached;
use crate::mapgen::{Climate, Landform, MapSize, OceanCoverage, Temperature, WorldAge};
use crate::rules::civilizations::{self, Civilization, RosterChoice};
use crate::world_setup::WorldSetup;
use macroquad::prelude::*;

const SCREEN_SIZE: Vec2 = vec2(1024.0, 768.0);
const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
const FADED: Color = Color::new(0.17, 0.11, 0.05, 0.4);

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
const SETTING_TITLES: [&str; 3] = ["Climate", "Temperature", "Age"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    World,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Size(Option<usize>),
    /// A thumbnail index counting across the three water groups.
    Land(Option<usize>),
    /// Climate, temperature or age, then the choice within it.
    Setting(usize, Option<usize>),
    Civ(Option<&'static str>),
    OpenRival(usize),
    PickRival(Option<&'static str>),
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
    rivals: [Option<&'static str>; 15],
    open_rival: Option<usize>,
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
            rivals: [None; 15],
            open_rival: None,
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

    fn rival_count(&self) -> usize {
        self.map_size().civilization_count() - 1
    }

    fn roster(&self) -> RosterChoice {
        RosterChoice {
            human: self.human,
            rivals: self.rivals[..self.rival_count()].to_vec(),
        }
    }

    fn apply(&mut self, action: Action) -> Outcome {
        match action {
            Action::Size(size) => self.size = size,
            Action::Land(land) => self.land = land,
            Action::Setting(setting, value) => self.settings[setting] = value,
            Action::Civ(id) => {
                self.human = id;
                for rival in &mut self.rivals {
                    if id.is_some() && *rival == id {
                        *rival = None;
                    }
                }
            }
            Action::OpenRival(seat) => self.open_rival = Some(seat),
            Action::PickRival(id) => {
                if let Some(seat) = self.open_rival.take() {
                    self.rivals[seat] = id;
                }
            }
            Action::CloseList => self.open_rival = None,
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
    pub(crate) seed: u64,
}

/// Runs the setup screens until the player starts a game; `None` means quit.
pub(crate) async fn choose_new_game(
    context: &AssetContext,
    seed: u64,
) -> AssetResult<Option<NewGame>> {
    let art = NewGameArt::load(&context.media)?;
    let mut civs: Vec<_> = civilizations::all().iter().collect();
    civs.sort_by_key(|civ| civ.name.as_str());
    let mut setup = Setup::new(seed);
    loop {
        let controls = draw(&setup, &art, &civs);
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
        match action.map(|action| setup.apply(action)) {
            Some(Outcome::Start) => {
                return Ok(Some(NewGame {
                    world: setup.world(),
                    roster: setup.roster(),
                    seed: setup.seed,
                }));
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

    /// A Civ III check box with its label.
    fn radio(&mut self, label: &str, x: f32, y: f32, w: f32, chosen: bool, action: Action) {
        let hover = self.control(x, y, w, 20.0, action);
        let column = if chosen {
            1.0
        } else if hover {
            2.0
        } else {
            0.0
        };
        let source = Rect::new(1.0 + 16.0 * column, 1.0, 15.0, 15.0);
        self.image(&self.art.checks, source, x, y + 2.0);
        self.text(label, x + 21.0, y + 15.0, 15, INK);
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

fn draw(setup: &Setup, art: &NewGameArt, civs: &[&'static Civilization]) -> Controls {
    let mut canvas = Canvas {
        origin: ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor(),
        mouse: Vec2::from(mouse_position()),
        art,
        controls: Vec::new(),
    };
    clear_background(Color::from_rgba(23, 19, 13, 255));
    match setup.page {
        Page::World => draw_world(&mut canvas, setup),
        Page::Player => draw_player(&mut canvas, setup, civs),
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

fn draw_player(canvas: &mut Canvas, setup: &Setup, civs: &[&'static Civilization]) {
    let art = canvas.art;
    let chosen = setup.human.and_then(civilizations::by_id);
    // The portrait sits behind the see-through window in the background.
    let portrait = chosen
        .and_then(|civ| art.leaders.get(civ.id.as_str()))
        .unwrap_or(&art.random_leader);
    canvas.full(portrait, 414.0, 25.0);
    canvas.full(&art.player_screen, 0.0, 0.0);
    canvas.centred("PLAYER SETUP", 190.0, 50.0, 24);
    canvas.centred("YOUR CIV", 195.0, 95.0, 16);

    for index in 0..=civs.len() {
        let civ = index.checked_sub(1).map(|at| civs[at]);
        let id = civ.map(|civ| civ.id.as_str());
        let x = 82.0 + 156.0 * (index / 16) as f32;
        let y = 116.0 + 21.0 * (index % 16) as f32;
        let label = civ.map_or("Random", |civ| civ.name.as_str());
        let action = Action::Civ(id);
        canvas.radio(label, x, y, 150.0, setup.human == id, action);
    }

    match chosen {
        Some(civ) => {
            canvas.centred(&format!("{} of the", civ.leader), 514.0, 303.0, 17);
            canvas.centred(&civ.noun, 514.0, 322.0, 17);
            canvas.centred(&civ.traits.join(", "), 514.0, 344.0, 14);
            let [first, second] = civ.starting_techs;
            let techs = format!("{}, {}", first.name(), second.name());
            let size = if measure_cached(&techs, 13).width > 190.0 {
                11
            } else {
                13
            };
            canvas.centred(&techs, 514.0, 364.0, size);
        }
        None => canvas.centred("A random leader", 514.0, 332.0, 17),
    }

    canvas.centred("YOUR OPPONENTS", 830.0, 95.0, 16);
    let arrow_x = 902.0;
    for (seat, rival) in setup.rivals.iter().enumerate().take(setup.rival_count()) {
        let y = 115.0 + 22.5 * seat as f32;
        let hover = canvas.control(658.0, y, 270.0, 21.0, Action::OpenRival(seat));
        let at = canvas.origin + vec2(658.0, y);
        let fill = if hover {
            Color::from_rgba(255, 250, 232, 255)
        } else {
            Color::from_rgba(250, 238, 207, 255)
        };
        draw_rectangle(at.x, at.y, 270.0, 21.0, fill);
        draw_rectangle_lines(at.x, at.y, 270.0, 21.0, 1.0, FADED);
        let name = rival
            .and_then(civilizations::by_id)
            .map_or("Random", |civ| civ.name.as_str());
        canvas.text(name, 666.0, y + 16.0, 15, INK);
        let tip = canvas.origin + vec2(arrow_x + 12.0, y + 15.0);
        draw_triangle(tip + vec2(-6.0, -8.0), tip + vec2(6.0, -8.0), tip, INK);
    }

    canvas.centred("WORLD", 118.0, 488.0, 15);
    let world = setup.world();
    let settings = world.settings;
    let lines = [
        format!(
            "{} world, {}, {}",
            name_of(&SIZES, world.size),
            name_of(&LANDFORMS, settings.landform),
            name_of(&WATER, settings.ocean_coverage),
        ),
        format!(
            "{} climate, {}, {}",
            name_of(&CLIMATES, settings.climate),
            name_of(&TEMPERATURES, settings.temperature),
            name_of(&AGES, settings.age),
        ),
        format!("{} civilizations", world.size.civilization_count()),
    ];
    for (row, line) in lines.iter().enumerate() {
        canvas.text(line, 88.0, 535.0 + 28.0 * row as f32, 17, INK);
    }

    canvas.ok_cancel(vec2(958.0, 724.0), vec2(989.0, 724.0));

    if let Some(seat) = setup.open_rival {
        draw_rival_list(canvas, setup, civs, seat);
    }
}

/// The open drop-down, laid over the civilization list.
fn draw_rival_list(
    canvas: &mut Canvas,
    setup: &Setup,
    civs: &[&'static Civilization],
    seat: usize,
) {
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
    canvas.centred(&format!("OPPONENT {}", seat + 1), 231.0, 102.0, 16);
    for index in 0..=civs.len() {
        let civ = index.checked_sub(1).map(|at| civs[at]);
        let id = civ.map(|civ| civ.id.as_str());
        let x = 82.0 + 156.0 * (index / 16) as f32;
        let y = 116.0 + 21.0 * (index % 16) as f32;
        let label = civ.map_or("Random", |civ| civ.name.as_str());
        if id.is_some_and(|id| setup.taken(id, seat)) {
            canvas.text(label, x + 21.0, y + 15.0, 15, FADED);
        } else {
            let chosen = setup.rivals[seat] == id;
            canvas.radio(label, x, y, 150.0, chosen, Action::PickRival(id));
        }
    }
}

fn name_of<T: PartialEq + Copy>(options: &[(T, &'static str)], value: T) -> &'static str {
    options
        .iter()
        .find(|(option, _)| *option == value)
        .map_or("", |&(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
