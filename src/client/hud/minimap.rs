//! Minimap rendering and viewport navigation.

use super::super::{
    BLACK, ClientSimulation, DrawTextureParams, FilterMode, Image, TILE_H, TILE_W, Texture2D,
    darken, draw_line, draw_texture_ex, minimap_color, player_color, vec2,
};
use super::{Color, Game, Rect, WHITE, draw_rectangle};

/// Terrain, blended toward the civilization color on claimed tiles.
fn tile_color(
    owner_colors: &mut Vec<Option<Color>>,
    sim: &ClientSimulation,
    tile: &crate::sim::MinimapTileView,
) -> Color {
    let terrain = minimap_color(tile.terrain);
    let Some(owner) = tile.owner else {
        return terrain;
    };
    let player = cached_owner_color(owner_colors, sim, owner);
    let blend = |a: f32, b: f32| a * 0.375 + b * 0.625;
    Color::new(
        blend(terrain.r, player.r),
        blend(terrain.g, player.g),
        blend(terrain.b, player.b),
        1.0,
    )
}

fn cached_owner_color(
    owner_colors: &mut Vec<Option<Color>>,
    sim: &ClientSimulation,
    owner: usize,
) -> Color {
    if owner >= owner_colors.len() {
        owner_colors.resize(owner + 1, None);
    }
    *owner_colors[owner]
        .get_or_insert_with(|| player_color(sim.player_team_palette_view(owner), owner))
}

/// Terrain/fog changes with campaign commands; camera and playback markers do not.
#[derive(Default)]
pub(in crate::client) struct MinimapCache {
    revision: Option<u64>,
    texture: Option<Texture2D>,
    pixels: Option<Image>,
    cities: Vec<crate::sim::MinimapCityView>,
}

fn minimap_image(sim: &ClientSimulation) -> Image {
    let wrap = sim.map_wrap();
    let width = 2 * wrap.width();
    let mut image = Image::gen_image_color(width as u16, wrap.height() as u16, BLACK);
    refresh_pixels(sim, &mut image);
    image
}

// Visibility can change anywhere after a command. Compare final RGBA values
// so unrelated revisions need no upload, even for remembered and tinted tiles.
fn refresh_pixels(sim: &ClientSimulation, image: &mut Image) -> std::ops::Range<usize> {
    let wrap = sim.map_wrap();
    let width = 2 * wrap.width() as usize;
    let mut changed = 0..0;
    let pixels = image.get_image_data_mut();
    let mut owner_colors = Vec::new();
    for y in 0..wrap.height() {
        for x in 0..wrap.width() {
            let tile = sim.minimap_tile_view(x, y);
            let color = if !tile.seen {
                Color::from_rgba(7, 13, 17, 255)
            } else if tile.visible {
                tile_color(&mut owner_colors, sim, &tile)
            } else {
                darken(tile_color(&mut owner_colors, sim, &tile), 0.53)
            };
            let color: [u8; 4] = color.into();
            let pixel = (2 * x + y % 2) as usize;
            let row = y as usize;
            for col in [pixel, (pixel + 1) % width] {
                let old = &mut pixels[row * width + col];
                if *old != color {
                    *old = color;
                    if changed.is_empty() {
                        changed.start = row;
                    }
                    changed.end = row + 1;
                }
            }
        }
    }
    changed
}

impl Game {
    fn refresh_minimap(&self) {
        let mut cache = self.presentation.minimap_cache.borrow_mut();
        if cache.revision == Some(self.sim.view_revision()) {
            return;
        }
        let started = crate::client::world::profile_start();
        let MinimapCache {
            texture, pixels, ..
        } = &mut *cache;
        let rows;
        if let (Some(texture), Some(image)) = (texture.as_ref(), pixels.as_mut()) {
            let changed = refresh_pixels(&self.sim, image);
            rows = changed.len();
            if rows == image.height as usize {
                texture.update(image);
            } else if rows > 0 {
                let stride = image.width as usize * 4;
                let band = Image {
                    width: image.width,
                    height: rows as u16,
                    bytes: image.bytes[changed.start * stride..changed.end * stride].to_vec(),
                };
                texture.update_part(
                    &band,
                    0,
                    changed.start as i32,
                    i32::from(band.width),
                    i32::from(band.height),
                );
            }
        } else {
            let image = minimap_image(&self.sim);
            rows = image.height as usize;
            let uploaded = Texture2D::from_image(&image);
            uploaded.set_filter(FilterMode::Nearest);
            *texture = Some(uploaded);
            *pixels = Some(image);
        }
        cache.cities = self.sim.minimap_city_views();
        cache.revision = Some(self.sim.view_revision());
        if let Some(started) = started {
            eprintln!(
                "minimap_cpu_us={} uploaded_rows={rows}",
                started.elapsed().as_micros()
            );
        }
    }

    /// The minimap's terrain picture, for other screens.
    pub(in crate::client) fn minimap_picture(&self) -> Texture2D {
        self.refresh_minimap();
        self.presentation
            .minimap_cache
            .borrow()
            .texture
            .clone()
            .expect("refreshed above")
    }

    pub(super) fn draw_minimap(&self) {
        let rect = self.minimap_rect();
        let scale = self.minimap_scale(rect);
        {
            self.refresh_minimap();
            let cache = self.presentation.minimap_cache.borrow();
            draw_texture_ex(
                cache.texture.as_ref().unwrap(),
                rect.x,
                rect.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(rect.w, rect.h)),
                    ..Default::default()
                },
            );
        }
        let city_overrides = self.presentation.playback.city_overrides();
        let override_views: Vec<_> = city_overrides
            .values()
            .map(|city| self.sim.minimap_city_override_view(city))
            .collect();
        let cache = self.presentation.minimap_cache.borrow();
        let cities = cache
            .cities
            .iter()
            .filter(|city| !city_overrides.contains_key(&city.id))
            .chain(override_views.iter());
        let mut owner_colors = Vec::new();
        for city in cities {
            let origin = self.minimap_tile_origin(rect, city.x, city.y);
            let marker = Rect::new(origin.x, origin.y, 2.0 * scale.x, scale.y);
            let color = cached_owner_color(&mut owner_colors, &self.sim, city.owner);
            if let Some(part) = marker.intersect(rect) {
                draw_rectangle(part.x, part.y, part.w, part.h, color);
            }
            if marker.right() > rect.right() {
                draw_rectangle(
                    rect.x,
                    marker.y,
                    marker.right() - rect.right(),
                    marker.h,
                    color,
                );
            }
        }

        let viewport = Self::viewport_rect();
        let camera =
            vec2(rect.x, rect.y) + (self.camera_overview_position() + vec2(1.0, 0.5)) * scale;
        let width = viewport.w * scale.x / (TILE_W * 0.5 * self.play.map_camera.zoom);
        let height = viewport.h * scale.y / (TILE_H * 0.5 * self.play.map_camera.zoom);
        let shifts_y = [0.0];
        for &wrap_y in &shifts_y {
            for wrap_x in [-rect.w, 0.0, rect.w] {
                let left = camera.x + wrap_x - width * 0.5;
                let top = camera.y + wrap_y - height * 0.5;
                let right = left + width;
                let bottom = top + height;
                for y in [top, bottom] {
                    if (rect.y..=rect.bottom()).contains(&y)
                        && left < rect.right()
                        && right > rect.x
                    {
                        draw_line(left.max(rect.x), y, right.min(rect.right()), y, 1.0, WHITE);
                    }
                }
                for x in [left, right] {
                    if (rect.x..=rect.right()).contains(&x)
                        && top < rect.bottom()
                        && bottom > rect.y
                    {
                        draw_line(x, top.max(rect.y), x, bottom.min(rect.bottom()), 1.0, WHITE);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_minimap_skips_upload_and_dirty_rows_include_wrapped_pixels() {
        let mut sim = ClientSimulation::new(crate::test_support::seeded_map());
        let mut image = minimap_image(&sim);
        assert!(refresh_pixels(&sim, &mut image).is_empty());
        image.set_pixel(0, 3, crate::client::BLANK);
        image.set_pixel(5, 6, crate::client::BLANK);
        assert_eq!(refresh_pixels(&sim, &mut image), 3..7);
        assert_eq!(image.bytes, minimap_image(&sim).bytes);
        sim.review_fixture().reveal_all_tiles();
        assert!(!refresh_pixels(&sim, &mut image).is_empty());
        assert_eq!(image.bytes, minimap_image(&sim).bytes);
    }

    #[test]
    fn minimap_tints_owned_tiles() {
        let mut sim = ClientSimulation::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        sim.review_fixture().leader_army();
        let image = minimap_image(&sim);
        // (10, 24) holds one of the fixture's cities, so it is owned and visible.
        let terrain = minimap_color(sim.minimap_tile_view(10, 24).terrain);
        let plain: [u8; 4] = terrain.into();
        let owned: [u8; 4] = image.get_pixel(20, 24).into();
        assert_ne!(owned, plain);
    }

    #[test]
    fn minimap_texture_preserves_staggered_tiles_and_horizontal_seam() {
        let mut sim = ClientSimulation::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        sim.review_fixture().reveal_all_tiles();
        let image = minimap_image(&sim);
        let wrap = sim.map_wrap();
        assert_eq!(i32::from(image.width), 2 * wrap.width());
        assert_eq!(i32::from(image.height), wrap.height());
        for y in 0..wrap.height() {
            for x in 0..wrap.width() {
                let tile = sim.minimap_tile_view(x, y);
                let expected = if tile.visible {
                    minimap_color(tile.terrain)
                } else {
                    darken(minimap_color(tile.terrain), 0.53)
                };
                let pixel = (2 * x + y % 2) as u32;
                assert_eq!(
                    image.get_pixel(pixel, y as u32),
                    Color::from_rgba(
                        (expected.r * 255.0) as u8,
                        (expected.g * 255.0) as u8,
                        (expected.b * 255.0) as u8,
                        255
                    )
                );
                assert_eq!(
                    image.get_pixel(pixel, y as u32),
                    image.get_pixel((pixel + 1) % u32::from(image.width), y as u32)
                );
            }
        }
    }
}
