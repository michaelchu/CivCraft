//! Keeps the top-level module dependencies pointing one way.
//!
//! The graph below is the production dependency graph at the time it was
//! written: lower layers (`random`, `world`, `rules`, `mapgen`, `map_palette`)
//! know nothing of `sim`, and `sim` knows nothing of the client, the headless
//! runner, scenarios or analytics. A new edge fails the test; add it to
//! `ALLOWED` only when the dependency is intended, and say why in the commit.
//!
//! Only `crate::<module>` paths in production code count. Items under
//! `#[cfg(test)]` and test files are skipped, so tests may reach across layers
//! for fixtures. The scan does not follow relative `super::` paths out of a
//! top-level module.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Each top-level module and the other top-level modules it may reference.
const ALLOWED: &[(&str, &[&str])] = &[
    ("analytics", &["sim"]),
    ("background", &[]),
    (
        "client",
        &[
            "background",
            "map_palette",
            "mapgen",
            "paths",
            "rules",
            "sim",
            "visual_test",
            "world",
            "world_setup",
        ],
    ),
    ("desktop", &["client", "paths"]),
    ("headless", &["analytics", "mapgen", "scenarios", "sim"]),
    ("map_palette", &["rules", "world"]),
    ("mapgen", &["random", "world"]),
    ("paths", &[]),
    ("random", &[]),
    ("rules", &["world"]),
    ("scenarios", &["mapgen", "rules", "sim", "world"]),
    (
        "sim",
        &["map_palette", "mapgen", "random", "rules", "world"],
    ),
    ("visual_test", &[]),
    ("world", &["random"]),
    ("world_setup", &["mapgen", "world"]),
];

fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn is_test_file(relative: &Path) -> bool {
    relative.components().any(|part| {
        let name = part.as_os_str().to_string_lossy();
        let stem = name.trim_end_matches(".rs");
        stem == "tests" || stem == "test" || stem.ends_with("_tests") || stem.ends_with("_test")
    })
}

/// Production lines of a file: comments removed, `#[cfg(test)]` items dropped.
fn production_text(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();
        if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("#[cfg(all(test") {
            i += 1;
            while i < lines.len() && lines[i].trim_start().starts_with("#[") {
                i += 1;
            }
            let (mut depth, mut opened) = (0i32, false);
            while i < lines.len() {
                let code = lines[i].split("//").next().unwrap_or("");
                depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;
                opened |= code.contains('{');
                let finished = if opened {
                    depth <= 0
                } else {
                    code.trim_end().ends_with(';')
                };
                i += 1;
                if finished {
                    break;
                }
            }
            continue;
        }
        out.push_str(lines[i].split("//").next().unwrap_or(""));
        out.push('\n');
        i += 1;
    }
    out
}

fn crate_modules_named(text: &str, known: &BTreeSet<&str>) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (at, _) in text.match_indices("crate::") {
        let before = text[..at].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':') {
            continue;
        }
        let name: String = text[at + "crate::".len()..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if known.contains(name.as_str()) {
            found.insert(name);
        }
    }
    found
}

fn production_edges() -> BTreeMap<String, BTreeMap<String, String>> {
    let root = source_root();
    let known: BTreeSet<&str> = ALLOWED.iter().map(|(name, _)| *name).collect();
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    let mut edges: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for path in files {
        let relative = path.strip_prefix(&root).unwrap();
        let top = relative
            .components()
            .next()
            .unwrap()
            .as_os_str()
            .to_string_lossy()
            .trim_end_matches(".rs")
            .to_string();
        if !known.contains(top.as_str()) || is_test_file(relative) {
            continue;
        }
        let text = production_text(&fs::read_to_string(&path).unwrap());
        for target in crate_modules_named(&text, &known) {
            if target != top {
                edges
                    .entry(top.clone())
                    .or_default()
                    .entry(target)
                    .or_insert_with(|| relative.display().to_string());
            }
        }
    }
    edges
}

#[test]
fn top_level_modules_only_depend_downward() {
    let edges = production_edges();
    let allowed: BTreeMap<&str, BTreeSet<&str>> = ALLOWED
        .iter()
        .map(|(name, deps)| (*name, deps.iter().copied().collect()))
        .collect();
    let mut violations = Vec::new();
    for (module, targets) in &edges {
        for (target, example) in targets {
            if !allowed[module.as_str()].contains(target.as_str()) {
                violations.push(format!("{module} -> {target} (first seen in {example})"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "unlisted production dependencies between top-level modules:\n  {}\nAdd the edge to ALLOWED in src/layering_tests.rs only if it is intended.",
        violations.join("\n  ")
    );
}

#[test]
fn allowed_edges_are_all_in_use() {
    let edges = production_edges();
    let mut stale = Vec::new();
    for (module, deps) in ALLOWED {
        for dep in *deps {
            let used = edges
                .get(*module)
                .is_some_and(|targets| targets.contains_key(*dep));
            if !used {
                stale.push(format!("{module} -> {dep}"));
            }
        }
    }
    assert!(
        stale.is_empty(),
        "ALLOWED lists dependencies that no longer exist; remove them so the \
         boundary stays tight:\n  {}",
        stale.join("\n  ")
    );
}

#[test]
fn every_top_level_module_is_listed() {
    let lib = fs::read_to_string(source_root().join("lib.rs")).unwrap();
    let known: BTreeSet<&str> = ALLOWED.iter().map(|(name, _)| *name).collect();
    let declared: Vec<String> = lib
        .lines()
        .filter_map(|line| line.strip_prefix("mod "))
        .map(|rest| rest.trim_end_matches(';').to_string())
        .filter(|name| name != "test_support" && !name.starts_with("layering"))
        .collect();
    let missing: Vec<_> = declared
        .iter()
        .filter(|name| !known.contains(name.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "new top-level modules must be given an entry in ALLOWED: {missing:?}"
    );
}
