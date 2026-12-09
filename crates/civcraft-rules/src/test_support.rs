//! Shared catalog-verification test helpers used by rules and simulation crates.

/// Check every `const NAME: Self = Self(N);` in `source` against the catalog
/// entry now at index N. `labels(N)` returns that entry's accepted spellings
/// (id, display name). Reordering a TOML catalog must fail here instead of
/// silently retargeting a hand-written index constant or persisted save value.
pub fn assert_index_constants_match_catalog(
    source: &str,
    labels: impl Fn(usize) -> Vec<String>,
    minimum: usize,
) {
    fn normalized(text: &str) -> String {
        text.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    }
    let mut checked = 0;
    for line in source.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed
            .strip_prefix("pub const ")
            .or_else(|| trimmed.strip_prefix("pub(crate) const "))
            .or_else(|| trimmed.strip_prefix("pub(super) const "))
        else {
            continue;
        };
        let Some((name, tail)) = rest.split_once(": Self = Self(") else {
            continue;
        };
        let Some(index) = tail
            .strip_suffix(");")
            .and_then(|n| n.parse::<usize>().ok())
        else {
            continue;
        };
        let spellings = labels(index);
        let expected = normalized(name);
        assert!(
            spellings.iter().any(|label| normalized(label) == expected),
            "{name} = Self({index}) but index {index} is {spellings:?}"
        );
        checked += 1;
    }
    assert!(checked >= minimum, "only checked {checked} constants");
}
