//! Barbarian camps. A village that let barbarians loose is their camp. It
//! stands on the village's tile until a unit that is not a barbarian enters
//! it, which takes its gold and ends it. Owner decision in AGENTS.md.

use crate::sim::{BARBARIANS, Simulation};
use serde::{Deserialize, Serialize};

/// Gold for dispersing a camp, as `CAPTURE_BARBARIAN` says.
pub(in crate::sim) const CAMP_GOLD: i32 = 25;

/// A standing camp. Saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Camp {
    pub tribe: String,
    pub at: (i32, i32),
}

impl Simulation {
    /// `owner` has moved a unit onto (x, y): a camp there is dispersed.
    pub(in crate::sim) fn enter_camp(&mut self, owner: usize, x: i32, y: i32) {
        if owner == BARBARIANS {
            return;
        }
        let Some(index) = self.camps.iter().position(|camp| camp.at == (x, y)) else {
            return;
        };
        let tribe = self.camps.remove(index).tribe;
        self.players[owner].gold += CAMP_GOLD;
        if self.is_viewer(owner) {
            self.add_event(format!(
                "We dispersed a {tribe} encampment and took {CAMP_GOLD} gold!"
            ));
            self.in_script_words("CAPTURE_BARBARIAN", &[("$BARBARIAN0", tribe)]);
            self.caption_last_notice_at(x, y);
        }
    }

    /// At the end of a turn: a camp a city was founded on is gone.
    pub(in crate::sim) fn forget_settled_camps(&mut self) {
        let mut camps = std::mem::take(&mut self.camps);
        camps.retain(|camp| self.city_at(camp.at.0, camp.at.1).is_none());
        self.camps = camps;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{HUMAN, UnitId, UnitKind};

    const CAMP_AT: (i32, i32) = (12, 20);

    fn tags(game: &Simulation) -> Vec<String> {
        game.notifications
            .iter()
            .filter_map(|notice| notice.script.as_ref().map(|line| line.tag.clone()))
            .collect()
    }

    /// A camp two tiles east of a unit of `owner`.
    fn camp(owner: usize) -> (Simulation, UnitId) {
        let mut game = Simulation::empty_grassland_world();
        let unit = game.spawn_unit(owner, UnitKind::Warrior, 10, 20);
        game.camps.push(Camp {
            tribe: "Goth".into(),
            at: CAMP_AT,
        });
        (game, unit)
    }

    fn enter(game: &mut Simulation, unit: UnitId) {
        assert!(game.enter_tile(unit, CAMP_AT.0, CAMP_AT.1, 0, None));
    }

    #[test]
    fn entering_a_camp_pays_25_gold_once_in_civ_iii_words() {
        let (mut game, unit) = camp(HUMAN);
        let gold = game.players[HUMAN].gold;
        enter(&mut game, unit);
        assert_eq!(game.players[HUMAN].gold, gold + 25);
        assert!(game.camps.is_empty());
        assert_eq!(tags(&game), ["CAPTURE_BARBARIAN"]);
        let text = &game.notifications.last().unwrap().text;
        assert_eq!(text, "We dispersed a Goth encampment and took 25 gold!");
        assert!(game.enter_tile(unit, 10, 20, 0, None));
        enter(&mut game, unit);
        assert_eq!(game.players[HUMAN].gold, gold + 25);
    }

    #[test]
    fn killing_barbarians_elsewhere_pays_nothing() {
        let (mut game, unit) = camp(HUMAN);
        let raider = game.spawn_unit(BARBARIANS, UnitKind::Warrior, 11, 21);
        let gold = game.players[HUMAN].gold;
        game.units.iter_mut().find(|u| u.id == raider).unwrap().hp = 0;
        game.resolve_combat(unit, raider, 11, 21, None);
        assert!(game.unit_by_id(raider).is_none());
        assert_eq!(game.players[HUMAN].gold, gold);
        assert_eq!(game.camps.len(), 1);
    }

    #[test]
    fn a_rival_is_paid_without_our_being_told_and_barbarians_leave_it_standing() {
        let (mut game, unit) = camp(BARBARIANS);
        enter(&mut game, unit);
        assert_eq!(game.camps.len(), 1);
        game.units.clear();
        let gold = game.players[1].gold;
        let rival = game.spawn_unit(1, UnitKind::Warrior, 10, 20);
        enter(&mut game, rival);
        assert_eq!(game.players[1].gold, gold + 25);
        assert!(tags(&game).is_empty());
    }
}
