//! Enslaving. A winner that enslaves (Javelin Thrower, Privateer,
//! Man-O-War) turns a killed enemy into a new unit of its own one time in
//! three (Conquests Civilopedia), attacking or defending.

use crate::sim::{Simulation, Unit, UnitId, UnitKind};

impl Simulation {
    /// The new unit stands on the winner's tile and keeps the loser's
    /// nationality.
    pub(in crate::sim) fn enslave_after_combat(&mut self, winner: UnitId, loser: &Unit) {
        let Some(winner) = self.unit_by_id(winner).cloned() else {
            return;
        };
        let result = winner.kind.conquests_rule().enslave_result;
        let Some(result) = UnitKind::all().find(|kind| kind.conquests_id() == Some(result)) else {
            return;
        };
        if self.rand_below(3) != 0 {
            return;
        }
        self.spawn_unit(winner.owner, result, winner.x, winner.y);
        if let Some(slave) = self.units.last_mut() {
            slave.nationality = loser.nationality;
        }
        if self.is_viewer(winner.owner) {
            let (unit, slave) = (winner.kind.name(), result.name());
            self.add_event(format!(
                "Your {unit} enslaved the enemy, creating a new {slave}!"
            ));
            self.in_script_words(
                "NORM_ENSLAVE",
                &[("$UNIT0", unit.to_owned()), ("$UNIT1", slave.to_owned())],
            );
            self.caption_last_notice_at(winner.x, winner.y);
        }
    }
}

#[cfg(test)]
mod tests;
