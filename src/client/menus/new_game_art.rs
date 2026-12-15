//! Civ III art for the world and player setup screens.

use super::asset_error::AssetResult;
use super::leader_clips::LeaderClips;
use super::media::MediaResolver;
use macroquad::prelude::*;
use std::collections::HashMap;

/// A preview sheet as drawn, with its hover and chosen variants.
pub(in crate::client) struct Sheets {
    pub(in crate::client) normal: Texture2D,
    pub(in crate::client) hover: Texture2D,
    pub(in crate::client) chosen: Texture2D,
}

pub(in crate::client) struct NewGameArt {
    pub(in crate::client) world_screen: Texture2D,
    pub(in crate::client) player_screen: Texture2D,
    /// Large landform previews: rows are water coverage, columns landform.
    pub(in crate::client) land: Texture2D,
    pub(in crate::client) land_thumbs: Sheets,
    /// Climate, temperature and age: three large previews over three thumbnails.
    pub(in crate::client) settings: [Texture2D; 3],
    /// Hover and chosen thumbnails for all three settings.
    pub(in crate::client) setting_hover: Texture2D,
    pub(in crate::client) setting_chosen: Texture2D,
    /// Leader portraits by civilization id.
    pub(in crate::client) leaders: HashMap<&'static str, Texture2D>,
    /// The same leaders moving, where the installation has their clips.
    pub(in crate::client) clips: LeaderClips,
    pub(in crate::client) random_leader: Texture2D,
    /// `buttonsFINAL.pcx`: the round buttons.
    pub(in crate::client) radios: Texture2D,
    /// `3checkboxes-USE.pcx`: the square rule switches.
    pub(in crate::client) checks: Texture2D,
    pub(in crate::client) ok_cancel: Texture2D,
}

/// Civilization ids and the `PediaIcons.txt` race each one is filed under.
pub(in crate::client) const RACES: [(&str, &str); 31] = [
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
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let art = |name: &str| crate::client::ui::art_keyed(media, name, &[]);
        let sprite = |name: &str| crate::client::ui::art(media, name);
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
            clips: LeaderClips::load(media)?,
            random_leader: art("PlayerSetup/WhoLeader")?,
            radios: sprite("buttonsFINAL")?,
            checks: sprite("3checkboxes-USE")?,
            ok_cancel: sprite("X-o_ALLstates-sprite")?,
        })
    }
}

/// Leader portraits by civilization id. A missing one is left out.
pub(in crate::client) fn leader_portraits(
    media: &MediaResolver,
) -> AssetResult<HashMap<&'static str, Texture2D>> {
    let sections = super::script_text::pedia_sections(media)?;
    let mut leaders = HashMap::new();
    for (id, race) in RACES {
        let key = format!("#RACE_{race}").to_ascii_uppercase();
        if let Some(path) = sections.get(&key).and_then(|lines| lines.first())
            && let Some(found) = media.lookup(&path.replace('\\', "/"))?
        {
            leaders.insert(id, crate::client::ui::pcx_texture(&found.path, &[])?);
        }
    }
    Ok(leaders)
}
