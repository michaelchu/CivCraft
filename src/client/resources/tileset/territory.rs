//! Territory borders: the recolourable border sheet and its texture cache.
use super::pcx::{DecodedPcx, TERRITORY_PCX_TRANSPARENT_INDICES, decode_pcx_indexed};
use super::sprite::nearest_texture;
use super::theme::Theme;
use super::{ArtTileset, locate_default_art};
use crate::client::asset_error::{AssetError, AssetResult};
use crate::client::media::MediaResolver;
use crate::client::{
    BLANK, DrawTextureParams, Image, ImageFormat, Rect, Texture2D, Vec2, WHITE, WORLD_ART_SCALE,
    draw_texture_ex, vec2,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs,
    path::Path,
};

fn territory_sprite_rect(center: Vec2, zoom: f32) -> Rect {
    let scale = WORLD_ART_SCALE * zoom;
    // Source cells have 8px of headroom above their 128×64 tile diamond.
    Rect::new(
        center.x - 64.0 * scale,
        center.y - 40.0 * scale,
        128.0 * scale,
        72.0 * scale,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TerritoryPixel {
    Transparent,
    Main,
    Secondary,
    Shadow(u8),
    Fixed([u8; 4]),
}

struct TerritorySheet {
    width: u16,
    height: u16,
    pixels: Vec<TerritoryPixel>,
}

impl TerritorySheet {
    fn from_indexed_pcx(pcx: &DecodedPcx, transparent_indices: &[u8]) -> Self {
        let pixels = pcx
            .indices
            .iter()
            .map(|&index| {
                let [red, green, blue] = pcx.palette[usize::from(index)];
                if transparent_indices.contains(&index) {
                    TerritoryPixel::Transparent
                } else if index == 64 {
                    TerritoryPixel::Main
                } else if index == 65 {
                    TerritoryPixel::Secondary
                } else if (240..=253).contains(&index) {
                    TerritoryPixel::Shadow(255u8.saturating_sub(green))
                } else if red > 200 && green < 40 && blue > 200 {
                    TerritoryPixel::Transparent
                } else {
                    TerritoryPixel::Fixed([red, green, blue, 255])
                }
            })
            .collect();
        Self {
            width: pcx.width,
            height: pcx.height,
            pixels,
        }
    }

    fn from_rgba_image(image: &Image) -> Self {
        let pixels = image
            .get_image_data()
            .iter()
            .map(|&pixel| {
                if pixel[3] == 0 {
                    TerritoryPixel::Transparent
                } else if pixel[0..3] == [236, 255, 0] {
                    TerritoryPixel::Main
                } else if pixel[0..3] == [255, 0, 0] {
                    TerritoryPixel::Secondary
                } else if pixel[0] == 255 && pixel[2] == 255 {
                    TerritoryPixel::Shadow(255u8.saturating_sub(pixel[1]))
                } else {
                    TerritoryPixel::Fixed(pixel)
                }
            })
            .collect();
        Self {
            width: image.width,
            height: image.height,
            pixels,
        }
    }

    fn rasterize(&self, main: [u8; 3], secondary: [u8; 3]) -> Image {
        let mut bytes = Vec::with_capacity(self.pixels.len() * 4);
        for &pixel in &self.pixels {
            let rgba = match pixel {
                TerritoryPixel::Transparent => [0, 0, 0, 0],
                TerritoryPixel::Main => [main[0], main[1], main[2], 255],
                TerritoryPixel::Secondary => [secondary[0], secondary[1], secondary[2], 255],
                TerritoryPixel::Shadow(alpha) => [0, 0, 0, alpha],
                TerritoryPixel::Fixed(rgba) => rgba,
            };
            bytes.extend_from_slice(&rgba);
        }
        Image {
            width: self.width,
            height: self.height,
            bytes,
        }
    }
}

type TerritoryColorPair = ([u8; 3], [u8; 3]);

// Allocate eight recoloured sheets at a time. Entries never move, even
// when a new colour appears partway through an already queued border pass.
#[derive(Default)]
struct BorderAtlas {
    slots: HashMap<TerritoryColorPair, usize>,
    pages: Vec<Texture2D>,
}

fn border_slot(index: usize) -> (usize, i32, i32) {
    (
        index / 8,
        (index % 4) as i32 * 256,
        (index / 4 % 2) as i32 * 288,
    )
}

pub(super) struct TerritoryArt {
    source: TerritorySheet,
    atlas: RefCell<BorderAtlas>,
    cache_hits: Cell<u64>,
    cache_misses: Cell<u64>,
}

impl TerritoryArt {
    pub(super) fn load(theme: &Theme, media: &MediaResolver) -> AssetResult<Self> {
        let territory_sheet = match theme.territory_sheet(false)? {
            Some(sheet) => sheet,
            None => Theme::read_images_only(&locate_default_art(media)?, media)?
                .territory_sheet(true)?
                .expect("required territory border texture"),
        };
        Ok(Self::new(territory_sheet))
    }

    fn new(source: TerritorySheet) -> Self {
        Self {
            source,
            atlas: RefCell::default(),
            cache_hits: Cell::new(0),
            cache_misses: Cell::new(0),
        }
    }

    fn draw(&self, center: Vec2, row: usize, hilly: bool, colors: TerritoryColorPair, zoom: f32) {
        let mut atlas = self.atlas.borrow_mut();
        let next = atlas.slots.len();
        let index = *atlas.slots.entry(colors).or_insert(next);
        let (page, left, top) = border_slot(index);
        if index == next {
            if page == atlas.pages.len() {
                atlas
                    .pages
                    .push(nearest_texture(&Image::gen_image_color(1024, 576, BLANK)));
            }
            let image = self.source.rasterize(colors.0, colors.1);
            let image = if (image.width, image.height) == (256, 288) {
                image
            } else {
                image.sub_image(Rect::new(0., 0., 256., 288.))
            };
            atlas.pages[page].update_part(&image, left, top, 256, 288);
            self.cache_misses.set(self.cache_misses.get() + 1);
        } else {
            self.cache_hits.set(self.cache_hits.get() + 1);
        }
        let texture = &atlas.pages[page];
        let rect = territory_sprite_rect(center, zoom);
        let size = vec2(rect.w, rect.h);
        let position = vec2(rect.x, rect.y);
        draw_texture_ex(
            texture,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(Rect::new(
                    left as f32 + if hilly { 128.0 } else { 0.0 },
                    top as f32 + row as f32 * 72.0,
                    128.0,
                    72.0,
                )),
                ..Default::default()
            },
        );
    }

    #[cfg(any(test, feature = "ui-review"))]
    fn cache_stats(&self) -> (u64, u64, usize) {
        (
            self.cache_hits.get(),
            self.cache_misses.get(),
            self.atlas.borrow().slots.len(),
        )
    }
}

fn read_territory_sheet(path: &Path, transparent_indices: &[u8]) -> AssetResult<TerritorySheet> {
    let bytes = fs::read(path).map_err(|e| AssetError::io("read image", path, e))?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pcx"))
    {
        let pcx = decode_pcx_indexed(&bytes).map_err(|e| AssetError::decode(path, e))?;
        Ok(TerritorySheet::from_indexed_pcx(&pcx, transparent_indices))
    } else {
        let image = Image::from_file_with_format(&bytes, Some(ImageFormat::Png))
            .map_err(|e| AssetError::decode(path, e))?;
        Ok(TerritorySheet::from_rgba_image(&image))
    }
}

impl Theme {
    fn territory_sheet(&self, required: bool) -> AssetResult<Option<TerritorySheet>> {
        let key = "territory";
        let default = "Terrain/Territory.pcx";
        let size = (256, 288);
        let override_path = self.paths.get(key);
        let relative = override_path.map_or(default, String::as_str);
        let transparent_indices = self
            .transparent_indices
            .get(key)
            .map(Vec::as_slice)
            .unwrap_or(&TERRITORY_PCX_TRANSPARENT_INDICES);
        let mut names = vec![relative.to_owned()];
        if Path::new(relative)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            names.push(
                Path::new(relative)
                    .with_extension("pcx")
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        let resolved = self
            .images
            .lookup_variants(&names)
            .map_err(|e| e.context(relative))?;
        let Some(resolved) = resolved else {
            if !required && override_path.is_none() {
                return Ok(None);
            }
            return Err(self.images.missing(relative));
        };
        let path = resolved.path;
        let sheet = read_territory_sheet(&path, transparent_indices)?;
        if sheet.width < size.0 || sheet.height < size.1 {
            return Err(format!(
                "{}: expected at least {}×{} pixels",
                path.display(),
                size.0,
                size.1
            )
            .into());
        }
        Ok(Some(sheet))
    }
}

impl ArtTileset {
    pub(in crate::client) fn draw_territory_border(
        &self,
        center: Vec2,
        row: usize,
        hilly: bool,
        palette_index: Option<u8>,
        owner: usize,
        zoom: f32,
    ) {
        let colors = palette_index
            .and_then(|index| self.units.team_palette(index))
            .map(|palette| (palette[64], palette[65]))
            .unwrap_or_else(|| crate::map_palette::border_colors_for_palette(palette_index, owner));
        self.territory.draw(center, row, hilly, colors, zoom);
    }

    #[cfg(any(test, feature = "ui-review"))]
    pub(in crate::client) fn territory_cache_stats(&self) -> (u64, u64, usize) {
        self.territory.cache_stats()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DecodedPcx, TERRITORY_PCX_TRANSPARENT_INDICES, TerritorySheet, territory_sprite_rect,
    };
    use crate::client::{TILE_H, TILE_W, WORLD_ART_SCALE, vec2};

    #[test]
    fn border_pages_have_unique_in_bounds_slots() {
        let mut slots = std::collections::HashSet::new();
        for i in 0..33 {
            let (page, x, y) = super::border_slot(i);
            assert!(slots.insert((page, x, y)));
            assert_eq!(page, i / 8);
            assert!(x % 256 == 0 && x + 256 <= 1024);
            assert!(y % 288 == 0 && y + 288 <= 576);
        }
    }

    #[test]
    fn source_diamond_vertices_match_the_tile_grid_at_every_zoom() {
        let center = vec2(320.0, 240.0);
        for zoom in [0.5, 0.78, 1.0, 1.5, 2.0] {
            let rect = territory_sprite_rect(center, zoom);
            let scale = WORLD_ART_SCALE * zoom;
            for (source, target) in [
                (vec2(64.0, 8.0), center - vec2(0.0, TILE_H * zoom * 0.5)),
                (vec2(128.0, 40.0), center + vec2(TILE_W * zoom * 0.5, 0.0)),
                (vec2(64.0, 72.0), center + vec2(0.0, TILE_H * zoom * 0.5)),
                (vec2(0.0, 40.0), center - vec2(TILE_W * zoom * 0.5, 0.0)),
            ] {
                assert!((vec2(rect.x, rect.y) + source * scale).distance(target) < 0.001);
            }
        }
    }

    #[test]
    fn territory_recoloring_tints_border_dashes_and_converts_magenta_shadow_beads() {
        let mut palette = [[0u8; 3]; 256];
        palette[1] = [177, 177, 177];
        // Indexed PCX mapping uses palette indices 64 and 65 directly even if a
        // mod changes their placeholder RGB values in Territory.pcx.
        palette[64] = [12, 34, 56];
        palette[65] = [78, 90, 12];
        palette[249] = [255, 163, 255];
        palette[252] = [255, 218, 255];
        palette[255] = [128, 0, 128];

        let pcx = DecodedPcx {
            width: 5,
            height: 1,
            indices: vec![64, 65, 249, 252, 1],
            palette,
        };
        let sheet = TerritorySheet::from_indexed_pcx(&pcx, &TERRITORY_PCX_TRANSPARENT_INDICES);
        let (rome_main, rome_secondary) = crate::map_palette::border_colors_for_palette(Some(1), 0);
        assert_eq!(rome_main, [227, 10, 10]);
        assert_eq!(rome_secondary, [176, 8, 8]);

        let recolored = sheet.rasterize(rome_main, rome_secondary);
        assert_eq!(
            recolored.get_image_data(),
            &[
                [227, 10, 10, 255],
                [176, 8, 8, 255],
                [0, 0, 0, 92],
                [0, 0, 0, 37],
                [0, 0, 0, 0],
            ]
        );
    }
}
