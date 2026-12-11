//! Event reports: capture, celebration, disease and election notices.
//!
//! Moved here from the flat `client/` root; module names and paths are
//! unchanged (`client.rs` re-exports each module).

#[allow(
    clippy::wildcard_imports,
    reason = "moved modules keep their `super::` paths, which now reach the client namespace through this group"
)]
use super::*;

pub(in crate::client) mod advisor_popup;
pub(in crate::client) mod advisor_prompts;
pub(in crate::client) mod capture;
pub(in crate::client) mod celebration;
pub(in crate::client) mod confirm;
pub(in crate::client) mod disease;
pub(in crate::client) mod election;
pub(in crate::client) mod end_game;
pub(in crate::client) mod notices;
