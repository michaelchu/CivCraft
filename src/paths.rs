//! Fixed on-disk locations shared by the desktop client.

#[cfg(feature = "desktop")]
pub(crate) const PREFERENCES_PATH: &str = "civcraft-preferences.json";
pub(crate) const LAST_WORLD_PATH: &str = "civcraft-last-world.json";

#[cfg(feature = "desktop")]
/// Creates the parent directory for an output path when one is specified.
pub(crate) fn ensure_parent(path: &str) {
    if let Some(parent) = std::path::Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
}
