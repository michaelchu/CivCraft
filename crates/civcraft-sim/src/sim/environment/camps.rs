//! Barbarian camps. A village of angry barbarians is the camp: the units
//! that come out of it are its camp, and when our units kill the last of
//! them the encampment is dispersed, for 25 gold and Civ III's
//! `CAPTURE_BARBARIAN` line. Only fights count; units lost any other way
//! just leave the camp. Owner decision in AGENTS.md.

use crate::sim::{BARBARIANS, Simulation, UnitId};

/// Gold for dispersing a camp, as `CAPTURE_BARBARIAN` says.
pub(in crate::sim) const CAMP_GOLD: i32 = 25;

/// The barbarians that came out of one village. Saved.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Camp {
    pub tribe: String,
    pub units: Vec<UnitId>,
}

impl Simulation {
    /// Every unit of every camp that still stands.
    pub(in crate::sim) fn camp_units_alive(&self) -> Vec<UnitId> {
        self.camps
            .iter()
            .flat_map(|camp| camp.units.iter().copied())
            .filter(|&id| self.unit_by_id(id).is_some())
            .collect()
    }

    /// After a fight in which `winner` killed some units: a camp that lost
    /// units to it and has none left is dispersed, paying the winner.
    pub(in crate::sim) fn disperse_camps(
        &mut self,
        alive_before: &[UnitId],
        winner: usize,
        at: (i32, i32),
    ) {
        if self.camps.is_empty() {
            return;
        }
        let killed: Vec<UnitId> = alive_before
            .iter()
            .copied()
            .filter(|&id| self.unit_by_id(id).is_none())
            .collect();
        let mut camps = std::mem::take(&mut self.camps);
        let mut dispersed = Vec::new();
        camps.retain(|camp| {
            let any_alive = camp.units.iter().any(|&id| self.unit_by_id(id).is_some());
            if any_alive {
                return true;
            }
            if camp.units.iter().any(|id| killed.contains(id)) {
                dispersed.push(camp.tribe.clone());
            }
            false
        });
        self.camps = camps;
        if winner == BARBARIANS {
            return;
        }
        for tribe in dispersed {
            self.players[winner].gold += CAMP_GOLD;
            if self.is_viewer(winner) {
                self.add_event(format!(
                    "We dispersed a {tribe} encampment and took {CAMP_GOLD} gold!"
                ));
                self.in_script_words("CAPTURE_BARBARIAN", &[("$BARBARIAN0", tribe)]);
                self.caption_last_notice_at(at.0, at.1);
            }
        }
    }

    /// At the end of a turn: camps with nobody left are forgotten.
    pub(in crate::sim) fn forget_empty_camps(&mut self) {
        let mut camps = std::mem::take(&mut self.camps);
        camps.retain(|camp| camp.units.iter().any(|&id| self.unit_by_id(id).is_some()));
        self.camps = camps;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, UnitKind, lifecycle};

    fn tags(game: &Simulation) -> Vec<String> {
        game.notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
            .collect()
    }

    /// A camp of two barbarians, and the means to kill one or both.
    fn camp() -> (Simulation, [UnitId; 2]) {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        let units = [
            game.spawn_unit(BARBARIANS, UnitKind::Horseman, 10, 20),
            game.spawn_unit(BARBARIANS, UnitKind::Horseman, 11, 20),
        ];
        game.camps.push(Camp {
            tribe: "Goth".into(),
            units: units.to_vec(),
        });
        (game, units)
    }

    fn kill(game: &mut Simulation, units: &[UnitId], winner: usize) {
        let before = game.camp_units_alive();
        game.remove_units_with_cargo_because(units.to_vec(), lifecycle::UnitRemoval::Combat);
        game.disperse_camps(&before, winner, (0, 0));
    }

    #[test]
    fn killing_the_last_of_a_camp_pays_25_gold_in_civ_iii_words() {
        let (mut game, units) = camp();
        let gold = game.players[HUMAN].gold;
        kill(&mut game, &units[..1], HUMAN);
        assert_eq!(game.players[HUMAN].gold, gold, "one is still alive");
        assert_eq!(game.camps.len(), 1);
        kill(&mut game, &units[1..], HUMAN);
        assert_eq!(game.players[HUMAN].gold, gold + 25);
        assert!(game.camps.is_empty());
        assert_eq!(tags(&game), ["CAPTURE_BARBARIAN"]);
        let text = &game.notifications.last().unwrap().text;
        assert_eq!(text, "We dispersed a Goth encampment and took 25 gold!");
    }

    #[test]
    fn only_a_fight_pays_and_only_to_the_winner() {
        // Lost any other way, a camp just ends.
        let (mut game, units) = camp();
        let gold = game.players[HUMAN].gold;
        game.remove_units_with_cargo_because(units.to_vec(), lifecycle::UnitRemoval::Attrition);
        game.forget_empty_camps();
        assert!(game.camps.is_empty());
        assert_eq!(game.players[HUMAN].gold, gold);
        // Barbarians winning a fight pay nobody.
        let (mut game, units) = camp();
        kill(&mut game, &units, BARBARIANS);
        assert!(game.camps.is_empty());
        assert!(tags(&game).is_empty());
    }

    #[test]
    fn a_rival_who_makes_the_kill_is_paid_but_we_are_not_told() {
        let (mut game, units) = camp();
        let gold = game.players[1].gold;
        kill(&mut game, &units, 1);
        assert_eq!(game.players[1].gold, gold + 25);
        assert!(tags(&game).is_empty());
    }
}
