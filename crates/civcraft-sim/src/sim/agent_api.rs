//! The public interface a computer seat's agent plays through: what the seat
//! may see ([`SeatView`]). Nothing here exposes `Simulation`.

pub mod view;

// The crate exports this module from Task 9; until then nothing outside the
// crate reads these names.
#[allow(unused_imports, reason = "Task 9 exports agent_api from the crate")]
pub use view::{OwnCity, OwnUnit, Pending, SeatView, SeenCity, SeenTile, SeenUnit, WorkOption};
