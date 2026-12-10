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
//! The group modules (`agents.rs`, ...) still glob the sim namespace with
//! `use super::*;`, which is what lets a leaf write `super::NAME` for any
//! sim-wide name. `GLOB_GROUPS` lists the groups that still do; a group
//! without the glob gets compiler-enforced explicit paths, and leaves never
//! glob.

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
    "client_views",
    "fixtures",
    "presentation",
    "tests",
    "ui_review",
];

/// Group files (under `src/sim`) that still glob the sim namespace.
const GLOB_GROUPS: &[&str] = &[
    "agents.rs",
    "environment.rs",
    "finance.rs",
    "io.rs",
    "military.rs",
    "mobility.rs",
    "politics.rs",
    "science.rs",
    "state.rs",
    "unit.rs",
    "urban.rs",
];

/// Known back edges: (from node, name as resolved, why it stays). The name is
/// the sim-wide name (`Government`, `exploration`) or a folder-qualified path
/// (`agents::turn`).
const BACK_EDGES: &[(&str, &str, &str)] = &[
    (
        "environment",
        "TreatyMap",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "environment",
        "advisors",
        "ObservedCity keeps the AI city memo because the save layout carries it; needs its own save-format design (B5 follow-up 5)",
    ),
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
        "events",
        "client_views",
        "presentation views project events into the client view records; desktop-only",
    ),
    (
        "finance",
        "Government",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "finance",
        "GovernorSettings",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "finance",
        "Pact",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "military",
        "Government",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "military",
        "Pact",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "mobility",
        "Base",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "mobility",
        "Contamination",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "mobility",
        "Pact",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "mobility",
        "PillageTarget",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "mobility",
        "advisors",
        "aircraft_ai is AI code under mobility/aviation; removed by B5 step 8",
    ),
    (
        "mobility",
        "ai_traits",
        "aircraft_ai is AI code under mobility/aviation; removed by B5 step 8",
    ),
    (
        "mobility",
        "combat_rules",
        "combat rule tables sit in military/; removed by B5 step 4",
    ),
    (
        "mobility",
        "combat_win_chance",
        "combat rule tables sit in military/; removed by B5 step 4",
    ),
    (
        "mobility",
        "exploration",
        "path search queues live in agents/exploration; removed by B5 step 3",
    ),
    (
        "politics",
        "ai_strategy",
        "AI code outside agents/; deferred: move it into agents/ (B5 follow-up 5)",
    ),
    (
        "politics",
        "ai_traits",
        "AI code outside agents/; deferred: move it into agents/ (B5 follow-up 5)",
    ),
    (
        "science",
        "ai_strategy",
        "research reads AI strategy weights; deferred (B5 follow-up 5)",
    ),
    (
        "state",
        "Base",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "state",
        "Contamination",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "state",
        "Government",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "state",
        "PillageTarget",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "state",
        "action_rules",
        "unit models call the static action lookups; deferred: move unit_lookups into state (B5 follow-up 3)",
    ),
    (
        "state",
        "native_unit_rules",
        "static unit catalog sits in unit/; removed by B5 step 5",
    ),
    (
        "state",
        "pf_actions",
        "caches holds the movement cache; deferred: invert the caches (B5 follow-up 4)",
    ),
    (
        "state",
        "research",
        "caches holds the research cache; deferred: invert the caches (B5 follow-up 4)",
    ),
    (
        "state",
        "unit_catalog",
        "static unit catalog sits in unit/; removed by B5 step 5",
    ),
    (
        "state",
        "unit_rules",
        "static unit catalog sits in unit/; removed by B5 step 5",
    ),
    (
        "unit",
        "Base",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "unit",
        "Contamination",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "unit",
        "Government",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "unit",
        "POWER_FACTOR",
        "combat rule tables sit in military/; removed by B5 step 4",
    ),
    (
        "unit",
        "Pact",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "unit",
        "PillageTarget",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "unit",
        "combat_rules",
        "combat rule tables sit in military/; removed by B5 step 4",
    ),
    (
        "unit",
        "ferries",
        "unit creation registers a new ferry in the AI ferry memory; deferred (B5 follow-up 5)",
    ),
    (
        "unit",
        "movement_rules",
        "movement rule tables sit in mobility/; removed by B5 step 4",
    ),
    (
        "urban",
        "Government",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "urban",
        "Pact",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "urban",
        "VictoryKind",
        "shared type defined beside its rules; deferred: move it into state/model (B5 follow-up 2)",
    ),
    (
        "urban",
        "agents::turn",
        "city production asks the AI build advice; deferred (B5 follow-up 5)",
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

#[test]
fn sim_namespace_globs_are_listed() {
    let layout = Layout::load();
    let mut globbing = BTreeSet::new();
    for (path, text) in scanned_files(&layout) {
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("usesuper::*;") || compact.contains("usecrate::sim::*;") {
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
        ("Government", "politics"),
        ("trace", "events"),
        ("save", "reports"),
        ("observation", "reports"),
        ("VisualEvent", "events"),
        ("turn", "root"),
        ("advisors", "agents"),
        ("exploration", "agents"),
    ] {
        assert_eq!(
            layout.names.get(name).map(String::as_str),
            Some(node),
            "name table entry for {name}"
        );
    }
    let source = "\
// super::exploration::ExplorerQueue in a comment
use super::exploration::ExplorerQueue;
use super::movement::step;
const TEXT: &str = \"super::super::Government\";
pub(in crate::sim::agents) fn f() {
    super::super::Government::Despotism;
    super::super::super::Government::Anarchy;
    crate::sim::turn::run();
    crate::sim::agents::turn::build_advice();
    crate::sim::io::observation::read();
    let x: crate::sim::trace::Event;
}
use crate::sim::{Government as G, trace::emit, self};
#[cfg(test)]
mod tests {
    use super::super::exploration::Hidden;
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
            (2, "exploration", "agents"),
            (3, "movement", "mobility"),
            (6, "Government", "politics"),
            (8, "turn", "root"),
            (9, "agents::turn", "agents"),
            (10, "io::observation", "reports"),
            (11, "trace", "events"),
            (13, "Government", "politics"),
            (13, "trace", "events"),
        ]
    );
    // Under a group, a child of that group wins over the sim-wide name; a
    // path that lands below the group (economy::observation) is not counted.
    let found = layout.references(
        "agents/leaders",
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
