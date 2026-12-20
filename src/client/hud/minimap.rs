//! Minimap rendering and viewport navigation.

use super::super::{
    BLACK, ClientSimulation, DrawTextureParams, FilterMode, Image, TILE_H, TILE_W, Texture2D,
    draw_line, draw_texture_ex, minimap_color, player_color, vec2,
};
use super::{Color, Game, Rect, WHITE, draw_rectangle};

/// 50/50 blend toward `Color::from_rgba(56, 60, 56, 255)` for explored fogged tiles.
fn fog_tint(color: Color) -> Color {
    let fog = Color::from_rgba(56, 60, 56, 255);
    Color::new(
        (color.r + fog.r) * 0.5,
        (color.g + fog.g) * 0.5,
        (color.b + fog.b) * 0.5,
        1.0,
    )
}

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
    let blend = |a: f32, b: f32| a * 0.25 + b * 0.75;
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
    upload_band: Option<Image>,
    owner_colors: Vec<Option<Color>>,
    tile_colors: Vec<[u8; 4]>,
    lookup: Vec<usize>,
    dimensions: Option<(i32, i32)>,
    cities: Vec<crate::sim::MinimapCityView>,
}

fn minimap_tile_at(u: f32, v: f32, map_w: i32, map_h: i32) -> (i32, i32) {
    let half_w = 2 * map_w;
    let half = half_w as f32;
    let base_y = v.floor() as i32;
    let mut best = (0, base_y.clamp(0, map_h - 1));
    let mut best_dist = f32::INFINITY;
    for ty in (base_y - 1).max(0)..=(base_y + 1).min(map_h - 1) {
        let parity = ty.rem_euclid(2);
        let tx = ((u - parity as f32 - 1.0) * 0.5)
            .round()
            .rem_euclid(map_w as f32) as i32;
        let raw_dx = u - (2 * tx + parity + 1) as f32;
        let du = (raw_dx + half * 0.5).rem_euclid(half) - half * 0.5;
        let dv = v - (ty as f32 + 0.5);
        let dist = du.abs() + dv.abs();
        if dist < best_dist {
            best_dist = dist;
            best = (tx, ty);
        }
    }
    best
}

fn paint(sim: &ClientSimulation, cache: &mut MinimapCache) -> std::ops::Range<usize> {
    let wrap = sim.map_wrap();
    let map_w = wrap.width();
    let map_h = wrap.height();
    let half_w = 2 * map_w;
    let owner_colors = &mut cache.owner_colors;
    owner_colors.clear();
    let tile_colors = &mut cache.tile_colors;
    tile_colors.clear();
    tile_colors.reserve(wrap.tile_count());
    for y in 0..map_h {
        for x in 0..map_w {
            let tile = sim.minimap_tile_view(x, y);
            let color = if !tile.seen {
                Color::from_rgba(7, 13, 17, 255)
            } else if tile.visible {
                tile_color(owner_colors, sim, &tile)
            } else {
                fog_tint(tile_color(owner_colors, sim, &tile))
            };
            tile_colors.push(color.into());
        }
    }
    // Render at ~2:1 aspect matching world proportions (TILE_W:TILE_H = 2:1) so
    // isometric diamond edges stay smooth instead of stretching into flat stripes.
    let img_h = 128.max(map_h);
    let img_w = 2 * half_w * img_h / map_h;
    if cache.dimensions != Some((map_w, map_h)) {
        cache.dimensions = Some((map_w, map_h));
        cache.lookup.clear();
        cache.lookup.reserve((img_w * img_h) as usize);
        for py in 0..img_h {
            let v = (py as f32 + 0.5) * map_h as f32 / img_h as f32;
            for px in 0..img_w {
                let u = (px as f32 + 0.5) * half_w as f32 / img_w as f32;
                let (tx, ty) = minimap_tile_at(u, v, map_w, map_h);
                cache.lookup.push((ty * map_w + tx) as usize);
            }
        }
        cache.pixels = Some(Image::gen_image_color(img_w as u16, img_h as u16, BLACK));
        cache.texture = None;
    }
    let pixels = cache.pixels.as_mut().unwrap().get_image_data_mut();
    let mut changed = 0..0;
    for (i, (&tile, pixel)) in cache.lookup.iter().zip(pixels).enumerate() {
        let color = tile_colors[tile];
        if *pixel != color {
            *pixel = color;
            let row = i / img_w as usize;
            if changed.is_empty() {
                changed.start = row;
            }
            changed.end = row + 1;
        }
    }
    changed
}

// Macroquad requires Image-backed bytes for partial uploads. Reserve space on
// the first partial upload so even a taller band can reuse the same allocation.
fn copy_rows(image: &Image, rows: std::ops::Range<usize>, band: &mut Image) {
    let stride = usize::from(image.width) * 4;
    band.width = image.width;
    band.height = rows.len() as u16;
    band.bytes.clear();
    band.bytes.reserve_exact(image.bytes.len());
    band.bytes
        .extend_from_slice(&image.bytes[rows.start * stride..rows.end * stride]);
}

#[cfg(test)]
fn minimap_image(sim: &ClientSimulation) -> Image {
    let mut cache = MinimapCache::default();
    paint(sim, &mut cache);
    cache.pixels.unwrap()
}

impl Game {
    fn refresh_minimap(&self) {
        let mut cache = self.presentation.minimap_cache.borrow_mut();
        let revision = self.sim.minimap_revision();
        if cache.revision == Some(revision) {
            return;
        }
        let started = crate::client::world::profile_start();
        let cache = &mut *cache;
        let changed = paint(&self.sim, cache);
        let image = cache.pixels.as_ref().unwrap();
        let rows;
        if let Some(texture) = cache.texture.as_ref() {
            rows = changed.len();
            if rows == image.height as usize {
                texture.update(image);
            } else if rows > 0 {
                let band = cache.upload_band.get_or_insert_with(Image::empty);
                copy_rows(image, changed.clone(), band);
                texture.update_part(
                    band,
                    0,
                    changed.start as i32,
                    i32::from(band.width),
                    i32::from(band.height),
                );
            }
        } else {
            rows = image.height as usize;
            let uploaded = Texture2D::from_image(image);
            uploaded.set_filter(FilterMode::Nearest);
            cache.texture = Some(uploaded);
        }
        cache.cities.clear();
        cache.cities.extend(self.sim.minimap_city_markers());
        cache.revision = Some(revision);
        if let Some(started) = started {
            eprintln!(
                "minimap_cpu_us={} uploaded_rows={rows} uploaded_bytes={} tiles={}",
                started.elapsed().as_micros(),
                rows * usize::from(image.width) * 4,
                cache.tile_colors.len(),
            );
        }
    }

    /// Draws the cached minimap terrain/fog/borders picture into `rect`.
    pub(in crate::client) fn draw_minimap_texture(&self, rect: Rect) {
        self.refresh_minimap();
        let cache = self.presentation.minimap_cache.borrow();
        draw_texture_ex(
            cache.texture.as_ref().expect("refreshed above"),
            rect.x,
            rect.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(rect.w, rect.h)),
                ..Default::default()
            },
        );
    }

    /// Draws a 3x3 marker dot on `tile` inside `rect`, clipping and wrapping horizontally.
    pub(in crate::client) fn draw_minimap_dot(&self, rect: Rect, tile: (i32, i32), color: Color) {
        let origin = self.minimap_tile_origin(rect, tile.0, tile.1);
        let marker = Rect::new(origin.x.floor(), origin.y.floor(), 3.0, 3.0);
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

    pub(super) fn draw_minimap(&self) {
        let rect = self.minimap_rect();
        let scale = self.minimap_scale(rect);
        self.draw_minimap_texture(rect);
        let city_overrides = self.presentation.playback.city_overrides();
        let override_tiles = city_overrides.values().map(|city| (city.x, city.y));
        let cache = self.presentation.minimap_cache.borrow();
        let cities = cache
            .cities
            .iter()
            .filter(|city| !city_overrides.contains_key(&city.id))
            .map(|city| (city.x, city.y))
            .chain(override_tiles);
        for tile in cities {
            self.draw_minimap_dot(rect, tile, WHITE);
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

    fn tile_center_pixel(image: &Image, map_w: i32, map_h: i32, x: i32, y: i32) -> (u32, u32) {
        let u = (2 * x + y.rem_euclid(2) + 1) as f32;
        let v = y as f32 + 0.5;
        let px = ((u * f32::from(image.width) / (2 * map_w) as f32).floor() as i32)
            .rem_euclid(i32::from(image.width)) as u32;
        let py = ((v * f32::from(image.height) / map_h as f32).floor() as i32)
            .clamp(0, i32::from(image.height) - 1) as u32;
        (px, py)
    }

    #[test]
    fn minimap_upload_tracks_dirty_rows() {
        let sim = ClientSimulation::new(crate::test_support::seeded_map());
        let mut cache = MinimapCache::default();
        paint(&sim, &mut cache);
        assert!(paint(&sim, &mut cache).is_empty());
        let image = cache.pixels.as_mut().unwrap();
        image.set_pixel(0, 3, crate::client::BLANK);
        image.set_pixel(5, 6, crate::client::BLANK);
        assert_eq!(paint(&sim, &mut cache), 3..7);
        assert_eq!(cache.pixels.unwrap().bytes, minimap_image(&sim).bytes);
    }

    #[test]
    fn minimap_band_reuses_storage_and_copies_only_changed_rows() {
        let mut image = Image::gen_image_color(7, 6, BLACK);
        image.set_pixel(4, 2, WHITE);
        image.set_pixel(2, 5, WHITE);
        let stride = usize::from(image.width) * 4;
        let mut band = Image::empty();
        copy_rows(&image, 2..3, &mut band);
        assert_eq!((band.width, band.height), (7, 1));
        assert_eq!(band.bytes, &image.bytes[2 * stride..3 * stride]);
        let ptr = band.bytes.as_ptr();
        copy_rows(&image, 1..6, &mut band);
        assert_eq!(band.bytes.as_ptr(), ptr);
        assert_eq!((band.width, band.height), (7, 5));
        assert_eq!(band.bytes, &image.bytes[stride..]);
        copy_rows(&image, 0..1, &mut band);
        assert_eq!(band.bytes, &image.bytes[..stride]);
    }

    #[test]
    fn minimap_reuses_color_buffers_and_refreshes_owner_colors() {
        let mut sim = ClientSimulation::new(crate::test_support::seeded_map());
        sim.review_fixture().leader_army();
        let mut cache = MinimapCache::default();
        paint(&sim, &mut cache);
        assert!(!cache.owner_colors.is_empty());
        let tiles = cache.tile_colors.as_ptr();
        let owners = cache.owner_colors.as_ptr();
        cache.owner_colors.fill(Some(crate::client::BLANK));
        assert!(paint(&sim, &mut cache).is_empty());
        assert_eq!(cache.tile_colors.as_ptr(), tiles);
        assert_eq!(cache.owner_colors.as_ptr(), owners);
        assert_eq!(cache.tile_colors.len(), sim.map_wrap().tile_count());
    }

    #[test]
    fn minimap_tints_owned_tiles() {
        let mut sim = ClientSimulation::from_simulation(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        sim.review_fixture().leader_army();
        let image = minimap_image(&sim);
        let wrap = sim.map_wrap();
        // (10, 24) holds one of the fixture's cities, so it is owned and visible.
        let terrain = minimap_color(sim.minimap_tile_view(10, 24).terrain);
        let plain: [u8; 4] = terrain.into();
        let (px, py) = tile_center_pixel(&image, wrap.width(), wrap.height(), 10, 24);
        let owned: [u8; 4] = image.get_pixel(px, py).into();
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
        let (map_w, map_h) = (wrap.width(), wrap.height());
        assert_eq!(i32::from(image.height), 128.max(map_h));
        assert_eq!(
            i32::from(image.width),
            2 * (2 * map_w) * i32::from(image.height) / map_h
        );
        for y in 0..map_h {
            for x in 0..map_w {
                let tile = sim.minimap_tile_view(x, y);
                let expected = if tile.visible {
                    minimap_color(tile.terrain)
                } else {
                    fog_tint(minimap_color(tile.terrain))
                };
                let (px, py) = tile_center_pixel(&image, map_w, map_h, x, y);
                assert_eq!(
                    image.get_pixel(px, py),
                    Color::from_rgba(
                        (expected.r * 255.0) as u8,
                        (expected.g * 255.0) as u8,
                        (expected.b * 255.0) as u8,
                        255
                    )
                );
            }
        }
        // Horizontal wrap seam: odd row's last tile wraps smoothly onto x = 0.
        assert_eq!(
            minimap_tile_at(0.0, 1.5, map_w, map_h),
            minimap_tile_at((2 * map_w) as f32, 1.5, map_w, map_h)
        );
    }
}
