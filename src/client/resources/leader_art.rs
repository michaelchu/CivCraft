//! The leaders' pictures, moving where the installation has their clips and
//! still where it does not.

use super::asset_error::AssetResult;
use super::leader_clips::LeaderClips;
use super::media::MediaResolver;
use super::script_text::{RACES, pedia_sections};
use super::{Texture2D, Vec2, WHITE, draw_texture};
use std::collections::HashMap;

pub(in crate::client) struct LeaderArt {
    clips: LeaderClips,
    /// Still portraits by civilization id.
    portraits: HashMap<&'static str, Texture2D>,
}

impl LeaderArt {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        Ok(Self {
            clips: LeaderClips::load(media)?,
            portraits: leader_portraits(media)?,
        })
    }

    /// Draws a civilization's leader in an age, with the face at `position`
    /// along its clip (see `LeaderFace`), or the still portrait if there is no
    /// clip. False if there is neither, for the screen to fill the space.
    pub(in crate::client) fn draw(
        &self,
        civilization: &str,
        era: usize,
        position: f32,
        at: Vec2,
    ) -> bool {
        if self.clips.draw(civilization, era, position, at) {
            return true;
        }
        let portrait = self.portraits.get(civilization);
        if let Some(portrait) = portrait {
            draw_texture(portrait, at.x, at.y, WHITE);
        }
        portrait.is_some()
    }
}

/// Leader portraits by civilization id. A missing one is left out.
fn leader_portraits(media: &MediaResolver) -> AssetResult<HashMap<&'static str, Texture2D>> {
    let sections = pedia_sections(media)?;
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
