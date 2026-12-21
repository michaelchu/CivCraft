//! Versioned policy for one seat. A file is sparse, a save is always complete.
//! The defaults come from constants.rs. Engine rules, search budgets and the
//! caps on saved notes deliberately have no profile keys.

use super::constants as c;
use bincode::Options;
use civcraft_sim::agent_api::{
    IMAGINED_COMMANDS_PER_TURN, IMAGINED_GAMES_PER_TURN, IMAGINED_TURNS_PER_TURN,
    MAX_COMMANDS_PER_TURN, MAX_TRACES_PER_TURN,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const VERSION: u8 = 1;

// Declare each setting once, with its default and legal range. The same
// validation applies to TOML input and saved values (including NaN and infinities).
macro_rules! policy_group {
    ($group:ident, $section:literal, { $($field:ident: $ty:ty = $default:ident $(, $range:expr)?;)+ }) => {
        #[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
        #[serde(default, deny_unknown_fields)]
        pub(super) struct $group {
            $(pub(super) $field: $ty,)+
        }

        impl Default for $group {
            fn default() -> Self {
                Self { $($field: c::$default,)+ }
            }
        }

        impl $group {
            fn validate(&self) -> Result<(), String> {
                $($(
                    if !($range).contains(&self.$field) {
                        return Err(format!("{}.{} must be in {:?}", $section, stringify!($field), $range));
                    }
                )?)+
                Ok(())
            }
        }
    };
}

policy_group!(Expansion, "expansion", {
    fresh_water_bonus: f64 = B_FRESH_WATER, 0.0..=50.0;
    coast_bonus: f64 = B_COAST, 0.0..=50.0;
    resource_bonus: f64 = B_RESOURCE, 0.0..=50.0;
    overlap_penalty: f64 = P_OVERLAP, 0.0..=20.0;
    distance_penalty: f64 = P_DISTANCE, 0.0..=10.0;
    min_city_spacing: i32 = MIN_CITY_SPACING, 2..=8;
    site_min_score: f64 = SITE_MIN_SCORE, 0.0..=300.0;
    cities_per_extra_settler: usize = CITIES_PER_EXTRA_SETTLER, 1..=20;
    settler_leaves_from: usize = SETTLER_LEAVES_FROM, 1..=20;
    citizen_rest_turns: u32 = CITIZEN_REST_TURNS, 0..=60;
    settler_switch_loss: i32 = SETTLER_SWITCH_LOSS, 0..=100;
    wonder_min_cities: usize = WONDER_MIN_CITIES, 1..=20;
});

policy_group!(Economy, "economy", {
    science_floor: i32 = SCIENCE_FLOOR, 0..=100;
    revolution_tax_room: i32 = REVOLUTION_TAX_ROOM, 0..=100;
    deficit_cover_turns: i32 = DEFICIT_COVER_TURNS, 1..=100;
    luxury_cap: i32 = LUXURY_CAP, 0..=100;
    gov_commit_turns: u32 = GOV_COMMIT_TURNS, 1..=100;
    gov_min_gain: f64 = GOV_MIN_GAIN, 0.0..=1.0;
    anarchy_bill_margin: i32 = ANARCHY_BILL_MARGIN, 0..=500;
});

impl Economy {
    /// Keep recurring costs from consuming the planned science share.
    pub(super) fn build_tax_cap(self) -> i32 {
        100 - self.science_floor
    }
}

policy_group!(Defense, "defense", {
    calm_exposed_garrison: usize = MIN_GARRISON_EXPOSED, 1..=5;
    front_menaced_extra: usize = FRONT_MENACED_EXTRA, 0..=4;
    front_warned_extra: usize = FRONT_WARNED_EXTRA, 0..=4;
    upgrade_reserve_turns: i32 = UPGRADE_RESERVE_TURNS, 0..=50;
    walls_rush_keep: i32 = WALLS_RUSH_KEEP, 0..=500;
    counter_min_odds: f64 = COUNTER_MIN_ODDS, 0.0..=1.0;
});

policy_group!(Diplomacy, "diplomacy", {
    deal_margin: f64 = DEAL_MARGIN, 0.0..=1.0;
    min_proposal_gold: f64 = MIN_PROPOSAL_GOLD, 0.0..=500.0;
    hostile_at: f64 = HOSTILE_AT, -100.0..=100.0;
    ally_trust: f64 = ALLY_TRUST, -100.0..=100.0;
    ask_cooldown_turns: u32 = ASK_COOLDOWN_TURNS, 1..=100;
    peace_hold_turns: u32 = PEACE_HOLD_TURNS, 0..=100;
});

policy_group!(Campaign, "campaign", {
    launch_margin: f64 = UNSEEN_MARGIN, 1.0..=3.0;
    muster_wait: u32 = MUSTER_WAIT, 0..=30;
    abort_loss_share: f64 = ABORT_LOSS_SHARE, 0.0..=1.0;
    hold_share: f64 = CAMPAIGN_HOLD_SHARE, 0.0..=1.0;
    strike_min_cities: usize = STRIKE_MIN_CITIES, 1..=50;
    strike_city_share: f64 = STRIKE_CITY_SHARE, 0.01..=1.0;
    strike_max_build_turns: i32 = STRIKE_MAX_BUILD_TURNS, 1..=100;
    siege_cost_share: f64 = SIEGE_COST_SHARE, 0.0..=2.0;
    siege_imagining: bool = SIEGE_IMAGINING;
});

/// The rate decision and the following turn's treasury prediction.
/// Rounded isolates the effect of the game's per-city remainders.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Forecast {
    #[default]
    Legacy,
    Rounded,
    Engine,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Planning {
    pub(super) forecast: Forecast,
    pub(super) corruption_weight: f64,
    pub(super) government_budget: bool,
    pub(super) timely_relief: bool,
    pub(super) flexible_science: bool,
    pub(super) wartime: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    version: u8,
    #[serde(default = "custom_name")]
    name: String,
    #[serde(default)]
    pub(super) expansion: Expansion,
    #[serde(default)]
    pub(super) economy: Economy,
    #[serde(default)]
    pub(super) defense: Defense,
    #[serde(default)]
    pub(super) diplomacy: Diplomacy,
    #[serde(default)]
    pub(super) campaign: Campaign,
    #[serde(default)]
    pub(super) planning: Planning,
}

fn custom_name() -> String {
    "custom".into()
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            version: VERSION,
            name: "baseline".into(),
            expansion: Expansion::default(),
            economy: Economy::default(),
            defense: Defense::default(),
            diplomacy: Diplomacy::default(),
            campaign: Campaign::default(),
            planning: Planning::default(),
        }
    }
}

impl Profile {
    pub(super) fn parse(source: &str) -> Result<Self, String> {
        let profile: Self = toml::from_str(source).map_err(|error| error.to_string())?;
        profile.validate()?;
        Ok(profile)
    }

    fn validate(&self) -> Result<(), String> {
        if self.planning.wartime && !self.planning.timely_relief {
            return Err("wartime requires timely_relief".into());
        }
        if self.version != VERSION {
            return Err(format!(
                "unsupported profile version {} (expected {VERSION})",
                self.version
            ));
        }
        if self.name.trim().is_empty()
            || self.name.len() > 64
            || self.name.chars().any(char::is_control)
        {
            return Err("profile name must be 1–64 bytes without control characters".into());
        }
        self.expansion.validate()?;
        self.economy.validate()?;
        self.defense.validate()?;
        self.diplomacy.validate()?;
        self.campaign.validate()?;
        if !(0.0..=1.0).contains(&self.planning.corruption_weight) {
            return Err("planning.corruption_weight must be in 0..=1".into());
        }
        let rates = self.economy;
        if rates.science_floor % 10 != 0 || rates.luxury_cap % 10 != 0 {
            return Err(
                "economy.science_floor and economy.luxury_cap must be multiples of 10".into(),
            );
        }
        if rates.luxury_cap > rates.build_tax_cap() {
            return Err("economy.science_floor plus economy.luxury_cap must be at most 100".into());
        }
        if rates.revolution_tax_room % 10 != 0 || rates.revolution_tax_room > rates.science_floor {
            return Err(
                "economy.revolution_tax_room must be a multiple of 10 up to economy.science_floor"
                    .into(),
            );
        }
        if self.diplomacy.hostile_at >= self.diplomacy.ally_trust {
            return Err("diplomacy.hostile_at must be below diplomacy.ally_trust".into());
        }
        Ok(())
    }

    // This is the last block in memory v12. Use fixed little-endian fields
    // and reject trailing bytes. A field order or type change needs a new
    // memory version, independently of the TOML schema.
    fn codec() -> impl Options {
        bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(1024)
    }

    pub(super) fn append(&self, out: &mut Vec<u8>) {
        // Preserve the exact v12/v13 profile bytes. The wartime flag is
        // represented by the presence of the v14 assessment in Memory.
        let p = self.planning;
        Self::codec()
            .serialize_into(
                out,
                &(
                    self.version,
                    &self.name,
                    &self.expansion,
                    &self.economy,
                    &self.defense,
                    &self.diplomacy,
                    &self.campaign,
                    (
                        p.forecast,
                        p.corruption_weight,
                        p.government_budget,
                        p.timely_relief,
                        p.flexible_science,
                    ),
                ),
            )
            .expect("a validated profile fits the memory block");
    }

    pub(super) fn decode(bytes: &[u8]) -> Option<Self> {
        let (
            version,
            name,
            expansion,
            economy,
            defense,
            diplomacy,
            campaign,
            (forecast, corruption_weight, government_budget, timely_relief, flexible_science),
        ) = Self::codec().deserialize(bytes).ok()?;
        let profile = Self {
            version,
            name,
            expansion,
            economy,
            defense,
            diplomacy,
            campaign,
            planning: Planning {
                forecast,
                corruption_weight,
                government_budget,
                timely_relief,
                flexible_science,
                wartime: false,
            },
        };
        profile.validate().ok()?;
        Some(profile)
    }

    // v11 ended at timely_relief. Preserve the saved policy and keep the
    // new spending choice off for games already in progress.
    pub(super) fn decode_v11(bytes: &[u8]) -> Option<Self> {
        let (
            version,
            name,
            expansion,
            economy,
            defense,
            diplomacy,
            campaign,
            (forecast, corruption_weight, government_budget, timely_relief),
        ) = Self::codec().deserialize(bytes).ok()?;
        let profile = Self {
            version,
            name,
            expansion,
            economy,
            defense,
            diplomacy,
            campaign,
            planning: Planning {
                forecast,
                corruption_weight,
                government_budget,
                timely_relief,
                flexible_science: false,
                wartime: false,
            },
        };
        profile.validate().ok()?;
        Some(profile)
    }

    // v10 ended at campaign. Decode that exact layout before supplying
    // defaults for new settings. Never accept a truncated newer save as v10.
    pub(super) fn decode_v10(bytes: &[u8]) -> Option<Self> {
        let (version, name, expansion, economy, defense, diplomacy, campaign) =
            Self::codec().deserialize(bytes).ok()?;
        let profile = Self {
            version,
            name,
            expansion,
            economy,
            defense,
            diplomacy,
            campaign,
            planning: Planning::default(),
        };
        profile.validate().ok()?;
        Some(profile)
    }

    pub(super) fn report(&self) -> Value {
        json!({
            "settings": self,
            "derived": { "build_tax_cap": self.economy.build_tax_cap() },
            "budgets": {
                "commands_per_turn": MAX_COMMANDS_PER_TURN,
                "traces_per_turn": MAX_TRACES_PER_TURN,
                "imagined_turns_per_turn": IMAGINED_TURNS_PER_TURN,
                "imagined_games_per_turn": IMAGINED_GAMES_PER_TURN,
                "imagined_commands_per_turn": IMAGINED_COMMANDS_PER_TURN,
                "sieges_imagined": c::SIEGES_IMAGINED,
                "siege_samples": c::SIEGE_SAMPLES,
                "path_tries": c::PATH_TRIES,
                "target_tries": c::TARGET_TRIES,
                "frontier_tries": c::FRONTIER_TRIES,
                "counter_tries": c::COUNTER_TRIES,
                "port_tries": c::PORT_TRIES
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonata::{Memory, Sonata};
    use civcraft_sim::agent_api::SeatAgent;

    #[test]
    fn baseline_file_lists_every_setting_at_its_default() {
        let file = include_str!("../../../../data/agents/sonata/baseline.toml");
        let baseline = Profile::default();
        assert_eq!(Profile::parse(file).unwrap(), baseline);
        assert_eq!(
            file.parse::<toml::Value>().unwrap(),
            toml::Value::try_from(baseline).unwrap()
        );
    }

    #[test]
    fn sparse_files_resolve_every_setting_and_survive_a_save() {
        let mut notes = Memory {
            next_review: 67,
            ..Memory::default()
        }
        .encode();
        let input = r#"
            version = 1
            name = "research"
            [expansion]
            coast_bonus = 5.75
            [economy]
            science_floor = 50
            [defense]
            calm_exposed_garrison = 1
            [diplomacy]
            deal_margin = 0.07
            [campaign]
            siege_imagining = false
            [planning]
            forecast = "engine"
            corruption_weight = 0.75
            government_budget = true
            timely_relief = true
            flexible_science = true
        "#;
        let report = Sonata::<false>
            .configure_profile(&mut notes, Some(input))
            .unwrap()
            .unwrap();
        assert_eq!(report["settings"]["economy"]["science_floor"], 50);
        assert_eq!(report["settings"]["planning"]["flexible_science"], true);
        assert_eq!(
            report["settings"]["economy"]["deficit_cover_turns"],
            c::DEFICIT_COVER_TURNS
        );
        assert_eq!(report["derived"]["build_tax_cap"], 50);
        let loaded = Memory::decode(&notes).unwrap();
        assert_eq!(loaded.profile, Profile::parse(input).unwrap());
        assert_eq!(loaded.next_review, 67);
        assert_eq!(
            Sonata::<false>.configure_profile(&mut notes, None).unwrap(),
            Some(report)
        );
        let before = notes.clone();
        assert!(
            Sonata::<false>
                .configure_profile(&mut notes, Some("version = 0"))
                .is_err()
        );
        assert_eq!(notes, before);
        // An explicit replacement starts from the baseline and keeps the notes.
        Sonata::<false>
            .configure_profile(&mut notes, Some("version=1\nname='baseline'"))
            .unwrap();
        let reset = Memory::decode(&notes).unwrap();
        assert_eq!(reset.profile, Profile::default());
        assert_eq!(reset.next_review, 67);
    }

    #[test]
    fn reject_unknown_malformed_and_inconsistent_settings() {
        for input in [
            "",
            "version=2",
            "version=1\nversion=1",
            "version=1\nname=' '",
            "version=1\n[search]\npath_tries=1",
            "version=1\n[economy]\nscience_flor=40",
            "version=1\n[economy]\nscience_floor=45",
            "version=1\n[economy]\nrevolution_tax_room=5",
            "version=1\n[economy]\nrevolution_tax_room=50",
            "version=1\n[economy]\nluxury_cap=13",
            "version=1\n[economy]\nscience_floor=70\nluxury_cap=40",
            "version=1\n[economy]\ndeficit_cover_turns=0",
            "version=1\n[expansion]\ncities_per_extra_settler=0",
            "version=1\n[expansion]\nresource_bonus=nan",
            "version=1\n[diplomacy]\nhostile_at=20.0\nally_trust=20.0",
            "version=1\n[defense]\ncalm_exposed_garrison=0",
            "version=1\n[campaign]\nmuster_wait=-1",
            "version=1\n[campaign]\nlaunch_margin=0.75",
            "version=1\n[campaign]\nsiege_cost_share=inf",
            "version=1\n[campaign]\nsiege_imagining=1",
            "version=1\n[planning]\nforecast='unknown'",
            "version=1\n[planning]\ncorruption_weight=nan",
            "version=1\n[planning]\ncorruption_weight=-0.1",
            "version=1\n[planning]\ncorruption_weight=1.1",
            "version=1\n[planning]\ngovernment_budget=1",
            "version=1\n[planning]\nflexible_science='yes'",
            "version=1\n[planning]\ntimely_releif=true",
        ] {
            assert!(Profile::parse(input).is_err(), "{input}");
        }
    }

    /// The memory as layouts before version 13 wrote it: without the
    /// empty refused-sites count that now precedes the profile.
    fn without_refused_sites(memory: &Memory) -> Vec<u8> {
        assert!(memory.refused_sites.is_empty());
        let mut bytes = memory.encode();
        let mut profile = Vec::new();
        memory.profile.append(&mut profile);
        let count = bytes.len() - profile.len() - 1;
        assert_eq!(bytes.remove(count), 0);
        bytes
    }

    #[test]
    fn v10_custom_settings_and_notes_survive_migration() {
        let mut old = Memory {
            next_review: 87,
            ..Memory::default()
        };
        old.profile.name = "custom-v10".into();
        old.profile.economy.science_floor = 50;
        old.profile.campaign.siege_imagining = false;
        let mut bytes = without_refused_sites(&old);
        bytes[0] = 10;
        let len = Profile::codec()
            .serialized_size(&Planning::default())
            .unwrap() as usize;
        // The v14 opt-in flag lives outside the planning block.
        bytes.truncate(bytes.len() - (len - 1));
        let loaded = Memory::decode(&bytes).unwrap();
        assert_eq!(loaded, old);
        assert_eq!(loaded.encode()[0], 13);
        assert_eq!(Memory::decode(&bytes[..bytes.len() - 1]), None);
        bytes.push(0);
        assert_eq!(Memory::decode(&bytes), None);
    }

    #[test]
    fn v11_keeps_all_planning_settings_and_disables_the_new_spending_choice() {
        let old = Memory {
            next_review: 45,
            profile: Profile::parse(include_str!("../../../../data/agents/sonata/planning.toml"))
                .unwrap(),
            ..Memory::default()
        };
        let mut bytes = without_refused_sites(&old);
        assert_eq!(bytes.pop(), Some(0));
        assert_eq!(Memory::decode(&bytes), None);
        bytes[0] = 11;
        let loaded = Memory::decode(&bytes).unwrap();
        assert_eq!(loaded, old);
        assert!(!loaded.profile.planning.flexible_science);
        assert_eq!(Memory::decode(&bytes[..bytes.len() - 1]), None);
        bytes.push(0);
        assert_eq!(Memory::decode(&bytes), None);
    }

    #[test]
    fn recovery_profile_changes_only_the_engine_forecasts_spending_choice() {
        let mut control =
            Profile::parse(include_str!("../../../../data/agents/sonata/forecast.toml")).unwrap();
        let recovery = Profile::parse(include_str!(
            "../../../../data/agents/sonata/science-recovery.toml"
        ))
        .unwrap();
        control.name = recovery.name.clone();
        control.planning.flexible_science = true;
        assert_eq!(control, recovery);
    }

    #[test]
    fn the_saved_profile_is_bounded_and_checked() {
        let mut profile = Profile {
            name: "a".repeat(64),
            ..Profile::default()
        };
        let mut bytes = Vec::new();
        profile.append(&mut bytes);
        assert_eq!(Profile::decode(&bytes), Some(profile.clone()));
        assert!(Profile::decode(&bytes[..bytes.len() - 1]).is_none());
        bytes.push(0);
        assert!(Profile::decode(&bytes).is_none());
        profile.economy.deficit_cover_turns = 0;
        bytes.clear();
        profile.append(&mut bytes);
        assert!(Profile::decode(&bytes).is_none());
    }
}
