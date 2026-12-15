//! Tile improvements: roads, rails, fortresses, mines, villages, pollution, airfields.
use super::sprite::{draw_sprite, nearest_texture, prepare_keyed_overlay, shadow_pixel};
use super::theme::Theme;
use super::{ArtTileset, HEIGHT, WIDTH, locate_default_art};
use crate::client::asset_error::AssetResult;
use crate::client::media::MediaResolver;
use crate::client::{Color, Image, Rect, Texture2D, Vec2};
use crate::rules::TechEra;
use std::collections::HashMap;

/// The rail cell joined on all eight sides, and how many pictures it has. Civ
/// III Conquests draws one of them at random for each such tile: this cell or
/// one from a seventeenth row, which only the railroad sheet has.
const FULL_CROSSING: usize = 255;
pub(in crate::client) const FULL_CROSSINGS: usize = 17;

/// The railroad cell for a connection mask. An older sheet without the last
/// row keeps its single full crossing.
fn railroad_cell(index: usize, crossing: usize, sheet_height: usize) -> usize {
    debug_assert!(crossing < FULL_CROSSINGS);
    if index == FULL_CROSSING && sheet_height >= 17 * HEIGHT {
        FULL_CROSSING + crossing
    } else {
        index
    }
}

fn route_source(index: usize) -> Rect {
    debug_assert!(index < 272, "route source index must fit the 16x17 sheet");
    Rect::new(
        ((index % 16) * WIDTH) as f32,
        ((index / 16) * HEIGHT) as f32,
        WIDTH as f32,
        HEIGHT as f32,
    )
}

fn building_source(kind: TerrainBuilding, sheet_width: usize) -> Rect {
    let (col, row) = match kind {
        // Conquests adds a fourth column of barricades. The older three-column
        // sheet still has a basic fort for every era.
        TerrainBuilding::Defense { upgraded, era } => {
            let col = if upgraded && sheet_width >= 4 * WIDTH {
                3
            } else {
                0
            };
            (col, era.index())
        }
        TerrainBuilding::Colony(era) => (1, era.index()),
        TerrainBuilding::Mine => (2, 1),
    };
    Rect::new(
        (col * WIDTH) as f32,
        (row * HEIGHT) as f32,
        WIDTH as f32,
        HEIGHT as f32,
    )
}

pub(super) const OPTIONAL_IMPROVEMENTS: [(&str, &str); 5] = [
    ("farmland", "farmland"),
    ("oil-well", "oil-well"),
    ("oil-platform", "oil-platform"),
    ("airstrip", "airstrip"),
    ("airbase", "airbase"),
];

/// A village's picture, fixed by where it stands.
fn village_source(x: i32, y: i32) -> Rect {
    // The sheet is three across with its ninth cell empty.
    let cell = (x.wrapping_mul(7).wrapping_add(y.wrapping_mul(3))).rem_euclid(8) as usize;
    Rect::new(
        ((cell % 3) * WIDTH) as f32,
        ((cell / 3) * HEIGHT) as f32,
        WIDTH as f32,
        HEIGHT as f32,
    )
}

/// What to draw for irrigated or farmed land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::client) enum FieldArt {
    Themed(&'static str),
    Irrigation,
}

/// What to draw for a tile that is dug or drilled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::client) enum DigArt {
    Themed(&'static str),
    Mine,
}

/// The installation has no farmland picture, so only a theme can supply one.
pub(in crate::client) fn field_art(
    farmland: bool,
    irrigation: bool,
    themed: impl Fn(&str) -> bool,
) -> Option<FieldArt> {
    if farmland && themed("farmland") {
        Some(FieldArt::Themed("farmland"))
    } else {
        (farmland || irrigation).then_some(FieldArt::Irrigation)
    }
}

/// The installation has no oil pictures either; the mine stands in for them.
pub(in crate::client) fn dig_art(
    platform: bool,
    well: bool,
    mine: bool,
    themed: impl Fn(&str) -> bool,
) -> Option<DigArt> {
    let oil = if platform {
        Some("oil-platform")
    } else {
        well.then_some("oil-well")
    };
    match oil {
        Some(role) if themed(role) => Some(DigArt::Themed(role)),
        Some(_) => Some(DigArt::Mine),
        None => mine.then_some(DigArt::Mine),
    }
}

/// One cell from the top row of the airfields sheet, drawn over its shadow.
fn airfield_cell(sheet: &Image, shadows: Option<&Image>, column: u16) -> Image {
    let mut cell =
        Image::gen_image_color(WIDTH as u16, HEIGHT as u16, Color::from_rgba(0, 0, 0, 0));
    let left = usize::from(column) * WIDTH;
    let width = WIDTH;
    for (index, pixel) in cell.get_image_data_mut().iter_mut().enumerate() {
        let (x, y) = (left + index % width, index / width);
        let source = sheet.get_image_data()[y * sheet.width() + x];
        if source[3] != 0 {
            *pixel = source;
        } else if let Some(shadows) = shadows {
            *pixel = shadow_pixel(shadows.get_image_data()[y * shadows.width() + x]);
        }
    }
    cell
}

#[derive(Clone, Copy)]
pub(in crate::client) enum TerrainBuilding {
    Defense { upgraded: bool, era: TechEra },
    Colony(TechEra),
    Mine,
}

impl TerrainBuilding {
    /// Match the two successive Fort and Fortress upgrades to the native
    /// fortress and barricade groups. Both use the viewing player's era.
    pub(in crate::client) fn defense(upgraded: bool, era: TechEra) -> Self {
        Self::Defense { upgraded, era }
    }
}

/// Textures for roads, rails and the tile improvements drawn over terrain.
pub(super) struct ImprovementArt {
    roads: Option<Texture2D>,
    railroads: Option<Texture2D>,
    terrain_buildings: Option<Texture2D>,
    villages: Option<Texture2D>,
    pollution: Option<Texture2D>,
    craters: Option<Texture2D>,
    optional_improvements: HashMap<&'static str, Texture2D>,
}

pub(super) fn load_improvement_art(
    theme: &Theme,
    media: &MediaResolver,
) -> AssetResult<ImprovementArt> {
    let mut fallback_theme = None;
    let route_texture = |key: &str,
                         file: &str,
                         fallback_theme: &mut Option<Theme>|
     -> AssetResult<Option<Texture2D>> {
        let default = format!("Terrain/{file}.png");
        let image = theme.image(key, &default, (2048, 1024), false)?;
        let image = if image.is_some() {
            image
        } else {
            if fallback_theme.is_none() {
                *fallback_theme =
                    Some(Theme::read_images_only(&locate_default_art(media)?, media)?);
            }
            fallback_theme
                .as_ref()
                .unwrap()
                .image(key, &default, (2048, 1024), false)?
        };
        Ok(image.map(|image| nearest_texture(&image)))
    };
    let roads = route_texture("roads", "roads", &mut fallback_theme)?;
    let railroads = route_texture("railroads", "railroads", &mut fallback_theme)?;
    let improvement_texture = |key: &str,
                               file: &str,
                               size: (u16, u16),
                               fallback_theme: &mut Option<Theme>|
     -> AssetResult<Option<Texture2D>> {
        let default = format!("Terrain/{file}.png");
        let image = theme.image(key, &default, size, false)?;
        let image = if image.is_some() {
            image
        } else {
            if fallback_theme.is_none() {
                *fallback_theme =
                    Some(Theme::read_images_only(&locate_default_art(media)?, media)?);
            }
            fallback_theme
                .as_ref()
                .unwrap()
                .image(key, &default, size, false)?
        };
        Ok(image.map(|mut image| {
            prepare_keyed_overlay(&mut image);
            nearest_texture(&image)
        }))
    };
    let terrain_buildings = improvement_texture(
        "terrain-buildings",
        "TerrainBuildings",
        (384, 256),
        &mut fallback_theme,
    )?;
    let villages = improvement_texture("goody-huts", "goodyhuts", (384, 192), &mut fallback_theme)?;
    let pollution = improvement_texture("pollution", "pollution", (640, 320), &mut fallback_theme)?;
    let craters = improvement_texture("craters", "craters", (640, 320), &mut fallback_theme)?;
    let mut optional_improvements = HashMap::new();
    for (role, file) in OPTIONAL_IMPROVEMENTS {
        if let Some(mut image) = theme.image(
            role,
            &format!("Terrain/{file}.png"),
            (WIDTH as u16, HEIGHT as u16),
            false,
        )? {
            prepare_keyed_overlay(&mut image);
            let texture = nearest_texture(&image);
            optional_improvements.insert(role, texture);
        }
    }
    let airfields = theme_or_default_airfields(theme, &mut fallback_theme, media)?;
    if let Some((sheet, shadows)) = airfields {
        for (column, role) in ["airstrip", "airbase"].into_iter().enumerate() {
            optional_improvements.entry(role).or_insert_with(|| {
                let cell = airfield_cell(&sheet, shadows.as_ref(), column as u16);
                nearest_texture(&cell)
            });
        }
    }
    Ok(ImprovementArt {
        roads,
        railroads,
        terrain_buildings,
        villages,
        pollution,
        craters,
        optional_improvements,
    })
}

/// The sheet and its shadows, from the theme or else the original art.
fn theme_or_default_airfields(
    theme: &Theme,
    fallback: &mut Option<Theme>,
    media: &MediaResolver,
) -> AssetResult<Option<(Image, Option<Image>)>> {
    const SIZE: (u16, u16) = (2 * WIDTH as u16, HEIGHT as u16);
    const SHEET: &str = "Terrain/x_airfields and detect.pcx";
    const SHADOWS: &str = "Terrain/X_AIRfields and detect_shadow.pcx";
    let (source, mut sheet) = if let Some(sheet) = theme.image("airfields", SHEET, SIZE, false)? {
        (theme, sheet)
    } else {
        if fallback.is_none() {
            *fallback = Some(Theme::read_images_only(&locate_default_art(media)?, media)?);
        }
        let fallback_theme = fallback.as_ref().expect("fallback theme was just read");
        let Some(sheet) = fallback_theme.image("airfields", SHEET, SIZE, false)? else {
            return Ok(None);
        };
        (fallback_theme, sheet)
    };
    prepare_keyed_overlay(&mut sheet);
    let shadows = source.image("airfield-shadows", SHADOWS, SIZE, false)?;
    Ok(Some((sheet, shadows)))
}

impl ImprovementArt {
    fn draw_village(&self, x: i32, y: i32, center: Vec2, size: Vec2) {
        if let Some(texture) = &self.villages {
            draw_sprite(texture, center, size, village_source(x, y));
        }
    }

    fn draw_road(&self, index: usize, center: Vec2, size: Vec2) -> bool {
        let Some(texture) = &self.roads else {
            return false;
        };
        draw_sprite(texture, center, size, route_source(index));
        true
    }

    fn draw_railroad(&self, index: usize, crossing: usize, center: Vec2, size: Vec2) -> bool {
        let Some(texture) = &self.railroads else {
            return false;
        };
        let cell = railroad_cell(index, crossing, texture.height() as usize);
        draw_sprite(texture, center, size, route_source(cell));
        true
    }

    /// Terrain improvement art uses the original TerrainBuildings sheet.
    fn draw_terrain_building(&self, kind: TerrainBuilding, center: Vec2, size: Vec2) -> bool {
        let Some(texture) = &self.terrain_buildings else {
            return false;
        };
        draw_sprite(
            texture,
            center,
            size,
            building_source(kind, texture.width() as usize),
        );
        true
    }

    fn has_optional_improvement(&self, role: &str) -> bool {
        self.optional_improvements.contains_key(role)
    }

    /// Optional one-cell Civ III mod art for improvements not present in the
    /// original game or selected theme terrain sheet.
    fn draw_optional_improvement(&self, role: &'static str, center: Vec2, size: Vec2) -> bool {
        let Some(texture) = self.optional_improvements.get(role) else {
            return false;
        };
        draw_sprite(
            texture,
            center,
            size,
            Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        );
        true
    }

    /// The referenced pollution/crater sheets use 5x5 128x64 cells. The index
    /// comes from the neighbor mask and stable single-tile variant selection.
    fn draw_contamination(&self, craters: bool, index: usize, center: Vec2, size: Vec2) -> bool {
        let texture = if craters {
            &self.craters
        } else {
            &self.pollution
        };
        let Some(texture) = texture else { return false };
        draw_sprite(
            texture,
            center,
            size,
            Rect::new(
                ((index % 5) * WIDTH) as f32,
                ((index / 5) * HEIGHT) as f32,
                WIDTH as f32,
                HEIGHT as f32,
            ),
        );
        true
    }
}

impl ArtTileset {
    pub(in crate::client) fn draw_village(&self, x: i32, y: i32, center: Vec2, size: Vec2) {
        self.improvements.draw_village(x, y, center, size)
    }

    pub(in crate::client) fn draw_road(&self, index: usize, center: Vec2, size: Vec2) -> bool {
        self.improvements.draw_road(index, center, size)
    }

    /// `crossing` picks one of the `FULL_CROSSINGS` for a fully joined tile.
    pub(in crate::client) fn draw_railroad(
        &self,
        index: usize,
        crossing: usize,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        self.improvements
            .draw_railroad(index, crossing, center, size)
    }

    pub(in crate::client) fn draw_terrain_building(
        &self,
        kind: TerrainBuilding,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        self.improvements.draw_terrain_building(kind, center, size)
    }

    pub(in crate::client) fn has_optional_improvement(&self, role: &str) -> bool {
        self.improvements.has_optional_improvement(role)
    }

    pub(in crate::client) fn draw_optional_improvement(
        &self,
        role: &'static str,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        self.improvements
            .draw_optional_improvement(role, center, size)
    }

    pub(in crate::client) fn draw_contamination(
        &self,
        craters: bool,
        index: usize,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        self.improvements
            .draw_contamination(craters, index, center, size)
    }
}

#[cfg(test)]
mod tests {
    use crate::client::{Color, Image};

    #[test]
    fn only_full_rail_crossings_vary_and_old_sheets_keep_one() {
        use super::{FULL_CROSSINGS, railroad_cell, route_source};
        let cells: std::collections::BTreeSet<_> = (0..FULL_CROSSINGS)
            .map(|crossing| railroad_cell(255, crossing, 1088))
            .collect();
        assert_eq!(cells, (255..272).collect());
        for crossing in 0..FULL_CROSSINGS {
            assert_eq!(railroad_cell(255, crossing, 1024), 255);
            for index in 0..255 {
                assert_eq!(railroad_cell(index, crossing, 1088), index);
            }
        }
        let last = route_source(271);
        assert_eq!((last.right(), last.bottom()), (2048.0, 1088.0));
    }

    #[test]
    fn fortifications_follow_the_viewing_era_and_available_upgrade_art() {
        use super::{TechEra, TerrainBuilding, building_source};
        for (row, era) in TechEra::ALL.into_iter().enumerate() {
            let fort = TerrainBuilding::defense(false, era);
            let fortress = TerrainBuilding::defense(true, era);
            let basic = building_source(fort, 512);
            let upgraded = building_source(fortress, 512);
            assert_eq!((basic.x, basic.y), (0.0, (64 * row) as f32));
            assert_eq!((upgraded.x, upgraded.y), (384.0, basic.y));
            assert_eq!(building_source(fortress, 384), basic);
            let colony = building_source(TerrainBuilding::Colony(era), 384);
            assert_eq!((colony.x, colony.y), (128.0, basic.y));
        }
        let mine = building_source(TerrainBuilding::Mine, 512);
        assert_eq!((mine.x, mine.y), (256.0, 64.0));
    }

    #[test]
    fn villages_vary_across_the_eight_pictures_of_their_sheet() {
        let cells: std::collections::HashSet<(i32, i32)> = (0..20)
            .flat_map(|x| (0..20).map(move |y| super::village_source(x, y)))
            .map(|cell| (cell.x as i32 / 128, cell.y as i32 / 64))
            .collect();
        assert_eq!(cells.len(), 8);
        assert!(
            cells
                .iter()
                .all(|&(x, y)| x < 3 && y < 3 && (x, y) != (2, 2))
        );
        assert_eq!(super::village_source(3, 4), super::village_source(3, 4));
    }

    #[test]
    fn farmland_without_its_own_art_shows_irrigation() {
        use super::FieldArt;
        let none = |_: &str| false;
        assert_eq!(
            super::field_art(true, false, none),
            Some(FieldArt::Irrigation)
        );
        assert_eq!(
            super::field_art(false, true, none),
            Some(FieldArt::Irrigation)
        );
        assert_eq!(
            super::field_art(true, true, |role| role == "farmland"),
            Some(FieldArt::Themed("farmland"))
        );
        assert_eq!(super::field_art(false, false, none), None);
    }

    #[test]
    fn oil_works_without_their_own_art_show_the_mine() {
        use super::DigArt;
        let none = |_: &str| false;
        assert_eq!(super::dig_art(false, true, false, none), Some(DigArt::Mine));
        assert_eq!(super::dig_art(true, false, false, none), Some(DigArt::Mine));
        assert_eq!(super::dig_art(false, false, true, none), Some(DigArt::Mine));
        assert_eq!(
            super::dig_art(true, false, false, |_| true),
            Some(DigArt::Themed("oil-platform"))
        );
        assert_eq!(
            super::dig_art(false, true, true, |_| true),
            Some(DigArt::Themed("oil-well"))
        );
        assert_eq!(super::dig_art(false, false, false, none), None);
    }

    #[test]
    fn an_airfield_cell_is_cut_from_the_sheet_over_its_shadow() {
        let mut sheet = Image::gen_image_color(256, 64, Color::from_rgba(0, 0, 0, 0));
        sheet.get_image_data_mut()[128] = [9, 8, 7, 255];
        let mut shadows = Image::gen_image_color(256, 64, Color::from_rgba(0, 0, 0, 0));
        shadows.get_image_data_mut()[128] = [0, 255, 0, 255];
        shadows.get_image_data_mut()[129] = [55, 255, 0, 255];
        let cell = super::airfield_cell(&sheet, Some(&shadows), 1);
        assert_eq!((cell.width(), cell.height()), (128, 64));
        assert_eq!(cell.get_image_data()[0], [9, 8, 7, 255]);
        assert_eq!(cell.get_image_data()[1], [0, 0, 0, 200]);
        assert_eq!(cell.get_image_data()[2][3], 0);
    }
}
