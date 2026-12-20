//! Civ III art for the research screen.

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use crate::rules::Tech;
use macroquad::prelude::*;
use std::collections::HashMap;

pub(crate) struct ResearchArt {
    /// One background per era, with the prerequisite arrows painted on.
    pub(in crate::client) screens: [Texture2D; 4],
    /// `techboxes.pcx`: card frames by era, size and research state.
    pub(in crate::client) boxes: Texture2D,
    pub(in crate::client) icons: HashMap<usize, Texture2D>,
    /// Small unit and building icons by `icon_key` of their names.
    pub(in crate::client) unlocks: HashMap<String, Texture2D>,
    /// Where each unit's icon sits on `unit_sheet`.
    pub(in crate::client) unit_cells: HashMap<String, Rect>,
    pub(in crate::client) unit_sheet: std::path::PathBuf,
    /// Science advisor portraits: eras are rows, moods are columns.
    pub(in crate::client) advisor: Texture2D,
    /// What the advisor says about each advance, by `Tech` index:
    /// `script.txt` `#SCIENCEADVICETECH<n>`.
    pub(in crate::client) advice: HashMap<usize, String>,
    /// The advisor's verdict on our research and the mood he gives it, by
    /// `script.txt` tag: `#SCIENCEADVICERANK_*`.
    pub(in crate::client) ranks: HashMap<&'static str, (String, usize)>,
    pub(in crate::client) speech: Texture2D,
    /// `scienceNAV.pcx`: era buttons in three states, then the two arrows.
    pub(in crate::client) button: Texture2D,
    pub(in crate::client) exit: Texture2D,
    pub(in crate::client) optional: Texture2D,
    pub(in crate::client) optional_shadow: Option<Texture2D>,
}

/// Catalog names that `PediaIcons.txt` files under another name.
const ICON_ALIASES: [(&str, &str); 26] = [
    ("A.Smith's Trading Co.", "Trading_Company"),
    ("Apollo Program", "Apollo_Project"),
    ("City Walls", "Walls"),
    ("Coastal Defense", "Coastal_Fortress"),
    ("Coinage", "Wealth"),
    ("Copernicus' Observatory", "Solar_System"),
    ("Heroic Epic", "Epic"),
    ("Intelligence Agency", "Intelligence_Center"),
    ("Iron Works", "Great_Ironworks"),
    ("Isaac Newton's College", "Great_University"),
    ("J.S. Bach's Cathedral", "Grand_Cathedral"),
    ("Leonardo's Workshop", "Inventor's_Workshop"),
    ("Magellan's Expedition", "Circumnavigation"),
    ("Mass Transit", "Mass_Transit_System"),
    ("Mausoleum of Mausolos", "Mausoleum"),
    ("Mfg. Plant", "Manufacturing_Plant"),
    ("Power Plant", "Coal_Plant"),
    ("Research Lab", "Lab"),
    ("SAM Battery", "SAM_Missile_Battery"),
    ("SDI Defense", "SDI"),
    ("SS Docking Bay", "SS_Landing_Docking_Bay"),
    ("Shakespeare's Theater", "Great_Playhouse"),
    ("Statue of Zeus", "Zeus"),
    ("Sun Tzu's War Academy", "Art_of_War"),
    ("Temple of Artemis", "Artemis"),
    ("Tactical Nuke", "NUKE"),
];

/// Expansion units, whose icon file names carry no number. These are their
/// cells in `units_32.pcx`, as `conquests.biq` records them.
const EXPANSION_CELLS: [(&str, usize); 26] = [
    ("Berserk", 74),
    ("Conquistador", 75),
    ("Keshik", 76),
    ("Sipahi", 77),
    ("Gallic_Swordsman", 78),
    ("Hwacha", 79),
    ("Libyan_Mercenary", 80),
    ("Ansar_Warrior", 82),
    ("Medieval_Infantry", 84),
    ("Guerilla", 85),
    ("Enkidu_Warrior", 175),
    ("Chasquis_Scout", 176),
    ("Javelin_Thrower", 177),
    ("Crusader", 180),
    ("Swiss_Mercenary", 181),
    ("WWII_Paratrooper", 185),
    ("Three_Man_Chariot", 186),
    ("Ancient_Cavalry", 187),
    ("Trebuchet", 190),
    ("Curragh", 195),
    ("Dromon", 196),
    ("Carrack", 198),
    ("Cruiser", 200),
    ("TOW_Infantry", 203),
    ("Flak", 205),
    ("Mobile_SAM", 206),
];

/// Matches catalog names against `PediaIcons.txt` entry names.
pub(in crate::client) fn icon_key(name: &str) -> String {
    let name = ICON_ALIASES
        .iter()
        .find(|(catalog, _)| *catalog == name)
        .map_or(name, |&(_, entry)| entry);
    let name = match name {
        "Modern Paratrooper" => "Paratrooper",
        "Numidian Mercenary" => "Libyan_Mercenary",
        "Chasqui Scout" => "Chasquis_Scout",
        _ => name,
    };
    let key: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    key.strip_prefix("the").map_or(key.clone(), str::to_owned)
}

impl ResearchArt {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let screen = |names: &[&str]| -> AssetResult<Texture2D> {
            let names: Vec<_> = names
                .iter()
                .map(|name| format!("Art/Advisors/{name}.pcx"))
                .collect();
            match media.lookup_variants(&names)? {
                Some(found) => texture(&found.path),
                None => Err(media.missing(&names[0])),
            }
        };
        let mut loaded = HashMap::new();
        let mut unlocks = HashMap::new();
        // Units come from the transparent sheet; the Civilopedia icons are
        // boxed in white.
        let unit_sheet = media.resolve("Art/Units/units_32.pcx")?;
        let sheet = crate::client::ui::pcx_image(&unit_sheet, &crate::client::ui::KEYS)?;
        let mut unit_cells = HashMap::new();
        // Conquests lists everything; older indexes fill any gaps.
        if let Some(sections) = super::script_text::pedia_sections_optional(media)? {
            for tech in Tech::all().filter(|tech| tech.is_researchable_advance()) {
                let key = format!("#TECH_{}", tech.name().replace(' ', "_")).to_ascii_uppercase();
                // A missing icon leaves the card with its name only.
                if let Some(path) = sections.get(&key).and_then(|lines| lines.first())
                    && let Some(found) = media.lookup(&path.replace('\\', "/"))?
                {
                    loaded.insert(tech.0, texture(&found.path)?);
                }
            }
            for (section_key, entries) in sections.iter() {
                let unit = section_key.strip_prefix("#ICON_PRTO_");
                let Some(name) = unit.or_else(|| section_key.strip_prefix("#ICON_BLDG_")) else {
                    continue;
                };
                // Large art comes first, then the same number of small icons.
                let paths: Vec<_> = entries
                    .iter()
                    .filter(|line| line.to_ascii_lowercase().ends_with(".pcx"))
                    .collect();
                let small = paths.get(paths.len() / 2);
                if unit.is_some() {
                    let cell = EXPANSION_CELLS
                        .iter()
                        .find(|&&(expansion, _)| expansion.eq_ignore_ascii_case(name))
                        .map(|&(_, cell)| cell)
                        .or_else(|| small.and_then(|path| leading_number(path)));
                    if let Some(rect) = cell.and_then(|cell| sheet_cell(&sheet, cell)) {
                        unit_cells.insert(icon_key(name), rect);
                        let icon = crate::client::ui::upload(&sheet.sub_image(rect));
                        unlocks.insert(icon_key(name), icon);
                    }
                } else if let Some(path) = small
                    && let Some(found) = media.lookup(&path.replace('\\', "/"))?
                {
                    unlocks.insert(icon_key(name), texture(&found.path)?);
                }
            }
        }
        let script = super::script_text::read(media, "script.txt")?;
        Ok(Self {
            advice: tech_advice(&script),
            ranks: rank_lines(&script),
            screens: [
                screen(&["science_ancient"])?,
                screen(&["science_middle"])?,
                screen(&["science_industrial_new", "science_industrial"])?,
                screen(&["science_modern"])?,
            ],
            boxes: texture(&media.resolve("Art/Advisors/techboxes.pcx")?)?,
            icons: loaded,
            unlocks,
            unit_cells,
            unit_sheet,
            advisor: keyed(&media.resolve("Art/SmallHeads/popupSCIENCE.pcx")?)?,
            speech: keyed(&media.resolve("Art/Advisors/dialogbox.pcx")?)?,
            button: keyed(&media.resolve("Art/Tech Chooser/scienceNAV.pcx")?)?,
            exit: keyed(&media.resolve("Art/exitBox-backgroundStates.pcx")?)?,
            optional: keyed(&media.resolve("Art/Advisors/non_required.pcx")?)?,
            optional_shadow: media
                .lookup("Art/Advisors/non_required_shadow.pcx")?
                .map(|found| keyed(&found.path))
                .transpose()?,
        })
    }
}

/// Where Civ III's tech list had Radio, which Conquests removed.
const RADIO: usize = 64;

/// The `script.txt` section with the advisor's words on the advance at
/// `position` in the Conquests tech list. The blurbs keep the original Civ
/// III numbering, so from Radio's place on each is one further along.
fn advice_section(position: usize) -> String {
    let number = if position < RADIO {
        position
    } else {
        position + 1
    };
    format!("SCIENCEADVICETECH{number}")
}

/// The Science Advisor's words on each advance, by `Tech` index. The catalog
/// lists the advances in Conquests order.
fn tech_advice(script: &str) -> HashMap<usize, String> {
    crate::rules::technologies::catalog()
        .technologies
        .iter()
        .enumerate()
        .filter_map(|(position, technology)| {
            let words = super::script_text::popup(script, &advice_section(position)).words;
            let words = words.replace(['{', '}'], "");
            (!words.is_empty()).then_some((technology.runtime_index, words))
        })
        .collect()
}

/// The Science Advisor's verdicts on our research, with his mood for each.
fn rank_lines(script: &str) -> HashMap<&'static str, (String, usize)> {
    super::research_view::RANK_TAGS
        .into_iter()
        .filter_map(|tag| {
            let popup = super::script_text::popup(script, tag);
            let mood = popup.speaker.map_or(0, |speaker| speaker.mood);
            let words = popup.words.replace(['[', ']'], "");
            (!words.is_empty()).then_some((tag, (words, mood)))
        })
        .collect()
}

/// The number leading a unit icon's file name, which is its sheet cell.
fn leading_number(path: &str) -> Option<usize> {
    path.rsplit(['\\', '/'])
        .next()?
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// A cell of `units_32.pcx`: 32 pixels square, with a one pixel rule between.
fn sheet_cell(sheet: &Image, number: usize) -> Option<Rect> {
    let columns = (usize::from(sheet.width) - 1) / 33;
    let (x, y) = (1 + 33 * (number % columns), 1 + 33 * (number / columns));
    if y + 32 > usize::from(sheet.height) {
        return None;
    }
    Some(Rect::new(x as f32, y as f32, 32.0, 32.0))
}

fn texture(path: &std::path::Path) -> AssetResult<Texture2D> {
    crate::client::ui::pcx_texture(path, &[])
}

/// A sprite whose last two palette entries are see-through.
fn keyed(path: &std::path::Path) -> AssetResult<Texture2D> {
    crate::client::ui::pcx_texture(path, &crate::client::ui::KEYS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advice_skips_the_place_radio_held() {
        assert_eq!(advice_section(0), "SCIENCEADVICETECH0");
        assert_eq!(advice_section(63), "SCIENCEADVICETECH63");
        // Rocketry follows Advanced Flight; blurb 64 is Radio's.
        assert_eq!(advice_section(64), "SCIENCEADVICETECH65");
        assert_eq!(advice_section(82), "SCIENCEADVICETECH83");
    }

    #[test]
    fn advice_is_read_from_the_script_without_braces() {
        let script = "#SCIENCEADVICETECH0\r\nAh yes, {Bronze Working.}\r\n\r\n\
                      #SCIENCEADVICETECH65\r\nWe need {Rocketry}.\r\n";
        let advice = tech_advice(script);
        assert_eq!(
            advice.get(&Tech::BRONZE_WORKING.0).map(String::as_str),
            Some("Ah yes, Bronze Working.")
        );
        let rocketry = crate::rules::technologies::runtime_index("Rocketry").unwrap();
        assert_eq!(advice[&rocketry], "We need Rocketry.");
        assert_eq!(advice.len(), 2);
    }

    #[test]
    fn rank_lines_keep_their_mood_and_lose_their_brackets() {
        let script = "#SCIENCEADVICERANK_WEAK\r\n#advisor Science Sad\r\n\
                      We [can't] allow this!\r\n\r\n";
        let ranks = rank_lines(script);
        assert_eq!(
            ranks.get("SCIENCEADVICERANK_WEAK"),
            Some(&(
                "We can't allow this!".to_owned(),
                super::super::script_text::SAD
            ))
        );
        assert_eq!(ranks.len(), 1);
    }

    /// Each installed blurb highlights the advance it belongs to.
    #[test]
    fn every_advance_gets_its_own_installed_advice() {
        let Some(root) = std::env::var_os("CIVCRAFT_SOURCE_DIR") else {
            return;
        };
        let media = MediaResolver::installation(std::path::Path::new(&root));
        let script = super::super::script_text::read(&media, "script.txt").unwrap();
        let plain = |text: &str| -> String {
            text.chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
                .to_ascii_lowercase()
        };
        for (position, technology) in crate::rules::technologies::catalog()
            .technologies
            .iter()
            .enumerate()
        {
            let words = super::super::script_text::popup(&script, &advice_section(position)).words;
            let named = words
                .split('{')
                .nth(1)
                .and_then(|rest| rest.split('}').next())
                .map(plain)
                .unwrap_or_default();
            let name = plain(&technology.name);
            // "Wheel" for The Wheel, "Refine" for Refining, "Robots" for Robotics.
            let stem = |word: &str| word.get(..5).unwrap_or(word).to_owned();
            assert!(
                name.contains(&stem(&named)) || named.contains(&stem(&name)),
                "{} got the advice on {named}",
                technology.name
            );
        }
    }
}
