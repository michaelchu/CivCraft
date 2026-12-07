//! Civ III's Preferences screen, opened from the main screen and the Main Menu.
//! Only auto-save and sound are built; every other box is greyed.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::{centred, sprite};
use super::media::MediaResolver;
use super::*;

pub(super) const SIZE: Vec2 = Vec2::new(1024.0, 768.0);
const INK: Color = Color::new(0.05, 0.05, 0.04, 1.0);
const GREYED: Color = Color::new(0.27, 0.25, 0.2, 1.0);

/// What the screen sets. It lasts as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Preferences {
    pub(crate) autosave: bool,
    all_muted: bool,
    all_volume: u8,
    music_muted: bool,
    music_volume: u8,
    sfx_muted: bool,
    sfx_volume: u8,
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
    ToggleSound(Channel),
    SetVolume(Channel, u8),
}

impl Preferences {
    pub(super) fn apply(&mut self, change: Change) {
        match change {
            Change::ToggleAutosave => self.autosave = !self.autosave,
            Change::ToggleSound(channel) => {
                let muted = self.channel(channel).0;
                *muted = !*muted;
            }
            Change::SetVolume(channel, volume) => *self.channel(channel).1 = volume.min(100),
        }
    }

    fn channel(&mut self, channel: Channel) -> (&mut bool, &mut u8) {
        match channel {
            Channel::All => (&mut self.all_muted, &mut self.all_volume),
            Channel::Music => (&mut self.music_muted, &mut self.music_volume),
            Channel::Effects => (&mut self.sfx_muted, &mut self.sfx_volume),
        }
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

pub(super) struct PreferencesArt {
    background: Texture2D,
    /// Empty, hovered and ticked.
    checks: Texture2D,
    scroll: Texture2D,
    words: Words,
}

impl PreferencesArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let texture = |name: &str| -> AssetResult<Texture2D> {
            let path = media.resolve(name)?;
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            let image = super::tileset::decode_pcx(&bytes, &[254, 255])
                .map_err(|error| AssetError::decode(&path, error))?;
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            Ok(texture)
        };
        Ok(Self {
            background: texture("civ3PTW/Art/interface/x_pref background.pcx")?,
            checks: texture("Conquests/Art/3checkboxes-USE.pcx")?,
            scroll: texture("Art/scroll.pcx")?,
            words: Words::read(&super::script_text::read(media, "labels.txt")?),
        })
    }

    /// Draws the screen and adds its controls. The O and X are the caller's.
    pub(super) fn draw(
        &self,
        preferences: Preferences,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let mouse = ui_pointer();
        sprite(
            &self.background,
            Rect::new(0.0, 0.0, SIZE.x, SIZE.y),
            origin,
        );
        let words = &self.words;
        centred(words.get(35), origin + vec2(512.0, 48.0), 26, INK);
        for (section, top) in [(36, 131.0), (37, 333.0), (38, 541.0)] {
            let at = origin + vec2(100.0, top);
            draw_text(words.get(section), at.x, at.y, 22.0, INK);
        }
        let mut check = |centre: Vec2, label: &str, ticked: bool, change: Option<Change>| {
            let at = origin + centre;
            let width = measure_cached(label, 14).width;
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
            let color = if change.is_some() { INK } else { GREYED };
            draw_text(label, at.x + 12.0, at.y + 5.0, 14.0, color);
            if let Some(change) = change {
                actions.push((hit, UiAction::Preference(change)));
            }
        };
        for (centre, word) in boxes() {
            let autosave = word == 1;
            check(
                centre,
                words.get(word),
                autosave && preferences.autosave,
                autosave.then_some(Change::ToggleAutosave),
            );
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
        // The scroll speed is not built, so its list stays shut.
        centred(words.get(0), origin + vec2(794.0, 218.0), 15, GREYED);
        centred("Normal", origin + vec2(785.0, 241.0), 15, GREYED);

        for (row, (channel, _, volume)) in sliders.into_iter().enumerate() {
            let top = origin.y + 552.0 + 30.0 * row as f32;
            let set = |volume| UiAction::Preference(Change::SetVolume(channel, volume));
            for (x, source, to) in [
                (261.0, 94.0, volume.saturating_sub(10)),
                (647.0, 71.0, (volume + 10).min(100)),
            ] {
                let button = Rect::new(origin.x + x, top + 1.0, 19.0, 19.0);
                let lit = if button.contains(mouse) { 23.0 } else { 0.0 };
                sprite(
                    &self.scroll,
                    Rect::new(source, 2.0 + lit, 19.0, 19.0),
                    button.point(),
                );
                actions.push((button, set(to)));
            }
            let (left, travel) = (origin.x + 281.0, 345.0);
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
                let hit = hit
                    .intersect(Rect::new(left, top, travel + 20.0, 21.0))
                    .unwrap_or(hit);
                actions.push((hit, set(tick * 10)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn every_box_has_its_own_word_from_the_run_of_labels() {
        let words: Vec<_> = boxes().map(|(_, word)| word).collect();
        assert_eq!(words, (1..31).collect::<Vec<_>>());
        let read = Words::read("Before\nMap Scroll Speed\nFirst box\n");
        assert_eq!((read.get(1), read.get(2)), ("First box", ""));
    }
}
