//! Civ III Conquests retreat: a fast unit worn down to its last hit point
//! can leave the fight alive. `Simulation::fight` says who may and at what
//! odds; this is the roll and where a defender goes.
//!
//! The chance is `own / (opponent + 50)` from the experience levels'
//! `retreat_bonus_percent` (34/50/58/66). It is rolled once, when a lost
//! round leaves the unit exactly 1 hit point and its opponent has more.
//! Aircraft, missiles and barbarians never retreat.

use super::fight::{Fight, RetreatOdds};
use crate::sim::{EIGHT_WAY_DIRS, Simulation, Unit};

/// Which side of a fight survived by retreating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum RetreatSide {
    Attacker,
    Defender,
}

/// A retreat that has been rolled and won. A defender also gets the adjacent
/// tile it flees to; an attacker stays where it attacked from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) struct Retreat {
    pub(in crate::sim) side: RetreatSide,
    pub(in crate::sim) to: Option<(i32, i32)>,
}

impl Simulation {
    /// The tile a defender flees to: directly away from the attacker, else
    /// one step clockwise of that, else one counterclockwise. It must be
    /// land it can enter, with no village, foreign unit or foreign city. One
    /// without an enemy combat unit in sight next to it comes first.
    pub(in crate::sim) fn retreat_destination(
        &self,
        defender: &Unit,
        attacker_pos: (i32, i32),
    ) -> Option<(i32, i32)> {
        let directions = EIGHT_WAY_DIRS.len();
        let away = (0..directions).find(|&direction| {
            self.map_wrap
                .eight_way_neighbor(attacker_pos.0, attacker_pos.1, direction)
                == Some((defender.x, defender.y))
        })?;
        let open: Vec<_> = [away, away + 1, away + directions - 1]
            .into_iter()
            .filter_map(|direction| {
                self.map_wrap
                    .eight_way_neighbor(defender.x, defender.y, direction % directions)
            })
            .filter(|&(x, y)| {
                let tile = self.tile(x, y);
                !tile.terrain.is_water()
                    && !tile.hut
                    && !self.treaty_blocks_move(defender, x, y)
                    && self.movement_cost_for(defender, x, y).is_some()
                    && !self.any_unit_at(x, y, |other| other.owner != defender.owner)
                    && self
                        .city_at(x, y)
                        .is_none_or(|city| city.owner == defender.owner)
            })
            .collect();
        let threatened = |x: i32, y: i32| {
            self.map_wrap.eight_way_neighbors(x, y).any(|(nx, ny)| {
                self.any_unit_at(nx, ny, |other| {
                    self.at_war(other.owner, defender.owner)
                        && other.kind.attack_strength() > 0
                        && self.unit_visible_to(defender.owner, other)
                })
            })
        };
        open.iter()
            .copied()
            .find(|&(x, y)| !threatened(x, y))
            .or(open.first().copied())
    }

    fn retreat_succeeds(&mut self, odds: RetreatOdds) -> bool {
        self.rand_below(odds.of) < odds.own
    }

    /// The attacker has just lost all but one hit point.
    pub(in crate::sim) fn roll_attacker_retreat(&mut self, fight: &Fight) -> Option<Retreat> {
        let odds = fight.attacker_retreat?;
        self.retreat_succeeds(odds).then_some(Retreat {
            side: RetreatSide::Attacker,
            to: None,
        })
    }

    /// The defender has just lost all but one hit point. With nowhere to go
    /// it fights on, its roll spent.
    pub(in crate::sim) fn roll_defender_retreat(
        &mut self,
        fight: &Fight,
        attacker: &Unit,
        defender: &Unit,
    ) -> Option<Retreat> {
        let odds = fight.defender_retreat?;
        if !self.retreat_succeeds(odds) {
            return None;
        }
        let to = self.retreat_destination(defender, (attacker.x, attacker.y))?;
        Some(Retreat {
            side: RetreatSide::Defender,
            to: Some(to),
        })
    }

    /// Moves a retreating defender to the tile it fled to. It is no longer
    /// fortified, but has not spent any movement and can still heal.
    pub(in crate::sim) fn apply_retreat(
        &mut self,
        defender_id: crate::sim::UnitId,
        retreat: Retreat,
    ) {
        let moved = self.unit_by_id(defender_id).is_some_and(|unit| unit.moved);
        if let Some((x, y)) = retreat.to {
            self.enter_tile(defender_id, x, y, 0, None);
            if let Some(unit) = self.units.iter_mut().find(|unit| unit.id == defender_id) {
                unit.moved = moved;
            }
        }
    }
}

#[cfg(test)]
mod tests;
