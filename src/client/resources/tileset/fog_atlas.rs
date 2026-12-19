//! The base-game fog-of-war atlas.
use super::pcx::decode_pcx;
use crate::client::Image;
use crate::client::asset_error::{AssetError, AssetResult};
use crate::client::media::MediaResolver;
use std::fs;

pub(crate) fn load_source_fog_atlas(media: &MediaResolver) -> AssetResult<Image> {
    // Preserve the selected base-game fog atlas as an explicit policy.
    let path = media.base_policy().resolve("Art/Terrain/FogOfWar.pcx")?;
    let bytes = fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
    let mut image =
        decode_pcx(&bytes, &[254, 255]).map_err(|error| AssetError::decode(&path, error))?;
    if (image.width, image.height) != (1152, 576) {
        return Err(format!(
            "{}: expected a 1152x576 Civ III fog atlas, got {}x{}",
            path.display(),
            image.width,
            image.height
        )
        .into());
    }
    // FogOfWar.pcx stores opacity inversely in its grayscale palette; magenta
    // color-key pixels stay transparent even though they also have a palette value.
    for pixel in image.bytes.as_chunks_mut::<4>().0.iter_mut() {
        let opacity = (255.0 - f32::from(pixel[0])) / 255.0;
        pixel[3] = (f32::from(pixel[3]) * opacity).round() as u8;
        pixel[0..3].fill(0);
    }
    Ok(image)
}
