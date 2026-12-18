//! Campaign notices in Civ III's words. A notice the sim tags with a
//! `script.txt` section is said with that section's text and its values put
//! in; any other, or one whose section the install lacks, keeps our wording.
//! The sections Civ III has an advisor speak as a popup of their own come up
//! as one here too (`NEWS_TAGS`), and so do a village's results, spoken by
//! the Domestic Advisor where their section names no advisor.

use std::borrow::Cow;

use super::advisor_popup::rows;
use super::script_text::Popup;
use crate::sim::{Notification, ScriptLine};

/// The tagged sections that come up as a popup, as in Civ III; every other
/// tagged section is a line among the turn's messages. The `GOODY_*`
/// popups are an owner decision (AGENTS.md, "Village tribes").
pub(in crate::client) const NEWS_TAGS: [&str; 69] = [
    "REVOLUTION",
    "GOODY_MONEY",
    "GOODY_MAPS",
    "GOODY_CITY",
    "GOODY_NOTHING",
    "GOODY_SETTLERS",
    "GOODY_MERCENARIES",
    "GOODY_BARBARIANS",
    "GOODY_TECH",
    "THEY_CAPTURE_CITY_GOLD",
    "CITY_LOST_WITH_WONDER",
    "THEY_DESTROY_CITY_GOLD",
    "THEY_RAZE_CITY_GOLD",
    "CITY_RAZED_WITH_WONDER",
    "MILITARYALLIANCEOURWAR",
    "MUTUALPROTECTIONOURWAR",
    "OURNUKEFAILED",
    "THEIRNUKEFAILEDBYUS",
    "THEIRNUKEFAILEDBYOTHERS",
    "NOSUPPORT",
    "MAINTSHORT",
    "HAVE_RESOURCE",
    "HAVE_RESOURCE_NO_UNIT",
    "HAVE_LUXURY",
    "SUMMARY_LOW_TREASURY",
    "SUMMARY_NEW_SMALL_WONDER",
    "SUMMARY_GOLDEN_AGE",
    "COLONY_BARBS",
    "COLONY_CIV",
    "GOODDISAPPEARED",
    "GOODAPPEARED",
    "NODIPLOMACY",
    "BARBARIAN_CAPTURE_CITY_PRODUCTION",
    "BARBARIAN_CAPTURE_CITY_POPULATION",
    "BARBARIAN_CAPTURE_CITY_GOLD",
    "BARBARIAN_DESTROY_WALLS",
    "THEY_CONVERT_CITY",
    "THEY_CONVERT_CITY_WITH_WONDER",
    "THEY_REFUSED_TO_CONVERT_CITY",
    "SUMMARY_END_GOLDEN_AGE",
    "SUMMARY_SCIENCE_AGE",
    "SUMMARY_END_SCIENCE_AGE",
    // Other nations' moves against us, and world events.
    "MILITARYALLIANCEAGAINSTUS",
    "MILITARYALLIANCEWARONUS",
    "MUTUALPROTECTIONWARONUS",
    "TRADEEMBARGO",
    "TRADEEMBARGOENDS",
    "CIV_DESTROYED_BY_PLAYER",
    "VERBOSE_CIV_DESTROYED",
    "VERBOSE_CIV_DESTROYED_BY_CIV",
    "WONDERPRODUCE",
    "WONDERCHANGE",
    // Resources, borders, barbarians and resistance at home.
    "LOSTGOOD",
    "CULTUREBORDEROVER",
    "SUMMARY_BARBARIAN_EXPLOSION_CITY",
    "RESISTERS",
    // Refused orders (`move_refusal`, `found_city`).
    "ALREADYMOVED",
    "NONCOMBATANT",
    "NOTAMPHIB",
    "COMBATCONQUER",
    "NOALLIANCE_AGGRESSION",
    "SETTLEMENTTOONEAR",
    // Civ III has an advisor speak these too; they were once only lines.
    "LOSTSPACESHIP",
    "DESTROYEDSPACESHIP",
    "SUMMARY_THEIR_SPACESHIP_PART",
    "SUMMARY_WONDER_OBSOLETE",
    "CULTUREBORDERVERBOSE",
    "SUMMARY_TRAVELERS_REPORT",
    "SUMMARY_THEY_DECLARE_WAR_ON_US",
];

/// Whether `notice` comes up as an advisor's popup.
pub(in crate::client) fn is_news(notice: &Notification) -> bool {
    notice
        .script
        .as_ref()
        .is_some_and(|line| popup_enabled(&line.tag, true))
}

pub(in crate::client) fn popup_enabled(tag: &str, show_wonder_starts: bool) -> bool {
    NEWS_TAGS.contains(&tag) && (show_wonder_starts || tag != "SUMMARY_TRAVELERS_REPORT")
}

/// Tags for an enemy taking, razing, or converting one of our cities.
pub(in crate::client) fn is_city_loss_tag(tag: &str) -> bool {
    matches!(
        tag,
        "THEY_CAPTURE_CITY_GOLD"
            | "CITY_LOST_WITH_WONDER"
            | "THEY_DESTROY_CITY_GOLD"
            | "THEY_RAZE_CITY_GOLD"
            | "CITY_RAZED_WITH_WONDER"
            | "BARBARIAN_CAPTURE_CITY_PRODUCTION"
            | "BARBARIAN_CAPTURE_CITY_POPULATION"
            | "BARBARIAN_CAPTURE_CITY_GOLD"
            | "THEY_CONVERT_CITY"
            | "THEY_CONVERT_CITY_WITH_WONDER"
    )
}

/// Tags for a razed city, which supersede a capture notice for the same city.
pub(in crate::client) fn is_city_raze_tag(tag: &str) -> bool {
    matches!(tag, "THEY_RAZE_CITY_GOLD" | "CITY_RAZED_WITH_WONDER")
}

/// Tags for a non-razed capture notice that a same-turn raze supersedes.
pub(in crate::client) fn is_city_capture_tag(tag: &str) -> bool {
    matches!(tag, "THEY_CAPTURE_CITY_GOLD" | "CITY_LOST_WITH_WONDER")
}

/// Immediate feedback to a player action (refused diplomacy or unit order).
pub(in crate::client) fn is_immediate_feedback_tag(tag: &str) -> bool {
    matches!(
        tag,
        "NODIPLOMACY"
            | "ALREADYMOVED"
            | "NONCOMBATANT"
            | "NOTAMPHIB"
            | "COMBATCONQUER"
            | "NOALLIANCE_AGGRESSION"
            | "SETTLEMENTTOONEAR"
    )
}

/// Tags for another civilization declaring war on us.
pub(in crate::client) fn is_war_declaration_tag(tag: &str) -> bool {
    matches!(
        tag,
        "SUMMARY_THEY_DECLARE_WAR_ON_US"
            | "MILITARYALLIANCEWARONUS"
            | "MUTUALPROTECTIONWARONUS"
            | "MILITARYALLIANCEAGAINSTUS"
    )
}

/// Urgent military and diplomatic news that should surface ahead of domestic
/// popups such as celebrations, city notices, production, and research.
pub(in crate::client) fn is_urgent_news_tag(tag: &str) -> bool {
    is_city_loss_tag(tag)
        || is_immediate_feedback_tag(tag)
        || is_war_declaration_tag(tag)
        || matches!(
            tag,
            "CIV_DESTROYED_BY_PLAYER" | "VERBOSE_CIV_DESTROYED" | "VERBOSE_CIV_DESTROYED_BY_CIV"
        )
}

/// Picks each `$<#n:one:many>` by `$NUMn`, as in `$NUM0 $<#0:shield:shields>`.
pub(in crate::client) fn plurals(words: &str, line: &ScriptLine) -> String {
    let mut text = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(start) = rest.find("$<#") {
        text.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        let Some(end) = after.find('>') else {
            text.push_str(&rest[start..]);
            return text;
        };
        let mut parts = after[..end].split(':');
        let number = parts.next().unwrap_or_default();
        let (one, many) = (
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        );
        let count = line
            .values
            .iter()
            .find(|(name, _)| *name == format!("$NUM{number}"))
            .and_then(|(_, value)| value.parse::<i64>().ok());
        text.push_str(if count == Some(1) { one } else { many });
        rest = &after[end + 1..];
    }
    text.push_str(rest);
    text
}

/// `popup`'s words for `line` on one line of text: its values put in, the
/// ruler addressed as `ruler`, and Civ III's breaks and emphasis dropped.
pub(in crate::client) fn script_words(popup: &Popup, line: &ScriptLine, ruler: &str) -> String {
    let mut words = plurals(&popup.words, line);
    // A value that ends a sentence with its own stop, "A.Smith's Trading
    // Co.", takes the place of the line's.
    for (name, value) in &line.values {
        if value.ends_with('.') {
            words = words.replace(&format!("{name}."), name);
        }
    }
    let mut values: Vec<(&str, &str)> = line
        .values
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    values.push(("$RULER_TITLE0", ruler));
    values.push(("$RULER_TITLE1", ruler));
    values.push(("$RULER_TITLE2", ruler));
    let link = values
        .iter()
        .find(|(name, _)| *name == "$LINK0")
        .map_or("", |(_, value)| *value);
    // Each row's pieces keep their own spacing, so that a linked word runs
    // into the stop after it; rows are joined by a space.
    rows(&words, &values, link)
        .iter()
        .map(|row| {
            row.spans
                .iter()
                .filter_map(|span| match span {
                    super::advisor_popup::Span::Words(words)
                    | super::advisor_popup::Span::Link(words) => Some(words.as_str()),
                    super::advisor_popup::Span::Pulldown => None,
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// An advisor's line on their own screen: `popup`'s words for `tag` with
/// `values` put in, and the mood its `#advisor` line names; or `ours` in
/// `mood` when the install lacks the section.
pub(in crate::client) fn advisor_says(
    popup: Option<&Popup>,
    tag: &str,
    ours: &str,
    values: &[(&str, String)],
    ruler: &str,
    mood: usize,
) -> (String, usize) {
    let line = ScriptLine {
        tag: tag.to_owned(),
        values: values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect(),
    };
    match popup.filter(|popup| !popup.words.is_empty()) {
        Some(popup) => {
            let said = popup.speaker.as_ref().map_or(mood, |speaker| speaker.mood);
            (script_words(popup, &line, ruler), said)
        }
        None => {
            let mut words = ours.to_owned();
            for (name, value) in values {
                words = words.replace(name, value);
            }
            (words, mood)
        }
    }
}

/// What `notice` says: Civ III's section when it has one in `script`, else
/// our own text.
pub(in crate::client) fn notice_words<'a>(
    script: impl Fn(&str) -> Option<&'a Popup>,
    notice: &'a Notification,
    ruler: &str,
) -> Cow<'a, str> {
    notice
        .script
        .as_ref()
        .and_then(|line| {
            let popup = script(&line.tag).filter(|popup| !popup.words.is_empty())?;
            Some(Cow::Owned(script_words(popup, line, ruler)))
        })
        .unwrap_or(Cow::Borrowed(notice.text.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_wonder_starts_preserves_completions_and_forced_changes() {
        assert!(popup_enabled("SUMMARY_TRAVELERS_REPORT", true));
        assert!(!popup_enabled("SUMMARY_TRAVELERS_REPORT", false));
        assert!(popup_enabled("WONDERPRODUCE", false));
        assert!(popup_enabled("WONDERCHANGE", false));
    }

    /// Whether an advisor speaks a line follows its `#advisor` flag in
    /// script.txt: a barbarian uprising does, a village ambush does not.
    #[test]
    fn popups_follow_the_advisor_flag_of_the_barbarian_lines() {
        assert!(NEWS_TAGS.contains(&"SUMMARY_BARBARIAN_EXPLOSION_CITY"));
        assert!(!NEWS_TAGS.contains(&"BARBARIAN_ATTACK"));
    }

    /// The colony lines and those of the Golden Age and Age of Science carry an `#advisor`.
    #[test]
    fn colony_and_golden_age_lines_are_advisor_popups() {
        for tag in [
            "COLONY_BARBS",
            "COLONY_CIV",
            "GOODDISAPPEARED",
            "GOODAPPEARED",
            "BARBARIAN_CAPTURE_CITY_PRODUCTION",
            "BARBARIAN_CAPTURE_CITY_POPULATION",
            "BARBARIAN_CAPTURE_CITY_GOLD",
            "SUMMARY_GOLDEN_AGE",
            "SUMMARY_END_GOLDEN_AGE",
            "SUMMARY_SCIENCE_AGE",
            "SUMMARY_END_SCIENCE_AGE",
        ] {
            assert!(NEWS_TAGS.contains(&tag), "{tag}");
        }
        // A new Leader is only a line among the messages.
        assert!(!NEWS_TAGS.contains(&"NEWMILLEADER"));
        assert!(!NEWS_TAGS.contains(&"NEWSCILEADER"));
    }

    #[test]
    fn an_advisor_without_the_section_says_ours_with_values() {
        let (words, mood) = advisor_says(
            None,
            "MISSING",
            "Rome is $HAPPY2.",
            &[("$HAPPY2", "unhappy".to_owned())],
            "Sire",
            2,
        );
        assert_eq!((words.as_str(), mood), ("Rome is unhappy.", 2));
    }

    fn line(tag: &str, values: &[(&str, &str)]) -> ScriptLine {
        ScriptLine {
            tag: tag.to_owned(),
            values: values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn a_count_of_one_takes_the_singular() {
        let words = "Our $UNIT0 has been converted into $NUM0 $<#0:shield:shields>.";
        let one = line("DISBANDSHIELDS", &[("$NUM0", "1")]);
        let five = line("DISBANDSHIELDS", &[("$NUM0", "5")]);
        assert_eq!(
            plurals(words, &one),
            "Our $UNIT0 has been converted into $NUM0 shield."
        );
        assert_eq!(
            plurals(words, &five),
            "Our $UNIT0 has been converted into $NUM0 shields."
        );
    }

    #[test]
    fn a_value_ending_in_a_stop_takes_the_place_of_the_lines() {
        let popup = Popup {
            words: "Completed $LINK0. Well done...".to_owned(),
            ..Popup::default()
        };
        let said = script_words(
            &popup,
            &line("WONDERPRODUCE", &[("$LINK0", "A.Smith's Trading Co.")]),
            "Sire",
        );
        assert_eq!(said, "Completed A.Smith's Trading Co. Well done...");
    }

    #[test]
    fn a_linked_word_runs_into_the_stop_after_it() {
        let popup = Popup {
            words: "This will make the citizens there $LINK<happy=GCON_Moods>. Good Work!"
                .to_owned(),
            ..Popup::default()
        };
        assert_eq!(
            script_words(&popup, &line("HAVE_LUXURY", &[]), "Sire"),
            "This will make the citizens there happy. Good Work!"
        );
    }

    #[test]
    fn a_section_is_said_on_one_line_with_its_values() {
        let popup = Popup {
            words: "Terrible news, $RULER_TITLE0! ^$CITY1 was captured by the [evil $CIVNOUN2!] \
                    ^They have stolen [$NUM0 gold] from its vaults."
                .to_owned(),
            ..Popup::default()
        };
        let captured = line(
            "THEY_CAPTURE_CITY_GOLD",
            &[("$CITY1", "Rome"), ("$CIVNOUN2", "Inca"), ("$NUM0", "30")],
        );
        assert_eq!(
            script_words(&popup, &captured, "Master"),
            "Terrible news, Master! Rome was captured by the evil Inca! \
             They have stolen 30 gold from its vaults."
        );
    }

    #[test]
    fn a_village_teaching_us_names_the_advance() {
        let popup = Popup {
            words: "The $BARBARIAN0 tribe has taught us ^^$LINK0.".to_owned(),
            ..Popup::default()
        };
        let taught = line(
            "GOODY_TECH",
            &[("$BARBARIAN0", "Goth"), ("$LINK0", "Bronze Working")],
        );
        assert_eq!(
            script_words(&popup, &taught, "Master"),
            "The Goth tribe has taught us Bronze Working."
        );
    }

    #[test]
    fn our_words_stand_without_the_section() {
        let mut notice = Notification {
            id: 1,
            turn: 1,
            category: Default::default(),
            priority: Default::default(),
            text: "Pollution appeared near Rome.".to_owned(),
            related_city: None,
            related_civilization: None,
            read: false,
            script: Some(line("POLLUTION", &[("$CITY0", "Rome")])),
        };
        let pollution = Popup {
            words: "Pollution strikes $CITY0.".to_owned(),
            ..Popup::default()
        };
        assert_eq!(
            notice_words(|_| None, &notice, ""),
            "Pollution appeared near Rome."
        );
        assert_eq!(
            notice_words(|_| Some(&pollution), &notice, ""),
            "Pollution strikes Rome."
        );
        notice.script = None;
        assert_eq!(
            notice_words(|_| Some(&pollution), &notice, ""),
            "Pollution appeared near Rome."
        );
    }
}
