//! Civ III art for the research screen.

use super::asset_error::AssetError;
use super::asset_error::AssetResult;
use super::media::MediaResolver;
use crate::rules::Tech;
use macroquad::prelude::*;
use std::collections::HashMap;

pub(crate) struct ResearchArt {
    /// One background per era, with the prerequisite arrows painted on.
    pub(super) screens: [Texture2D; 4],
    /// `techboxes.pcx`: card frames by era, size and research state.
    pub(super) boxes: Texture2D,
    pub(super) icons: HashMap<usize, Texture2D>,
}

impl ResearchArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let screen = |names: &[&str]| -> AssetResult<Texture2D> {
            let names: Vec<_> = names
                .iter()
                .map(|name| format!("Art/Advisors/{name}.pcx"))
                .collect();
            match media.lookup_variants(&names)? {
                Some(found) => texture(&found.path),
                None => Err(media.missing(&names[0])),
            }
        };
        let mut loaded = HashMap::new();
        let index = media.lookup("Text/PediaIcons.txt")?;
        if let Some(index) = index {
            let bytes = std::fs::read(&index.path)
                .map_err(|error| AssetError::io("read asset", &index.path, error))?;
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<_> = text.lines().map(str::trim).collect();
            for tech in Tech::all().filter(|tech| tech.is_researchable_advance()) {
                let key = format!("#TECH_{}", tech.name().replace(' ', "_"));
                // A missing icon leaves the card with its name only.
                if let Some(at) = lines
                    .iter()
                    .position(|line| line.eq_ignore_ascii_case(&key))
                    && let Some(path) = lines.get(at + 1)
                    && let Some(found) = media.lookup(&path.replace('\\', "/"))?
                {
                    loaded.insert(tech.0, texture(&found.path)?);
                }
            }
        }
        Ok(Self {
            screens: [
                screen(&["science_ancient"])?,
                screen(&["science_middle"])?,
                screen(&["science_industrial_new", "science_industrial"])?,
                screen(&["science_modern"])?,
            ],
            boxes: texture(&media.resolve("Art/Advisors/techboxes.pcx")?)?,
            icons: loaded,
        })
    }
}

fn texture(path: &std::path::Path) -> AssetResult<Texture2D> {
    let bytes = std::fs::read(path).map_err(|error| AssetError::io("read asset", path, error))?;
    let image =
        super::tileset::decode_pcx(&bytes, &[]).map_err(|error| AssetError::decode(path, error))?;
    let texture = Texture2D::from_image(&image);
    texture.set_filter(FilterMode::Nearest);
    Ok(texture)
}
