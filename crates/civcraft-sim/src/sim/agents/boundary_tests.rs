//! Keeps the computer players from writing world state directly.
//!
//! The AI (`agents/` plus the AI parts of governor layout, government advisor
//! and diplomacy) may read the whole world, but a change to players, cities,
//! units, tiles, diplomacy or goto orders has to go through a named rule method
//! owned by the rule modules (`set_goto_order`, `set_unit_state`,
//! `lower_trust`, `with_hypothetical_building`, ...). This is the in-crate form
//! of the step 5 boundary in `docs/SIM_SPLIT_PLAN.md`.
//!
//! The scan reads production source only: comments, literals, `#[cfg(test)]`
//! items and test files are skipped. It flags, on a `self`, `sim`, `game` or
//! `simulation` receiver, an assignment to a world field or anything under it,
//! a `&mut` borrow of one, and a call to a mutating collection or `GotoOrders`
//! method on one. State owned by the AI (`ai.*`, `caches`) and observation
//! (`trace`) are not world fields. A new violation fails the test; add it to
//! `ALLOWED` only when the write is deliberate, and say why next to it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::sim::tests::source_scan::{is_test_file, production_text_keeping_lines, rust_files};

/// `Simulation` fields that hold world state (everything but `ai`, `caches`,
/// `trace` and the fixed setup fields).
const WORLD_FIELDS: &[&str] = &[
    "players",
    "cities",
    "units",
    "tiles",
    "diplomacy",
    "goto_orders",
    "trade_routes",
    "completed_wonders",
    "built_units_for_human",
    "built_wonders_for_human",
    "built_improvements_for_human",
    "population_limits_for_human",
    "advances_gained_for_human",
    "order_threats",
    "human_build_preferences",
    "space_race",
    "nation_scores",
    "global_advances",
    "government_adoptions",
    "turn",
    "year",
    "year_0_hack",
    "random",
    "ids",
    "events",
    "notifications",
    "religion",
    "visual_events",
    "game_over",
    "game_result",
    "game_rules",
    "conquests",
    "outbreaks",
    "climate",
    "observed_map",
    "city_records",
    "recon_revealed_tiles",
    "governors",
    "volcanoes",
    "list_order",
    "founder_phase",
    "visibility_refresh",
];

/// Methods that change the value they are called on. `take` and `replace` are
/// left out because they are mostly iterator adapters on these paths.
const MUTATING_METHODS: &[&str] = &[
    "push",
    "push_back",
    "push_front",
    "insert",
    "remove",
    "retain",
    "retain_mut",
    "clear",
    "truncate",
    "drain",
    "extend",
    "extend_from_slice",
    "pop",
    "pop_back",
    "pop_front",
    "swap_remove",
    "swap",
    "sort",
    "sort_by",
    "sort_by_key",
    "sort_by_cached_key",
    "sort_unstable",
    "sort_unstable_by",
    "sort_unstable_by_key",
    "dedup",
    "resize",
    "append",
    "fill",
    "reverse",
    "get_mut",
    "iter_mut",
    "values_mut",
    "last_mut",
    "first_mut",
    "as_mut",
    "entry",
    "set",
    "cancel",
    "cancel_all",
    "begin_batch",
    "end_batch",
    "begin_planning",
    "end_planning",
];

/// Files outside `agents/` that are AI code, relative to `src/sim`.
const AI_FILES_OUTSIDE_AGENTS: &[&str] = &[
    "politics/government/advisor.rs",
    "politics/diplomacy/attitude.rs",
    "politics/diplomacy/needs.rs",
    "politics/diplomacy/trade_policy.rs",
    "politics/diplomacy/war_planning.rs",
];

/// Deliberate direct writes: (file under `src/sim`, text the flagged statement
/// must contain, why it stays).
const ALLOWED: &[(&str, &str, &str)] = &[];

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn skip_spaces(chars: &[char], mut at: usize) -> usize {
    while chars.get(at).is_some_and(|c| c.is_whitespace()) {
        at += 1;
    }
    at
}

/// Index just past the delimiter that closes the one at `at`.
fn skip_balanced(chars: &[char], at: usize) -> usize {
    let (open, close) = match chars[at] {
        '(' => ('(', ')'),
        '[' => ('[', ']'),
        _ => ('{', '}'),
    };
    let mut depth = 0;
    let mut i = at;
    while i < chars.len() {
        if chars[i] == open {
            depth += 1;
        } else if chars[i] == close {
            depth -= 1;
            if depth == 0 {
                return i + 1;
            }
        }
        i += 1;
    }
    chars.len()
}

fn read_ident(chars: &[char], at: usize) -> (String, usize) {
    let mut end = at;
    while chars.get(end).is_some_and(|c| is_ident(*c)) {
        end += 1;
    }
    (chars[at..end].iter().collect(), end)
}

/// True when an assignment operator (not a comparison or a closure arrow)
/// starts at `at`.
fn assignment_at(chars: &[char], at: usize) -> bool {
    let next = chars.get(at + 1).copied();
    match chars.get(at) {
        Some('=') => !matches!(next, Some('=' | '>')),
        Some('+' | '-' | '*' | '/' | '%' | '|' | '&' | '^') => next == Some('='),
        Some('<') => chars.get(at + 1) == Some(&'<') && chars.get(at + 2) == Some(&'='),
        Some('>') => chars.get(at + 1) == Some(&'>') && chars.get(at + 2) == Some(&'='),
        _ => false,
    }
}

struct Violation {
    line: usize,
    statement: String,
}

/// Every place the text assigns to, borrows mutably or calls a mutating method
/// on a world field of the simulation.
fn world_writes(text: &str) -> Vec<Violation> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !is_ident(chars[i]) || (i > 0 && (is_ident(chars[i - 1]) || chars[i - 1] == '.')) {
            i += 1;
            continue;
        }
        let (word, after_word) = read_ident(&chars, i);
        let start = i;
        i = after_word;
        if !matches!(word.as_str(), "self" | "sim" | "game" | "simulation") {
            continue;
        }
        let dot = skip_spaces(&chars, after_word);
        if chars.get(dot) != Some(&'.') {
            continue;
        }
        let field_at = skip_spaces(&chars, dot + 1);
        let (field, mut cursor) = read_ident(&chars, field_at);
        if !WORLD_FIELDS.contains(&field.as_str()) {
            continue;
        }
        // Walk the access chain: `.name`, `.name(args)`, `[index]`.
        let mut mutating_call = None;
        let mut last_was_call = false;
        loop {
            let next = skip_spaces(&chars, cursor);
            match chars.get(next) {
                Some('.') => {
                    let name_at = skip_spaces(&chars, next + 1);
                    let (name, after_name) = read_ident(&chars, name_at);
                    if name.is_empty() {
                        break;
                    }
                    cursor = after_name;
                    let paren = skip_spaces(&chars, cursor);
                    if chars.get(paren) == Some(&'(') {
                        if MUTATING_METHODS.contains(&name.as_str()) && mutating_call.is_none() {
                            mutating_call = Some(name);
                        }
                        cursor = skip_balanced(&chars, paren);
                        last_was_call = true;
                    } else {
                        last_was_call = false;
                    }
                }
                Some('[') => {
                    cursor = skip_balanced(&chars, next);
                    last_was_call = false;
                }
                _ => break,
            }
        }
        let borrowed = {
            let mut back = start;
            while back > 0 && chars[back - 1].is_whitespace() {
                back -= 1;
            }
            back >= 4
                && chars[back - 4..back].iter().collect::<String>() == "&mut"
                && !chars
                    .get(back.wrapping_sub(5))
                    .is_some_and(|c| is_ident(*c))
        };
        let assigned = !last_was_call && assignment_at(&chars, skip_spaces(&chars, cursor));
        if mutating_call.is_some() || assigned || borrowed {
            let statement: String = chars[start..cursor.min(chars.len())]
                .iter()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let prefix = if borrowed { "&mut " } else { "" };
            found.push(Violation {
                line: chars[..start].iter().filter(|c| **c == '\n').count() + 1,
                statement: format!("{prefix}{statement}"),
            });
        }
    }
    found
}

fn scanned_files(sim: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    rust_files(&sim.join("agents"), &mut files);
    files.extend(AI_FILES_OUTSIDE_AGENTS.iter().map(|file| sim.join(file)));
    files.retain(|path| !is_test_file(path.strip_prefix(sim).unwrap()));
    files.sort();
    files
}

#[test]
fn ai_code_does_not_write_world_state_directly() {
    let sim = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sim");
    let mut used = vec![false; ALLOWED.len()];
    let mut failures = Vec::new();
    let files = scanned_files(&sim);
    assert!(files.len() > 40, "the scan should reach the AI sources");
    for path in files {
        let relative = path
            .strip_prefix(&sim)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let text = production_text_keeping_lines(&fs::read_to_string(&path).unwrap());
        for violation in world_writes(&text) {
            let allowed = ALLOWED.iter().position(|(file, snippet, _)| {
                *file == relative && violation.statement.contains(snippet)
            });
            match allowed {
                Some(index) => used[index] = true,
                None => failures.push(format!(
                    "{relative}:{}: `{}`",
                    violation.line, violation.statement
                )),
            }
        }
    }
    assert!(
        failures.is_empty(),
        "the AI writes world state directly; add a rule method (see \
         docs/SIM_SPLIT_PLAN.md, \"Step 5 boundary\") or, for a deliberate \
         exception, an ALLOWED entry:\n{}",
        failures.join("\n")
    );
    let stale: Vec<_> = ALLOWED
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|((file, snippet, _), _)| format!("{file}: {snippet}"))
        .collect();
    assert!(stale.is_empty(), "stale ALLOWED entries: {stale:?}");
}

#[test]
fn the_scan_flags_each_kind_of_direct_write() {
    let cases = [
        "self.players[owner].gold -= 5;",
        "self.units.iter_mut().find(|u| u.id == id).unwrap().state = x;",
        "self.goto_orders.set(id, tile);",
        "let city = &mut self.cities[index];",
        "sim.diplomacy\n    .relations\n    .get_mut(&key)\n    .unwrap()\n    .offer = None;",
        "self.tiles[i].road = true;",
        "self.cities.push(city);",
    ];
    for case in cases {
        assert_eq!(world_writes(case).len(), 1, "should flag: {case}");
    }
    let reads = [
        "let gold = self.players[owner].gold;",
        "if self.players[owner].gold == 5 {}",
        "self.units.iter().filter(|u| u.id == id).count();",
        "self.goto_orders.get(id);",
        "self.ai.memory.ground_targets.insert(id, city);",
        "self.caches.clear();",
        "let city = &self.cities[index];",
        "self.cities.iter().take(2).count();",
        "self.trace.count_operation(\"x\", 1);",
    ];
    for case in reads {
        assert!(world_writes(case).is_empty(), "should not flag: {case}");
    }
}

/// The AI rates units through the shared `combat_rules::unit_rating` and its
/// `AI_POWER_DIVIDER` (Freeciv daiunit.h `POWER_DIVIDER`). A local divisor
/// constant or an inline `power * hp * firepower / divisor` copy would let
/// the AI estimate drift from the shared formula again (review DRY-8).
#[test]
fn ai_code_rates_units_through_the_shared_unit_rating() {
    let sim = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sim");
    let banned = [
        "ADVISOR_POWER_DIVIDER",
        "POWER_FACTOR * 3",
        "/ AI_POWER_DIVIDER",
    ];
    let mut failures = Vec::new();
    for path in scanned_files(&sim) {
        let relative = path.strip_prefix(&sim).unwrap().display().to_string();
        let text = production_text_keeping_lines(&fs::read_to_string(&path).unwrap());
        for (index, line) in text.lines().enumerate() {
            let squashed = line.split_whitespace().collect::<Vec<_>>().join(" ");
            for pattern in banned {
                if squashed.contains(pattern) {
                    failures.push(format!("{relative}:{}: {pattern}", index + 1));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "use combat_rules::unit_rating / AI_POWER_DIVIDER instead:\n{}",
        failures.join("\n")
    );
}
