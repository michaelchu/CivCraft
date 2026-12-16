//! The settings chosen when a campaign starts: difficulty, barbarian activity,
//! AI aggression and which victories are open.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    Chieftain,
    Warlord,
    #[default]
    Regent,
    Monarch,
    Emperor,
    Demigod,
    Deity,
    Sid,
}

/// One row of the Conquests difficulty table, restated relative to Regent.
#[derive(Clone, Copy, Debug)]
pub struct Handicaps {
    /// Citizens the human's cities keep content, compared with Regent.
    pub human_content: i32,
    /// AI production and research cost, in percent.
    pub ai_cost_percent: i32,
    /// Units a computer nation gets with its first city.
    pub ai_defenders: usize,
    pub ai_attackers: usize,
    pub ai_settlers: usize,
    pub ai_workers: usize,
    pub ai_free_support: i32,
    pub ai_free_support_per_city: i32,
    /// The human's attack and defense bonus against barbarians, in percent.
    /// Computer players fight them with Regent's.
    pub barbarian_combat_bonus: i32,
}

impl Difficulty {
    pub const ALL: [Self; 8] = [
        Self::Chieftain,
        Self::Warlord,
        Self::Regent,
        Self::Monarch,
        Self::Emperor,
        Self::Demigod,
        Self::Deity,
        Self::Sid,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Chieftain => "Chieftain",
            Self::Warlord => "Warlord",
            Self::Regent => "Regent",
            Self::Monarch => "Monarch",
            Self::Emperor => "Emperor",
            Self::Demigod => "Demigod",
            Self::Deity => "Deity",
            Self::Sid => "Sid",
        }
    }

    pub const fn handicaps(self) -> Handicaps {
        // content, cost, defenders, attackers, settlers, workers, support,
        // support per city, barbarian bonus
        let (content, cost, def, off, settlers, workers, support, per_city, barbarians) = match self
        {
            Self::Chieftain => (2, 200, 0, 0, 0, 0, 0, 0, 800),
            Self::Warlord => (1, 120, 0, 0, 0, 0, 0, 0, 400),
            Self::Regent => (0, 100, 0, 0, 0, 0, 0, 0, 200),
            Self::Monarch => (0, 90, 2, 1, 0, 0, 4, 1, 100),
            Self::Emperor => (-1, 80, 4, 2, 0, 1, 8, 2, 50),
            Self::Demigod => (-1, 70, 6, 3, 1, 2, 12, 3, 25),
            Self::Deity => (-1, 60, 8, 4, 1, 2, 16, 4, 0),
            Self::Sid => (-1, 40, 12, 6, 2, 4, 24, 8, 0),
        };
        Handicaps {
            human_content: content,
            ai_cost_percent: cost,
            ai_defenders: def,
            ai_attackers: off,
            ai_settlers: settlers,
            ai_workers: workers,
            ai_free_support: support,
            ai_free_support_per_city: per_city,
            barbarian_combat_bonus: barbarians,
        }
    }

    /// Conquests `DIFF` maximum government transition time: the longest
    /// anarchy a computer player sits through at this difficulty. The record
    /// holds 0 for Chieftain, Warlord and Regent, read as no limit, since a
    /// zero-turn AI anarchy would favour the AI most at the easiest levels.
    pub const fn ai_max_anarchy_turns(self) -> Option<i32> {
        match self {
            Self::Chieftain | Self::Warlord | Self::Regent => None,
            Self::Monarch => Some(4),
            Self::Emperor => Some(3),
            Self::Demigod | Self::Deity => Some(2),
            Self::Sid => Some(1),
        }
    }

    /// Conquests `DIFF` percentage of optimal cities for corruption/waste.
    pub const fn optimal_city_percent(self) -> i32 {
        match self {
            Self::Chieftain => 100,
            Self::Warlord => 95,
            Self::Regent => 90,
            Self::Monarch => 85,
            Self::Emperor => 80,
            Self::Demigod => 70,
            Self::Deity => 60,
            Self::Sid => 50,
        }
    }
}

/// One Conquests world size: a `WSIZ` record of conquests.biq, checked
/// against tests/fixtures/civ3_world_size_records.json.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Civ3WorldSize {
    pub name: &'static str,
    /// Optimal number of cities, the base of corruption and waste.
    pub optimal_cities: i32,
    pub tech_rate: i32,
    pub width: i32,
    pub height: i32,
    pub civilizations: usize,
    /// How far apart starting places on one landmass should be.
    pub start_distance: i32,
    /// Culture an empire needs for a cultural victory on this size. Not a
    /// `WSIZ` field: community figures adopted by the owner (see the culture
    /// design), kept beside the size record so one lookup serves both.
    pub empire_culture_target: i64,
}

impl Civ3WorldSize {
    /// WSIZ counts both parities. Only alternating columns exist in each row.
    pub const fn playable_width(self) -> i32 {
        self.width / 2
    }

    /// The `WSIZ` record whose playable area is closest to a map's tile
    /// count; a tie goes to the smaller size. Every size-keyed rule (tech rate,
    /// cultural victory target) reads the record through this one choice.
    pub fn closest_to_area(tiles: usize) -> &'static Civ3WorldSize {
        CIV3_WORLD_SIZES
            .iter()
            .min_by_key(|size| {
                (size.playable_width() as i64 * size.height as i64).abs_diff(tiles as i64)
            })
            .expect("world size table is not empty")
    }
}

/// `conquests.biq` RULE `defaultDifficultyLevel`
/// (tests/fixtures/civ3_rule_records.json): the difficulty whose percentage of
/// optimal cities every computer player uses.
pub const CIV3_DEFAULT_DIFFICULTY: Difficulty = Difficulty::Regent;

/// `conquests.biq` RULE `futureTechCost`
/// (tests/fixtures/civ3_rule_records.json): the base cost of a future
/// technology, scaled like an ordinary advance's cost.
pub const CIV3_FUTURE_TECH_COST: i32 = 400;

/// The five Conquests `WSIZ` records, smallest first.
pub const CIV3_WORLD_SIZES: [Civ3WorldSize; 5] = {
    const fn size(
        name: &'static str,
        optimal_cities: i32,
        tech_rate: i32,
        dimension: i32,
        civilizations: usize,
        start_distance: i32,
        empire_culture_target: i64,
    ) -> Civ3WorldSize {
        Civ3WorldSize {
            name,
            optimal_cities,
            tech_rate,
            width: dimension,
            height: dimension,
            civilizations,
            start_distance,
            empire_culture_target,
        }
    }
    [
        size("Tiny", 14, 160, 60, 4, 11, 60_000),
        size("Small", 17, 200, 80, 6, 11, 80_000),
        size("Standard", 20, 240, 100, 8, 12, 100_000),
        size("Large", 28, 320, 130, 12, 18, 130_000),
        size("Huge", 36, 400, 160, 16, 24, 160_000),
    ]
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Barbarians {
    None,
    Sedentary,
    #[default]
    Roaming,
    Restless,
    Raging,
}

impl Barbarians {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Sedentary,
        Self::Roaming,
        Self::Restless,
        Self::Raging,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "No Barbarians",
            Self::Sedentary => "Sedentary",
            Self::Roaming => "Roaming",
            Self::Restless => "Restless",
            Self::Raging => "Raging",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aggression {
    Least,
    Less,
    #[default]
    Normal,
    More,
    Most,
}

impl Aggression {
    pub const ALL: [Self; 5] = [
        Self::Least,
        Self::Less,
        Self::Normal,
        Self::More,
        Self::Most,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Least => "Least Aggressive",
            Self::Less => "Less Aggressive",
            Self::Normal => "Normal",
            Self::More => "More Aggressive",
            Self::Most => "Most Aggressive",
        }
    }

    /// How much more trust a computer civilization may still have in a rival
    /// and go to war anyway. Trust runs from -10000 to 10000.
    pub const fn war_trust_shift(self) -> i32 {
        match self {
            Self::Least => -7500,
            Self::Less => -6000,
            Self::Normal => 0,
            Self::More => 2000,
            Self::Most => 4000,
        }
    }

    /// Wars a computer civilization may already be fighting and still choose
    /// to start another.
    pub const fn extra_wars(self) -> usize {
        match self {
            Self::Least | Self::Less | Self::Normal => 0,
            Self::More => 1,
            Self::Most => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Victories {
    pub space_race: bool,
    pub culture: bool,
    pub conquest: bool,
    pub domination: bool,
    pub diplomatic: bool,
}

impl Default for Victories {
    fn default() -> Self {
        Self {
            space_race: true,
            culture: true,
            conquest: true,
            domination: true,
            diplomatic: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRules {
    pub difficulty: Difficulty,
    pub barbarians: Barbarians,
    pub aggression: Aggression,
    pub victories: Victories,
    /// "Allow Cultural Conversions": whether cities go over to another nation.
    #[serde(default = "allowed")]
    pub cultural_conversions: bool,
}

const fn allowed() -> bool {
    true
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            difficulty: Default::default(),
            barbarians: Default::default(),
            aggression: Default::default(),
            victories: Default::default(),
            cultural_conversions: allowed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The difficulty table restates the conquests.biq DIFF records
    /// (tests/fixtures/civ3_difficulty_records.json) relative to Regent.
    #[test]
    fn difficulties_follow_the_civ3_biq_records() {
        let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/civ3_difficulty_records.json"
        ))
        .unwrap();
        assert_eq!(records.len(), Difficulty::ALL.len());
        let regent = &records[Difficulty::Regent as usize];
        let int = |record: &serde_json::Value, field: &str| record[field].as_i64().unwrap() as i32;
        for (difficulty, record) in Difficulty::ALL.into_iter().zip(&records) {
            let name = difficulty.name();
            assert_eq!(record["name"], name);
            let handicaps = difficulty.handicaps();
            assert_eq!(
                handicaps.human_content,
                int(record, "content_citizens") - int(regent, "content_citizens"),
                "{name} content citizens"
            );
            assert_eq!(
                handicaps.ai_cost_percent,
                int(record, "cost_factor") * 100 / int(regent, "cost_factor"),
                "{name} cost factor"
            );
            let start = |field: &str| usize::try_from(int(record, field)).unwrap();
            assert_eq!(handicaps.ai_defenders, start("ai_defence_start"), "{name}");
            assert_eq!(handicaps.ai_attackers, start("ai_offence_start"), "{name}");
            assert_eq!(
                handicaps.ai_settlers,
                start("extra_start_settlers"),
                "{name}"
            );
            assert_eq!(handicaps.ai_workers, start("extra_start_workers"), "{name}");
            assert_eq!(
                handicaps.ai_free_support,
                int(record, "additional_free_support"),
                "{name}"
            );
            assert_eq!(
                handicaps.ai_free_support_per_city,
                int(record, "bonus_for_each_city"),
                "{name}"
            );
            assert_eq!(
                handicaps.barbarian_combat_bonus,
                int(record, "attack_barbarians_bonus"),
                "{name} barbarian bonus"
            );
            assert_eq!(
                difficulty.optimal_city_percent(),
                int(record, "percent_optimal"),
                "{name} optimal cities"
            );
            // Corruption leaves this scaling out because it changes nothing.
            assert_eq!(int(record, "corruption_percent"), 100, "{name}");
        }
    }

    #[test]
    fn rule_constants_follow_the_civ3_rule_record() {
        let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/civ3_rule_records.json"
        ))
        .unwrap();
        assert_eq!(
            CIV3_DEFAULT_DIFFICULTY as u64,
            records[0]["default_difficulty_level"].as_u64().unwrap()
        );
        assert_eq!(
            i64::from(CIV3_FUTURE_TECH_COST),
            records[0]["future_tech_cost"].as_i64().unwrap()
        );
    }

    #[test]
    fn the_closest_world_size_is_chosen_by_tile_count() {
        let name = |tiles| Civ3WorldSize::closest_to_area(tiles).name;
        // Civ III's 36x48 campaign preset (1,728 tiles) is nearest Tiny.
        assert_eq!(name(36 * 48), "Tiny");
        assert_eq!(name(30 * 60), "Tiny");
        // Midway between Tiny (1,800) and Small (3,200) the smaller wins.
        assert_eq!(name(2_500), "Tiny");
        assert_eq!(name(2_501), "Small");
        assert_eq!(name(50 * 100), "Standard");
        assert_eq!(name(65 * 130), "Large");
        assert_eq!(name(200 * 200), "Huge");
    }

    #[test]
    fn world_sizes_follow_the_civ3_biq_records() {
        let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/civ3_world_size_records.json"
        ))
        .unwrap();
        assert_eq!(records.len(), CIV3_WORLD_SIZES.len());
        for (record, size) in records.iter().zip(CIV3_WORLD_SIZES) {
            let int = |field: &str| record[field].as_i64().unwrap() as i32;
            assert_eq!(record["name"], size.name);
            assert_eq!(size.optimal_cities, int("optimal_number_of_cities"));
            assert_eq!(size.tech_rate, int("tech_rate"));
            assert_eq!((size.width, size.height), (int("width"), int("height")));
            assert_eq!(size.civilizations, int("number_of_civs") as usize);
            assert_eq!(size.start_distance, int("distance_between_civs"));
        }
    }
}
