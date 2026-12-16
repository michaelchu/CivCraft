//! Fit the painted miniatures into the 50px cells used by markers::resource_cell.
use super::{FilterType, RgbaImage, imageops};

// Longest side at map scale, in atlas order. Keep the whale substantial
// and leave room around the smaller deposits for the terrain beneath.
const EXTENTS: [u32; 26] = [
    23, 21, 20, 20, 23, 22, // horses through rubber
    19, 16, 19, 22, 20, 26, // aluminum through incense
    22, 24, 21, 20, 31, 23, // spices through game
    23, 23, 21, 21, 22, 30, // fish through oasis
    22, 21, // sugar and tobacco
];

pub fn sheets() -> (RgbaImage, RgbaImage) {
    let source = image::open("examples/island/resources.png")
        .unwrap()
        .into_rgba8();
    assert_eq!(source.dimensions(), (1374, 1145));
    let mut icons = RgbaImage::new(300, 300);
    let mut shadows = RgbaImage::new(300, 300);
    for (index, extent) in EXTENTS.into_iter().enumerate() {
        let col = index as u32 % 6;
        let row = index as u32 / 6;
        let mut cell = imageops::crop_imm(&source, col * 229, row * 229, 229, 229).to_image();
        // Premultiply before resampling to avoid dark fringes at this scale.
        for p in cell.pixels_mut() {
            let alpha = u16::from(p[3]);
            for channel in &mut p.0[..3] {
                *channel = (u16::from(*channel) * alpha / 255) as u8;
            }
        }
        let (mut left, mut top, mut right, mut bottom) = (229, 229, 0, 0);
        for (x, y, _) in cell.enumerate_pixels().filter(|(_, _, p)| p[3] > 128) {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
        let (w, h) = (right + 1 - left, bottom + 1 - top);
        let scale = |v| (v * extent + w.max(h) / 2) / w.max(h);
        let sprite = imageops::resize(
            &*imageops::crop_imm(&cell, left, top, w, h),
            scale(w),
            scale(h),
            FilterType::Lanczos3,
        );
        let cx = col * 50 + 25;
        let foot = row * 50 + 25 + sprite.height() / 2;
        for (x, y, p) in sprite.enumerate_pixels().filter(|(_, _, p)| p[3] >= 75) {
            let mut color = *p;
            for channel in &mut color.0[..3] {
                let original = f32::from(*channel) * 255. / f32::from(p[3]);
                *channel = (original * 1.18 - 8.) as u8;
            }
            color[3] = p[3].saturating_mul(2);
            // Let the map's water show through the painted spray.
            let aquatic = matches!(index, 16 | 18);
            if aquatic && y * 2 > sprite.height() && color[2] > color[0] && color[1] > 100 {
                color[3] /= 3;
            }
            let px = cx + x - sprite.width() / 2;
            let height = sprite.height() - y;
            icons.put_pixel(px, foot - height, color);
            // Flatten the silhouette away from the light. The loader uses
            // black with alpha and only draws it outside the icon.
            let depth = if aquatic { 4 } else { 1 };
            let shadow = shadows.get_pixel_mut(px + 1 + height / 6, foot + depth - height / 6);
            shadow[3] = shadow[3].max((112 - height * 2) as u8);
        }
    }
    (icons, imageops::blur(&shadows, 0.85))
}
