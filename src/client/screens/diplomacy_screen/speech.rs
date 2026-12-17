//! Civ III's diplomacy dialogue, read from the game's own `diplomacy.txt`.
//!
//! Each `#TAG` holds lines laid out by civilization, relative strength and
//! mood, with `$` placeholders that the comments above the tag explain.

use crate::sim::Nation;
use std::collections::HashMap;

/// Civ III's civilization order in the file. One slot is unused.
const CIVILIZATIONS: [&str; 32] = [
    "rome",
    "egypt",
    "greece",
    "babylon",
    "germany",
    "russia",
    "china",
    "america",
    "japan",
    "france",
    "india",
    "persia",
    "aztecs",
    "zululand",
    "iroquois",
    "england",
    "mongols",
    "spain",
    "scandinavia",
    "ottomans",
    "celts",
    "arabia",
    "carthage",
    "korea",
    "sumeria",
    "hittites",
    "",
    "portugal",
    "netherlands",
    "byzantines",
    "inca",
    "maya",
];
/// Strength and mood levels, where a tag varies by them.
const LEVELS: usize = 3;

/// Who is speaking to whom, and how.
#[derive(Debug, Clone, Default)]
pub(crate) struct Speaker {
    pub(crate) civilization: Option<String>,
    pub(crate) them: Nation,
    pub(crate) us: Nation,
    /// 0 weaker than us, 1 a match, 2 stronger.
    pub(crate) power: usize,
    /// 0 friendly, 1 annoyed, 2 furious.
    pub(crate) mood: usize,
    /// Chooses among the variations; the same value gives the same line.
    pub(crate) pick: usize,
    /// What `$GIVE` names, and `$GET`.
    pub(crate) give: String,
    pub(crate) get: String,
    /// What `$CITY` names.
    pub(crate) city: String,
    /// Nation named in slot 5 of the three informed refusals.
    pub(crate) witness: Option<String>,
}

#[derive(Default)]
struct Tag {
    by_civilization: bool,
    by_power: bool,
    by_mood: bool,
    lines: Vec<String>,
    /// What the comments say each numbered placeholder stands for.
    slots: HashMap<u32, String>,
}

#[derive(Default)]
pub(crate) struct Speeches(HashMap<String, Tag>);

impl Speeches {
    pub(crate) fn parse(bytes: &[u8]) -> Self {
        let text: String = bytes.iter().map(|&byte| windows_1252(byte)).collect();
        let mut tags: HashMap<String, Tag> = HashMap::new();
        let mut current: Option<String> = None;
        let mut slots = HashMap::new();
        for line in text.lines().map(str::trim) {
            if let Some(comment) = line.strip_prefix(';') {
                if let Some((name, meaning)) = comment.split_once('=')
                    && let Some(number) = name.trim().strip_prefix('$').and_then(trailing_number)
                {
                    slots.insert(number, meaning.trim().to_owned());
                }
            } else if let Some(header) = line.strip_prefix('#') {
                if header.starts_with(|c: char| c.is_ascii_uppercase()) {
                    let name = header.to_owned();
                    let tag = Tag {
                        slots: std::mem::take(&mut slots),
                        ..Tag::default()
                    };
                    tags.insert(name.clone(), tag);
                    current = Some(name);
                } else if let Some(tag) = current.as_ref().and_then(|name| tags.get_mut(name))
                    && let Some((key, value)) = header.split_once(' ')
                {
                    match key {
                        "civ" => tag.by_civilization = value.trim() == "1",
                        "power" => tag.by_power = value.trim() == "1",
                        "mood" => tag.by_mood = value.trim() == "1",
                        _ => {}
                    }
                }
            } else if !line.is_empty()
                && let Some(tag) = current.as_ref().and_then(|name| tags.get_mut(name))
            {
                tag.lines.push(line.to_owned());
            }
        }
        Self(tags)
    }

    /// A line for `tag`, or `None` if the file has none that can be filled in.
    pub(crate) fn say(&self, tag: &str, speaker: &Speaker) -> Option<String> {
        let tag = self.0.get(tag)?;
        let civilizations = if tag.by_civilization {
            CIVILIZATIONS.len()
        } else {
            1
        };
        let powers = if tag.by_power { LEVELS } else { 1 };
        let moods = if tag.by_mood { LEVELS } else { 1 };
        let groups = civilizations * powers * moods;
        let (size, start) = if tag.lines.len() % groups == 0 && !tag.lines.is_empty() {
            let size = tag.lines.len() / groups;
            let civilization = if tag.by_civilization {
                let id = speaker.civilization.as_deref()?;
                CIVILIZATIONS.iter().position(|&known| known == id)?
            } else {
                0
            };
            let power = speaker.power.min(powers - 1);
            let mood = speaker.mood.min(moods - 1);
            (
                size,
                ((civilization * powers + power) * moods + mood) * size,
            )
        } else {
            // Not laid out as its header says: any line will do.
            (tag.lines.len(), 0)
        };
        (0..size).find_map(|step| {
            let line = &tag.lines[start + (speaker.pick % size + step) % size];
            fill(line.trim_matches('"'), &tag.slots, speaker)
        })
    }
}

/// `line` with its placeholders filled, or `None` if one cannot be.
fn fill(line: &str, slots: &HashMap<u32, String>, speaker: &Speaker) -> Option<String> {
    let mut filled = String::new();
    let mut rest = line;
    while let Some(at) = rest.find('$') {
        filled.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let letters = rest
            .find(|c: char| !c.is_ascii_uppercase())
            .unwrap_or(rest.len());
        let (kind, after) = rest.split_at(letters);
        let digits = after
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after.len());
        let (number, after) = after.split_at(digits);
        rest = after;
        let word = match kind {
            "AI" | "LEADER" | "LEADERNAME" => speaker.them.leader.as_str(),
            "PLAYER" | "PLAYERNAME" => speaker.us.leader.as_str(),
            "GIVE" => speaker.give.as_str(),
            "GET" if !speaker.get.is_empty() => speaker.get.as_str(),
            "CITY" => speaker.city.as_str(),
            "CIVNAME" if number == "5" && speaker.witness.is_some() => {
                speaker.witness.as_deref()?
            }
            "CIVNAME" | "CIVADJ" | "CIVNOUN" => {
                let meaning = slots.get(&number.parse().ok()?)?.to_ascii_lowercase();
                let nation = if meaning.starts_with("player") {
                    &speaker.us
                } else if meaning.starts_with("ai") {
                    &speaker.them
                } else {
                    return None;
                };
                if meaning.contains("noun") {
                    &nation.noun
                } else if meaning.contains("adj") {
                    &nation.adjective
                } else {
                    &nation.name
                }
            }
            _ => return None,
        };
        if word.is_empty() {
            return None;
        }
        filled.push_str(word);
    }
    filled.push_str(rest);
    Some(filled)
}

fn trailing_number(name: &str) -> Option<u32> {
    let digits = name.len() - name.chars().rev().take_while(char::is_ascii_digit).count();
    name[digits..].parse().ok()
}

pub(crate) fn windows_1252(byte: u8) -> char {
    match byte {
        0x85 => '…',
        0x91 | 0x92 => '\'',
        0x93 | 0x94 => '"',
        0x96 | 0x97 => '-',
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up text in the file's layout.
    fn sample() -> Speeches {
        let mut file = String::from(
            "; $PLAYER0 = player's name\r\n; $CIVADJ1 = AI's people (NOUN)\r\n\
             #HELLO\r\n#civ 0\r\n#power 0\r\n#mood 1\r\n#random 2\r\n\
             \"Warm one.\"\r\n\"Warm $PLAYER0 from the $CIVADJ1.\"\r\n\
             \"Cool one.\"\r\n\"Cool two.\"\r\n\
             \"Cold one.\"\r\n\"Cold two.\"\r\n\
             ; $CITY0 = a city\r\n#PLACE\r\n#civ 0\r\n#power 0\r\n#mood 0\r\n#random 2\r\n\
             \"Near $CITY0.\"\r\n\"Nowhere.\"\r\n\
             #OURS\r\n#civ 1\r\n#power 0\r\n#mood 0\r\n#random 1\r\n",
        );
        for civ in 0..32 {
            file.push_str(&format!("\"Civ {civ}.\"\r\n"));
        }
        Speeches::parse(file.as_bytes())
    }

    fn speaker(mood: usize, pick: usize) -> Speaker {
        Speaker {
            civilization: Some("egypt".to_owned()),
            them: Nation {
                noun: "Egyptians".to_owned(),
                ..Nation::default()
            },
            us: Nation {
                leader: "Caesar".to_owned(),
                ..Nation::default()
            },
            city: String::new(),
            witness: None,
            get: String::new(),
            power: 1,
            mood,
            pick,
            give: String::new(),
        }
    }

    #[test]
    fn informed_refusal_names_the_wronged_nation() {
        let mut who = speaker(0, 0);
        who.witness = Some("Persia".to_owned());
        assert_eq!(
            fill("Ask $CIVNAME5.", &HashMap::new(), &who).as_deref(),
            Some("Ask Persia.")
        );
    }

    #[test]
    fn mood_chooses_the_group_and_pick_the_line() {
        let say = |mood, pick| sample().say("HELLO", &speaker(mood, pick)).unwrap();
        assert_eq!(say(0, 0), "Warm one.");
        assert_eq!(say(1, 1), "Cool two.");
        assert_eq!(say(2, 4), "Cold one.");
    }

    #[test]
    fn placeholders_follow_the_comments() {
        let line = sample().say("HELLO", &speaker(0, 1)).unwrap();
        assert_eq!(line, "Warm Caesar from the Egyptians.");
    }

    #[test]
    fn a_line_we_cannot_fill_is_passed_over() {
        assert_eq!(sample().say("PLACE", &speaker(0, 0)).unwrap(), "Nowhere.");
    }

    #[test]
    fn each_civilization_has_its_own_line() {
        assert_eq!(sample().say("OURS", &speaker(0, 7)).unwrap(), "Civ 1.");
        assert_eq!(sample().say("MISSING", &speaker(0, 0)), None);
    }
}
