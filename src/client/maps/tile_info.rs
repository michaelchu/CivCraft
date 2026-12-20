//! Civ III's Terrain Info card: the tile's picture over its name and output.

use super::{
    Assets, Game, Rect, Vec2, WHITE, draw_text, draw_texture_ex, fit_text, get_internal_gl,
    screen_dpi_scale, screen_height, screen_width, ui, vec2, world,
};
use macroquad::prelude::{Color, DrawTextureParams};

/// Where things sit on `TileInfo.pcx`.
const CARD: Vec2 = Vec2::new(196.0, 173.0);
const PICTURE: Rect = Rect {
    x: 35.0,
    y: 23.0,
    w: 128.0,
    h: 64.0,
};
const LINES: [f32; 3] = [121.0, 135.0, 149.0];

/// The names down the left, three at most: what is left over shares a line.
fn name_lines(names: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = names.iter().take(2).cloned().collect();
    if names.len() > 2 {
        lines.push(names[2..].join(", "));
    }
    lines
}

impl Game {
    pub(in crate::client) fn draw_tile_info(&self, assets: &Assets, at: Vec2, (x, y): (i32, i32)) {
        let Some(info) = self.sim.tile_info_view(x, y) else {
            return;
        };
        let origin = vec2(
            at.x.clamp(4.0, (screen_width() - CARD.x - 4.0).max(4.0)),
            at.y.clamp(4.0, (screen_height() - CARD.y - 4.0).max(4.0)),
        )
        .floor();

        // The frame's diamond is see-through, so the tile goes underneath.
        let window = Rect::new(
            origin.x + PICTURE.x,
            origin.y + PICTURE.y,
            PICTURE.w,
            PICTURE.h,
        );
        let scale = screen_dpi_scale();
        unsafe {
            get_internal_gl().quad_gl.scissor(Some((
                (window.x * scale) as i32,
                (window.y * scale) as i32,
                (window.w * scale) as i32,
                (window.h * scale) as i32,
            )));
        }
        world::WorldPainter::new(self, assets).draw_tile_picture(
            x,
            y,
            window.center(),
            window.size(),
        );
        unsafe {
            get_internal_gl().quad_gl.scissor(None);
        }
        let art = &assets.city_screen;
        ui::sprite(&art.tile_info, Rect::new(0.0, 0.0, CARD.x, CARD.y), origin);
        draw_texture_ex(
            &art.close,
            origin.x + 171.0,
            origin.y + 8.0,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(1.0, 46.0, 36.0, 44.0)),
                dest_size: Some(vec2(18.0, 22.0)),
                ..Default::default()
            },
        );

        let ink = Color::from_rgba(25, 20, 12, 255);
        let text = |text: &str, x: f32, y: f32| {
            draw_text(text, origin.x + x, origin.y + y, 13.0, ink);
        };
        let ownership = match (&info.city_name, &info.owner_name) {
            (Some(city), Some(owner)) => Some(format!("{city} ({owner})")),
            (Some(city), None) => Some(city.clone()),
            (None, Some(owner)) => Some(owner.clone()),
            (None, None) => None,
        };
        if let Some(ownership) = ownership {
            text(&fit_text(&ownership, 13.0, 156.0), 22.0, 105.0);
        }
        let output = [
            format!("Food: {}", info.food),
            format!("Shields: {}", info.shields),
            format!("Gold: {}", info.gold),
        ];
        for (line, y) in output.iter().zip(LINES) {
            text(line, 118.0, y);
        }
        // Names stand level with the lower lines of the output.
        let names = name_lines(&super::view_text::tile_names(&info));
        for (name, y) in names
            .iter()
            .zip(&LINES[LINES.len().saturating_sub(names.len().max(2))..])
        {
            text(&fit_text(name, 13.0, 92.0), 22.0, *y);
        }
        text(&format!("Defense: +{}%", info.defense_bonus), 22.0, 163.0);
        text(&format!("Move: {}", info.movement_cost), 118.0, 163.0);
    }
}

#[cfg(test)]
mod tests {
    use super::name_lines;

    #[test]
    fn extra_names_share_the_last_line() {
        let names: Vec<String> = ["Forest", "Ivory", "River", "Road"]
            .map(str::to_owned)
            .into();
        assert_eq!(name_lines(&names[..2]), ["Forest", "Ivory"]);
        assert_eq!(name_lines(&names), ["Forest", "Ivory", "River, Road"]);
    }
}
