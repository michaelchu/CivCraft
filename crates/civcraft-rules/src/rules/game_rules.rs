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
    pub ai_defenders: usize,
    pub ai_attackers: usize,
    pub ai_settlers: usize,
    pub ai_workers: usize,
    pub ai_free_support: i32,
    pub ai_free_support_per_city: i32,
    /// The human's extra attack against barbarians, in percent.
    pub barbarian_attack_bonus: i32,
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
            Self::Chieftain => (2, 200, 0, 0, 0, 0, 0, 0, 600),
            Self::Warlord => (1, 120, 0, 0, 0, 0, 0, 0, 200),
            Self::Regent => (0, 100, 0, 0, 0, 0, 0, 0, 0),
            Self::Monarch => (0, 90, 2, 1, 0, 0, 4, 1, 0),
            Self::Emperor => (-1, 80, 4, 2, 0, 1, 8, 2, 0),
            Self::Demigod => (-1, 70, 6, 3, 1, 2, 12, 3, 0),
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
            barbarian_attack_bonus: barbarians,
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRules {
    pub difficulty: Difficulty,
    pub barbarians: Barbarians,
    pub aggression: Aggression,
    pub victories: Victories,
}
