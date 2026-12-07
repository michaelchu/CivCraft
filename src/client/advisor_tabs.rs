//! The column of advisor faces down the left of every advisor screen, for
//! moving from one advisor to another.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::sprite;
use super::media::MediaResolver;
use super::research_tree::SCREEN_SIZE;
use super::*;

/// In the order of the sheet's rows, which is also the order on screen.
const ADVISORS: [(Overlay, UiAction); 6] = [
    (Overlay::Cities, UiAction::ToggleCityList),
    (Overlay::Trade, UiAction::ToggleTradeList),
    (Overlay::Units, UiAction::ToggleUnitList),
    (Overlay::Foreign, UiAction::ToggleForeignList),
    (Overlay::Culture, UiAction::ToggleCultureList),
    (Overlay::Research, UiAction::OpenResearch),
];
const SIZE: f32 = 55.0;
/// The sheet's columns.
const RESTING: f32 = 0.0;
const HOVERED: f32 = 1.0;
const CHOSEN: f32 = 2.0;

/// Where a face sits on the 1024x768 screen.
fn face(row: usize) -> Rect {
    Rect::new(5.0, 243.0 + row as f32 * 62.0, SIZE, SIZE)
}

pub(super) struct AdvisorTabs(Texture2D);

impl AdvisorTabs {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let path = media.resolve("Art/SmallHeads/advisor_tab.pcx")?;
        let bytes =
            std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
        let image = super::tileset::decode_pcx(&bytes, &[254, 255])
            .map_err(|error| AssetError::decode(&path, error))?;
        let texture = Texture2D::from_image(&image);
        texture.set_filter(FilterMode::Nearest);
        Ok(Self(texture))
    }
}

impl Game {
    /// Draws the faces over an advisor screen and adds them to its controls.
    pub(super) fn with_advisor_tabs(
        &self,
        assets: &Assets,
        mut actions: Vec<(Rect, UiAction)>,
    ) -> Vec<(Rect, UiAction)> {
        let origin = ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor();
        let mouse = Vec2::from(mouse_position());
        for (row, (advisor, open)) in ADVISORS.into_iter().enumerate() {
            let rect = face(row).offset(origin);
            let chosen = self.overlay == advisor;
            let column = if chosen {
                CHOSEN
            } else if rect.contains(mouse) {
                HOVERED
            } else {
                RESTING
            };
            let source = Rect::new(
                1.0 + column * (SIZE + 1.0),
                1.0 + row as f32 * (SIZE + 1.0),
                SIZE,
                SIZE,
            );
            sprite(&assets.advisor_tabs.0, source, rect.point());
            // Choosing the open advisor again would close it.
            if !chosen {
                actions.push((rect, open));
            }
        }
        actions
    }
}
