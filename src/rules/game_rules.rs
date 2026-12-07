//! The settings chosen when a campaign starts: difficulty, barbarian activity,
//! AI aggression and which victories are open.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Difficulty {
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
pub(crate) struct Handicaps {
    /// Citizens the human's cities keep content, compared with Regent.
    pub(crate) human_content: i32,
    /// AI production and research cost, in percent.
    pub(crate) ai_cost_percent: i32,
    pub(crate) ai_defenders: usize,
    pub(crate) ai_attackers: usize,
    pub(crate) ai_settlers: usize,
    pub(crate) ai_workers: usize,
    pub(crate) ai_free_support: i32,
    pub(crate) ai_free_support_per_city: i32,
    /// The human's extra attack against barbarians, in percent.
    pub(crate) barbarian_attack_bonus: i32,
}

impl Difficulty {
    pub(crate) const ALL: [Self; 8] = [
        Self::Chieftain,
        Self::Warlord,
        Self::Regent,
        Self::Monarch,
        Self::Emperor,
        Self::Demigod,
        Self::Deity,
        Self::Sid,
    ];

    pub(crate) const fn name(self) -> &'static str {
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

    pub(crate) const fn handicaps(self) -> Handicaps {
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Barbarians {
    None,
    Sedentary,
    #[default]
    Roaming,
    Restless,
    Raging,
}

impl Barbarians {
    pub(crate) const ALL: [Self; 5] = [
        Self::None,
        Self::Sedentary,
        Self::Roaming,
        Self::Restless,
        Self::Raging,
    ];

    pub(crate) const fn name(self) -> &'static str {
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
pub(crate) enum Aggression {
    Least,
    Less,
    #[default]
    Normal,
    More,
    Most,
}

impl Aggression {
    pub(crate) const ALL: [Self; 5] = [
        Self::Least,
        Self::Less,
        Self::Normal,
        Self::More,
        Self::Most,
    ];

    pub(crate) const fn name(self) -> &'static str {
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
    pub(crate) const fn war_trust_shift(self) -> i32 {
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
    pub(crate) const fn extra_wars(self) -> usize {
        match self {
            Self::Least | Self::Less | Self::Normal => 0,
            Self::More => 1,
            Self::Most => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Victories {
    pub(crate) space_race: bool,
    pub(crate) culture: bool,
    pub(crate) conquest: bool,
    pub(crate) domination: bool,
    pub(crate) diplomatic: bool,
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
pub(crate) struct GameRules {
    pub(crate) difficulty: Difficulty,
    pub(crate) barbarians: Barbarians,
    pub(crate) aggression: Aggression,
    pub(crate) victories: Victories,
}
