//! Civ III's own screen text, read from the install like its art: the labels of
//! `labels.txt` and the advisors' lines of `script.txt`.

use super::asset_error::{AssetError, AssetResult};
use super::media::MediaResolver;
use std::collections::HashMap;

/// The columns of the advisors' portrait sheets.
pub(super) const HAPPY: usize = 0;
const ANGRY: usize = 1;
pub(super) const SAD: usize = 2;
const SURPRISED: usize = 3;

pub(super) struct Line {
    pub(super) mood: usize,
    pub(super) words: String,
}

/// The Conquests copy of a text file, or the original game's.
pub(super) fn read(media: &MediaResolver, name: &str) -> AssetResult<String> {
    let path = match media.lookup(&format!("Conquests/Text/{name}"))? {
        Some(found) => found.path,
        None => media.resolve(&format!("Text/{name}"))?,
    };
    let bytes = std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
    Ok(bytes.into_iter().map(super::windows_1252).collect())
}

/// The entries listed under `#tag` in a labels file, up to the next blank line.
pub(super) fn labels(text: &str, tag: &str) -> Vec<String> {
    let heading = format!("#{tag}");
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != heading)
        .skip(1)
        .take_while(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// Every advisor line of a script file, by its tag.
pub(super) fn advice(text: &str) -> HashMap<String, Line> {
    let mut lines = HashMap::new();
    let mut rows = text.lines().map(str::trim).peekable();
    while let Some(row) = rows.next() {
        let Some(tag) = row.strip_prefix('#') else {
            continue;
        };
        let Some(speaker) = rows.next_if(|row| row.starts_with("#advisor ")) else {
            continue;
        };
        let mood = match speaker.split_whitespace().last() {
            Some("Angry") => ANGRY,
            Some("Sad") => SAD,
            Some("Surprised") => SURPRISED,
            _ => HAPPY,
        };
        let words: Vec<_> = std::iter::from_fn(|| {
            rows.next_if(|row| !row.is_empty() && !row.starts_with(['#', ';']))
        })
        .collect();
        if !words.is_empty() {
            let words = words.join(" ");
            lines.insert(tag.to_owned(), Line { mood, words });
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_of_labels_ends_at_a_blank_line() {
        let text = "#OTHER\r\nNo\r\n#SCREEN\r\nTitle\r\nLocal\r\n\r\nLater\r\n";
        assert_eq!(labels(text, "SCREEN"), ["Title", "Local"]);
    }

    #[test]
    fn advice_keeps_the_mood_and_the_words() {
        let text = "#NEEDMORE\r\n#advisor Trade Sad\r\nWe lack $RESOURCE0.\r\n\r\n#PLAIN\r\nx\r\n";
        let lines = advice(text);
        assert_eq!(lines["NEEDMORE"].mood, SAD);
        assert_eq!(lines["NEEDMORE"].words, "We lack $RESOURCE0.");
        assert!(!lines.contains_key("PLAIN"));
    }
}
