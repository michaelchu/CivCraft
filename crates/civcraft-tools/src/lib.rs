//! Shared typed profile-report schema used by `ramp_report` and `profile_diff`.

use serde::Deserialize;
use std::collections::BTreeMap;

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RunInfo {
    #[serde(default)]
    pub git_commit: serde_json::Value,
    #[serde(default)]
    pub working_tree_dirty: serde_json::Value,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PhaseProfile {
    pub phase: String,
    pub elapsed_seconds: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SpanProfile {
    pub name: String,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub inclusive_seconds: f64,
    #[serde(default)]
    pub exclusive_seconds: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TurnProfile {
    #[serde(default)]
    pub turn: i64,
    #[serde(default)]
    pub city_count: u64,
    #[serde(default)]
    pub unit_count: u64,
    pub elapsed_seconds: f64,
    #[serde(default = "default_true")]
    pub details_recorded: bool,
    #[serde(default)]
    pub phases: Vec<PhaseProfile>,
    #[serde(default)]
    pub spans: Vec<SpanProfile>,
    #[serde(default)]
    pub operations: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProfileReport {
    #[serde(default)]
    pub run: RunInfo,
    #[serde(default)]
    pub turn_profiles: Option<Vec<TurnProfile>>,
}

impl ProfileReport {
    pub fn from_json_str(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| format!("invalid JSON: {error}"))
    }

    pub fn profiles(&self) -> Result<&[TurnProfile], String> {
        self.turn_profiles
            .as_deref()
            .ok_or_else(|| "report is missing turn_profiles".to_owned())
    }
}
