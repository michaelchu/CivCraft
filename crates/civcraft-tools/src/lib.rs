//! Shared typed profile-report schema used by `ramp_report` and `profile_diff`.

pub use civcraft_profile_schema::{PhaseProfile, SpanProfile, TurnProfile};
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ScenarioInfo {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub agents: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RunInfo {
    #[serde(default)]
    pub configuration: serde_json::Value,
    #[serde(default)]
    pub scenario: ScenarioInfo,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub git_commit: serde_json::Value,
    #[serde(default)]
    pub working_tree_dirty: serde_json::Value,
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
