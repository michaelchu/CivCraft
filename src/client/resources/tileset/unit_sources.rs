//! Where each unit's animations and sounds live, read from the unit INIs.
use super::theme::Theme;
use crate::client::asset_error::{AssetError, AssetResult};
use crate::client::media::MediaResolver;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub(super) const ENSLAVED_WORKER_ROLE: &str = "unit-enslaved-worker";
pub(super) const SCIENTIFIC_LEADER_ROLE: &str = "unit-scientific-leader";

#[cfg(test)]
fn load_campaign_unit_ini_paths(
    source: &Path,
    paths: &mut HashMap<String, String>,
) -> AssetResult<()> {
    load_campaign_unit_ini_paths_with_resolver(&MediaResolver::installation(source), paths)
}
pub(super) fn load_campaign_unit_ini_paths_with_resolver(
    media: &MediaResolver,
    paths: &mut HashMap<String, String>,
) -> AssetResult<()> {
    let mut identities = 0;
    for unit in &crate::rules::native::units().units {
        identities += 1;
        let role = format!("unit-{}", unit.id.replace('_', "-"));
        let folders = unit.art_folder.split('|').collect::<Vec<_>>();
        let labels = unit.art_root.split('|').collect::<Vec<_>>();
        if folders.len() != labels.len() {
            return Err(format!("{} has unmatched art folder/root variants", unit.name).into());
        }
        for (variant, (folder, label)) in folders.into_iter().zip(labels).enumerate() {
            let ini =
                crate::client::unit_media::UnitMedia::new(media).catalog_ini(label, folder)?;
            let key = if variant == 0 {
                role.clone()
            } else {
                let era = [
                    "ancient-times",
                    "middle-ages",
                    "industrial-ages",
                    "modern-times",
                ]
                .get(variant)
                .ok_or_else(|| format!("{} has too many era art variants", unit.name))?;
                format!("{role}-era-{era}")
            };
            paths
                .entry(key)
                .or_insert_with(|| ini.to_string_lossy().into_owned());
        }
    }
    for (role, folder) in [
        (ENSLAVED_WORKER_ROLE, "Enslaved Worker"),
        (SCIENTIFIC_LEADER_ROLE, "SciLeader"),
    ] {
        let ini =
            crate::client::unit_media::UnitMedia::new(media).catalog_ini("conquests", folder)?;
        paths
            .entry(role.to_owned())
            .or_insert_with(|| ini.to_string_lossy().into_owned());
    }
    let expected_units = crate::rules::native::units().units.len();
    if identities != expected_units {
        return Err(format!(
            "expected {expected_units} campaign units when loading art, got {identities}"
        )
        .into());
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub(super) struct UnitAnimationSource {
    pub(super) role: String,
    pub(super) path: PathBuf,
    pub(super) timing_seconds: Option<f32>,
    pub(super) normal_speed: Option<u32>,
    pub(super) fast_speed: Option<u32>,
}

#[derive(Clone, Debug)]
pub(in crate::client) struct UnitSoundSource {
    pub(in crate::client) path: PathBuf,
}

fn expand_unit_animation_ini(
    theme: &Theme,
    role: &str,
    relative_path: &str,
) -> AssetResult<(Vec<UnitAnimationSource>, HashMap<String, UnitSoundSource>)> {
    let ini_path = theme.resolve_theme_file(relative_path)?;
    let contents = fs::read_to_string(&ini_path)
        .map_err(|error| AssetError::io("read unit INI", &ini_path, error))?;
    let mut section = String::new();
    let mut animations_raw = Vec::<(String, String)>::new();
    let mut timings = HashMap::<String, f32>::new();
    let mut normal_speed = None;
    let mut fast_speed = None;
    let mut animations = Vec::new();
    let mut sounds = HashMap::new();
    for line in contents.lines() {
        let line = line.split(';').next().unwrap_or_default().trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_uppercase();
            continue;
        }
        let Some((action, filename)) = line.split_once('=') else {
            continue;
        };
        let action = action.trim().to_ascii_uppercase();
        let value = filename.trim().trim_matches('"');
        match section.as_str() {
            "ANIMATIONS" if !value.is_empty() && value.to_ascii_lowercase().ends_with(".flc") => {
                animations_raw.push((action, value.to_owned()));
            }
            "TIMING" if !value.is_empty() => {
                let duration = value.parse::<f32>().map_err(|error| {
                    format!(
                        "{}: invalid [Timing] value for {action}: {error}",
                        ini_path.display()
                    )
                })?;
                if !duration.is_finite() || duration < 0.0 {
                    return Err(format!(
                        "{}: invalid negative/nonfinite timing for {action}",
                        ini_path.display()
                    )
                    .into());
                }
                timings.insert(action, duration);
            }
            "SPEED" if !value.is_empty() => {
                let speed = value.parse::<u32>().map_err(|error| {
                    format!(
                        "{}: invalid [Speed] value for {action}: {error}",
                        ini_path.display()
                    )
                })?;
                if speed == 0 {
                    return Err(format!(
                        "{}: [Speed] value for {action} must be positive",
                        ini_path.display()
                    )
                    .into());
                }
                let slot = match action.as_str() {
                    "NORMAL SPEED" => &mut normal_speed,
                    "FAST SPEED" => &mut fast_speed,
                    _ => continue,
                };
                if slot.is_some_and(|existing| existing != speed) {
                    return Err(format!(
                        "{}: conflicting [Speed] values for {action}",
                        ini_path.display()
                    )
                    .into());
                }
                *slot = Some(speed);
            }
            "SOUND EFFECTS" if !value.is_empty() => {
                match crate::client::unit_media::UnitMedia::new(&theme.media)
                    .lookup(&ini_path, value)
                    .map_err(|e| e.context(format!("{}: sound {value}", ini_path.display())))?
                {
                    Some(found) => {
                        sounds.insert(action, UnitSoundSource { path: found.path });
                    }
                    None if crate::client::unit_media::UnitMedia::is_known_missing(value) => {}
                    None => eprintln!("{}: optional sound '{value}' missing", ini_path.display()),
                }
            }
            _ => {}
        }
    }
    for (action, filename) in animations_raw {
        let suffix = unit_animation_suffix(&action);
        let path = theme.resolve_unit_file(&ini_path, &filename)?;
        animations.push(UnitAnimationSource {
            role: format!("{role}{suffix}"),
            path,
            timing_seconds: timings.get(&action).copied(),
            normal_speed,
            fast_speed,
        });
    }
    if !animations.iter().any(|animation| animation.role == role) {
        return Err(format!("{}: [Animations] has no DEFAULT FLC", ini_path.display()).into());
    }
    Ok((animations, sounds))
}

fn unit_animation_suffix(action: &str) -> String {
    let suffix = match action {
        "DEFAULT" => return String::new(),
        "BLANK" => "blank",
        "WALK" => "walk",
        "RUN" => "run",
        "ATTACK1" => "attack",
        "ATTACK2" => "attack-2",
        "ATTACK3" => "attack-3",
        "DEFEND" => "defend",
        "DEATH" => "death",
        "DEAD" => "dead",
        "FORTIFY" => "fortify",
        "FORTIFYHOLD" => "fortify-hold",
        "FIDGET" => "fidget",
        "VICTORY" => "victory",
        "TURNLEFT" => "turn-left",
        "TURNRIGHT" => "turn-right",
        "BUILD" => "build",
        "ROAD" => "road",
        "STOP_AT_LAST_FRAME" => "stop-at-last-frame",
        "PAUSEROAD" => "pause-road",
        "PAUSEMINE" => "pause-mine",
        "PAUSEIRRIGATE" => "pause-irrigate",
        "MINE" => "mine",
        "IRRIGATE" => "irrigate",
        "FORTRESS" => "fortress",
        "CAPTURE" => "capture",
        "FOREST" => "forest",
        "PAUSEFOREST" => "pause-forest",
        "JUNGLE" => "jungle",
        _ => return format!("-{}", action.to_ascii_lowercase().replace('_', "-")),
    };
    format!("-{suffix}")
}

/// Where each unit animation and its sounds are found.
pub(super) struct UnitAnimationSources {
    pub(super) animations: HashMap<String, UnitAnimationSource>,
    pub(super) sounds: HashMap<String, HashMap<String, UnitSoundSource>>,
}

pub(super) fn load_unit_animation_sources(theme: &Theme) -> AssetResult<UnitAnimationSources> {
    let unit_paths = theme
        .paths
        .iter()
        .filter(|(role, _)| role.starts_with("unit-"))
        .collect::<Vec<_>>();
    let mut resolved_unit_paths = HashMap::<String, UnitAnimationSource>::new();
    let mut unit_sound_sources = HashMap::<String, HashMap<String, UnitSoundSource>>::new();
    for (role, relative_path) in unit_paths.iter().copied().filter(|(_, path)| {
        !Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
    }) {
        resolved_unit_paths.insert(
            role.clone(),
            UnitAnimationSource {
                role: role.clone(),
                path: theme.resolve_theme_file(relative_path)?,
                timing_seconds: None,
                normal_speed: None,
                fast_speed: None,
            },
        );
    }
    for (role, relative_path) in unit_paths.iter().copied().filter(|(_, path)| {
        Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
    }) {
        let (animations, sounds) = expand_unit_animation_ini(theme, role, relative_path)?;
        if !sounds.is_empty() {
            unit_sound_sources.entry(role.clone()).or_insert(sounds);
        }
        for animation in animations {
            resolved_unit_paths
                .entry(animation.role.clone())
                .or_insert(animation);
        }
    }
    Ok(UnitAnimationSources {
        animations: resolved_unit_paths,
        sounds: unit_sound_sources,
    })
}

#[cfg(test)]
mod tests {
    use super::super::theme::Theme;
    use super::expand_unit_animation_ini;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn campaign_ini_selection_uses_catalog_names_with_mixed_case_directories() {
        let install =
            std::env::temp_dir().join(format!("civcraft-unit-media-{}", std::process::id()));
        for unit in &crate::rules::native::units().units {
            for (folder, label) in unit.art_folder.split('|').zip(unit.art_root.split('|')) {
                let edition = match label {
                    "base" => "art/units",
                    "ptw" => "civ3ptw/art/units",
                    "conquests" => "conquests/art/units",
                    _ => unreachable!(),
                };
                let directory = install.join(edition).join(folder.to_ascii_lowercase());
                std::fs::create_dir_all(&directory).unwrap();
                std::fs::write(directory.join("unrelated.ini"), "wrong").unwrap();
                std::fs::write(
                    directory.join(format!("{}.ini", folder.to_ascii_lowercase())),
                    "selected",
                )
                .unwrap();
            }
        }
        for folder in ["enslaved worker", "scileader"] {
            let directory = install.join("conquests/art/units").join(folder);
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(directory.join(format!("{folder}.ini")), "selected").unwrap();
        }
        let mut paths = std::collections::HashMap::new();
        super::load_campaign_unit_ini_paths(&install, &mut paths).unwrap();
        // One per identity, plus three later eras for each of four with era art.
        // And the two special looks.
        assert_eq!(paths.len(), 106);
        assert!(paths.contains_key("unit-enslaved-worker"));
        assert!(paths.contains_key("unit-scientific-leader"));
        for ini in paths.values() {
            assert_eq!(std::fs::read_to_string(ini).unwrap(), "selected");
        }
        std::fs::remove_dir_all(install).unwrap();
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_unit_ini_expands_all_states_timings_and_shared_windows_paths() {
        let directory = std::env::temp_dir().join(format!(
            "civ3-unit-ini-theme-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let unit_directory = directory.join("civ3PTW/Art/Units/Berserk");
        let shared_directory = directory.join("Art/Units/Longbowman");
        fs::create_dir_all(&unit_directory).unwrap();
        fs::create_dir_all(&shared_directory).unwrap();
        let ini = unit_directory.join("Berserk.INI");
        fs::write(
            &ini,
            "[Speed]\nFast Speed=225\n[Animations]\nDEFAULT=Default.flc\nRUN=Run.flc\nATTACK1=AttackA.flc\nATTACK2=..\\..\\..\\..\\Art\\Units\\Longbowman\\AttackB.FLC\nDEATH=Death.flc\nFIDGET=Fidget.flc\nCAPTURE=Capture.flc\n[Timing]\nDEFAULT=0.5\nRUN=0.25\nATTACK1=0.4\nATTACK2=0.75\nDEATH=0.8\nFIDGET=1.25\nCAPTURE=0.5\n[Sound Effects]\nATTACK1=Attack.wav\nRUN=Run.amb\nBLANK=\n",
        )
        .unwrap();
        for filename in [
            "Default.flc",
            "Run.flc",
            "AttackA.flc",
            "Death.flc",
            "Fidget.flc",
            "Capture.flc",
        ] {
            fs::write(unit_directory.join(filename), b"stub").unwrap();
        }
        fs::write(unit_directory.join("Attack.wav"), b"wav").unwrap();
        fs::write(unit_directory.join("Run.amb"), b"amb").unwrap();
        let shared_attack = shared_directory.join("AttackB.flc");
        fs::write(&shared_attack, b"stub").unwrap();
        let theme = Theme::read(&directory.join("civ3PTW/Art")).unwrap();
        let (animations, sounds) =
            expand_unit_animation_ini(&theme, "unit-berserk", "Units/Berserk/Berserk.INI").unwrap();
        let by_role = animations
            .iter()
            .map(|animation| (animation.role.as_str(), animation))
            .collect::<HashMap<_, _>>();
        assert_eq!(by_role["unit-berserk"].timing_seconds, Some(0.5));
        assert_eq!(by_role["unit-berserk-run"].timing_seconds, Some(0.25));
        assert_eq!(by_role["unit-berserk-attack"].timing_seconds, Some(0.4));
        assert_eq!(by_role["unit-berserk-attack-2"].timing_seconds, Some(0.75));
        assert_eq!(by_role["unit-berserk-death"].timing_seconds, Some(0.8));
        assert_eq!(by_role["unit-berserk-fidget"].timing_seconds, Some(1.25));
        assert_eq!(by_role["unit-berserk-capture"].timing_seconds, Some(0.5));
        assert!(
            by_role["unit-berserk-attack-2"]
                .path
                // The resolver returns canonical paths; macOS temp directories
                // may be reached through symlinks such as /var -> /private/var.
                .starts_with(shared_directory.canonicalize().unwrap())
        );
        assert!(by_role["unit-berserk-attack-2"].path.is_file());
        assert!(sounds["ATTACK1"].path.ends_with("Attack.wav"));
        assert!(sounds["RUN"].path.ends_with("Run.amb"));
        fs::remove_file(ini).unwrap();
        fs::remove_dir_all(directory).unwrap();
    }
}
