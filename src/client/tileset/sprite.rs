//! Texture upload and drawing helpers shared by every art group.
use crate::client::{
    DrawTextureParams, FilterMode, Image, Rect, Texture2D, Vec2, WHITE, draw_texture_ex,
};

/// An uploaded texture sampled without smoothing, as all pixel art is.
pub(super) fn nearest_texture(image: &Image) -> Texture2D {
    let texture = Texture2D::from_image(image);
    texture.set_filter(FilterMode::Nearest);
    texture
}

pub(super) fn prepare_keyed_overlay(image: &mut Image) {
    for pixel in image.get_image_data_mut() {
        let magenta = pixel[0] > 200 && pixel[1] < 40 && pixel[2] > 200;
        let green = pixel[0] < 40 && pixel[1] > 200 && pixel[2] < 40;
        if magenta || green {
            pixel[3] = 0;
        }
    }
}

pub(super) fn draw_sprite(texture: &Texture2D, center: Vec2, size: Vec2, source: Rect) {
    draw_texture_ex(
        texture,
        center.x - size.x * 0.5,
        center.y - size.y * 0.5,
        WHITE,
        DrawTextureParams {
            dest_size: Some(size),
            source: Some(source),
            ..Default::default()
        },
    );
}

/// Civ III stores the shadow mask in green. The red channel carries inverse
/// opacity, so it is drawn as a neutral black shadow.
pub(super) fn shadow_pixel(shadow: [u8; 4]) -> [u8; 4] {
    let opacity = 255u8.saturating_sub(shadow[0]);
    [
        0,
        0,
        0,
        ((u16::from(opacity) * u16::from(shadow[3])) / 255) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::prepare_keyed_overlay;
    use crate::client::{BLANK, Image};

    /// Mirrors Civ III behavior.
    #[test]
    fn native_optional_overlay_key_colors_are_transparent() {
        let mut image = Image::gen_image_color(2, 1, BLANK);
        image.get_image_data_mut()[0] = [255, 0, 255, 255];
        image.get_image_data_mut()[1] = [0, 255, 0, 255];
        prepare_keyed_overlay(&mut image);
        assert_eq!(image.get_image_data(), &[[255, 0, 255, 0], [0, 255, 0, 0]]);
    }
}
