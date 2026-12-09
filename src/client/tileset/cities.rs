//! City art: the five regional city sheets, their walls and ruins.
use super::ArtTileset;
use super::sprite::{draw_sprite, nearest_texture, prepare_keyed_overlay};
use super::theme::Theme;
use crate::client::asset_error::AssetResult;
use crate::client::{Rect, Texture2D, Vec2, vec2};
use std::{collections::HashMap, path::Path};

/// Which part of a city sheet shows a city, and whether it is the walled one.
pub(in crate::client) struct CityPicture {
    pub(in crate::client) walls: bool,
    pub(in crate::client) source: Rect,
}

/// City sheets are four eras by three sizes. Walls only show around a town.
pub(in crate::client) fn city_picture(size: i32, era: u8, walled: bool) -> CityPicture {
    let column = match size {
        ..=6 => 0,
        7..=12 => 1,
        _ => 2,
    };
    CityPicture {
        walls: walled && column == 0,
        source: Rect::new(
            column as f32 * 167.0,
            f32::from(era.min(3)) * 95.0,
            167.0,
            95.0,
        ),
    }
}

pub(super) const CITY_STYLES: [(&str, &str); 5] = [
    ("asian", "rASIAN"),
    ("american", "rAMER"),
    ("european", "rEURO"),
    ("middle_eastern", "rMIDEAST"),
    ("roman", "rROMAN"),
];

pub(super) fn civilization_city_style<'a>(
    civilization_name: &str,
    mappings: &'a HashMap<String, String>,
) -> Option<&'a str> {
    if mappings.is_empty() {
        return None;
    }
    let slug = civilization_name.to_ascii_lowercase().replace(' ', "-");
    mappings.get(&slug).map(String::as_str)
}

/// City ruins, walls and the five regional city sheets.
pub(super) struct CityArt {
    ruins: Option<Texture2D>,
    city_walls: HashMap<&'static str, Texture2D>,
    cities: HashMap<&'static str, Texture2D>,
    civilization_city_styles: HashMap<String, String>,
}

pub(super) fn load_city_art(theme: &Theme, path: &Path) -> AssetResult<CityArt> {
    // Ruins sit beside the city sheets, three sizes in a row.
    let ruins = theme
        .image("city-ruins", "Cities/destroy.pcx", (501, 95), false)?
        .map(|mut image| {
            prepare_keyed_overlay(&mut image);
            nearest_texture(&image)
        });
    let mut city_walls = HashMap::new();
    for (style, file) in CITY_STYLES {
        let wall = format!("{}WALL", file.trim_start_matches('r'));
        let key = format!("city-wall-{style}");
        let default = format!("Cities/{wall}.pcx");
        if let Some(mut image) = theme.image(&key, &default, (167, 380), false)? {
            prepare_keyed_overlay(&mut image);
            let texture = nearest_texture(&image);
            city_walls.insert(style, texture);
        }
    }
    let mut cities = HashMap::new();
    for (style, file) in CITY_STYLES {
        let key = format!("city-{style}");
        let default = format!("Cities/{file}.png");
        let mut image = theme
            .image(&key, &default, (501, 380), true)?
            .expect("required city image");
        if image.width() < 501 || image.height() < 380 {
            return Err(format!("{}: expected at least 501×380 pixels", path.display()).into());
        }
        // Civ III city sheets use the bright magenta key color for transparency.
        for pixel in image.get_image_data_mut() {
            if pixel[0] > 200 && pixel[1] < 40 && pixel[2] > 200 {
                pixel[3] = 0;
            }
        }
        let texture = nearest_texture(&image);
        cities.insert(style, texture);
    }
    Ok(CityArt {
        ruins,
        city_walls,
        cities,
        civilization_city_styles: theme.civilization_city_styles.clone(),
    })
}

impl CityArt {
    fn city_texture(&self, style: &str) -> &Texture2D {
        self.cities.get(style).unwrap_or(&self.cities["european"])
    }

    /// The sheet for a city: its walled one if asked and the art has it.
    fn city_texture_at(&self, style: u8, civilization_id: Option<&str>, walls: bool) -> &Texture2D {
        if let Some(civilization) = civilization_id.and_then(crate::rules::civilizations::by_id)
            && let Some(style) =
                civilization_city_style(&civilization.name, &self.civilization_city_styles)
        {
            return self.walled_or_open(style, walls);
        }
        let style = ["asian", "american", "european", "middle_eastern", "roman"]
            .get(style as usize)
            .copied()
            .unwrap_or("european");
        self.walled_or_open(style, walls)
    }

    fn walled_or_open(&self, style: &str, walls: bool) -> &Texture2D {
        match self.city_walls.get(style) {
            Some(texture) if walls => texture,
            _ => self.city_texture(style),
        }
    }

    /// Ruins are drawn like a city: native size, scaled by the world zoom.
    fn draw_ruins(&self, ruin: u8, center: Vec2, zoom: f32) {
        if let Some(texture) = &self.ruins {
            let size = vec2(167.0, 95.0) * zoom;
            let source = Rect::new(f32::from(ruin.min(2)) * 167.0, 0.0, 167.0, 95.0);
            draw_sprite(texture, center, size, source);
        }
    }
}

impl ArtTileset {
    /// The sheet for a city: its walled one if asked and the art has it.
    pub(in crate::client) fn city_texture_at(
        &self,
        style: u8,
        civilization_id: Option<&str>,
        walls: bool,
    ) -> &Texture2D {
        self.cities.city_texture_at(style, civilization_id, walls)
    }

    /// Ruins are drawn like a city: native size, scaled by the world zoom.
    pub(in crate::client) fn draw_ruins(&self, ruin: u8, center: Vec2, zoom: f32) {
        self.cities.draw_ruins(ruin, center, zoom)
    }
}

#[cfg(test)]
mod tests {
    use crate::client::Rect;

    #[test]
    fn only_a_walled_town_shows_its_walls() {
        let town = super::city_picture(6, 2, true);
        assert!(town.walls);
        assert_eq!(town.source, Rect::new(0.0, 190.0, 167.0, 95.0));
        assert!(!super::city_picture(6, 2, false).walls);
        let city = super::city_picture(7, 2, true);
        assert!(!city.walls);
        assert_eq!(city.source, Rect::new(167.0, 190.0, 167.0, 95.0));
        assert_eq!(super::city_picture(13, 9, false).source.x, 334.0);
        assert_eq!(super::city_picture(13, 9, false).source.y, 285.0);
    }
}
