//! Source-text helpers shared by the in-crate source scans
//! (`agents/boundary_tests.rs`, `layering_tests.rs`): blank comments and
//! literals, strip `#[cfg(test)]` items, and list the Rust files under a folder.

use std::fs;
use std::path::{Path, PathBuf};

/// Replaces comments and string and char literals with spaces, keeping
/// newlines, so delimiters and `crate::` inside them are not counted.
pub(in crate::sim) fn blank_literals(source: &str) -> String {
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

pub(in crate::sim) fn starts_with_at(chars: &[char], at: usize, pattern: &str) -> bool {
    pattern
        .chars()
        .enumerate()
        .all(|(k, p)| chars.get(at + k) == Some(&p))
}

/// Index just past the `#[...]` attribute that starts at `at`.
pub(in crate::sim) fn skip_attribute(chars: &[char], mut at: usize) -> usize {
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
pub(in crate::sim) fn skip_item(chars: &[char], mut at: usize) -> usize {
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

pub(in crate::sim) fn production_text_keeping_lines(source: &str) -> String {
    let chars: Vec<char> = blank_literals(source).chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if starts_with_at(&chars, i, "#[cfg(test)]") || starts_with_at(&chars, i, "#[cfg(all(test")
        {
            let from = i;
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
            // Keep line numbers: the skipped item leaves its newlines behind.
            out.extend(chars[from..i].iter().filter(|c| **c == '\n'));
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub(in crate::sim) fn is_test_file(relative: &Path) -> bool {
    relative.components().any(|part| {
        let name = part.as_os_str().to_string_lossy();
        let stem = name.trim_end_matches(".rs");
        stem == "tests" || stem == "test" || stem.ends_with("_tests") || stem.ends_with("_test")
    })
}

pub(in crate::sim) fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}
