//! Compare legal assault units by delivered strength. Forecasting actual
//! battles still belongs to the combat model, including defender-specific odds.
use super::can_take;
use crate::sonata::constants::ETA_SCALE;
use civcraft_sim::agent_api::{OwnCity, Production, UnitKind};
use std::cmp::Reverse;

pub(crate) fn is_strike_kind(kind: UnitKind) -> bool {
    let s = kind.stats();
    // Include mobile, balanced assault units without stripping basic guards.
    can_take(kind) && (s.attack > s.defense || (s.attack == s.defense && s.moves > 1))
}

/// Intrinsic capability for research and comparing existing forces. Attack
/// dominates; holding captured ground and redeploying between fights matter
/// even for units arriving on the same turn. These are heuristic weights.
pub(crate) fn strike_value(kind: UnitKind) -> i32 {
    let s = kind.stats();
    8 * s.attack + 2 * s.defense.min(s.attack) + 3 * (s.moves - 1).max(0)
}

#[derive(Clone, Copy)]
pub(crate) struct Workshop {
    pub(crate) shields: i32,
    pub(crate) stored: i32,
    pub(crate) distance: i32,
}

impl Workshop {
    fn build(self, kind: UnitKind) -> i32 {
        if self.shields <= 0 {
            return i32::MAX;
        }
        1 + (kind.stats().cost - self.stored - 1).max(0) / self.shields
    }

    pub(crate) fn eta(self, kind: UnitKind) -> i32 {
        self.build(kind).saturating_add(travel(self.distance, kind))
    }

    // Use the campaign planner's time discount. Cost is paid in construction
    // turns, so stored shields and faster workshops change the preferred unit.
    fn value(self, kind: UnitKind) -> i32 {
        (1000.0 * f64::from(strike_value(kind)) / (1.0 + f64::from(self.eta(kind)) / ETA_SCALE))
            as i32
    }

    fn rank(self, kind: UnitKind) -> (i32, i32, Reverse<usize>) {
        (self.value(kind), -kind.stats().cost, Reverse(kind.index()))
    }

    pub(crate) fn best(self, city: &OwnCity, max_build: i32) -> Option<UnitKind> {
        legal(city)
            .filter(|&k| self.build(k) <= max_build)
            .max_by_key(|&k| self.rank(k))
    }

    pub(crate) fn trace(self, city: &OwnCity, chosen: UnitKind) -> String {
        let runner = legal(city)
            .filter(|&k| k != chosen)
            .max_by_key(|&k| self.rank(k));
        format!(
            "city={} chosen={} value={} eta={} runner={} value2={} eta2={} legal={}",
            city.id.get(),
            chosen.index(),
            self.value(chosen),
            self.eta(chosen),
            runner.map_or(-1, |k| k.index() as i32),
            runner.map_or(-1, |k| self.value(k)),
            runner.map_or(-1, |k| self.eta(k)),
            legal(city).count()
        )
    }
}

fn legal(city: &OwnCity) -> impl Iterator<Item = UnitKind> + '_ {
    city.build_choices
        .iter()
        .filter_map(|choice| match *choice {
            Production::Unit(kind) if is_strike_kind(kind) => Some(kind),
            _ => None,
        })
}

/// When researching or forecasting a hypothetical force, no source
/// workshop is assigned yet. Compare raw capability per reinforcement slot.
pub(crate) fn best_attacker(city: &OwnCity) -> Option<UnitKind> {
    legal(city).max_by_key(|&k| (strike_value(k), -k.stats().cost, Reverse(k.index())))
}

pub(super) fn travel(distance: i32, kind: UnitKind) -> i32 {
    let moves = kind.stats().moves.max(1);
    (distance + moves - 1) / moves
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_close_workshop_prefers_fast_completion_but_distance_rewards_mobility() {
        let near = Workshop {
            shields: 5,
            stored: 0,
            distance: 1,
        };
        let far = Workshop {
            distance: 14,
            ..near
        };
        let foot = UnitKind::Longbowman;
        let mounted = UnitKind::Knight;
        assert!(near.rank(foot) > near.rank(mounted));
        assert!(far.rank(foot) < far.rank(mounted));
        assert_eq!(far.eta(mounted), 21);
        let funded = Workshop { stored: 70, ..near };
        assert!(funded.rank(mounted) > funded.rank(foot));
        assert!(is_strike_kind(UnitKind::Samurai));
        assert!(!is_strike_kind(UnitKind::Warrior));
        assert!(strike_value(UnitKind::MedievalInfantry) > strike_value(foot));
    }
}
