//! Native civilization catalog. Stable IDs identify civilizations; names are display content.
//! catalog construction does not depend on imported RACE records.

use crate::rules::Tech;
use std::sync::OnceLock;

#[derive(Debug)]
pub struct Civilization {
    pub id: String,
    /// Display label; gameplay identity is the stable `id`.
    pub name: String,
    pub noun: String,
    #[allow(dead_code)] // Source-backed catalog metadata for future leader and UI text.
    pub adjective: String,
    pub leader: String,
    pub leader_gender: crate::rules::native::LeaderGender,
    pub cities: Vec<String>,
    pub city_art_style: u8,
    pub starting_techs: [Tech; 2],
    /// Conquests trait names, for the setup screen.
    pub traits: Vec<&'static str>,
    pub primary_color_index: u8,
    pub secondary_color_index: u8,
    /// Raw Conquests RACE CultureGroup index; separate from culture points.
    #[allow(dead_code)] // Kept as source metadata for city-style and culture rules.
    pub culture_group_index: i32,
}

fn parse_tech(name: &str, line: usize) -> Tech {
    Tech::all()
        .find(|&tech| tech.name() == name)
        .unwrap_or_else(|| panic!("unknown starting technology {name:?} on row {line}"))
}

fn parse_catalog() -> Vec<Civilization> {
    let mut result = Vec::new();
    for (index, native) in crate::rules::native::civilizations()
        .civilizations
        .iter()
        .enumerate()
    {
        result.push(Civilization {
            id: native.id.clone(),
            name: native.name.clone(),
            noun: native.noun.clone(),
            adjective: native.adjective.clone(),
            leader: native.leader.clone(),
            leader_gender: native.leader_gender,
            primary_color_index: native.primary_color_index,
            secondary_color_index: native.secondary_color_index,
            city_art_style: native.city_style,
            starting_techs: [
                parse_tech(&native.starting_techs[0], index + 1),
                parse_tech(&native.starting_techs[1], index + 1),
            ],
            culture_group_index: native.culture_group_index,
            traits: [
                (native.agricultural, "Agricultural"),
                (native.commercial, "Commercial"),
                (native.expansionist, "Expansionist"),
                (native.industrious, "Industrious"),
                (native.militaristic, "Militaristic"),
                (native.religious, "Religious"),
                (native.scientific, "Scientific"),
                (native.seafaring, "Seafaring"),
            ]
            .into_iter()
            .filter_map(|(has, name)| has.then_some(name))
            .collect(),
            cities: native.cities.clone(),
        });
    }
    assert_eq!(
        result.len(),
        31,
        "Conquests has 31 playable civilization records"
    );
    result
}

pub fn all() -> &'static [Civilization] {
    static CIVILIZATIONS: OnceLock<Vec<Civilization>> = OnceLock::new();
    CIVILIZATIONS.get_or_init(parse_catalog)
}

/// conquests.biq RACE `aggressionLevel`, from -2 to 2.
pub fn aggression(id: &str) -> i32 {
    match id {
        "germany" | "zululand" | "mongols" => 2,
        "rome" | "russia" | "japan" | "persia" | "aztecs" | "scandinavia" | "celts" | "arabia"
        | "hittites" => 1,
        "china" | "iroquois" | "carthage" | "korea" | "sumeria" => -1,
        "france" | "india" => -2,
        _ => 0,
    }
}

/// conquests.biq RACE "build often", one bit per governor category: offense,
/// defense, artillery, Settlers, Workers, ships, aircraft, growth, production,
/// happiness, science, wealth, trade, exploration and culture. No nation has
/// anything on its "build never" list.
pub fn build_often(id: &str) -> u32 {
    match id {
        "rome" => 387,
        "egypt" => 16768,
        "greece" => 21536,
        "babylon" => 1154,
        "germany" => 17409,
        "russia" => 1216,
        "china" => 1408,
        "america" => 16832,
        "japan" => 545,
        "france" => 20992,
        "india" => 22656,
        "persia" => 6145,
        "aztecs" => 8321,
        "zululand" => 1,
        "iroquois" => 4480,
        "england" => 22560,
        "mongols" => 257,
        "spain" => 28704,
        "scandinavia" => 33,
        "ottomans" => 516,
        "celts" => 16641,
        "arabia" => 16512,
        "carthage" => 160,
        "korea" => 6148,
        "sumeria" => 17408,
        "hittites" => 4097,
        "netherlands" => 290,
        "portugal" => 14368,
        "byzantines" => 21026,
        "inca" => 18449,
        "maya" => 16658,
        _ => 0,
    }
}

pub fn by_id(id: &str) -> Option<&'static Civilization> {
    all().iter().find(|civilization| civilization.id == id)
}

/// The civilizations a player asked for; `None` leaves a seat to the seed.
#[derive(Clone, Debug)]
pub struct RosterChoice {
    pub human: Option<&'static str>,
    /// Rival seats in turn order.
    pub rivals: Vec<Option<&'static str>>,
}

impl Default for RosterChoice {
    fn default() -> Self {
        Self {
            human: Some("rome"),
            rivals: Vec::new(),
        }
    }
}

/// Rome as the human civilization, with an AI roster that varies by world seed.
pub fn select_roster(seed: u64, slot_count: usize) -> Vec<&'static Civilization> {
    choose_roster(seed, slot_count, &RosterChoice::default())
}

/// Seats the chosen civilizations and fills the rest by world seed.
/// This uses a local SplitMix stream, so roster selection does not consume any
/// map-generation or gameplay random draws.
pub fn choose_roster(
    seed: u64,
    slot_count: usize,
    choice: &RosterChoice,
) -> Vec<&'static Civilization> {
    assert!((1..=16).contains(&slot_count));
    let named = |id: &str| by_id(id).expect("chosen civilization is in the catalog");
    let mut seats = vec![None; slot_count];
    let wanted = std::iter::once(choice.human).chain(choice.rivals.iter().copied());
    let mut taken: Vec<&str> = Vec::new();
    for (seat, id) in seats.iter_mut().zip(wanted) {
        // A civilization asked for twice keeps only its first seat.
        if let Some(id) = id.filter(|id| !taken.contains(id)) {
            taken.push(id);
            *seat = Some(named(id));
        }
    }
    let mut candidates = all()
        .iter()
        .filter(|civilization| !taken.contains(&civilization.id.as_str()))
        .collect::<Vec<_>>();
    let mut state = seed ^ 0x4356_3343_4956_5331;
    for index in (1..candidates.len()).rev() {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^= value >> 31;
        candidates.swap(index, (value as usize) % (index + 1));
    }
    let mut rest = candidates.into_iter();
    seats
        .into_iter()
        .map(|seat| seat.or_else(|| rest.next()).expect("31 civilizations"))
        .collect()
}

pub fn next_city_name(civilization_id: &str, occupied: impl Fn(&str) -> bool) -> Option<String> {
    let civilization = by_id(civilization_id)?;
    for name in &civilization.cities {
        if !occupied(name) {
            return Some(name.clone());
        }
    }
    for generation in 1.. {
        for name in &civilization.cities {
            let candidate = match generation {
                1 if name == "Tokyo" => "Neo-Tokyo".to_owned(),
                1 => format!("New {name}"),
                n => format!("New {name} {n}"),
            };
            if !occupied(&candidate) {
                return Some(candidate);
            }
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_civilizations_take_their_seats_and_the_rest_are_filled() {
        let roster = choose_roster(
            7,
            16,
            &RosterChoice {
                human: Some("japan"),
                rivals: vec![None, Some("rome"), Some("japan")],
            },
        );
        assert_eq!(roster[0].id, "japan");
        assert_eq!(roster[2].id, "rome");
        let unique: std::collections::HashSet<_> = roster.iter().map(|civ| &civ.id).collect();
        assert_eq!(unique.len(), 16);
    }

    #[test]
    fn conquests_civilization_catalog_covers_31_unique_source_races() {
        assert_eq!(all().len(), 31);
        for civilization in all() {
            assert!((0..=4).contains(&civilization.culture_group_index));
            assert!(!civilization.leader.is_empty());
            assert!(civilization.city_art_style < 5);
            assert!((civilization.primary_color_index as usize) < 32);
            assert!((civilization.secondary_color_index as usize) < 32);
            assert_eq!(
                civilization.cities.first().map(String::as_str),
                Some(match civilization.id.as_str() {
                    "rome" => "Rome",
                    "egypt" => "Thebes",
                    "greece" => "Athens",
                    "babylon" => "Babylon",
                    _ => civilization.cities[0].as_str(),
                })
            );
            assert_eq!(
                civilization
                    .cities
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len(),
                civilization.cities.len()
            );
        }
        assert_eq!(by_id("rome").unwrap().culture_group_index, 2);
    }

    #[test]
    fn native_toml_civilizations_match_the_legacy_extraction() {
        let native = crate::rules::native::civilizations();
        assert_eq!(native.civilizations.len(), all().len());
        for source in all() {
            let migrated = native
                .civilizations
                .iter()
                .find(|civilization| civilization.id == source.id)
                .unwrap_or_else(|| panic!("native TOML is missing {}", source.id));
            assert_eq!(migrated.name, source.name);
            assert_eq!(migrated.noun, source.noun);
            assert_eq!(migrated.adjective, source.adjective);
            assert_eq!(migrated.leader, source.leader);
            assert_eq!(migrated.primary_color_index, source.primary_color_index);
            assert_eq!(migrated.secondary_color_index, source.secondary_color_index);
            assert_eq!(migrated.city_style, source.city_art_style);
            assert_eq!(migrated.culture_group_index, source.culture_group_index);
            assert_eq!(migrated.cities, source.cities);
            assert_eq!(
                migrated.starting_techs,
                source
                    .starting_techs
                    .iter()
                    .map(|tech| tech.name().to_owned())
                    .collect::<Vec<_>>()
            );
            assert_eq!(migrated.starting_units.len(), 2);
            assert_eq!(migrated.starting_units[0].id, "Settler");
            assert_eq!(migrated.starting_units[0].count, 1);
            assert_eq!(migrated.starting_units[1].id, "Worker");
            assert_eq!(migrated.starting_units[1].count, 1);
        }
    }

    #[test]
    fn stable_ids_resolve_every_civilization_and_display_names_are_not_ids() {
        for civilization in all() {
            assert_eq!(by_id(&civilization.id).unwrap().name, civilization.name);
        }
        assert!(by_id("Crimson League").is_none());
        assert!(by_id("Iron Confederation").is_none());
        assert!(by_id("Americans").is_none());
    }

    #[test]
    fn map_roster_keeps_rome_and_is_seeded_without_changing_civ_count() {
        for count in [4, 6, 8, 12, 16] {
            let first = select_roster(42, count);
            assert_eq!(first.len(), count);
            assert_eq!(first[0].id, "rome");
            assert_eq!(
                first
                    .iter()
                    .map(|civ| civ.id.as_str())
                    .collect::<std::collections::HashSet<_>>()
                    .len(),
                count
            );
            assert_eq!(
                select_roster(42, count)
                    .iter()
                    .map(|civ| &civ.id)
                    .collect::<Vec<_>>(),
                first.iter().map(|civ| &civ.id).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn city_names_follow_source_order_and_overflow_without_duplicates() {
        assert_eq!(next_city_name("rome", |_| false).as_deref(), Some("Rome"));
        assert_eq!(
            next_city_name("rome", |name| name == "Rome" || name == "Veii").as_deref(),
            Some("Antium")
        );
        let cities = &by_id("rome").unwrap().cities;
        assert_eq!(
            next_city_name("rome", |name| cities.iter().any(|city| city == name)).as_deref(),
            Some("New Rome")
        );
        assert!(next_city_name("unknown", |_| false).is_none());
    }
}
