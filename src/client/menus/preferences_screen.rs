//! Civ III's Preferences screen, opened from the main screen and the Main Menu.
//! Boxes for what is not built are greyed.

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use super::{
    Color, MouseButton, Rect, Texture2D, UiAction, Vec2, draw_text, is_mouse_button_down,
    measure_cached, screen_height, screen_width, ui_pointer, vec2,
};
use crate::client::ui::{
    COMBO_HEIGHT, COMBO_ROW, DARK_INK, SCREEN_SIZE, centred, combo_edge, combo_row_sized, sprite,
};

/// The size of each option's words; the headings keep their own.
const OPTION: u16 = 13;

const GREYED: Color = Color::new(0.27, 0.25, 0.2, 1.0);

/// What the screen sets, kept from one run to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub(crate) autosave: bool,
    all_muted: bool,
    all_volume: u8,
    music_muted: bool,
    music_volume: u8,
    sfx_muted: bool,
    sfx_volume: u8,
    always_wait: bool,
    animate_battles: bool,
    animate_manual_moves: bool,
    animate_automatic_moves: bool,
    animate_enemy_moves: bool,
    #[serde(default = "default_scroll_speed")]
    scroll_speed: u8,
    #[serde(default = "on")]
    wonder_popup: bool,
    #[serde(default = "on")]
    disorder_popup: bool,
    #[serde(rename = "show_build_orders")]
    build_orders: bool,
    capital_governor_default: bool,
    repeat_units: bool,
    #[serde(default = "on")]
    team_disc: bool,
    terrain_yields: bool,
    pop_dropshadow: bool,
    no_population_warnings: bool,
    advanced_unit_buttons: bool,
    show_manual_moves: bool,
    units_over_cities: bool,
    animate_friend_moves: bool,
    cancel_for_friendly: bool,
    cancel_for_enemy: bool,
}

fn on() -> bool {
    true
}

/// The Map Scroll Speed choices, with the camera step each gives per arrow press.
const SCROLL_SPEEDS: [(&str, f32); 3] = [("Slow", 0.25), ("Normal", 0.5), ("Fast", 1.0)];
const NORMAL_SCROLL_SPEED: u8 = 1;

fn default_scroll_speed() -> u8 {
    NORMAL_SCROLL_SPEED
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Toggle {
    AlwaysWait,
    AnimateBattles,
    AnimateManualMoves,
    AnimateAutomaticMoves,
    AnimateEnemyMoves,
    WonderPopup,
    DisorderPopup,
    BuildOrders,
    CapitalGovernorDefault,
    RepeatUnits,
    TeamDisc,
    TerrainYields,
    PopDropshadow,
    NoPopulationWarnings,
    AdvancedUnitButtons,
    ShowManualMoves,
    UnitsOverCities,
    AnimateFriendMoves,
    CancelForFriendly,
    CancelForEnemy,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            autosave: false,
            all_muted: false,
            all_volume: 100,
            music_muted: false,
            music_volume: 50,
            sfx_muted: false,
            sfx_volume: 50,
            always_wait: true,
            animate_battles: true,
            animate_manual_moves: true,
            animate_automatic_moves: true,
            animate_enemy_moves: true,
            scroll_speed: NORMAL_SCROLL_SPEED,
            wonder_popup: true,
            disorder_popup: true,
            build_orders: false,
            capital_governor_default: false,
            repeat_units: false,
            team_disc: true,
            terrain_yields: false,
            pop_dropshadow: true,
            no_population_warnings: false,
            advanced_unit_buttons: true,
            show_manual_moves: true,
            units_over_cities: true,
            animate_friend_moves: true,
            cancel_for_friendly: false,
            cancel_for_enemy: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Channel {
    All,
    Music,
    Effects,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    ToggleAutosave,
    Toggle(Toggle),
    ToggleSound(Channel),
    SetVolume(Channel, u8),
    SetScrollSpeed(u8),
}

impl Preferences {
    pub(in crate::client) fn apply(&mut self, change: Change) {
        match change {
            Change::ToggleAutosave => self.autosave = !self.autosave,
            Change::SetScrollSpeed(speed) => {
                self.scroll_speed = speed.min(SCROLL_SPEEDS.len() as u8 - 1);
            }
            Change::Toggle(toggle) => {
                let on = self.option(toggle);
                *on = !*on;
            }
            Change::ToggleSound(channel) => {
                let muted = self.channel(channel).0;
                *muted = !*muted;
            }
            Change::SetVolume(channel, volume) => *self.channel(channel).1 = volume.min(100),
        }
    }

    fn option(&mut self, toggle: Toggle) -> &mut bool {
        match toggle {
            Toggle::AlwaysWait => &mut self.always_wait,
            Toggle::AnimateBattles => &mut self.animate_battles,
            Toggle::AnimateManualMoves => &mut self.animate_manual_moves,
            Toggle::AnimateAutomaticMoves => &mut self.animate_automatic_moves,
            Toggle::AnimateEnemyMoves => &mut self.animate_enemy_moves,
            Toggle::WonderPopup => &mut self.wonder_popup,
            Toggle::DisorderPopup => &mut self.disorder_popup,
            Toggle::BuildOrders => &mut self.build_orders,
            Toggle::CapitalGovernorDefault => &mut self.capital_governor_default,
            Toggle::RepeatUnits => &mut self.repeat_units,
            Toggle::TerrainYields => &mut self.terrain_yields,
            Toggle::TeamDisc => &mut self.team_disc,
            Toggle::PopDropshadow => &mut self.pop_dropshadow,
            Toggle::NoPopulationWarnings => &mut self.no_population_warnings,
            Toggle::AdvancedUnitButtons => &mut self.advanced_unit_buttons,
            Toggle::ShowManualMoves => &mut self.show_manual_moves,
            Toggle::UnitsOverCities => &mut self.units_over_cities,
            Toggle::AnimateFriendMoves => &mut self.animate_friend_moves,
            Toggle::CancelForFriendly => &mut self.cancel_for_friendly,
            Toggle::CancelForEnemy => &mut self.cancel_for_enemy,
        }
    }

    pub(crate) fn is_on(mut self, toggle: Toggle) -> bool {
        *self.option(toggle)
    }

    /// A missing or unreadable file gives the defaults.
    pub(crate) fn load(path: &std::path::Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(crate) fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        std::fs::write(path, bytes).map_err(|error| error.to_string())
    }

    fn channel(&mut self, channel: Channel) -> (&mut bool, &mut u8) {
        match channel {
            Channel::All => (&mut self.all_muted, &mut self.all_volume),
            Channel::Music => (&mut self.music_muted, &mut self.music_volume),
            Channel::Effects => (&mut self.sfx_muted, &mut self.sfx_volume),
        }
    }

    /// The camera step for one arrow-key press, from Map Scroll Speed.
    pub(crate) fn pan_step(&self) -> f32 {
        SCROLL_SPEEDS[usize::from(self.scroll_speed) % SCROLL_SPEEDS.len()].1
    }

    /// Whether the music is silent, and how loud it is under the master volume.
    pub(crate) fn music(&self) -> (bool, u8) {
        self.mixed(self.music_muted, self.music_volume)
    }

    /// The same for sound effects.
    pub(crate) fn effects(&self) -> (bool, u8) {
        self.mixed(self.sfx_muted, self.sfx_volume)
    }

    fn mixed(&self, muted: bool, volume: u8) -> (bool, u8) {
        let level = u16::from(volume) * u16::from(self.all_volume) / 100;
        (self.all_muted || muted, level as u8)
    }
}

/// The screen's words, which `labels.txt` lists in one run.
struct Words(Vec<String>);

impl Words {
    fn read(labels: &str) -> Self {
        Self(
            labels
                .lines()
                .map(str::trim)
                .skip_while(|line| *line != "Map Scroll Speed")
                .take(39)
                .map(str::to_owned)
                .collect(),
        )
    }

    fn get(&self, index: usize) -> &str {
        self.0.get(index).map_or("", String::as_str)
    }
}

/// Each checkbox: the middle of its box and which word names it.
fn boxes() -> impl Iterator<Item = (Vec2, usize)> {
    // The left of each column, its top, its first word and its rows.
    [
        (110.0, 150.0, 1, &[0, 1, 2, 3, 4, 5][..]),
        (407.0, 150.0, 7, &[0, 1, 2, 3, 4, 5]),
        (665.0, 150.0, 13, &[0, 1, 2, 5]),
        (110.0, 353.0, 17, &[0, 1, 2, 3, 4, 5]),
        (407.0, 353.0, 23, &[0, 1, 2, 3, 4]),
        (665.0, 353.0, 28, &[0, 1, 2]),
    ]
    .into_iter()
    .flat_map(|(x, top, first, rows)| {
        rows.iter()
            .enumerate()
            .map(move |(index, &row)| (vec2(x, top + 22.0 * row as f32), first + index))
    })
}

/// What the box named by a word sets, if it is built.
fn box_change(word: usize) -> Option<Change> {
    let toggle = match word {
        1 => return Some(Change::ToggleAutosave),
        3 => Toggle::AlwaysWait,
        23 => Toggle::AnimateBattles,
        24 => Toggle::AnimateManualMoves,
        25 => Toggle::AnimateAutomaticMoves,
        27 => Toggle::AnimateEnemyMoves,
        6 => Toggle::WonderPopup,
        7 => Toggle::DisorderPopup,
        10 => Toggle::BuildOrders,
        2 => Toggle::CapitalGovernorDefault,
        30 => Toggle::RepeatUnits,
        8 => Toggle::TerrainYields,
        22 => Toggle::TeamDisc,
        9 => Toggle::PopDropshadow,
        12 => Toggle::NoPopulationWarnings,
        14 => Toggle::AdvancedUnitButtons,
        17 => Toggle::ShowManualMoves,
        21 => Toggle::UnitsOverCities,
        26 => Toggle::AnimateFriendMoves,
        28 => Toggle::CancelForFriendly,
        29 => Toggle::CancelForEnemy,
        _ => return None,
    };
    Some(Change::Toggle(toggle))
}

pub(in crate::client) struct PreferencesArt {
    background: Texture2D,
    combo: crate::client::ui::ComboArt,
    /// Empty, hovered and ticked.
    checks: Texture2D,
    pub(in crate::client) scroll: Texture2D,
    words: Words,
}

impl PreferencesArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let texture = |name: &str| {
            crate::client::ui::pcx_texture(&media.resolve(name)?, &crate::client::ui::KEYS)
        };
        Ok(Self {
            background: texture("civ3PTW/Art/interface/x_pref background.pcx")?,
            combo: crate::client::ui::ComboArt::load(media)?,
            checks: texture("Conquests/Art/3checkboxes-USE.pcx")?,
            scroll: chrome.scroll.clone(),
            words: Words::read(&super::script_text::read(media, "labels.txt")?),
        })
    }

    /// Draws the screen and adds its controls. The O and X are the caller's.
    pub(in crate::client) fn draw(
        &self,
        preferences: Preferences,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let mouse = ui_pointer();
        sprite(
            &self.background,
            Rect::new(0.0, 0.0, SCREEN_SIZE.x, SCREEN_SIZE.y),
            origin,
        );
        let words = &self.words;
        centred(words.get(35), origin + vec2(512.0, 48.0), 26, DARK_INK);
        for (section, top) in [(36, 131.0), (37, 333.0), (38, 541.0)] {
            let at = origin + vec2(100.0, top);
            draw_text(words.get(section), at.x, at.y, 22.0, DARK_INK);
        }
        let mut check = |centre: Vec2, label: &str, ticked: bool, change: Option<Change>| {
            let at = origin + centre;
            let width = measure_cached(label, OPTION).width;
            let hit = Rect::new(at.x - 8.0, at.y - 10.0, width + 23.0, 20.0);
            let column = if ticked {
                33.0
            } else if change.is_some() && hit.contains(mouse) {
                17.0
            } else {
                1.0
            };
            sprite(
                &self.checks,
                Rect::new(column, 1.0, 15.0, 15.0),
                at - vec2(7.0, 7.0),
            );
            let color = if change.is_some() { DARK_INK } else { GREYED };
            draw_text(label, at.x + 12.0, at.y + 5.0, f32::from(OPTION), color);
            if let Some(change) = change {
                actions.push((hit, UiAction::Preference(change)));
            }
        };
        for (centre, word) in boxes() {
            let change = box_change(word);
            let ticked = match change {
                Some(Change::Toggle(toggle)) => preferences.is_on(toggle),
                Some(_) => preferences.autosave,
                None => false,
            };
            check(centre, words.get(word), ticked, change);
        }
        let sliders = [
            (Channel::All, preferences.all_muted, preferences.all_volume),
            (
                Channel::Music,
                preferences.music_muted,
                preferences.music_volume,
            ),
            (
                Channel::Effects,
                preferences.sfx_muted,
                preferences.sfx_volume,
            ),
        ];
        for (row, (channel, muted, _)) in sliders.into_iter().enumerate() {
            let centre = vec2(110.0, 562.0 + 30.0 * row as f32);
            let change = Change::ToggleSound(channel);
            check(centre, words.get(31 + row), !muted, Some(change));
        }
        // Map Scroll Speed is the city governor's combo box, over the box the
        // background art draws for it.
        centred(words.get(0), origin + vec2(794.0, 218.0), OPTION, DARK_INK);
        let picked = usize::from(preferences.scroll_speed) % SCROLL_SPEEDS.len();
        let field = speed_field(origin);
        self.combo
            .draw_sized(field, SCROLL_SPEEDS[picked].0, OPTION);
        actions.push((field, UiAction::ToggleScrollSpeeds));

        for (row, (channel, _, volume)) in sliders.into_iter().enumerate() {
            let top = origin.y + 552.0 + 30.0 * row as f32;
            let set = |volume| UiAction::Preference(Change::SetVolume(channel, volume));
            for (x, source, to) in [
                (261.0, 94.0, volume.saturating_sub(10)),
                (647.0, 71.0, (volume + 10).min(100)),
            ] {
                crate::client::ui::arrow_button(
                    &self.scroll,
                    vec2(origin.x + x, top + 1.0),
                    vec2(source, 2.0),
                    vec2(0.0, 23.0),
                    set(to),
                    actions,
                );
            }
            let (left, travel) = (origin.x + 281.0, 345.0);
            let track = Rect::new(left, top, travel + 20.0, 21.0);
            sprite(
                &self.scroll,
                Rect::new(46.0, 139.0, 20.0, 20.0),
                vec2(
                    left + (travel * f32::from(volume) / 100.0).round(),
                    top + 1.0,
                ),
            );
            for tick in 0..=10_u8 {
                let x = left + 10.0 + travel * f32::from(tick) / 10.0;
                let hit = Rect::new(x - travel / 20.0, top, travel / 10.0, 21.0);
                // The end ticks stop where the arrows begin.
                let hit = hit.intersect(track).unwrap_or(hit);
                actions.push((hit, set(tick * 10)));
            }
            let mouse = ui_pointer();
            if is_mouse_button_down(MouseButton::Left) && track.contains(mouse) {
                let thumb_center = mouse.x.clamp(left + 10.0, left + 10.0 + travel);
                let dragged = (((thumb_center - (left + 10.0)) / travel) * 100.0).round() as u8;
                actions.push((track, set(dragged)));
            }
        }
    }

    /// The open Map Scroll Speed list, drawn over everything else on the
    /// screen, O and X included.
    pub(in crate::client) fn draw_scroll_speeds(
        &self,
        preferences: Preferences,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let field = speed_field(origin);
        let picked = usize::from(preferences.scroll_speed) % SCROLL_SPEEDS.len();
        // A click anywhere else closes the list, as the governor's does.
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        actions.push((screen, UiAction::ToggleScrollSpeeds));
        let height = SCROLL_SPEEDS.len() as f32 * COMBO_ROW;
        combo_edge(Rect::new(field.x, field.bottom(), field.w, height));
        for (index, (label, _)) in SCROLL_SPEEDS.iter().enumerate() {
            let y = field.bottom() + index as f32 * COMBO_ROW;
            let hit = Rect::new(field.x, y, field.w, COMBO_ROW);
            combo_row_sized(hit, label, index == picked, OPTION);
            let speed = Change::SetScrollSpeed(index as u8);
            actions.push((hit, UiAction::PickScrollSpeed(speed)));
        }
    }
}

/// Map Scroll Speed's combo box, over the box the background art draws for it.
fn speed_field(origin: Vec2) -> Rect {
    Rect::new(origin.x + 716.0, origin.y + 225.0, 154.0, COMBO_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_set_comes_back_and_a_bad_file_gives_the_defaults() {
        let dir = std::env::temp_dir().join(format!("civcraft-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("prefs.json");
        assert_eq!(Preferences::load(&path), Preferences::default());
        let mut preferences = Preferences::default();
        preferences.apply(Change::ToggleAutosave);
        preferences.apply(Change::SetVolume(Channel::Music, 20));
        preferences.apply(Change::Toggle(Toggle::AnimateBattles));
        preferences.save(&path).unwrap();
        assert_eq!(Preferences::load(&path), preferences);
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Preferences::load(&path), Preferences::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn each_built_option_starts_ticked_and_has_its_own_box() {
        let mut preferences = Preferences::default();
        for (word, toggle) in [
            (3, Toggle::AlwaysWait),
            (23, Toggle::AnimateBattles),
            (24, Toggle::AnimateManualMoves),
            (25, Toggle::AnimateAutomaticMoves),
            (27, Toggle::AnimateEnemyMoves),
            (6, Toggle::WonderPopup),
            (7, Toggle::DisorderPopup),
            (22, Toggle::TeamDisc),
        ] {
            assert_eq!(box_change(word), Some(Change::Toggle(toggle)));
            assert!(preferences.is_on(toggle));
            preferences.apply(Change::Toggle(toggle));
            assert!(!preferences.is_on(toggle));
        }
        // Build orders open the city screen for a finished unit, so they are
        // opt-in: by default the new unit is focused instead.
        assert_eq!(box_change(10), Some(Change::Toggle(Toggle::BuildOrders)));
        assert!(!preferences.is_on(Toggle::BuildOrders));
        assert_eq!(box_change(1), Some(Change::ToggleAutosave));
        assert_eq!(
            box_change(2),
            Some(Change::Toggle(Toggle::CapitalGovernorDefault))
        );
        // Word 30 is "Always Build Previously Built Unit", after the two
        // Cancel Orders boxes.
        assert_eq!(box_change(30), Some(Change::Toggle(Toggle::RepeatUnits)));
        assert_eq!(box_change(29), Some(Change::Toggle(Toggle::CancelForEnemy)));
        assert_eq!(
            box_change(28),
            Some(Change::Toggle(Toggle::CancelForFriendly))
        );
        // Still unbuilt: the book cursor, tutorial, colour-blind help,
        // renegotiating deals, following other moves and multiplayer.
        assert_eq!(box_change(8), Some(Change::Toggle(Toggle::TerrainYields)));
        assert!(!preferences.is_on(Toggle::TerrainYields));
        for word in [4, 5, 11, 13, 15, 16, 18, 19, 20] {
            assert_eq!(box_change(word), None);
        }
    }

    #[test]
    fn the_master_volume_scales_and_silences_both_channels() {
        let mut preferences = Preferences::default();
        assert_eq!(preferences.music(), (false, 50));
        preferences.apply(Change::SetVolume(Channel::All, 40));
        preferences.apply(Change::SetVolume(Channel::Effects, 200));
        assert_eq!(preferences.music(), (false, 20));
        assert_eq!(preferences.effects(), (false, 40));
        preferences.apply(Change::ToggleSound(Channel::All));
        assert!(preferences.music().0 && preferences.effects().0);
    }

    #[test]
    fn the_capital_governor_and_repeat_options_start_off() {
        let preferences = Preferences::default();
        assert!(!preferences.is_on(Toggle::CapitalGovernorDefault));
        assert!(!preferences.is_on(Toggle::RepeatUnits));
    }

    #[test]
    fn the_picked_map_scroll_speed_sets_the_pan_step() {
        let mut preferences = Preferences::default();
        assert_eq!(preferences.pan_step(), 0.5);
        preferences.apply(Change::SetScrollSpeed(2));
        assert_eq!(preferences.pan_step(), 1.0);
        preferences.apply(Change::SetScrollSpeed(0));
        assert_eq!(preferences.pan_step(), 0.25);
        preferences.apply(Change::SetScrollSpeed(9));
        assert_eq!(preferences.pan_step(), 1.0);
    }

    #[test]
    fn a_saved_file_without_a_scroll_speed_keeps_the_normal_speed() {
        let saved = r#"{"autosave":true,"all_muted":false,"all_volume":100,"music_muted":false,
            "music_volume":50,"sfx_muted":false,"sfx_volume":50,"always_wait":true,
            "animate_battles":true,"animate_manual_moves":true,"animate_automatic_moves":true,
            "animate_enemy_moves":true}"#;
        let loaded: Preferences = serde_json::from_str(saved).unwrap();
        assert_eq!(loaded.pan_step(), 0.5);
        assert!(loaded.autosave);
    }

    #[test]
    fn every_box_has_its_own_word_from_the_run_of_labels() {
        let words: Vec<_> = boxes().map(|(_, word)| word).collect();
        assert_eq!(words, (1..31).collect::<Vec<_>>());
        let read = Words::read("Before\nMap Scroll Speed\nFirst box\n");
        assert_eq!((read.get(1), read.get(2)), ("First box", ""));
    }
}
