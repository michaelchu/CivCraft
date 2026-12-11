//! Civ III Conquests retreat: a fast land unit that would die in a fight can
//! survive it with 1 hit point. Design and owner decisions:
//! `docs/superpowers/specs/2026-12-11-retreat-design.md`.
//!
//! Eligibility and odds are community-sourced (Conquests manual, ch. 8, and
//! CivFanatics testing), with the BIQ experience-level `retreat_bonus_percent`
//! (34/50/58/66) as the definite input. Owner decisions (2026-12-11): fast
//! attackers and fast defenders both retreat; the chance is
//! `100 * A / (D + 50)`; the attacker never advances into a vacated tile;
//! Armies never retreat; a unit that starts the battle at 1 HP may retreat.

use crate::sim::unit_rules::{default_experience_rank, experience_rank};
use crate::sim::{EIGHT_WAY_DIRS, Simulation, Unit, UnitKind};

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

/// `100 * A / (D + 50)` percent, A the retreating unit's and D its
/// opponent's `retreat_bonus_percent`, clamped to 0..=100.
pub(in crate::sim) fn retreat_chance_percent(own_bonus: i32, opponent_bonus: i32) -> i32 {
    (100 * own_bonus / (opponent_bonus + 50).max(1)).clamp(0, 100)
}

impl Simulation {
    /// The unit's retreat bonus; an Army (or a missing record) counts as the
    /// default rank.
    fn retreat_bonus(unit: &Unit) -> i32 {
        let rank = if unit.kind == UnitKind::Army {
            default_experience_rank()
        } else {
            unit.veteran
        };
        experience_rank(rank).retreat_bonus_percent
    }

    /// Whether `retreater` could survive a lethal round against `opponent`,
    /// before the roll. `opponent_hp` is the opponent's hit points now.
    pub(in crate::sim) fn retreat_possible(
        retreater: &Unit,
        opponent: &Unit,
        opponent_hp: i32,
    ) -> bool {
        retreater.kind.is_fast()
            && !opponent.kind.is_fast()
            && retreater.kind != UnitKind::Army
            && opponent_hp >= 2
    }

    /// The tile a defender flees to: adjacent, enterable, with no foreign
    /// unit or city, farthest from the attacker, ties by direction order.
    pub(in crate::sim) fn retreat_destination(
        &self,
        defender: &Unit,
        attacker_pos: (i32, i32),
    ) -> Option<(i32, i32)> {
        let from_attacker: Vec<(i32, i32)> = EIGHT_WAY_DIRS
            .into_iter()
            .filter_map(|(dx, dy)| {
                self.map_wrap
                    .eight_way_offset(attacker_pos.0, attacker_pos.1, dx, dy)
            })
            .collect();
        let mut best: Option<(i32, (i32, i32))> = None;
        for (dx, dy) in EIGHT_WAY_DIRS {
            let Some((tx, ty)) = self
                .map_wrap
                .eight_way_offset(defender.x, defender.y, dx, dy)
            else {
                continue;
            };
            if (tx, ty) == attacker_pos
                || self.treaty_blocks_move(defender, tx, ty)
                || self.movement_cost_for(defender, tx, ty).is_none()
                || self.any_unit_at(tx, ty, |other| {
                    other.owner != defender.owner
                        && !self.diplomacy.military_access(defender.owner, other.owner)
                })
                || self
                    .city_at_cached(tx, ty)
                    .is_some_and(|city| city.owner != defender.owner)
            {
                continue;
            }
            let distance = if from_attacker.contains(&(tx, ty)) {
                1
            } else {
                2
            };
            if best.is_none_or(|(score, _)| distance > score) {
                best = Some((distance, (tx, ty)));
            }
        }
        best.map(|(_, tile)| tile)
    }

    /// Rolls the retreat for `retreater` at the moment a lost round would
    /// kill it. `None` means it dies. Draws from the game's random stream
    /// only when a retreat is possible. `fight_tile` is the defender's tile.
    pub(in crate::sim) fn roll_retreat(
        &mut self,
        side: RetreatSide,
        attacker: &Unit,
        defender: &Unit,
        opponent_hp: i32,
        fight_tile: (i32, i32),
    ) -> Option<Retreat> {
        let (retreater, opponent) = match side {
            RetreatSide::Attacker => (attacker, defender),
            RetreatSide::Defender => (defender, attacker),
        };
        if !Self::retreat_possible(retreater, opponent, opponent_hp) {
            return None;
        }
        let to = match side {
            RetreatSide::Attacker => None,
            RetreatSide::Defender => {
                // A city defender holds its city; others need a free tile.
                if self.city_at(fight_tile.0, fight_tile.1).is_some() {
                    return None;
                }
                Some(self.retreat_destination(defender, (attacker.x, attacker.y))?)
            }
        };
        let chance = retreat_chance_percent(
            Self::retreat_bonus(retreater),
            Self::retreat_bonus(opponent),
        );
        (self.rand_below(100) < chance).then_some(Retreat { side, to })
    }

    /// Moves a retreating defender to the tile it fled to. The attacker never
    /// follows.
    pub(in crate::sim) fn apply_retreat(
        &mut self,
        defender_id: crate::sim::UnitId,
        retreat: Retreat,
    ) {
        if let Some((x, y)) = retreat.to {
            self.enter_tile(defender_id, x, y, 0, None);
        }
    }
}

#[cfg(test)]
mod tests;
