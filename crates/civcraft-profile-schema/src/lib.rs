//! The per-turn profile records of a headless report's `turn_profiles`.
//!
//! One definition that the simulation serializes and the report tools
//! deserialize. It depends only on `serde`, so both sides can share it. Names
//! are `Cow<'static, str>`: the simulation borrows its static span and
//! operation names, while a deserialized report owns them. The phase type is
//! generic so the simulation can keep its `Phase` enum; readers use `String`.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PhaseProfile<P = String> {
    pub phase: P,
    pub elapsed_seconds: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpanProfile {
    pub name: Cow<'static, str>,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub inclusive_seconds: f64,
    #[serde(default)]
    pub exclusive_seconds: f64,
}

/// Field order is the report's JSON key order; keep it stable.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TurnProfile<P = String> {
    #[serde(default)]
    pub turn: i64,
    #[serde(default = "default_true")]
    pub details_recorded: bool,
    #[serde(default)]
    pub city_count: u64,
    #[serde(default)]
    pub unit_count: u64,
    pub elapsed_seconds: f64,
    #[serde(default = "Vec::new")]
    pub phases: Vec<PhaseProfile<P>>,
    #[serde(default)]
    pub spans: Vec<SpanProfile>,
    #[serde(default)]
    pub operations: BTreeMap<Cow<'static, str>, u64>,
}
