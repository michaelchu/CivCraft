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
    (
        "desktop",
        &[
            "client",
            "mapgen",
            "paths",
            "sim",
            "visual_test",
            "world_setup",
        ],
    ),
    (
        "headless",
        &["analytics", "mapgen", "scenarios", "sim", "world_setup"],
    ),
    ("map_palette", &["rules", "world"]),
    ("mapgen", &["random", "world"]),
    ("paths", &[]),
    ("profile_schema", &[]),
    ("random", &[]),
    ("rules", &["world"]),
    ("scenarios", &["mapgen", "rules", "sim", "world"]),
    (
        "sim",
        &["map_palette", "profile_schema", "random", "rules", "world"],
    ),
    ("tools", &["profile_schema"]),
    ("visual_test", &[]),
    ("world", &["random"]),
    ("world_setup", &["mapgen", "world"]),
];

fn workspace_roots() -> Vec<PathBuf> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut roots = vec![manifest.join("src")];
    if let Ok(entries) = fs::read_dir(manifest.join("crates")) {
        for entry in entries.flatten() {
            let src = entry.path().join("src");
            if src.is_dir() {
                roots.push(src);
            }
        }
    }
    roots.sort();
    roots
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

/// Test files by name. The first component is the top-level module itself
/// (`visual_test.rs` is production code), so only the rest of the path counts.
fn is_test_file(relative: &Path) -> bool {
    relative.components().skip(1).any(|part| {
        let name = part.as_os_str().to_string_lossy();
        let stem = name.trim_end_matches(".rs");
        stem == "tests" || stem == "test" || stem.ends_with("_tests") || stem.ends_with("_test")
    })
}

/// Replaces comments and string and char literals with spaces, keeping
/// newlines, so delimiters and `crate::` inside them are not counted.
fn blank_literals(source: &str) -> String {
    let c: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let blank = |out: &mut String, ch: char| out.push(if ch == '\n' { '\n' } else { ' ' });
    let mut i = 0;
    while i < c.len() {
        if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c[i] == '/' && c.get(i + 1) == Some(&'*') {
            let mut depth = 0;
            while i < c.len() {
                if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    blank(&mut out, c[i]);
                    i += 1;
                }
            }
        } else if c[i] == '"' || (c[i] == 'r' && matches!(c.get(i + 1), Some('"' | '#'))) {
            let mut hashes = 0;
            if c[i] == 'r' {
                out.push(' ');
                i += 1;
                while c.get(i) == Some(&'#') {
                    hashes += 1;
                    out.push(' ');
                    i += 1;
                }
                if c.get(i) != Some(&'"') {
                    continue;
                }
            }
            out.push(' ');
            i += 1;
            while i < c.len() {
                if hashes == 0 && c[i] == '\\' {
                    out.push(' ');
                    i += 1;
                    if i < c.len() {
                        blank(&mut out, c[i]);
                        i += 1;
                    }
                } else if c[i] == '"' && (0..hashes).all(|k| c.get(i + 1 + k) == Some(&'#')) {
                    for _ in 0..=hashes {
                        out.push(' ');
                    }
                    i += 1 + hashes;
                    break;
                } else {
                    blank(&mut out, c[i]);
                    i += 1;
                }
            }
        } else if c[i] == '\'' {
            // A char literal, not a lifetime: 'x' or an escape such as '\n'.
            let len = if c.get(i + 1) == Some(&'\\') {
                (i + 2..(i + 8).min(c.len()))
                    .find(|&k| c[k] == '\'')
                    .map(|k| k + 1 - i)
            } else if c.get(i + 2) == Some(&'\'') {
                Some(3)
            } else {
                None
            };
            if let Some(len) = len {
                for _ in 0..len {
                    out.push(' ');
                }
                i += len;
            } else {
                out.push(c[i]);
                i += 1;
            }
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

fn starts_with_at(chars: &[char], at: usize, pattern: &str) -> bool {
    pattern
        .chars()
        .enumerate()
        .all(|(k, p)| chars.get(at + k) == Some(&p))
}

/// Index just past the `#[...]` attribute that starts at `at`.
fn skip_attribute(chars: &[char], mut at: usize) -> usize {
    let mut depth = 0;
    while at < chars.len() {
        match chars[at] {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
        at += 1;
    }
    at
}

/// Index just past the item (or struct field, or `use`) that starts at `at`.
/// A closing delimiter of an enclosing block ends the item without being
/// consumed, so a last field with no trailing comma is handled.
fn skip_item(chars: &[char], mut at: usize) -> usize {
    let (mut depth, mut angle, mut braced) = (0i32, 0i32, false);
    while at < chars.len() {
        let c = chars[at];
        let arrow = at > 0 && matches!(chars[at - 1], '-' | '=');
        match c {
            '(' | '[' => depth += 1,
            '{' => {
                depth += 1;
                braced = true;
            }
            ')' | ']' => {
                if depth == 0 {
                    return at;
                }
                depth -= 1;
            }
            '}' => {
                if depth == 0 {
                    return at;
                }
                depth -= 1;
                if depth == 0 && braced {
                    return at + 1;
                }
            }
            '<' if !braced && depth == 0 => angle += 1,
            '>' if !braced && depth == 0 && !arrow && angle > 0 => angle -= 1,
            ';' | ',' if depth == 0 && angle == 0 => return at + 1,
            _ => {}
        }
        at += 1;
    }
    at
}

/// Production code of a file: comments and literals blanked, `#[cfg(test)]`
/// items, fields and imports dropped.
fn production_text(source: &str) -> String {
    let chars: Vec<char> = blank_literals(source).chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if starts_with_at(&chars, i, "#[cfg(test)]") || starts_with_at(&chars, i, "#[cfg(all(test")
        {
            i = skip_attribute(&chars, i);
            loop {
                while chars.get(i).is_some_and(|c| c.is_whitespace()) {
                    i += 1;
                }
                if starts_with_at(&chars, i, "#[") {
                    i = skip_attribute(&chars, i);
                } else {
                    break;
                }
            }
            i = skip_item(&chars, i);
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn leading_identifier(text: &str) -> String {
    text.trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

/// Direct workspace crate prefixes mapped to their logical layer names.
const WORKSPACE_CRATE_PREFIXES: &[(&str, &str)] = &[
    ("civcraft_rules::", "rules"),
    ("civcraft_mapgen::", "mapgen"),
    ("civcraft_sim::", "sim"),
    ("civcraft_scenarios::", "scenarios"),
    ("civcraft_headless::", "headless"),
    ("civcraft_profile_schema::", "profile_schema"),
    ("civcraft_tools::", "tools"),
];

/// Crates whose whole source tree is one layer rather than a set of top-level
/// modules (their `src` has no `mod` tree, only `lib.rs` and binaries).
fn single_layer_crate(src_root: &Path) -> Option<&'static str> {
    let crate_dir = src_root.parent()?.file_name()?.to_str()?;
    match crate_dir {
        "civcraft-profile-schema" => Some("profile_schema"),
        "civcraft-tools" => Some("tools"),
        _ => None,
    }
}

/// The top-level modules named by `crate::name`, grouped imports such as
/// `use crate::{sim::Simulation, rules::Tech};`, and direct workspace crate
/// imports (`civcraft_*::`).
fn crate_modules_named(text: &str, known: &BTreeSet<&str>) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (at, _) in text.match_indices("crate::") {
        let before = text[..at].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':') {
            continue;
        }
        let rest = &text[at + "crate::".len()..];
        let names: Vec<String> = if let Some(group) = rest.strip_prefix('{') {
            let mut depth = 0;
            let mut entries = Vec::new();
            let mut start = 0;
            for (k, c) in group.char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' if depth == 0 => {
                        entries.push(&group[start..k]);
                        break;
                    }
                    '}' => depth -= 1,
                    ',' if depth == 0 => {
                        entries.push(&group[start..k]);
                        start = k + 1;
                    }
                    _ => {}
                }
            }
            entries.into_iter().map(leading_identifier).collect()
        } else {
            vec![leading_identifier(rest)]
        };
        for name in names {
            if known.contains(name.as_str()) {
                found.insert(name);
            }
        }
    }
    for &(prefix, layer) in WORKSPACE_CRATE_PREFIXES {
        for (at, _) in text.match_indices(prefix) {
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':') {
                continue;
            }
            let rest = &text[at + prefix.len()..];
            let sub = leading_identifier(rest);
            if known.contains(sub.as_str()) {
                found.insert(sub);
            } else if known.contains(layer) {
                found.insert(layer.to_owned());
            }
        }
    }
    found
}

fn collect_edges(include_tests: bool) -> BTreeMap<String, BTreeMap<String, String>> {
    let known: BTreeSet<&str> = ALLOWED.iter().map(|(name, _)| *name).collect();
    let mut edges: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for root in workspace_roots() {
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        for path in files {
            let relative = path.strip_prefix(&root).unwrap();
            let top = single_layer_crate(&root)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    relative
                        .components()
                        .next()
                        .unwrap()
                        .as_os_str()
                        .to_string_lossy()
                        .trim_end_matches(".rs")
                        .to_string()
                });
            if !known.contains(top.as_str()) || (!include_tests && is_test_file(relative)) {
                continue;
            }
            let raw = fs::read_to_string(&path).unwrap();
            let text = if include_tests {
                blank_literals(&raw)
            } else {
                production_text(&raw)
            };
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
    }
    edges
}

fn production_edges() -> BTreeMap<String, BTreeMap<String, String>> {
    collect_edges(false)
}

#[test]
fn top_level_modules_including_tests_have_no_layer_cycles() {
    let edges = collect_edges(true);
    let mut state: BTreeMap<&str, u8> = BTreeMap::new();
    let mut stack: Vec<(&str, Option<String>)> = Vec::new();

    fn find_cycle<'a>(
        node: &'a str,
        edges: &'a BTreeMap<String, BTreeMap<String, String>>,
        state: &mut BTreeMap<&'a str, u8>,
        stack: &mut Vec<(&'a str, Option<String>)>,
    ) -> Option<String> {
        state.insert(node, 1);
        if let Some(neighbors) = edges.get(node) {
            for (next, example) in neighbors {
                let next_str = next.as_str();
                match state.get(next_str).copied().unwrap_or(0) {
                    1 => {
                        let start = stack.iter().position(|(m, _)| *m == next_str).unwrap();
                        let mut parts: Vec<String> = stack[start..]
                            .iter()
                            .map(|(m, ex)| match ex {
                                Some(ex) => format!("{m} ({ex})"),
                                None => (*m).to_string(),
                            })
                            .collect();
                        parts.push(format!("{node} -> {next_str} ({example})"));
                        return Some(parts.join(" -> "));
                    }
                    0 => {
                        stack.push((next_str, Some(example.clone())));
                        if let Some(cycle) = find_cycle(next_str, edges, state, stack) {
                            return Some(cycle);
                        }
                        stack.pop();
                    }
                    _ => {}
                }
            }
        }
        state.insert(node, 2);
        None
    }

    for (module, _) in ALLOWED {
        if state.get(*module).copied().unwrap_or(0) == 0 {
            stack.push((*module, None));
            if let Some(cycle) = find_cycle(module, &edges, &mut state, &mut stack) {
                panic!("dependency cycle across top-level modules (including tests): {cycle}");
            }
            stack.pop();
        }
    }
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

/// The module a line declares, if it is `mod x;` with any visibility.
fn declared_module(line: &str) -> Option<String> {
    let mut rest = line.trim();
    if let Some(after) = rest.strip_prefix("pub") {
        rest = after.trim_start();
        if rest.starts_with('(') {
            rest = rest[rest.find(')')? + 1..].trim_start();
        }
    }
    let name = leading_identifier(rest.strip_prefix("mod ")?);
    (!name.is_empty()).then_some(name)
}

#[test]
fn every_top_level_module_is_listed() {
    let known: BTreeSet<&str> = ALLOWED.iter().map(|(name, _)| *name).collect();
    let mut declared = Vec::new();
    for root in workspace_roots() {
        let lib_path = root.join("lib.rs");
        if let Ok(lib) = fs::read_to_string(&lib_path) {
            declared.extend(
                lib.lines()
                    .filter_map(declared_module)
                    .filter(|name| name != "test_support" && !name.starts_with("layering")),
            );
        }
    }
    let missing: Vec<_> = declared
        .iter()
        .filter(|name| !known.contains(name.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "new top-level modules must be given an entry in ALLOWED: {missing:?}"
    );
}

#[test]
fn the_scanner_reads_what_it_claims_to() {
    let known: BTreeSet<&str> = ["sim", "rules", "world"].into_iter().collect();
    let text = production_text(
        r#"
use crate::{sim::Simulation, rules::{Tech, Unit}, other::X};
#[cfg(test)]
use crate::world::Terrain;
pub struct S {
    a: u32,
    #[cfg(test)]
    only_in_tests: Vec<(u32, u32)>,
    b: crate::world::Resource,
}
#[cfg(test)]
mod tests {
    fn f() { let _ = crate::sim::Hidden; }
}
// crate::world::InAComment
const NOT_CODE: &str = "crate::world::InAString";
"#,
    );
    let found = crate_modules_named(&text, &known);
    assert_eq!(
        found.iter().map(String::as_str).collect::<Vec<_>>(),
        ["rules", "sim", "world"]
    );
    assert!(!text.contains("Hidden") && !text.contains("only_in_tests"));
    assert!(!text.contains("InAComment") && !text.contains("InAString"));
    assert_eq!(
        declared_module("pub(crate) mod new_layer;").as_deref(),
        Some("new_layer")
    );
    assert_eq!(declared_module("    pub mod x;").as_deref(), Some("x"));
    assert_eq!(declared_module("mod y;").as_deref(), Some("y"));
    assert_eq!(declared_module("use crate::x;"), None);
}
