//! Map markers and icons: movement LEDs, city banner icons, harbour/barracks/airport markers, resources.
use super::pcx::{DEFAULT_PCX_TRANSPARENT_INDICES, decode_pcx};
use super::sprite::{draw_sprite, nearest_texture, shadow_pixel};
use super::theme::Theme;
use super::{ArtTileset, locate_default_art};
use crate::client::asset_error::{AssetError, AssetResult};
use crate::client::media::MediaResolver;
use crate::client::{
    Color, DrawTextureParams, Image, Rect, Resource, Texture2D, Vec2, WHITE, draw_texture_ex, vec2,
};
use std::fs;

/// The three 18-pixel cells of Civ III's `city icons.pcx`, made to be
/// stacked on one another.
#[derive(Clone, Copy)]
pub(in crate::client) enum CityIcon {
    EspionageShield,
    CapitalStar,
    CapitalDot,
}

impl CityIcon {
    fn source(self) -> Rect {
        Rect::new(1.0 + 19.0 * self as u8 as f32, 1.0, 18.0, 18.0)
    }
}

/// The map markers beside a city, from `airAndHarb.pcx` and `barracks.pcx`.
#[derive(Clone, Copy)]
pub(in crate::client) enum CityMarker {
    Harbor,
    Barracks,
    Airport,
}

impl CityMarker {
    /// The marker's middle, in art pixels from the city's tile center, as
    /// measured from Civ III screenshots.
    fn offset(self) -> Vec2 {
        match self {
            Self::Harbor => vec2(-64.0, 28.0),
            Self::Barracks => vec2(64.0, 6.0),
            Self::Airport => vec2(64.0, 26.0),
        }
    }

    /// The marker's cell in its sheet, inside the one-pixel grid.
    fn source(self) -> Rect {
        let left = match self {
            Self::Harbor => 27.0,
            Self::Barracks | Self::Airport => 1.0,
        };
        Rect::new(left, 1.0, 25.0, 17.0)
    }
}

/// The movement LEDs, city icon sheets, and resource icons.
pub(super) struct MarkerArt {
    movement_indicators: Texture2D,
    city_icons: Texture2D,
    air_and_harbor_markers: Texture2D,
    barracks_marker: Texture2D,
    resources: Option<ResourceArt>,
}

// The LEDs start at (1, 1). Their unused grid corner can provide a solid
// fill without switching textures between a health bar, LED and stack.
const SOLID: Rect = Rect::new(0.5, 0.5, 0.0, 0.0);

fn prepare_movement_sheet(image: &mut Image) {
    image.get_image_data_mut()[0] = WHITE.into();
}

pub(super) fn load_marker_art(theme: &Theme, media: &MediaResolver) -> AssetResult<MarkerArt> {
    let movement_image = theme.image(
        "movement-indicators",
        "interface/MovementLED.PCX",
        (36, 8),
        false,
    )?;
    let mut movement_image = if let Some(image) = movement_image {
        image
    } else {
        Theme::read_images_only(&locate_default_art(media)?, media)?
            .image(
                "movement-indicators",
                "interface/MovementLED.PCX",
                (36, 8),
                true,
            )?
            .expect("required unit movement indicator texture")
    };
    prepare_movement_sheet(&mut movement_image);
    let movement_indicators = nearest_texture(&movement_image);
    let icons_path = theme
        .media
        .base_policy()
        .resolve("Art/Cities/city icons.pcx")?;
    let icons_bytes =
        fs::read(&icons_path).map_err(|error| AssetError::io("read asset", &icons_path, error))?;
    let icons_image = decode_pcx(&icons_bytes, &DEFAULT_PCX_TRANSPARENT_INDICES)
        .map_err(|error| AssetError::decode(&icons_path, error))?;
    let city_icons = nearest_texture(&icons_image);
    let marker_sheet = |name: &str| {
        let path = theme.media.resolve(name)?;
        let bytes = fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
        let image = decode_pcx(&bytes, &DEFAULT_PCX_TRANSPARENT_INDICES)
            .map_err(|error| AssetError::decode(&path, error))?;
        let texture = nearest_texture(&image);
        Ok::<_, AssetError>(texture)
    };
    let air_and_harbor_markers = marker_sheet("Art/Cities/airAndHarb.pcx")?;
    let barracks_marker = marker_sheet("Art/Cities/barracks.pcx")?;
    let resources = theme.image("resources", "resources.png", (300, 300), false)?;
    let shadows = theme.image(
        "resource-shadows",
        "resources_shadows.png",
        (300, 300),
        false,
    )?;
    let resources = if let Some(mut image) = resources {
        let mut present = prepare_resource_sheet(&mut image, shadows.as_ref());
        if (0..26).any(|i| !present[i / 6][i % 6]) {
            let stock = Theme::read_images_only(&locate_default_art(media)?, media)?;
            if let Some(mut fallback) =
                stock.image("resources", "resources.png", (300, 300), false)?
            {
                let shadow = stock.image(
                    "resource-shadows",
                    "resources_shadows.png",
                    (300, 300),
                    false,
                )?;
                let available = prepare_resource_sheet(&mut fallback, shadow.as_ref());
                for i in 0..26 {
                    let (row, col) = (i / 6, i % 6);
                    if present[row][col] || !available[row][col] {
                        continue;
                    }
                    for y in row * 50..row * 50 + 50 {
                        let to = y * image.width() + col * 50;
                        let from = y * fallback.width() + col * 50;
                        image.get_image_data_mut()[to..to + 50]
                            .copy_from_slice(&fallback.get_image_data()[from..from + 50]);
                    }
                    present[row][col] = true;
                }
            }
        }
        let texture = nearest_texture(&image);
        Some(ResourceArt { texture, present })
    } else {
        None
    };
    Ok(MarkerArt {
        movement_indicators,
        city_icons,
        air_and_harbor_markers,
        barracks_marker,
        resources,
    })
}

struct ResourceArt {
    texture: Texture2D,
    present: [[bool; 6]; 6],
}

fn resource_cell(resource: Resource) -> (usize, usize) {
    use Resource::*;
    match resource {
        Horses => (0, 0),
        Iron => (0, 1),
        Saltpeter => (0, 2),
        Coal => (0, 3),
        Oil => (0, 4),
        Rubber => (0, 5),
        Aluminum => (1, 0),
        Uranium => (1, 1),
        Wine => (1, 2),
        Furs => (1, 3),
        Dyes => (1, 4),
        Incense => (1, 5),
        Spice => (2, 0),
        Ivory => (2, 1),
        Silk => (2, 2),
        Gems => (2, 3),
        Whales => (2, 4),
        Game => (2, 5),
        Fish => (3, 0),
        Cattle => (3, 1),
        Wheat => (3, 2),
        Gold => (3, 3),
        TropicalFruit => (3, 4),
        Oasis => (3, 5),
        Sugar => (4, 0),
        Tobacco => (4, 1),
    }
}

fn prepare_resource_sheet(image: &mut Image, shadows: Option<&Image>) -> [[bool; 6]; 6] {
    let mut present = [[false; 6]; 6];
    let width = image.width();
    let pixels = image.get_image_data_mut();
    for y in 0..300 {
        for x in 0..300 {
            let pixel = &mut pixels[y * width + x];
            if x % 50 == 0 || y % 50 == 0 {
                // The original atlas grid is opaque. Clear its pixels before
                // upload so exact UV endpoints cannot sample a magenta line.
                *pixel = [0; 4];
            } else if pixel[3] != 0 {
                present[y / 50][x / 50] = true;
            } else if let Some(shadows) = shadows {
                let shadow = shadows.get_image_data()[y * shadows.width() + x];
                *pixel = shadow_pixel(shadow);
            }
        }
    }
    present
}

impl MarkerArt {
    /// One of the icons on a city's banner, `size` pixels square.
    fn draw_city_icon(&self, icon: CityIcon, position: Vec2, size: f32) {
        draw_texture_ex(
            &self.city_icons,
            position.x.round(),
            position.y.round(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(size, size)),
                source: Some(icon.source()),
                ..Default::default()
            },
        );
    }

    /// A marker beside the city whose tile center is `center`. `scale` is the
    /// screen pixels per art pixel.
    fn draw_city_marker(&self, marker: CityMarker, center: Vec2, scale: f32) {
        let texture = match marker {
            CityMarker::Barracks => &self.barracks_marker,
            CityMarker::Harbor | CityMarker::Airport => &self.air_and_harbor_markers,
        };
        let source = marker.source();
        let size = source.size() * scale;
        let position = center + marker.offset() * scale - size * 0.5;
        draw_texture_ex(
            texture,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(source),
                ..Default::default()
            },
        );
    }

    fn draw_unit_movement_indicator(
        &self,
        bar_origin: Vec2,
        moves_left: i32,
        full_movement: i32,
        camera_zoom: f32,
    ) {
        let index = if moves_left <= 0 {
            4
        } else if moves_left >= full_movement {
            0
        } else {
            2
        };
        let crop_size = vec2(6.0, 6.0);
        let size = crop_size / camera_zoom;
        let position = bar_origin - vec2(2.0, 6.0) / camera_zoom;
        draw_texture_ex(
            &self.movement_indicators,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(Rect::new(1.0 + 7.0 * index as f32, 1.0, 6.0, 6.0)),
                ..Default::default()
            },
        );
    }

    fn draw_resource(&self, resource: Resource, center: Vec2, size: Vec2) -> bool {
        let Some(art) = &self.resources else {
            return false;
        };
        let (row, col) = resource_cell(resource);
        if !art.present[row][col] {
            return false;
        }
        let width = size.x * 0.44;
        draw_sprite(
            &art.texture,
            center - vec2(0.0, size.y * 0.05),
            vec2(width, width),
            Rect::new((col * 50 + 1) as f32, (row * 50 + 1) as f32, 49.0, 49.0),
        );
        true
    }
}

impl ArtTileset {
    /// One of the icons on a city's banner, `size` pixels square.
    pub(in crate::client) fn draw_city_icon(&self, icon: CityIcon, position: Vec2, size: f32) {
        self.markers.draw_city_icon(icon, position, size)
    }

    /// A marker beside the city whose tile center is `center`. `scale` is the
    /// screen pixels per art pixel.
    pub(in crate::client) fn draw_city_marker(&self, marker: CityMarker, center: Vec2, scale: f32) {
        self.markers.draw_city_marker(marker, center, scale)
    }

    pub(in crate::client) fn draw_unit_marker_rect(&self, rect: Rect, color: Color) {
        draw_texture_ex(
            &self.markers.movement_indicators,
            rect.x,
            rect.y,
            color,
            DrawTextureParams {
                dest_size: Some(rect.size()),
                source: Some(SOLID),
                pivot: Some(Vec2::ZERO),
                ..Default::default()
            },
        );
    }

    pub(in crate::client) fn draw_unit_movement_indicator(
        &self,
        bar_origin: Vec2,
        moves_left: i32,
        full_movement: i32,
        camera_zoom: f32,
    ) {
        self.markers.draw_unit_movement_indicator(
            bar_origin,
            moves_left,
            full_movement,
            camera_zoom,
        )
    }

    pub(in crate::client) fn draw_resource(
        &self,
        resource: Resource,
        center: Vec2,
        size: Vec2,
    ) -> bool {
        self.markers.draw_resource(resource, center, size)
    }
}

#[cfg(test)]
mod tests {
    use super::{SOLID, prepare_movement_sheet, prepare_resource_sheet};
    use crate::client::{BLACK, BLANK, Image};

    #[test]
    fn marker_fill_samples_only_the_unused_grid_corner() {
        let mut image = Image::gen_image_color(36, 8, BLANK);
        let pixels = image.get_image_data_mut();
        for (i, p) in pixels.iter_mut().enumerate() {
            *p = [i as u8, 7, 10, 90];
        }
        let original = pixels.to_vec();
        prepare_movement_sheet(&mut image);
        let pixels = image.get_image_data();
        assert_eq!(SOLID, super::Rect::new(0.5, 0.5, 0., 0.));
        assert_eq!(pixels[0], [255; 4]);
        assert_eq!(pixels[1..], original[1..]);
    }

    #[test]
    fn resources_keep_art_and_shadows_without_sampling_the_grid() {
        let mut image = Image::gen_image_color(300, 300, BLANK);
        let shadows = Image::gen_image_color(300, 300, BLACK);
        image.get_image_data_mut()[50] = [200, 0, 200, 255];
        image.get_image_data_mut()[301] = [23, 44, 55, 255];
        let present = prepare_resource_sheet(&mut image, Some(&shadows));
        assert!(present[0][0]);
        assert!(!present[0][1], "a shadow alone cannot supply an icon");
        let pixels = image.get_image_data();
        assert_eq!(pixels[50], [0; 4]);
        assert_eq!(pixels[350], [0; 4]);
        assert_eq!(pixels[301], [23, 44, 55, 255]);
        assert_eq!(pixels[302], [0, 0, 0, 255]);
    }
}
