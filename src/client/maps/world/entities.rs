//! Rendering of cities, units, and other world entities.

use super::super::tileset::{CityIcon, CityMarker, city_picture};
use super::super::{
    Assets, BLACK, Color, DrawTextureParams, Game, HUMAN, RenderedCityView, TextDimensions, WHITE,
    draw_ellipse, draw_ellipse_lines, draw_line, draw_rectangle, draw_rectangle_lines, draw_text,
    draw_texture_ex, get_time, measure_cached, player_color,
};
use super::{Rect, RenderedUnitView, Vec2, WORLD_ART_SCALE, vec2};
use crate::client::preferences_screen::Toggle;
use crate::sim::CityGrowth;

/// Civ III FLIC direction row 2 faces southeast, toward the lower right.
const FORTIFY_FACING: u8 = 2;

fn centered_sprite_position(center: Vec2, width: f32, height: f32) -> Vec2 {
    center - vec2(width, height) * 0.5
}

fn centered_text_baseline(row_top: f32, row_height: f32, metrics: TextDimensions) -> f32 {
    row_top + (row_height - metrics.height) * 0.5 + metrics.offset_y
}

fn city_size_text_color(background: Color) -> Color {
    let brightness = background.r * 0.299 + background.g * 0.587 + background.b * 0.114;
    if brightness >= 0.52 { BLACK } else { WHITE }
}

/// The population's drop shadow: dark under white figures, pale under black.
fn city_size_shadow_color(text: Color) -> Color {
    if text == WHITE {
        Color::new(0.0, 0.0, 0.0, 0.75)
    } else {
        Color::new(1.0, 1.0, 1.0, 0.5)
    }
}

/// Capitals with a Palace render one size tier larger, clamped to metropolis (`0x4c71b0`).
fn city_sprite_size(size: i32, palace: bool) -> i32 {
    if !palace {
        return size;
    }
    match size {
        ..=6 => 7,
        _ => 13,
    }
}

fn city_banner_name_color(growth: Option<CityGrowth>) -> Color {
    match growth {
        Some(CityGrowth::Famine(_)) => Color::from_rgba(248, 0, 0, 255),
        Some(CityGrowth::Stagnant | CityGrowth::Blocked) => Color::from_rgba(255, 224, 0, 255),
        _ => Color::from_rgba(244, 235, 201, 255),
    }
}

fn city_banner_highlight_color(disorder: bool, resisting: bool) -> Option<Color> {
    if disorder {
        Some(Color::from_rgba(220, 64, 48, 180))
    } else if resisting {
        Some(Color::from_rgba(224, 152, 48, 180))
    } else {
        None
    }
}

impl Game {
    pub(in crate::client) fn draw_observed_city(
        &self,
        assets: &Assets,
        city: &RenderedCityView,
        center: Vec2,
        zoom: f32,
    ) {
        let world_zoom = zoom;
        let zoom = zoom * WORLD_ART_SCALE;
        let picture = city_picture(
            city_sprite_size(city.size, city.palace),
            city.art_era,
            city.walled,
        );
        let texture = assets.art_tileset.city_texture_at(
            city.art_style,
            city.civilization_id.as_deref(),
            picture.walls,
        );
        // Draw the source frame at native size, scaled only by world zoom.
        let (city_w, city_h) = (167.0 * zoom, 95.0 * zoom);
        let position = centered_sprite_position(center, city_w, city_h);
        draw_texture_ex(
            texture,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(city_w, city_h)),
                source: Some(picture.source),
                ..Default::default()
            },
        );
        let markers = [
            (city.harbor, CityMarker::Harbor),
            (city.barracks, CityMarker::Barracks),
            (city.airport && city.owner == HUMAN, CityMarker::Airport),
        ];
        for (_, marker) in markers.into_iter().filter(|(shown, _)| *shown) {
            assets.art_tileset.draw_city_marker(marker, center, zoom);
        }
        if city.celebrating {
            assets
                .art_tileset
                .draw_fireworks(get_time(), center, world_zoom);
        }
        if city.disorder {
            assets
                .art_tileset
                .draw_disorder_smoke(get_time(), center, world_zoom);
        }
    }

    pub(in crate::client) fn draw_city_label_at_zoom(
        &self,
        assets: &Assets,
        city: &RenderedCityView,
        center: Vec2,
        zoom: f32,
    ) {
        let production_text = city
            .production
            .map(super::super::view_text::production_label);
        let top_text = city.growth.map_or_else(
            || city.name.clone(),
            |growth| {
                format!(
                    "{} : {}",
                    city.name,
                    super::super::view_text::growth_label(growth)
                )
            },
        );
        let center_font = (11.0 * zoom).max(9.0);
        let top_metrics = measure_cached(&top_text, center_font as u16);
        let bottom_metrics = production_text
            .as_ref()
            .map(|production| measure_cached(production, center_font as u16));
        // The reference selection ring is tile-sized; its bottom must clear
        // the label too, regardless of which unit is currently focused.
        let top = super::city_bar::label_top(center.y, zoom);
        let horizontal_padding = (6.0 * zoom).max(4.0);
        // Keep the two information rows close together, like the compact
        // Civ III banner, while leaving a small inset above and below them.
        let vertical_padding = (2.0 * zoom).max(1.5);
        let center_width = (top_metrics
            .width
            .max(bottom_metrics.as_ref().map_or(0.0, |metrics| metrics.width))
            + horizontal_padding * 2.0)
            .max((94.0 * zoom).max(82.0));
        let row_height = (center_font + vertical_padding * 0.5).max(12.0);
        let row_count = if production_text.is_some() { 2.0 } else { 1.0 };
        let icon_size = (18.0 * zoom).max(14.0).round();
        // A one-line banner still has room around the icons and the name.
        let height =
            (row_height * row_count + vertical_padding).max(icon_size + (6.0 * zoom).max(4.0));
        let top_row_height = if production_text.is_some() {
            row_height
        } else {
            height
        };
        let size_text = city.size.to_string();
        let size_font = (19.0 * zoom).max(14.0);
        let size_metrics = measure_cached(&size_text, size_font as u16);
        let badge = city.capital || city.espionage;
        let side_padding = (4.0 * zoom).max(2.5);
        let side_width = size_metrics.width.max(icon_size) + side_padding * 2.0;
        let width = center_width + side_width * if badge { 2.0 } else { 1.0 };
        let left = center.x - width * 0.5;
        let palette_index = self.sim.player_team_palette_view(city.owner);
        let owner_color = player_color(palette_index, city.owner);

        // Civ III's city banner is a three-part bar: population, two centered
        // information rows, and the capital and espionage icons.
        draw_rectangle(
            left,
            top,
            side_width,
            height,
            Color {
                a: 205.0 / 255.0,
                ..owner_color
            },
        );
        draw_rectangle(
            left + side_width,
            top,
            center_width,
            height,
            Color::from_rgba(19, 20, 18, 185),
        );
        if badge {
            draw_rectangle(
                left + side_width + center_width,
                top,
                side_width,
                height,
                Color {
                    a: 205.0 / 255.0,
                    ..owner_color
                },
            );
        }
        draw_rectangle_lines(
            left,
            top,
            width,
            height,
            1.0,
            Color::from_rgba(15, 15, 13, 235),
        );
        if let Some(highlight) = city_banner_highlight_color(city.disorder, city.resisting) {
            draw_rectangle_lines(
                left + 1.0,
                top + 1.0,
                (width - 2.0).max(1.0),
                (height - 2.0).max(1.0),
                1.0,
                highlight,
            );
        }
        draw_line(
            left + side_width,
            top,
            left + side_width,
            top + height,
            1.0,
            Color::from_rgba(15, 15, 13, 235),
        );
        if badge {
            draw_line(
                left + side_width + center_width,
                top,
                left + side_width + center_width,
                top + height,
                1.0,
                Color::from_rgba(15, 15, 13, 235),
            );
        }
        if production_text.is_some() {
            draw_line(
                left + side_width,
                top + row_height,
                left + side_width + center_width,
                top + row_height,
                1.0,
                Color::from_rgba(92, 92, 83, 210),
            );
        }

        let size_x = left + (side_width - size_metrics.width) * 0.5;
        let size_baseline = centered_text_baseline(top, height, size_metrics);
        let size_color = city_size_text_color(owner_color);
        if self.shell.preferences.is_on(Toggle::PopDropshadow) {
            // One pixel down and right, in the size's opposite shade.
            let shadow = city_size_shadow_color(size_color);
            draw_text(
                &size_text,
                size_x + 1.0,
                size_baseline + 1.0,
                size_font,
                shadow,
            );
        }
        draw_text(&size_text, size_x, size_baseline, size_font, size_color);

        let text_left = left + side_width;
        draw_text(
            &top_text,
            text_left + (center_width - top_metrics.width) * 0.5,
            centered_text_baseline(top, top_row_height, top_metrics),
            center_font,
            city_banner_name_color(city.growth),
        );
        if let (Some(production), Some(metrics)) =
            (production_text.as_ref(), bottom_metrics.as_ref())
        {
            draw_text(
                production,
                text_left + (center_width - metrics.width) * 0.5,
                centered_text_baseline(top + row_height, row_height, *metrics),
                center_font,
                Color::from_rgba(222, 220, 202, 255),
            );
        }

        if badge {
            let box_left = left + side_width + center_width;
            let position = vec2(
                box_left + (side_width - icon_size) * 0.5,
                top + (height - icon_size) * 0.5,
            );
            let icons = [
                (city.espionage, CityIcon::EspionageShield),
                (city.capital, CityIcon::CapitalStar),
                (city.capital, CityIcon::CapitalDot),
            ];
            for (_, icon) in icons.into_iter().filter(|(shown, _)| *shown) {
                assets.art_tileset.draw_city_icon(icon, position, icon_size);
            }
            if city.espionage {
                self.screens
                    .espionage
                    .add_badge(Rect::new(box_left, top, side_width, height), city.owner);
            }
        }
    }

    /// Civ III's team-colour ring under a unit stack.
    pub(in crate::client) fn draw_team_disc(
        &self,
        assets: &Assets,
        owner: usize,
        center: Vec2,
        zoom: f32,
    ) {
        let palette_index = self.sim.player_team_palette_view(owner);
        let color = player_color(palette_index, owner);
        assets.art_tileset.draw_team_disc(center, zoom, color);
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "A viewport supplies its own zoom for shared entity rendering."
    )]
    pub(in crate::client) fn draw_unit_at_zoom(
        &self,
        assets: &Assets,
        unit: &RenderedUnitView,
        center: Vec2,
        stack_count: usize,
        action: super::super::tileset::UnitArtAction,
        animation_progress: f32,
        playback_duration_seconds: Option<f32>,
        zoom: f32,
    ) {
        let unit_zoom = zoom * WORLD_ART_SCALE;
        let unit_w = 58.0 * unit_zoom;
        let unit_h = 44.0 * unit_zoom;
        let is_selected = self.play.selection.active_unit() == Some(unit.id);
        let is_group_selected = self.play.selection.units().contains(&unit.id);
        if is_selected {
            assets.art_tileset.draw_unit_cursor(center, zoom);
        } else if is_group_selected {
            draw_ellipse_lines(
                center.x,
                center.y - 9.0 * zoom,
                unit_w * 0.47,
                unit_h * 0.57,
                0.0,
                (2.0 * zoom).max(1.5),
                Color::from_rgba(255, 220, 112, 230),
            );
        }
        let facing = if matches!(
            action,
            super::super::tileset::UnitArtAction::Fortify
                | super::super::tileset::UnitArtAction::FortifyHold
        ) {
            FORTIFY_FACING
        } else {
            unit.facing
        };
        let palette_index = self.sim.player_team_palette_view(unit.owner);
        let native_unit_drawn = assets.art_tileset.draw_unit(
            unit.kind,
            unit.owner,
            palette_index,
            facing,
            unit.dress,
            action,
            animation_progress,
            playback_duration_seconds,
            center,
            unit_zoom,
            unit.moves_left > 0,
        );
        if !native_unit_drawn {
            let color = player_color(palette_index, unit.owner);
            draw_ellipse(
                center.x,
                center.y - 9.0 * zoom,
                unit_w * 0.35,
                unit_h * 0.42,
                0.0,
                color,
            );
            draw_ellipse_lines(
                center.x,
                center.y - 9.0 * zoom,
                unit_w * 0.35,
                unit_h * 0.42,
                0.0,
                (1.5 * zoom).max(1.0),
                BLACK,
            );
            draw_line(
                center.x,
                center.y - unit_h * 0.55,
                center.x,
                center.y + unit_h * 0.25,
                (2.0 * zoom).max(1.0),
                WHITE,
            );
        }
        self.draw_unit_health_at_zoom(assets, unit, center, zoom);
        self.draw_unit_stack_marks(stack_count, center, zoom);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tileset::city_picture;
    use super::{
        centered_sprite_position, centered_text_baseline, city_banner_highlight_color,
        city_banner_name_color, city_size_text_color, city_sprite_size,
    };
    use crate::sim::CityGrowth;
    use macroquad::prelude::{BLACK, Color, TextDimensions, WHITE, vec2};

    #[test]
    fn city_size_text_uses_black_on_light_and_white_on_dark_backgrounds() {
        assert_eq!(
            city_size_text_color(Color::from_rgba(240, 220, 180, 255)),
            BLACK
        );
        assert_eq!(
            city_size_text_color(Color::from_rgba(40, 70, 150, 255)),
            WHITE
        );
    }

    #[test]
    fn city_sprite_bounds_are_centered_on_the_tile() {
        let tile_center = vec2(320.0, 240.0);
        for size in [vec2(90.0, 54.0), vec2(69.0, 52.0)] {
            let top_left = centered_sprite_position(tile_center, size.x, size.y);
            assert_eq!(top_left + size * 0.5, tile_center);
        }
    }

    #[test]
    fn city_label_text_is_vertically_centered_in_its_row() {
        let metrics = TextDimensions {
            width: 40.0,
            height: 8.0,
            offset_y: 7.0,
        };
        let baseline = centered_text_baseline(20.0, 14.0, metrics);
        let raster_top = baseline - metrics.offset_y;
        assert_eq!(raster_top - 20.0, 3.0);
        assert_eq!(20.0 + 14.0 - (raster_top + metrics.height), 3.0);
    }

    #[test]
    fn city_banner_name_color_reflects_growth_status() {
        assert_eq!(
            city_banner_name_color(Some(CityGrowth::Famine(2))),
            Color::from_rgba(248, 0, 0, 255)
        );
        assert_eq!(
            city_banner_name_color(Some(CityGrowth::Stagnant)),
            Color::from_rgba(255, 224, 0, 255)
        );
        assert_eq!(
            city_banner_name_color(Some(CityGrowth::Blocked)),
            Color::from_rgba(255, 224, 0, 255)
        );
        assert_eq!(
            city_banner_name_color(Some(CityGrowth::Turns(4))),
            Color::from_rgba(244, 235, 201, 255)
        );
        assert_eq!(
            city_banner_name_color(None),
            Color::from_rgba(244, 235, 201, 255)
        );
    }

    #[test]
    fn city_banner_highlights_disorder_or_resistance() {
        assert!(city_banner_highlight_color(false, false).is_none());
        assert!(city_banner_highlight_color(true, false).is_some());
        assert!(city_banner_highlight_color(false, true).is_some());
    }

    #[test]
    fn palace_capitals_bump_city_sprite_size_tier_clamped_to_metropolis() {
        assert_eq!(
            city_picture(city_sprite_size(3, false), 0, true).source.x,
            0.0
        );
        assert_eq!(
            city_picture(city_sprite_size(3, true), 0, true).source.x,
            167.0
        );
        assert_eq!(
            city_picture(city_sprite_size(9, true), 0, false).source.x,
            334.0
        );
        assert_eq!(
            city_picture(city_sprite_size(15, true), 0, false).source.x,
            334.0
        );
    }
}
