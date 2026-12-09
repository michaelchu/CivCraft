//! The base-game fog-of-war atlas.
use super::pcx::decode_pcx;
use crate::client::Image;
use crate::client::asset_error::{AssetError, AssetResult};
use crate::client::media::MediaResolver;
use std::fs;

// 1.0 preserves the source alpha; higher values tighten the black fog fade.
const FOG_ALPHA_GAMMA: f32 = 1.8;
// Lower gamma gives remembered terrain a stronger shade than current sight.
const REMEMBERED_FOG_ALPHA_GAMMA: f32 = 1.2;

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
    for (index, pixel) in image.bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let col = (index % 1152) / 128;
        let row = (index / 1152) / 64;
        // Each atlas axis encodes two base-three knowledge states: unknown=0,
        // remembered=1, visible=2. Strengthen cells with remembered corners;
        // keep the unknown/visible boundary's existing fade curve.
        let remembered = [col % 3, col / 3, row % 3, row / 3].contains(&1);
        let gamma = if remembered {
            REMEMBERED_FOG_ALPHA_GAMMA
        } else {
            FOG_ALPHA_GAMMA
        };
        let opacity = (255.0 - f32::from(pixel[0])) / 255.0;
        let curved_opacity = opacity.powf(gamma);
        pixel[3] = (f32::from(pixel[3]) * curved_opacity).round() as u8;
        pixel[0..3].fill(0);
    }
    Ok(image)
}
