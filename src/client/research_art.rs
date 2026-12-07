//! Civ III art for the research screen.

use super::asset_error::AssetError;
use super::asset_error::AssetResult;
use super::media::MediaResolver;
use crate::rules::Tech;
use macroquad::prelude::*;
use std::collections::HashMap;

pub(crate) struct ResearchArt {
    /// One background per era, with the prerequisite arrows painted on.
    pub(super) screens: [Texture2D; 4],
    /// `techboxes.pcx`: card frames by era, size and research state.
    pub(super) boxes: Texture2D,
    pub(super) icons: HashMap<usize, Texture2D>,
    /// Small unit and building icons by `icon_key` of their names.
    pub(super) unlocks: HashMap<String, Texture2D>,
    /// Science advisor portraits: eras are rows, moods are columns.
    pub(super) advisor: Texture2D,
    pub(super) speech: Texture2D,
    /// `scienceNAV.pcx`: era buttons in three states, then the two arrows.
    pub(super) button: Texture2D,
    pub(super) exit: Texture2D,
    pub(super) optional: Texture2D,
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

/// Matches catalog names against `PediaIcons.txt` entry names.
pub(super) fn icon_key(name: &str) -> String {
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
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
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
        // Conquests lists everything; older indexes fill any gaps.
        let index = match media.lookup("Conquests/Text/PediaIcons.txt")? {
            Some(found) => Some(found),
            None => media.lookup("Text/PediaIcons.txt")?,
        };
        if let Some(index) = index {
            let bytes = std::fs::read(&index.path)
                .map_err(|error| AssetError::io("read asset", &index.path, error))?;
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<_> = text.lines().map(str::trim).collect();
            for tech in Tech::all().filter(|tech| tech.is_researchable_advance()) {
                let key = format!("#TECH_{}", tech.name().replace(' ', "_"));
                // A missing icon leaves the card with its name only.
                if let Some(at) = lines
                    .iter()
                    .position(|line| line.eq_ignore_ascii_case(&key))
                    && let Some(path) = lines.get(at + 1)
                    && let Some(found) = media.lookup(&path.replace('\\', "/"))?
                {
                    loaded.insert(tech.0, texture(&found.path)?);
                }
            }
            for (at, line) in lines.iter().enumerate() {
                let Some(name) = line
                    .strip_prefix("#ICON_PRTO_")
                    .or_else(|| line.strip_prefix("#ICON_BLDG_"))
                else {
                    continue;
                };
                // Large art comes first, then the same number of small icons.
                let paths: Vec<_> = lines[at + 1..]
                    .iter()
                    .take_while(|line| !line.starts_with('#'))
                    .filter(|line| line.to_ascii_lowercase().ends_with(".pcx"))
                    .collect();
                let small = paths.get(paths.len() / 2);
                if let Some(path) = small
                    && let Some(found) = media.lookup(&path.replace('\\', "/"))?
                {
                    unlocks.insert(icon_key(name), texture(&found.path)?);
                }
            }
        }
        Ok(Self {
            screens: [
                screen(&["science_ancient"])?,
                screen(&["science_middle"])?,
                screen(&["science_industrial_new", "science_industrial"])?,
                screen(&["science_modern"])?,
            ],
            boxes: texture(&media.resolve("Art/Advisors/techboxes.pcx")?)?,
            icons: loaded,
            unlocks,
            advisor: keyed(&media.resolve("Art/SmallHeads/popupSCIENCE.pcx")?)?,
            speech: keyed(&media.resolve("Art/Advisors/dialogbox.pcx")?)?,
            button: keyed(&media.resolve("Art/Tech Chooser/scienceNAV.pcx")?)?,
            exit: keyed(&media.resolve("Art/Advisors/advisor_EXIT.pcx")?)?,
            optional: keyed(&media.resolve("Art/Advisors/non_required.pcx")?)?,
        })
    }
}

fn texture(path: &std::path::Path) -> AssetResult<Texture2D> {
    load_texture_pcx(path, &[])
}

/// A sprite whose last two palette entries are see-through.
fn keyed(path: &std::path::Path) -> AssetResult<Texture2D> {
    load_texture_pcx(path, &[254, 255])
}

fn load_texture_pcx(path: &std::path::Path, transparent: &[u8]) -> AssetResult<Texture2D> {
    let bytes = std::fs::read(path).map_err(|error| AssetError::io("read asset", path, error))?;
    let image = super::tileset::decode_pcx(&bytes, transparent)
        .map_err(|error| AssetError::decode(path, error))?;
    let texture = Texture2D::from_image(&image);
    texture.set_filter(FilterMode::Nearest);
    Ok(texture)
}
