//! Civ III's own screen text, read from the install like its art: the labels of
//! `labels.txt` and the advisors' lines of `script.txt`.

use super::asset_error::{AssetError, AssetResult};
use super::media::MediaResolver;
use std::collections::HashMap;

/// The columns of the advisors' portrait sheets.
pub(in crate::client) const HAPPY: usize = 0;
pub(in crate::client) const ANGRY: usize = 1;
pub(in crate::client) const SAD: usize = 2;
const SURPRISED: usize = 3;

pub(in crate::client) struct Line {
    pub(in crate::client) mood: usize,
    pub(in crate::client) words: String,
}

/// The Conquests copy of a text file, or the original game's.
/// Cached by canonical path so repeated startup reads of `labels.txt`,
/// `script.txt`, and `PediaIcons.txt` only touch disk and decode once.
pub(in crate::client) fn read(media: &MediaResolver, name: &str) -> AssetResult<String> {
    use std::cell::RefCell;
    use std::path::PathBuf;
    thread_local! {
        static CACHE: RefCell<HashMap<PathBuf, String>> = RefCell::new(HashMap::new());
    }
    let path = match media.lookup(&format!("Conquests/Text/{name}"))? {
        Some(found) => found.path,
        None => media.resolve(&format!("Text/{name}"))?,
    };
    if let Some(cached) = CACHE.with(|cache| cache.borrow().get(&path).cloned()) {
        return Ok(cached);
    }
    let bytes = std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
    let text: String = bytes.into_iter().map(super::windows_1252).collect();
    CACHE.with(|cache| {
        cache.borrow_mut().insert(path, text.clone());
    });
    Ok(text)
}

/// Optional variant of [`read`] that returns `Ok(None)` when neither
/// `Conquests/Text/{name}` nor `Text/{name}` exists.
pub(in crate::client) fn read_optional(
    media: &MediaResolver,
    name: &str,
) -> AssetResult<Option<String>> {
    if media.lookup(&format!("Conquests/Text/{name}"))?.is_none()
        && media.lookup(&format!("Text/{name}"))?.is_none()
    {
        return Ok(None);
    }
    read(media, name).map(Some)
}

pub(in crate::client) type PediaSections = std::sync::Arc<HashMap<String, Vec<String>>>;

/// Civilization ids and the `PediaIcons.txt` race each one is filed under.
pub(in crate::client) const RACES: [(&str, &str); 31] = [
    ("america", "AMERICAN"),
    ("arabia", "ARABS"),
    ("aztecs", "AZTECS"),
    ("babylon", "BABYLON"),
    ("byzantines", "BYZANTINES"),
    ("carthage", "CARTHAGINIANS"),
    ("celts", "CELTS"),
    ("china", "CHINESE"),
    ("egypt", "EGYPTIANS"),
    ("england", "ENGLISH"),
    ("france", "FRENCH"),
    ("germany", "GERMANS"),
    ("greece", "GREEKS"),
    ("hittites", "HATTI"),
    ("inca", "INCANS"),
    ("india", "INDIAN"),
    ("iroquois", "IROQUOIS"),
    ("japan", "JAPANESE"),
    ("korea", "KOREANS"),
    ("maya", "MAYANS"),
    ("mongols", "MONGOLS"),
    ("netherlands", "DUTCH"),
    ("ottomans", "OTTOMANS"),
    ("persia", "PERSIAN"),
    ("portugal", "PORTUGAL"),
    ("rome", "ROMANS"),
    ("russia", "RUSSIAN"),
    ("scandinavia", "VIKINGS"),
    ("spain", "SPANISH"),
    ("sumeria", "SUMERIA"),
    ("zululand", "ZULU"),
];

/// Parsed `PediaIcons.txt` sections keyed by uppercased `#TAG`, mapping each
/// heading to its immediately following trimmed lines until the next `#` tag
/// or blank line. Cached by canonical path so startup screens do O(1) lookups
/// without re-reading or linearly rescanning `PediaIcons.txt`.
pub(in crate::client) fn pedia_sections(media: &MediaResolver) -> AssetResult<PediaSections> {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::sync::Arc;
    thread_local! {
        static CACHE: RefCell<HashMap<PathBuf, PediaSections>> = RefCell::new(HashMap::new());
    }
    let path = match media.lookup("Conquests/Text/PediaIcons.txt")? {
        Some(found) => found.path,
        None => media.resolve("Text/PediaIcons.txt")?,
    };
    if let Some(cached) = CACHE.with(|cache| cache.borrow().get(&path).cloned()) {
        return Ok(cached);
    }
    let text = read(media, "PediaIcons.txt")?;
    let mut sections: HashMap<String, Vec<String>> = HashMap::new();
    let mut current: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            current = None;
        } else if line.starts_with('#') {
            let key = line.to_ascii_uppercase();
            sections.entry(key.clone()).or_default();
            current = Some(key);
        } else if let Some(key) = &current
            && let Some(entries) = sections.get_mut(key)
        {
            entries.push(line.to_owned());
        }
    }
    let arc = Arc::new(sections);
    CACHE.with(|cache| {
        cache.borrow_mut().insert(path, arc.clone());
    });
    Ok(arc)
}

pub(in crate::client) fn pedia_sections_optional(
    media: &MediaResolver,
) -> AssetResult<Option<PediaSections>> {
    if media.lookup("Conquests/Text/PediaIcons.txt")?.is_none()
        && media.lookup("Text/PediaIcons.txt")?.is_none()
    {
        return Ok(None);
    }
    pedia_sections(media).map(Some)
}

/// The entries listed under `#tag` in a labels file, up to the next blank line.
pub(in crate::client) fn labels(text: &str, tag: &str) -> Vec<String> {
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
pub(in crate::client) fn advice(text: &str) -> HashMap<String, Line> {
    let mut lines = HashMap::new();
    let mut rows = text.lines().map(str::trim).peekable();
    while let Some(row) = rows.next() {
        let Some(tag) = row.strip_prefix('#') else {
            continue;
        };
        let Some(speaker) = rows.next_if(|row| row.starts_with("#advisor ")) else {
            continue;
        };
        let mood = mood(speaker.split_whitespace().nth(2));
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

/// Who speaks a popup: an advisor's name, such as `Science`, and the mood
/// they wear, as a column of their portrait sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::client) struct Speaker {
    pub(in crate::client) advisor: String,
    pub(in crate::client) mood: usize,
}

/// A popup of a script file: its caption, its words and the choices listed.
#[derive(Default)]
pub(in crate::client) struct Popup {
    pub(in crate::client) caption: String,
    /// The advisor of its `#advisor` line, if it has one.
    pub(in crate::client) speaker: Option<Speaker>,
    pub(in crate::client) words: String,
    pub(in crate::client) items: Vec<String>,
    /// The choice its `#active` line picks first.
    pub(in crate::client) active: Option<usize>,
    /// Lines after the first blank line, up to the next one. A few
    /// questions with no `#itemlist` (`MIMIMI`, `REALLYRETIRE`) put their
    /// answers there.
    pub(in crate::client) later: Vec<String>,
    /// Whether its `#map_center` line brings the view to the event.
    pub(in crate::client) map_center: bool,
}

/// The column of a mood word in an `#advisor` line; none or an unknown one is
/// the happy face.
fn mood(word: Option<&str>) -> usize {
    match word.map(str::to_ascii_lowercase).as_deref() {
        Some("angry") => ANGRY,
        Some("sad") => SAD,
        Some("surprised") => SURPRISED,
        _ => HAPPY,
    }
}

/// Every section of `text`, by tag.
pub(in crate::client) fn popups(text: &str) -> HashMap<String, Popup> {
    text.lines()
        .map(str::trim)
        .filter_map(|line| line.strip_prefix('#'))
        .filter(|tag| {
            !tag.is_empty()
                && tag
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        })
        .map(|tag| (tag.to_owned(), popup(text, tag)))
        .collect()
}

pub(in crate::client) fn popup(text: &str, tag: &str) -> Popup {
    let heading = format!("#{tag}");
    let mut popup = Popup::default();
    let mut words = Vec::new();
    let mut listing = false;
    for line in text
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != heading)
        .skip(1)
        .take_while(|line| !line.is_empty())
    {
        if let Some(caption) = line.strip_prefix("#caption ") {
            popup.caption = caption.to_owned();
        } else if let Some(speaker) = line.strip_prefix("#advisor ") {
            let mut words = speaker.split_whitespace();
            popup.speaker = words.next().map(|advisor| Speaker {
                advisor: advisor.to_owned(),
                mood: mood(words.next()),
            });
        } else if let Some(active) = line.strip_prefix("#active ") {
            popup.active = active.trim().parse().ok();
        } else if line == "#itemlist" {
            listing = true;
        } else if line.starts_with("#map_center") {
            popup.map_center = true;
        } else if line.starts_with(['#', ';']) {
            continue;
        } else if listing {
            popup.items.push(line.to_owned());
        } else {
            words.push(line);
        }
    }
    popup.words = words.join(" ");
    popup.later = text
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != heading)
        .skip(1)
        .skip_while(|line| !line.is_empty())
        .skip(1)
        .take_while(|line| !line.is_empty() && !line.starts_with('#'))
        .filter(|line| !line.starts_with(';'))
        .map(str::to_owned)
        .collect();
    popup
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
    fn a_popup_gives_its_caption_text_and_items() {
        let text = "#PICK\r\n#caption Kinds\r\n#text\r\nChoose one.\r\n\r\n\
                    #ASK\r\n#advisor Domestic\r\nSure?\r\n#itemlist\r\nAye.\r\nNay.\r\n\r\n";
        let pick = popup(text, "PICK");
        assert_eq!(
            (pick.caption.as_str(), pick.words.as_str()),
            ("Kinds", "Choose one.")
        );
        assert_eq!(popup(text, "ASK").items, ["Aye.", "Nay."]);
    }

    #[test]
    fn answers_after_a_blank_line_are_kept_apart() {
        let text = "#ASK\r\n#caption Hm\r\nReady?\r\n\r\nNo.\r\nYes.\r\n\r\n#NEXT\r\nOK\r\n";
        let ask = popup(text, "ASK");
        assert_eq!(
            (ask.words.as_str(), ask.later.clone()),
            ("Ready?", vec!["No.".to_owned(), "Yes.".to_owned()])
        );
        assert!(popup(text, "NEXT").later.is_empty());
    }

    #[test]
    fn a_popup_names_its_advisor_mood_and_first_choice() {
        let text = "#ASK\r\n#map_center 1\r\n#advisor Science Sad\r\n#text\r\nWhat now?\r\n\
                    #itemlist\r\nThis.\r\nThat.\r\n#active 1\r\n\r\n\
                    #PLAIN\r\n#advisor Domestic\r\nOK.\r\n";
        let ask = popup(text, "ASK");
        let speaker = ask.speaker.expect("an advisor speaks");
        assert_eq!((speaker.advisor.as_str(), speaker.mood), ("Science", SAD));
        assert_eq!((ask.words.as_str(), ask.active), ("What now?", Some(1)));
        assert_eq!(popup(text, "PLAIN").speaker.map(|s| s.mood), Some(HAPPY));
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
