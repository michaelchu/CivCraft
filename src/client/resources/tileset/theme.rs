//! The theme manifest (`tileset.conf`) and its sheet lookup.
use super::cities::CITY_STYLES;
use super::ground::LAND_SHEETS;
use super::overlays::{IRRIGATION, OVERLAYS};
use super::pcx::{DEFAULT_PCX_TRANSPARENT_INDICES, TERRITORY_PCX_TRANSPARENT_INDICES, decode_pcx};
use super::unit_sources::load_campaign_unit_ini_paths_with_resolver;
use crate::client::asset_error::{AssetError, AssetResult};
use crate::client::media::MediaResolver;
use crate::client::{Image, ImageFormat};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Theme {
    pub(super) media: MediaResolver,
    pub(super) images: MediaResolver,
    pub(super) paths: HashMap<String, String>,
    pub(super) transparent_indices: HashMap<String, Vec<u8>>,
    pub(super) civilization_city_styles: HashMap<String, String>,
}

impl Theme {
    pub(super) fn read_with_media(path: &Path, media: &MediaResolver) -> AssetResult<Self> {
        Self::read_inner(path, media, true)
    }
    pub(super) fn read_images_only(path: &Path, media: &MediaResolver) -> AssetResult<Self> {
        Self::read_inner(path, media, false)
    }
    #[cfg(test)]
    pub(super) fn read(path: &Path) -> AssetResult<Self> {
        let root = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(Path::new("."))
        };
        let install = root
            .parent()
            .filter(|p| {
                p.file_name().is_some_and(|n| {
                    n.eq_ignore_ascii_case("Conquests") || n.eq_ignore_ascii_case("civ3PTW")
                })
            })
            .and_then(Path::parent);
        let media = install
            .map(MediaResolver::installation)
            .unwrap_or_else(|| MediaResolver::new(vec![root.to_owned()]));
        Self::read_inner(path, &media, false)
    }
    fn read_inner(path: &Path, media: &MediaResolver, load_units: bool) -> AssetResult<Self> {
        let (root, manifest) = if path.is_dir() {
            (path, path.join("tileset.conf"))
        } else {
            (path.parent().unwrap_or(Path::new(".")), path.to_owned())
        };
        let mut paths = HashMap::new();
        let mut transparent_indices = HashMap::new();
        let mut civilization_city_styles = HashMap::new();
        if !path.is_dir() || manifest.exists() {
            let contents = fs::read_to_string(&manifest)
                .map_err(|error| AssetError::io("read theme manifest", &manifest, error))?;
            for (index, line) in contents.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let entry = line
                    .split_once('=')
                    .map(|(key, value)| (key.trim(), value.trim()));
                let valid = |key: &str| {
                    LAND_SHEETS.iter().any(|entry| entry.0 == key)
                        || OVERLAYS.iter().any(|entry| entry.0 == key)
                        || IRRIGATION.iter().any(|entry| entry.0 == key)
                        || key.strip_prefix("unit-").is_some_and(|name| {
                            !name.is_empty()
                                && name.chars().all(|character| {
                                    character.is_ascii_lowercase()
                                        || character.is_ascii_digit()
                                        || character == '-'
                                })
                        })
                        || matches!(
                            key,
                            "water"
                                | "sea"
                                | "ocean"
                                | "polar"
                                | "river-delta"
                                | "river-mountain"
                                | "roads"
                                | "railroads"
                                | "terrain-buildings"
                                | "pollution"
                                | "craters"
                                // Retired improvements: still accepted so
                                // older themes load.
                                | "oil-well"
                                | "farmland"
                                | "oil-platform"
                                | "airstrip"
                                | "airbase"
                                | "resources"
                                | "movement-indicators"
                                | "resource-shadows"
                                | "city-asian"
                                | "city-american"
                                | "city-european"
                                | "city-middle_eastern"
                                | "city-roman"
                                | "city-wall-asian"
                                | "city-wall-american"
                                | "city-wall-european"
                                | "city-wall-middle_eastern"
                                | "city-wall-roman"
                                | "goody-huts"
                                | "city-ruins"
                                | "territory"
                        )
                };
                let Some((key, value)) = entry else {
                    return Err(format!(
                        "{}:{}: expected a unique sheet role and path",
                        manifest.display(),
                        index + 1
                    )
                    .into());
                };
                if let Some(role) = key.strip_prefix("transparent-") {
                    let parsed = value
                        .split(',')
                        .map(str::trim)
                        .map(str::parse::<u8>)
                        .collect::<Result<Vec<_>, _>>();
                    match parsed {
                        Ok(indices)
                            if valid(role)
                                && !indices.is_empty()
                                && !transparent_indices.contains_key(role) =>
                        {
                            transparent_indices.insert(role.to_owned(), indices);
                        }
                        _ => {
                            return Err(format!(
                                "{}:{}: expected unique transparent palette indices 0–255 for a sheet role",
                                manifest.display(),
                                index + 1
                            ).into());
                        }
                    }
                } else if let Some(civilization) = key.strip_prefix("civilization-style.") {
                    let valid_civilization = !civilization.is_empty()
                        && civilization.chars().all(|character| {
                            character.is_ascii_lowercase()
                                || character.is_ascii_digit()
                                || character == '-'
                        });
                    let valid_style = CITY_STYLES.iter().any(|(style, _)| *style == value);
                    if valid_civilization
                        && valid_style
                        && !civilization_city_styles.contains_key(civilization)
                    {
                        civilization_city_styles.insert(civilization.to_owned(), value.to_owned());
                    } else {
                        return Err(format!(
                            "{}:{}: expected a unique civilization-style.<slug> mapping to one of {}",
                            manifest.display(),
                            index + 1,
                            CITY_STYLES
                                .iter()
                                .map(|(style, _)| *style)
                                .collect::<Vec<_>>()
                                .join(", ")
                        ).into());
                    }
                } else if valid(key) && !value.is_empty() && !paths.contains_key(key) {
                    paths.insert(key.to_owned(), value.to_owned());
                } else {
                    return Err(format!(
                        "{}:{}: expected a unique sheet role and path",
                        manifest.display(),
                        index + 1
                    )
                    .into());
                }
            }
        }
        let is_default = media
            .prefixed("Art")
            .roots()
            .any(|p| p.canonicalize().ok() == root.canonicalize().ok());
        let images = if is_default {
            media.prefixed("Art")
        } else {
            media.prefixed("Art").with_override(root)
        };
        let media = if is_default {
            media.clone()
        } else {
            media.with_override(root)
        };
        if load_units {
            load_campaign_unit_ini_paths_with_resolver(&media, &mut paths)?;
        }
        Ok(Self {
            media,
            images,
            paths,
            transparent_indices,
            civilization_city_styles,
        })
    }

    pub(super) fn image(
        &self,
        key: &str,
        default: &str,
        size: (u16, u16),
        required: bool,
    ) -> AssetResult<Option<Image>> {
        let override_path = self.paths.get(key);
        let relative = override_path.map_or(default, String::as_str);
        let transparent_indices = self
            .transparent_indices
            .get(key)
            .map(Vec::as_slice)
            .unwrap_or(if key == "territory" {
                &TERRITORY_PCX_TRANSPARENT_INDICES
            } else {
                &DEFAULT_PCX_TRANSPARENT_INDICES
            });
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
        let (_, image) = read_theme_image(&path, transparent_indices)?;
        if image.width < size.0 || image.height < size.1 {
            return Err(format!(
                "{}: expected at least {}×{} pixels",
                path.display(),
                size.0,
                size.1
            )
            .into());
        }
        Ok(Some(image))
    }

    /// A required `Terrain/<file>.png` sheet of at least `size` pixels.
    pub(super) fn required_terrain_sheet(
        &self,
        key: &str,
        file: &str,
        size: (u16, u16),
    ) -> AssetResult<Image> {
        self.image(key, &format!("Terrain/{file}.png"), size, true)
            .map(Option::unwrap)
    }

    pub(super) fn resolve_theme_file(&self, reference: &str) -> AssetResult<PathBuf> {
        if Path::new(reference).is_absolute() {
            return self.media.existing(Path::new(reference));
        }
        match self
            .images
            .lookup(reference)
            .map_err(|e| e.context(reference))?
        {
            Some(found) => Ok(found.path),
            None => self.media.resolve(reference),
        }
    }
    pub(super) fn resolve_unit_file(
        &self,
        ini_path: &Path,
        reference: &str,
    ) -> AssetResult<PathBuf> {
        crate::client::unit_media::UnitMedia::new(&self.media).resolve(ini_path, reference)
    }
}

fn read_theme_image(path: &Path, transparent_indices: &[u8]) -> AssetResult<(PathBuf, Image)> {
    let bytes = fs::read(path).map_err(|e| AssetError::io("read image", path, e))?;
    let image = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pcx"))
    {
        decode_pcx(&bytes, transparent_indices).map_err(|e| AssetError::decode(path, e))?
    } else {
        Image::from_file_with_format(&bytes, Some(ImageFormat::Png))
            .map_err(|e| AssetError::decode(path, e))?
    };
    Ok((path.to_owned(), image))
}

#[cfg(test)]
mod tests {
    use super::super::cities::civilization_city_style;
    use super::super::improvements::OPTIONAL_IMPROVEMENTS;
    use super::Theme;
    use std::fs;

    #[test]
    fn biome_manifest_roles_are_optional_and_preserve_legacy_vegetation() {
        let directory =
            std::env::temp_dir().join(format!("civ3-biome-theme-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(&manifest, "vegetation = Terrain/legacy.png\nvegetation-plains = Terrain/plains.pcx\nvegetation-tundra = Terrain/pines.pcx\nvolcano-snow = Terrain/snow.pcx\n").unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(theme.paths["vegetation"], "Terrain/legacy.png");
        assert_eq!(theme.paths["vegetation-tundra"], "Terrain/pines.pcx");
        fs::remove_file(&manifest).unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert!(
            theme
                .image("vegetation-tundra", "missing.pcx", (768, 880), false)
                .unwrap()
                .is_none()
        );
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn arbitrary_install_name_falls_back_and_resolves_image_directories() {
        let install =
            std::env::temp_dir().join(format!("civcraft-complete-{}", std::process::id()));
        let root = install.join("Conquests/Art");
        std::fs::create_dir_all(&root).unwrap();
        let base = install.join("Art/tErRaIn");
        std::fs::create_dir_all(&base).unwrap();
        image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255]))
            .save(base.join("MiXeD.png"))
            .unwrap();
        let theme = super::Theme::read(&root).unwrap();
        let loaded = theme
            .image("fixture", "Terrain/mixed.png", (1, 1), true)
            .unwrap()
            .unwrap();
        assert_eq!(loaded.get_image_data(), &[[1, 2, 3, 255]]);
        std::fs::remove_dir_all(install).unwrap();
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn theme_manifest_accepts_original_native_river_sheet_roles() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-river-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(
            &manifest,
            "river-delta = Terrain/deltaRivers.pcx\nriver-mountain = Terrain/mtnRivers.pcx\ntransparent-river-delta = 254,255\ntransparent-river-mountain = 254,255\n",
        )
        .unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(
            theme.paths.get("river-delta").map(String::as_str),
            Some("Terrain/deltaRivers.pcx")
        );
        assert_eq!(
            theme.paths.get("river-mountain").map(String::as_str),
            Some("Terrain/mtnRivers.pcx")
        );
        assert_eq!(theme.transparent_indices["river-delta"], [254, 255]);
        assert_eq!(theme.transparent_indices["river-mountain"], [254, 255]);
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn theme_manifest_maps_civilizations_to_native_city_styles() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-city-style-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(
            &manifest,
            "civilization-style.romans = roman\ncivilization-style.greeks = european\ncivilization-style.egyptians = middle_eastern\n",
        )
        .unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(theme.civilization_city_styles["romans"], "roman");
        assert_eq!(theme.civilization_city_styles["greeks"], "european");
        assert_eq!(
            theme.civilization_city_styles["egyptians"],
            "middle_eastern"
        );
        assert_eq!(
            civilization_city_style("Romans", &theme.civilization_city_styles),
            Some("roman")
        );
        assert_eq!(
            civilization_city_style("Greeks", &theme.civilization_city_styles),
            Some("european")
        );

        fs::write(&manifest, "civilization-style.romans = nonexistent\n").unwrap();
        assert!(
            Theme::read(&directory)
                .err()
                .unwrap()
                .to_string()
                .contains("civilization-style")
        );
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn theme_manifest_accepts_pc_or_png_road_sheet_roles() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-road-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(
            &manifest,
            "roads = Terrain/roads.pcx\nrailroads = Terrain/railroads.png\n",
        )
        .unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(theme.paths["roads"], "Terrain/roads.pcx");
        assert_eq!(theme.paths["railroads"], "Terrain/railroads.png");
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn theme_manifest_accepts_native_improvement_sheet_roles() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-improvement-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::create_dir_all(&directory).unwrap();
        let manifest = directory.join("tileset.conf");
        fs::write(
            &manifest,
            "terrain-buildings = Terrain/TerrainBuildings.pcx\npollution = Terrain/pollution.pcx\ncraters = Terrain/craters.png\nfarmland = Terrain/farmland.pcx\noil-well = Terrain/oil-well.pcx\noil-platform = Terrain/oil-platform.png\nairstrip = Terrain/airstrip.pcx\nairbase = Terrain/airbase.png\nunit-warrior = Units/Warrior/Default.flc\nunit-warrior-run = Units/Warrior/Run.flc\nunit-warrior-attack = Units/Warrior/Attack.flc\nunit-stealth-fighter = Units/Stealth Fighter/Default.flc\n",
        )
        .unwrap();
        let theme = Theme::read(&directory).unwrap();
        assert_eq!(
            theme.paths["terrain-buildings"],
            "Terrain/TerrainBuildings.pcx"
        );
        assert_eq!(theme.paths["pollution"], "Terrain/pollution.pcx");
        assert_eq!(theme.paths["craters"], "Terrain/craters.png");
        for (role, _) in OPTIONAL_IMPROVEMENTS {
            assert!(theme.paths.contains_key(role));
        }
        assert_eq!(theme.paths["unit-warrior"], "Units/Warrior/Default.flc");
        assert_eq!(theme.paths["unit-warrior-run"], "Units/Warrior/Run.flc");
        assert_eq!(
            theme.paths["unit-warrior-attack"],
            "Units/Warrior/Attack.flc"
        );
        assert_eq!(
            theme.paths["unit-stealth-fighter"],
            "Units/Stealth Fighter/Default.flc"
        );
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(directory).unwrap();
    }
}
