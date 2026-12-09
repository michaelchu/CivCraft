//! UI-review staging and test scene builders (hidden; `desktop` builds).
//!
//! The review gallery stages each scene by editing the simulation directly
//! through [`ReviewFixture`]. This module is compiled into every desktop build
//! so `cargo build` and `cargo test` share one compiled crate, but only tests
//! and the `civcraft` crate's `ui-review` feature may call the fixtures: the
//! workspace `clippy.toml` disallows them elsewhere. It also exports the event
//! constructors the desktop crate's tests build scenes from.

pub use super::client_views::TreatySideView;
pub use super::notifications::NotificationCategory;
pub use super::presentation::{AirMissionVisual, AirMissionVisualKind, CombatVisual};
pub use super::ui_review::*;
