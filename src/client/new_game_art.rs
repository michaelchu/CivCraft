//! Civ III art for the world and player setup screens.

use super::asset_error::{AssetError, AssetResult};
use super::media::MediaResolver;
use macroquad::prelude::*;
use std::collections::HashMap;

/// A preview sheet as drawn, with its hover and chosen variants.
pub(super) struct Sheets {
    pub(super) normal: Texture2D,
    pub(super) hover: Texture2D,
    pub(super) chosen: Texture2D,
}

pub(super) struct NewGameArt {
    pub(super) world_screen: Texture2D,
    pub(super) player_screen: Texture2D,
    /// Large landform previews: rows are water coverage, columns landform.
    pub(super) land: Texture2D,
    pub(super) land_thumbs: Sheets,
    /// Climate, temperature and age: three large previews over three thumbnails.
    pub(super) settings: [Texture2D; 3],
    /// Hover and chosen thumbnails for all three settings.
    pub(super) setting_hover: Texture2D,
    pub(super) setting_chosen: Texture2D,
    /// Leader portraits by civilization id.
    pub(super) leaders: HashMap<&'static str, Texture2D>,
    pub(super) random_leader: Texture2D,
    /// `buttonsFINAL.pcx`: the round buttons.
    pub(super) radios: Texture2D,
    /// `3checkboxes-USE.pcx`: the square rule switches.
    pub(super) checks: Texture2D,
    pub(super) ok_cancel: Texture2D,
}

/// Civilization ids and the `PediaIcons.txt` race each one is filed under.
pub(super) const RACES: [(&str, &str); 31] = [
    ("america", "AMERICAN"),
    ("arabia", "ARABS"),
    ("aztecs", "AZTECS"),
    ("babylon", "BABYLON"),
    ("byzantines", "BYZANTINES"),
    ("carthage", "CARTHAGINIANS"),
    ("celts", "CELTS"),
    ("china", "CHINESE"),
    ("egypt", "EGYPTIANS"),
    ("england", "ENGLISH"),
    ("france", "FRENCH"),
    ("germany", "GERMANS"),
    ("greece", "GREEKS"),
    ("hittites", "HATTI"),
    ("inca", "INCANS"),
    ("india", "INDIAN"),
    ("iroquois", "IROQUOIS"),
    ("japan", "JAPANESE"),
    ("korea", "KOREANS"),
    ("maya", "MAYANS"),
    ("mongols", "MONGOLS"),
    ("netherlands", "DUTCH"),
    ("ottomans", "OTTOMANS"),
    ("persia", "PERSIAN"),
    ("portugal", "PORTUGAL"),
    ("rome", "ROMANS"),
    ("russia", "RUSSIAN"),
    ("scandinavia", "VIKINGS"),
    ("spain", "SPANISH"),
    ("sumeria", "SUMERIA"),
    ("zululand", "ZULU"),
];

impl NewGameArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let art = |name: &str| texture(&media.resolve(&format!("Art/{name}.pcx"))?, &[]);
        let sprite = |name: &str| texture(&media.resolve(&format!("Art/{name}.pcx"))?, &[254, 255]);
        Ok(Self {
            world_screen: art("WorldSetup/background")?,
            player_screen: sprite("PlayerSetup/playerSetup")?,
            land: art("WorldSetup/landmassWaterlarge")?,
            land_thumbs: Sheets {
                normal: art("WorldSetup/landmassWaterSMALL")?,
                hover: art("WorldSetup/landmassWaterSMALLrollovers")?,
                chosen: art("WorldSetup/landmassWaterSMALLdepress")?,
            },
            settings: [
                art("WorldSetup/climate")?,
                art("WorldSetup/temperature")?,
                art("WorldSetup/age")?,
            ],
            setting_hover: art("WorldSetup/CLIMTEMPAGERollovers")?,
            setting_chosen: art("WorldSetup/CLIMTEMPAGEDepress")?,
            leaders: leader_portraits(media)?,
            random_leader: art("PlayerSetup/WhoLeader")?,
            radios: sprite("buttonsFINAL")?,
            checks: sprite("3checkboxes-USE")?,
            ok_cancel: sprite("X-o_ALLstates-sprite")?,
        })
    }
}

/// Leader portraits by civilization id. A missing one is left out.
pub(super) fn leader_portraits(
    media: &MediaResolver,
) -> AssetResult<HashMap<&'static str, Texture2D>> {
    let index = match media.lookup("Conquests/Text/PediaIcons.txt")? {
        Some(found) => found.path,
        None => media.resolve("Text/PediaIcons.txt")?,
    };
    let bytes =
        std::fs::read(&index).map_err(|error| AssetError::io("read asset", &index, error))?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    let mut leaders = HashMap::new();
    for (id, race) in RACES {
        let key = format!("#RACE_{race}");
        if let Some(at) = lines
            .iter()
            .position(|line| line.eq_ignore_ascii_case(&key))
            && let Some(path) = lines.get(at + 1)
            && let Some(found) = media.lookup(&path.replace('\\', "/"))?
        {
            leaders.insert(id, texture(&found.path, &[])?);
        }
    }
    Ok(leaders)
}

fn texture(path: &std::path::Path, transparent: &[u8]) -> AssetResult<Texture2D> {
    let bytes = std::fs::read(path).map_err(|error| AssetError::io("read asset", path, error))?;
    let image = super::tileset::decode_pcx(&bytes, transparent)
        .map_err(|error| AssetError::decode(path, error))?;
    let texture = Texture2D::from_image(&image);
    texture.set_filter(FilterMode::Nearest);
    Ok(texture)
}
