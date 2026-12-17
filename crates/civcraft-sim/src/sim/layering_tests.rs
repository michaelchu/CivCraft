//! Keeps the simulation subsystem folders in a fixed order (B5).
//!
//! `ORDER` lists the folders lowest first. A folder may name what sits at or
//! below its own rank; naming something higher is a back edge and needs a
//! `BACK_EDGES` entry that says why. Removing an edge makes its entry stale,
//! and a stale entry fails `back_edges_are_all_in_use`, so the table only
//! shrinks. This is the in-crate counterpart of the crate-level scanner in
//! `src/layering_tests.rs`; `docs/SIMULATION_STATE.md` ("Simulation folder
//! order") describes the order.
//!
//! What counts as a reference: a name spelled `crate::sim::NAME`, or
//! `super::...::NAME` with exactly the number of `super`s that reaches the sim
//! root or the file's group module (including the entries of a `use` list
//! after either). Names resolve through a table built from `sim.rs` itself:
//! each re-exported module maps to its folder, and each item `sim.rs`
//! re-exports maps to the folder of the module it comes from. Under a group
//! module, a child of that group wins over a sim-wide name, so
//! `agents::turn` is not the root `turn`. Vocabulary that `sim.rs` defines or
//! glob-imports (`Simulation`, `model::*`, `topology::*`, `crate::rules`) is
//! not tracked.
//!
//! Limit: this sees named paths only. Most coupling between folders goes
//! through `Simulation` methods and fields (`self.ai.*`, `ai_goto_unit`, ...),
//! which a path scan cannot attribute to a folder. Passing this test does not
//! mean a folder uses nothing above it; see `docs/SIM_SPLIT_PLAN.md`
//! (step 5) for that work.
//!
//! No group module (`agents.rs`, ...) globs the sim namespace any more, so
//! the compiler makes a leaf name a sibling as `super::sibling` and every
//! other sim-wide name as `crate::sim::NAME`. `GLOB_GROUPS` lists any file
//! that still globs an in-crate module (`use super::*;`, `use crate::sim::x::*;`
//! and the like; none today), and leaves never glob.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::sim::tests::source_scan::{
    blank_literals, is_test_file, production_text_keeping_lines, rust_files,
};

/// Nodes, lowest first. Folder nodes carry the folder's name; `events`,
/// `reports` and `root` are assigned by `NODE_OVERRIDES` or by sitting at the
/// sim root.
const ORDER: &[&str] = &[
    "state",
    "events",
    "unit",
    "mobility",
    "military",
    "environment",
    "finance",
    "science",
    "urban",
    "politics",
    "agents",
    "reports",
    "root",
];

/// Path prefixes under `src/sim` (no `.rs`) that belong to another node than
/// their folder; the longest prefix wins. `io` is split: its write-only sinks
/// are used by everything, while observation and saves read everything.
const NODE_OVERRIDES: &[(&str, &str)] = &[
    ("io", "reports"),
    ("io/lifecycle", "events"),
    ("io/military_observation", "events"),
    ("io/observation", "reports"),
    ("io/research_observation", "events"),
    ("io/save", "reports"),
    ("io/trace", "events"),
    ("presentation", "events"),
];

/// Root modules that keep their children in a folder but are not subsystem
/// folders: they sit at the root node (or their `NODE_OVERRIDES` node).
const ROOT_MODULE_FOLDERS: &[&str] = &[
    "agent_api",
    "client_views",
    "fixtures",
    "presentation",
    "tests",
    "turnless",
    "ui_review",
];

/// Group files (under `src/sim`) that still glob the sim namespace. Keep it
/// empty: a new glob would hide upward names from the compiler.
const GLOB_GROUPS: &[&str] = &[];

/// Known back edges: (from node, name as resolved, why it stays). The name is
/// the sim-wide name (`Government`, `escorts`) or a folder-qualified path
/// (`agents::turn`).
const BACK_EDGES: &[(&str, &str, &str)] = &[
    (
        "environment",
        "culture",
        "border radius comes from city culture; deferred: move city_culture_border_radius below environment",
    ),
    (
        "environment",
        "io::save",
        "ObservedCity serializes through the saved City layout; the save record types belong to io/save",
    ),
    (
        "mobility",
        "military::bombardment",
        "bombing runs and the shot at a passing unit need the one set of bombardment odds; the runs stay with the aircraft missions",
    ),
    (
        "mobility",
        "military::fight",
        "the same shots roll Civ III's 1024 parts, as a battle does",
    ),
    (
        "events",
        "client_views",
        "presentation views project events into the client view records; desktop-only",
    ),
];

fn sim_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sim")
}

fn rank(node: &str) -> usize {
    ORDER
        .iter()
        .position(|n| *n == node)
        .unwrap_or_else(|| panic!("node `{node}` is not in ORDER"))
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// What the scan needs to know about the tree.
struct Layout {
    /// Subsystem folders (root modules with a folder that are not root modules).
    groups: BTreeSet<String>,
    /// Children of each group: `.rs` stems and folders under it.
    children: BTreeMap<String, BTreeSet<String>>,
    /// Sim-wide names (modules and items `sim.rs` brings in) to their node.
    names: BTreeMap<String, String>,
}

impl Layout {
    fn load() -> Self {
        let sim = sim_dir();
        let mut groups = BTreeSet::new();
        let mut children = BTreeMap::new();
        for entry in fs::read_dir(&sim).unwrap() {
            let path = entry.unwrap().path();
            if !path.is_dir() {
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if ROOT_MODULE_FOLDERS.contains(&name.as_str()) {
                continue;
            }
            let kids = fs::read_dir(&path)
                .unwrap()
                .map(|e| {
                    let p = e.unwrap().path();
                    p.file_stem().unwrap().to_string_lossy().into_owned()
                })
                .collect();
            children.insert(name.clone(), kids);
            groups.insert(name);
        }
        let source =
            fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sim.rs")).unwrap();
        let mut layout = Layout {
            groups,
            children,
            names: BTreeMap::new(),
        };
        layout.names = layout.name_table(&source);
        layout
    }

    /// The node a file (path under `src/sim`, no `.rs`) belongs to.
    fn node_of(&self, path: &str) -> String {
        let best = NODE_OVERRIDES
            .iter()
            .filter(|(prefix, _)| {
                path == *prefix
                    || path
                        .strip_prefix(prefix)
                        .is_some_and(|r| r.starts_with('/'))
            })
            .max_by_key(|(prefix, _)| prefix.len());
        if let Some((_, node)) = best {
            return (*node).to_string();
        }
        let first = path.split('/').next().unwrap();
        if self.groups.contains(first) {
            first.to_string()
        } else {
            "root".to_string()
        }
    }

    /// Builds the sim-wide name table from the text of `sim.rs`.
    fn name_table(&self, sim_rs: &str) -> BTreeMap<String, String> {
        let text = blank_literals(sim_rs);
        let mut names = BTreeMap::new();
        let mut uses = Vec::new();
        for statement in text.split(';') {
            let words: Vec<&str> = statement.split_whitespace().collect();
            if let Some(at) = words.iter().position(|w| *w == "mod") {
                if let Some(name) = words.get(at + 1)
                    && at + 2 == words.len()
                {
                    names.insert((*name).to_string(), self.node_of(name));
                }
            } else if let Some(at) = words.iter().position(|w| *w == "use") {
                uses.push(words[at + 1..].join(" "));
            }
        }
        // Folder re-exports first (`use folder::module`), then items re-exported
        // from a module the table already knows (`use module::{A, B}`).
        let mut items = Vec::new();
        for path in uses {
            let mut parts = path.splitn(2, "::");
            let (Some(first), Some(rest)) = (parts.next(), parts.next()) else {
                continue;
            };
            if self.groups.contains(first) {
                for leaf in use_leaves(rest) {
                    let module = leaf.split("::").next().unwrap().to_string();
                    let node = self.node_of(&format!("{first}/{module}"));
                    names.insert(module, node);
                }
            } else {
                items.push((first.to_string(), rest.to_string()));
            }
        }
        for (module, rest) in items {
            let Some(node) = names.get(&module).cloned() else {
                continue;
            };
            for leaf in use_leaves(&rest) {
                let name = match leaf.split_once(" as ") {
                    Some((_, alias)) => alias.to_string(),
                    None => leaf.rsplit("::").next().unwrap().to_string(),
                };
                if name != "*" && name != "self" {
                    names.entry(name).or_insert_with(|| node.clone());
                }
            }
        }
        names
    }

    /// Named references from a production file at `path` (under `src/sim`,
    /// no `.rs`) to sim-wide names: (line, name, node).
    fn references(&self, path: &str, text: &str) -> Vec<(usize, String, String)> {
        let components: Vec<&str> = path.split('/').collect();
        let depth = components.len();
        let group = (depth >= 2 && self.groups.contains(components[0])).then_some(components[0]);
        let c: Vec<char> = text.chars().collect();
        let mut found = Vec::new();
        let mut i = 0;
        while i < c.len() {
            let starts_path = i == 0 || !(is_ident(c[i - 1]) || c[i - 1] == ':');
            if !starts_path {
                i += 1;
                continue;
            }
            let start = i;
            let landing = if starts_with(&c, i, "crate::sim::") {
                i += "crate::sim::".len();
                Some(None)
            } else if starts_with(&c, i, "super::") {
                let mut supers = 0;
                while starts_with(&c, i, "super::") {
                    supers += 1;
                    i += "super::".len();
                }
                if supers == depth {
                    Some(None)
                } else if supers + 1 == depth && group.is_some() {
                    Some(group)
                } else {
                    None
                }
            } else {
                None
            };
            let Some(landing) = landing else {
                i = start + 1;
                continue;
            };
            let before: String = c[..start].iter().collect();
            if before.trim_end().ends_with("(in") {
                continue;
            }
            let line = c[..start].iter().filter(|ch| **ch == '\n').count() + 1;
            let entries = if c.get(i) == Some(&'{') {
                let end = matching_brace(&c, i);
                let list: String = c[i + 1..end].iter().collect();
                i = end;
                split_top_level(&list)
            } else {
                let mut end = i;
                while end < c.len() && (is_ident(c[end]) || c[end] == ':') {
                    end += 1;
                }
                let entry: String = c[i..end].iter().collect();
                i = end;
                vec![entry]
            };
            for entry in entries {
                if let Some((name, node)) = self.resolve(landing, &entry) {
                    found.push((line, name, node));
                }
            }
        }
        found
    }

    /// Resolves one path (`name`, `name::rest` or a `use` list entry) that
    /// starts at the sim root (`landing == None`) or at a group module.
    fn resolve(&self, landing: Option<&str>, entry: &str) -> Option<(String, String)> {
        let path = entry.split(" as ").next().unwrap_or(entry);
        let entry: String = path.chars().filter(|ch| !ch.is_whitespace()).collect();
        let mut segments = entry.split("::");
        let first = segments.next().filter(|s| !s.is_empty())?;
        if !first.chars().all(is_ident) || first == "self" || first == "super" {
            return None;
        }
        if let Some(group) = landing
            && self
                .children
                .get(group)
                .is_some_and(|kids| kids.contains(first))
        {
            return Some((first.to_string(), self.node_of(&format!("{group}/{first}"))));
        }
        if self.groups.contains(first) {
            return Some(
                match segments
                    .next()
                    .filter(|s| s.chars().all(is_ident) && !s.is_empty())
                {
                    Some(second) => (
                        format!("{first}::{second}"),
                        self.node_of(&format!("{first}/{second}")),
                    ),
                    None => (first.to_string(), self.node_of(first)),
                },
            );
        }
        let node = self.names.get(first)?;
        Some((first.to_string(), node.clone()))
    }
}

fn starts_with(c: &[char], at: usize, pattern: &str) -> bool {
    pattern
        .chars()
        .enumerate()
        .all(|(k, p)| c.get(at + k) == Some(&p))
}

fn matching_brace(c: &[char], open: usize) -> usize {
    let mut depth = 0;
    for (k, ch) in c.iter().enumerate().skip(open) {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return k;
                }
            }
            _ => {}
        }
    }
    c.len()
}

/// Splits a `use` list body at its top-level commas.
fn split_top_level(list: &str) -> Vec<String> {
    let (mut out, mut depth, mut current) = (Vec::new(), 0, String::new());
    for ch in list.chars() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    out.push(current);
    out.into_iter().filter(|e| !e.trim().is_empty()).collect()
}

/// The leaves of a `use` tail (`a`, `a::b`, `{a, b as c}`).
fn use_leaves(rest: &str) -> Vec<String> {
    let rest = rest.trim();
    let body = rest
        .strip_prefix('{')
        .and_then(|r| r.strip_suffix('}'))
        .unwrap_or(rest);
    split_top_level(body)
        .into_iter()
        .map(|leaf| leaf.trim().to_string())
        .collect()
}

/// Production files under `src/sim` outside the root node, with their path
/// (no `.rs`) and text.
fn scanned_files(layout: &Layout) -> Vec<(String, String)> {
    let sim = sim_dir();
    let mut files = Vec::new();
    rust_files(&sim, &mut files);
    let mut out = Vec::new();
    for path in files {
        let relative = path.strip_prefix(&sim).unwrap();
        if is_test_file(relative) {
            continue;
        }
        let name = relative
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches(".rs")
            .to_string();
        if layout.node_of(&name) == "root" {
            continue;
        }
        let text = production_text_keeping_lines(&fs::read_to_string(&path).unwrap());
        out.push((name, text));
    }
    for group in &layout.groups {
        let text = production_text_keeping_lines(
            &fs::read_to_string(sim.join(format!("{group}.rs"))).unwrap(),
        );
        out.push((group.clone(), text));
    }
    out.push((
        "presentation".to_string(),
        production_text_keeping_lines(&fs::read_to_string(sim.join("presentation.rs")).unwrap()),
    ));
    out.sort();
    out
}

/// Every upward edge: (from node, name) to (target node, sample locations).
fn back_edges(layout: &Layout) -> BTreeMap<(String, String), (String, Vec<String>)> {
    let mut edges: BTreeMap<(String, String), (String, Vec<String>)> = BTreeMap::new();
    for (path, text) in scanned_files(layout) {
        let from = layout.node_of(&path);
        for (line, name, node) in layout.references(&path, &text) {
            if rank(&node) > rank(&from) {
                let entry = edges
                    .entry((from.clone(), name))
                    .or_insert_with(|| (node.clone(), Vec::new()));
                entry.1.push(format!("{path}.rs:{line}"));
            }
        }
    }
    edges
}

#[test]
fn sim_folders_only_depend_downward() {
    let layout = Layout::load();
    let edges = back_edges(&layout);
    assert!(
        layout.names.len() > 100,
        "the name table should hold the sim.rs re-exports"
    );
    let failures: Vec<String> = edges
        .iter()
        .filter(|((from, name), _)| !BACK_EDGES.iter().any(|(f, n, _)| f == from && n == name))
        .map(|((from, name), (to, samples))| {
            let shown: Vec<_> = samples.iter().take(3).cloned().collect();
            format!(
                "{from} -> {to} via `{name}` ({} uses): {}",
                samples.len(),
                shown.join(", ")
            )
        })
        .collect();
    assert!(
        failures.is_empty(),
        "a sim folder names something above it in ORDER; move the code down, \
         or for a deliberate exception add a BACK_EDGES entry with the reason:\n{}",
        failures.join("\n")
    );
}

#[test]
fn back_edges_are_all_in_use() {
    let layout = Layout::load();
    let edges = back_edges(&layout);
    let stale: Vec<_> = BACK_EDGES
        .iter()
        .filter(|(from, name, _)| !edges.contains_key(&(from.to_string(), name.to_string())))
        .map(|(from, name, _)| format!("({from}, {name})"))
        .collect();
    assert!(stale.is_empty(), "stale BACK_EDGES entries: {stale:?}");
    let mut seen = BTreeSet::new();
    for (from, name, why) in BACK_EDGES {
        assert!(
            seen.insert((from, name)),
            "duplicate entry ({from}, {name})"
        );
        assert!(!why.trim().is_empty(), "({from}, {name}) needs a reason");
    }
}

#[test]
fn every_sim_folder_is_ranked() {
    let layout = Layout::load();
    for group in &layout.groups {
        let node = layout.node_of(group);
        assert!(
            ORDER.contains(&node.as_str()),
            "folder `{group}` has no rank: add it to ORDER (or NODE_OVERRIDES)"
        );
    }
    for (prefix, node) in NODE_OVERRIDES {
        assert!(
            ORDER.contains(node),
            "override target `{node}` is not in ORDER"
        );
        let path = sim_dir().join(prefix);
        assert!(
            path.is_dir() || path.with_extension("rs").is_file(),
            "override `{prefix}` names no file or folder"
        );
    }
    for node in ORDER {
        let virtual_node =
            *node == "root" || NODE_OVERRIDES.iter().any(|(_, target)| target == node);
        assert!(
            virtual_node || layout.groups.contains(*node),
            "ORDER node `{node}` is neither a folder nor an override target"
        );
    }
    for folder in ROOT_MODULE_FOLDERS {
        assert!(
            sim_dir().join(folder).is_dir(),
            "ROOT_MODULE_FOLDERS entry `{folder}` has no folder"
        );
    }
}

/// The wildcard imports of in-crate modules in `text`: any `use` rooted at
/// `super`, `crate` or `self` that ends a lowercase (module) segment with
/// `::*`, at any depth and inside `{...}` groups. A glob over an enum's
/// variants (`use Mission::*;`, uppercase segment) and globs of other crates
/// are allowed.
fn module_globs(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for statement in text.split(';') {
        let compact: String = statement.chars().filter(|c| !c.is_whitespace()).collect();
        let Some(start) = compact.rfind("use") else {
            continue;
        };
        let used = &compact[start + 3..];
        let root = used.trim_start_matches("::");
        if !["super::", "crate::", "self::"]
            .iter()
            .any(|prefix| root.starts_with(prefix))
        {
            continue;
        }
        for (at, _) in used.match_indices("::*") {
            let before = &used[..at];
            let segment = before.rsplit([':', '{', ',']).next().unwrap_or("");
            if segment
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase())
            {
                found.push(used.to_string());
            }
        }
    }
    found
}

#[test]
fn module_glob_detection_covers_nested_and_grouped_forms() {
    for flagged in [
        "use super::*;",
        "use super::super::*;",
        "use crate::sim::*;",
        "use crate::sim::urban::*;",
        "pub(in crate::sim) use self::cities::*;",
        "use crate::sim::{\n    Unit,\n    military::*,\n};",
    ] {
        assert!(!module_globs(flagged).is_empty(), "missed {flagged}");
    }
    for allowed in [
        "use EspionageMission::*;",
        "use crate::sim::Production::*;",
        "use std::collections::*;",
        "use crate::sim::{Unit, City};",
        "fn f() { let x = a::b; }",
    ] {
        assert!(module_globs(allowed).is_empty(), "flagged {allowed}");
    }
}

#[test]
fn sim_namespace_globs_are_listed() {
    let layout = Layout::load();
    let mut globbing = BTreeSet::new();
    for (path, text) in scanned_files(&layout) {
        if !module_globs(&text).is_empty() {
            globbing.insert(format!("{path}.rs"));
        }
    }
    let listed: BTreeSet<String> = GLOB_GROUPS.iter().map(|g| (*g).to_string()).collect();
    let unlisted: Vec<_> = globbing.difference(&listed).collect();
    assert!(
        unlisted.is_empty(),
        "these files glob the sim namespace; name what they use instead: {unlisted:?}"
    );
    let stale: Vec<_> = listed.difference(&globbing).collect();
    assert!(stale.is_empty(), "stale GLOB_GROUPS entries: {stale:?}");
}

#[test]
fn the_folder_scanner_reads_what_it_claims_to() {
    let layout = Layout::load();
    for (name, node) in [
        ("EspionageMission", "politics"),
        ("trace", "events"),
        ("save", "reports"),
        ("observation", "reports"),
        ("VisualEvent", "events"),
        ("turn", "root"),
        ("advisors", "agents"),
        ("guards", "agents"),
    ] {
        assert_eq!(
            layout.names.get(name).map(String::as_str),
            Some(node),
            "name table entry for {name}"
        );
    }
    let source = "\
// super::guards::GuardTarget in a comment
use super::guards::GuardTarget;
use super::movement::step;
const TEXT: &str = \"super::super::EspionageMission\";
pub(in crate::sim::agents) fn f() {
    super::super::EspionageMission::Despotism;
    super::super::super::EspionageMission::Anarchy;
    crate::sim::turn::run();
    crate::sim::agents::turn::build_advice();
    crate::sim::io::observation::read();
    let x: crate::sim::trace::Event;
}
use crate::sim::{EspionageMission as G, trace::emit, self};
#[cfg(test)]
mod tests {
    use super::super::guards::Hidden;
}
";
    let text = production_text_keeping_lines(source);
    let found: Vec<(usize, &str, &str)> = layout
        .references("mobility/normal_paths", &text)
        .iter()
        .map(|(l, n, d)| (*l, leak(n), leak(d)))
        .collect();
    assert_eq!(
        found,
        vec![
            (2, "guards", "agents"),
            (3, "movement", "mobility"),
            (6, "EspionageMission", "politics"),
            (8, "turn", "root"),
            (9, "agents::turn", "agents"),
            (10, "io::observation", "reports"),
            (11, "trace", "events"),
            (13, "EspionageMission", "politics"),
            (13, "trace", "events"),
        ]
    );
    // Under a group, a child of that group wins over the sim-wide name; a
    // path that lands below the group (economy::observation) is not counted.
    let found = layout.references(
        "agents/guards",
        "use super::turn::x; super::observation::y;",
    );
    assert_eq!(
        found,
        vec![
            (1, "turn".to_string(), "agents".to_string()),
            (1, "observation".to_string(), "reports".to_string())
        ]
    );
    assert!(
        layout
            .references("finance/economy/city", "super::observation::read();")
            .is_empty()
    );
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// The calendar skips year zero at the BC/AD transition. Only the
/// calendar interprets the correction bit. Saves and imagined worlds copy it.
#[test]
fn calendar_correction_stays_out_of_gameplay_rules() {
    let root = sim_dir();
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    for file in files {
        let path = file.strip_prefix(&root).unwrap();
        if is_test_file(path)
            || matches!(
                path.to_string_lossy().replace('\\', "/").as_str(),
                "state/calendar.rs" | "io/save.rs" | "io/save/schema.rs" | "agent_api/imagined.rs"
            )
        {
            continue;
        }
        let source = fs::read_to_string(&file).unwrap();
        if source.contains("year_0_hack") {
            assert!(
                !production_text_keeping_lines(&source).contains("year_0_hack"),
                "{}: leave the year-zero correction to state::calendar",
                path.display()
            );
        }
    }
}
