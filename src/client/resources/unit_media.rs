//! Civ III unit catalog and owning-INI search policies, above filesystem lookup.
use super::{
    asset_error::AssetResult,
    media::{MediaClass, MediaResolver, ResolvedMedia},
};
use std::path::{Path, PathBuf};
/// Exact bad references in the shipped Civ III unit INIs (we never edit that data),
/// each mapped to the file it was meant to name, or `None` where no such file exists.
const KNOWN_DATA_FIXES: &[(&str, Option<&str>)] = &[
    ("F-15 Attack.amb", Some("F-15Attack.amb")),
    ("SwordmanFortify .wav", Some("SwordmanFortify.wav")),
    ("InfantryDeath .wav", Some("InfantryDeath.wav")),
    ("..\\Worker Modern Times\\WorkerModernCapture.wav", None),
];
pub(in crate::client) struct UnitMedia<'a> {
    media: &'a MediaResolver,
}
impl<'a> UnitMedia<'a> {
    pub fn new(media: &'a MediaResolver) -> Self {
        Self { media }
    }
    pub fn catalog_ini(&self, edition: &str, folder: &str) -> AssetResult<PathBuf> {
        // Like Civ III, a later edition's copy of a unit folder replaces the
        // earlier one (PTW's redrawn Cannon, Conquests' Destroyer, ...). The
        // installation roots are already ordered Conquests, PTW, base.
        let editions: &[MediaClass] = match edition {
            "base" => &[MediaClass::Conquests, MediaClass::Ptw, MediaClass::Base],
            "ptw" => &[MediaClass::Conquests, MediaClass::Ptw],
            "conquests" => &[MediaClass::Conquests],
            _ => return Err(format!("Unknown unit art edition '{edition}'").into()),
        };
        let classes = [
            MediaClass::Scenario,
            MediaClass::Packaged,
            MediaClass::Explicit,
        ]
        .into_iter()
        .chain(editions.iter().copied())
        .collect::<Vec<_>>();
        self.media
            .classes(&classes)
            .resolve(&format!("Art/Units/{folder}/{folder}.ini"))
    }
    fn resolver(&self, owner: &Path) -> AssetResult<MediaResolver> {
        let parent = owner.parent().ok_or("Media owner has no parent")?;
        let mut roots = vec![parent.to_owned()];
        if let Some(folder) = parent.file_name() {
            roots.extend(self.media.roots().map(|p| p.join("Art/Units").join(folder)));
        }
        roots.extend(self.media.prefixed("Art").roots().map(Path::to_owned));
        roots.extend(self.media.roots().map(Path::to_owned));
        Ok(self.media.searching(roots))
    }
    pub fn resolve(&self, owner: &Path, name: &str) -> AssetResult<PathBuf> {
        self.resolver(owner)?
            .resolve(name)
            .map_err(|e| e.context(format!("Unit INI {}", owner.display())))
    }
    /// True for a sound reference the shipped game data gets wrong and that has no
    /// correct target, so a missing file is expected rather than worth a warning.
    pub fn is_known_missing(name: &str) -> bool {
        KNOWN_DATA_FIXES
            .iter()
            .any(|(bad, fix)| *bad == name && fix.is_none())
    }
    pub fn lookup(&self, owner: &Path, name: &str) -> AssetResult<Option<ResolvedMedia>> {
        let name = match KNOWN_DATA_FIXES.iter().find(|(bad, _)| *bad == name) {
            Some((_, Some(fixed))) => *fixed,
            Some((_, None)) => return Ok(None),
            None => name,
        };
        self.resolver(owner)?
            .lookup(name)
            .map_err(|e| e.context(format!("Unit INI {}", owner.display())))
    }
}
#[cfg(feature = "desktop-audio")]
use std::{collections::HashMap, fs};
#[cfg(feature = "desktop-audio")]
pub(in crate::client) fn build_unit_audio_index(
    media: &MediaResolver,
) -> AssetResult<HashMap<String, PathBuf>> {
    fn visit(
        directory: &Path,
        files: &mut HashMap<String, PathBuf>,
        visited: &mut std::collections::HashSet<PathBuf>,
        media: &MediaResolver,
    ) -> AssetResult<()> {
        let directory = match MediaResolver::new(vec![directory.to_owned()]).lookup(".")? {
            Some(found) => found.path,
            None => return Ok(()),
        };
        if !visited.insert(directory.clone()) {
            return Ok(());
        }
        media.existing(&directory)?;
        let mut entries = fs::read_dir(&directory)
            .map_err(|e| {
                super::asset_error::AssetError::io("read unit sound directory", &directory, e)
            })?
            .map(|entry| entry.map(|e| e.path()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| {
                super::asset_error::AssetError::io("read unit sound entry", &directory, e)
            })?;
        entries.sort();
        for path in entries {
            if path.is_dir() {
                visit(&path, files, visited, media)?
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
            {
                let path = media.existing(&path)?;
                files
                    .entry(
                        path.file_name()
                            .unwrap()
                            .to_string_lossy()
                            .to_ascii_lowercase(),
                    )
                    .or_insert(path);
            }
        }
        Ok(())
    }
    let mut files = HashMap::new();
    let mut visited = std::collections::HashSet::new();
    for root in media.prefixed("Art/Units").roots() {
        visit(root, &mut files, &mut visited, media)?
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn fixture(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "civcraft-unit-policy-{label}-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root.canonicalize().unwrap()
    }
    #[test]
    fn unit_owner_shared_references_and_invalid_optional_requests() {
        let root = fixture("owner");
        let owner = root.join("Conquests/Art/Units/Archer/Archer.ini");
        fs::create_dir_all(owner.parent().unwrap()).unwrap();
        fs::write(&owner, "ini").unwrap();
        let shared = root.join("Art/Units/Archer/run.flc");
        fs::create_dir_all(shared.parent().unwrap()).unwrap();
        fs::write(&shared, "run").unwrap();
        let resolver = MediaResolver::installation(&root);
        assert_eq!(
            UnitMedia::new(&resolver)
                .resolve(&owner, "RUN.FLC")
                .unwrap(),
            shared
        );
        assert_eq!(
            UnitMedia::new(&resolver)
                .lookup(&owner, "RUN.FLC")
                .unwrap()
                .unwrap()
                .class,
            MediaClass::Base
        );
        fs::write(owner.parent().unwrap().join("local.flc"), "local").unwrap();
        assert_eq!(
            UnitMedia::new(&resolver)
                .lookup(&owner, "local.flc")
                .unwrap()
                .unwrap()
                .class,
            MediaClass::Conquests
        );

        assert_eq!(
            UnitMedia::new(&resolver)
                .resolve(&owner, "..\\..\\..\\..\\Art\\Units\\Archer\\run.flc")
                .unwrap(),
            shared
        );
        fs::write(root.join("blocked"), "file").unwrap();
        assert!(resolver.lookup("blocked/child").is_err());
        assert!(resolver.lookup("/absolute").is_err());
        assert!(resolver.lookup("genuinely-missing").unwrap().is_none());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn known_data_fixes_rename_or_report_expected_missing() {
        let root = fixture("fixes");
        let owner = root.join("Art/Units/Infantry/Infantry.ini");
        fs::create_dir_all(owner.parent().unwrap()).unwrap();
        fs::write(&owner, "ini").unwrap();
        fs::write(owner.parent().unwrap().join("InfantryDeath.wav"), "wav").unwrap();
        let resolver = MediaResolver::installation(&root);
        let media = UnitMedia::new(&resolver);
        assert!(
            media
                .lookup(&owner, "InfantryDeath .wav")
                .unwrap()
                .is_some()
        );
        assert!(media.lookup(&owner, "Other .wav").unwrap().is_none());
        let worker = "..\\Worker Modern Times\\WorkerModernCapture.wav";
        assert!(UnitMedia::is_known_missing(worker));
        assert!(!UnitMedia::is_known_missing("Other .wav"));
        assert!(media.lookup(&owner, worker).unwrap().is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
