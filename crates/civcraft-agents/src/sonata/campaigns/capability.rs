//! Compare legal assault units by delivered strength. Forecasting actual
//! battles still belongs to the combat model, including defender-specific odds.
use super::{can_take, is_siege};
use crate::sonata::constants::{ASSAULT_FLOOR_ODDS, COMMITTED_FLOOR_ODDS, ETA_SCALE};
use crate::sonata::{memory::Memory, plans};
use civcraft_sim::agent_api::{OwnCity, Production, UnitKind};
use std::cmp::Reverse;

pub(crate) fn is_strike_kind(kind: UnitKind) -> bool {
    can_assault(kind, false)
}

/// An assault is a job, not an immutable unit type. A balanced archer
/// replacement or a versatile veteran can be a genuine attacker. Reserve
/// eligibility and the defender-specific odds are separate requirements.
/// A basic guard with attack 1 never becomes an assault unit this way.
pub(crate) fn can_assault(kind: UnitKind, directed: bool) -> bool {
    let s = kind.stats();
    can_take(kind)
        && (s.attack > s.defense
            || (s.attack == s.defense && s.moves > 1)
            || (directed && s.attack >= 2 && 3 * s.attack >= 2 * s.defense))
}

/// The same set of eligible attackers and the same minimum odds are
/// applied to the real force, hypothetical reinforcements and imagined
/// sieges. A signature unit gets a *ranking* edge only for a favorable
/// engagement that already passes the ordinary odds and exchange checks.
#[derive(Clone, Copy)]
pub(crate) struct AssaultPolicy {
    pub(super) directed: bool,
    pub(super) floor: f64,
    inspire: Option<UnitKind>,
}

impl AssaultPolicy {
    pub(crate) fn launch(memory: &Memory) -> Self {
        let d = &memory.director;
        Self {
            directed: d.enabled,
            floor: ASSAULT_FLOOR_ODDS,
            inspire: d
                .signature
                .filter(|_| d.enabled && d.golden && d.window >= 60),
        }
    }

    pub(super) fn committed(memory: &Memory) -> Self {
        Self {
            floor: COMMITTED_FLOOR_ODDS,
            ..Self::launch(memory)
        }
    }

    pub(in crate::sonata) fn rank(self, kind: UnitKind, chance: f64) -> f64 {
        if self.inspire == Some(kind) && chance >= 0.6 {
            chance + 0.025
        } else {
            chance
        }
    }
}

/// Marginal mission values are planning preferences, never combat modifiers.
/// Keeping the same mission at every comparison lets a hybrid serve on either
/// side of a front without counting a single body twice.
pub(super) fn field_power(kind: UnitKind, directed: bool) -> i32 {
    let base = strike_value(kind);
    if !directed {
        return base;
    }
    let s = kind.stats();
    base + 2 * i32::from(s.ignores_terrain)
        + i32::from(kind.blitz()) * s.attack
        + (s.hp - 3).max(0) * s.attack
}

pub(crate) fn landing_value(kind: UnitKind) -> i32 {
    field_power(kind, true) + i32::from(kind.amphibious()) * 2 * kind.stats().attack
}

pub(crate) fn scout_value(kind: UnitKind) -> i32 {
    let s = kind.stats();
    6 * s.moves + 4 * i32::from(s.ignores_terrain) + s.defense.min(3)
}

pub(super) fn siege_value(kind: UnitKind) -> i32 {
    let s = kind.stats();
    4 * s.bombard * s.rate_of_fire
        + s.bombard_range
        + i32::from(kind.has_lethal_bombard_against(UnitKind::Warrior)) * s.bombard
}

/// A garrison must still stop the same blow. A flexible defender is worth
/// at most two extra turns in a safe workshop. In an emergency it must cost
/// no more than the immediately available conventional defender.
pub(crate) fn defender_for(
    city: &OwnCity,
    directed: bool,
    urgent: bool,
    shields: i32,
) -> Option<UnitKind> {
    let basic = plans::best_defender(city)?;
    if !directed || shields <= 0 {
        return Some(basic);
    }
    let hold = basic.stats();
    let budget = hold.cost + if urgent { 0 } else { 2 * shields };
    legal(city, true)
        .filter(|&k| {
            let s = k.stats();
            k.can_fortify()
                && s.defense >= hold.defense
                && s.attack > hold.attack
                && s.cost <= budget
                && s.pop_cost <= hold.pop_cost
                && (!k.requires_support() || basic.requires_support())
        })
        .max_by_key(|&k| (field_power(k, true), -k.stats().cost, Reverse(k.index())))
        .or(Some(basic))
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
    pub(super) fn build(self, kind: UnitKind) -> i32 {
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
    fn value(self, kind: UnitKind, directed: bool) -> i32 {
        (1000.0 * f64::from(field_power(kind, directed))
            / (1.0 + f64::from(self.eta(kind)) / ETA_SCALE)) as i32
    }

    fn rank(self, kind: UnitKind, directed: bool) -> (i32, i32, Reverse<usize>) {
        (
            self.value(kind, directed),
            -kind.stats().cost,
            Reverse(kind.index()),
        )
    }

    #[cfg(test)]
    pub(crate) fn best(self, city: &OwnCity, max_build: i32) -> Option<UnitKind> {
        self.best_for(city, max_build, false)
    }

    pub(crate) fn best_for(
        self,
        city: &OwnCity,
        max_build: i32,
        directed: bool,
    ) -> Option<UnitKind> {
        legal(city, directed)
            .filter(|&k| self.build(k) <= max_build)
            .max_by_key(|&k| self.rank(k, directed))
    }

    /// The short Golden Age opportunity can break a close choice. Never
    /// substitute an attacker for a requested battery, a unit not present in
    /// this city's legal resource menu or a unit past its delivery deadline.
    pub(in crate::sonata) fn prefer_signature(
        self,
        city: &OwnCity,
        memory: &Memory,
        chosen: UnitKind,
        max_build: i32,
    ) -> UnitKind {
        let doctrine = &memory.director;
        if !doctrine.enabled || doctrine.window < 60 || !doctrine.golden {
            return chosen;
        }
        let Some(unique) = doctrine.signature else {
            return chosen;
        };
        if unique == chosen
            || !city.build_choices.contains(&Production::Unit(unique))
            || self.build(unique) > max_build
            || self.eta(unique) > self.eta(chosen).saturating_add(3)
            || (unique.requires_support() && !chosen.requires_support())
            || unique.stats().pop_cost > chosen.stats().pop_cost
        {
            return chosen;
        }
        let comparable = if is_siege(chosen) {
            is_siege(unique) && siege_value(unique) >= siege_value(chosen)
        } else {
            can_assault(chosen, true)
                && can_assault(unique, true)
                && self.value(unique, true) * 10 >= self.value(chosen, true) * 9
        };
        if comparable { unique } else { chosen }
    }

    pub(crate) fn trace(self, city: &OwnCity, chosen: UnitKind, directed: bool) -> String {
        let runner = legal(city, directed)
            .filter(|&k| k != chosen)
            .max_by_key(|&k| self.rank(k, directed));
        format!(
            "city={} chosen={} value={} eta={} runner={} value2={} eta2={} legal={}",
            city.id.get(),
            chosen.index(),
            self.value(chosen, directed),
            self.eta(chosen),
            runner.map_or(-1, |k| k.index() as i32),
            runner.map_or(-1, |k| self.value(k, directed)),
            runner.map_or(-1, |k| self.eta(k)),
            legal(city, directed).count()
        )
    }
}

fn legal(city: &OwnCity, directed: bool) -> impl Iterator<Item = UnitKind> + '_ {
    city.build_choices
        .iter()
        .filter_map(move |choice| match *choice {
            Production::Unit(kind) if can_assault(kind, directed) => Some(kind),
            _ => None,
        })
}

/// When researching or forecasting a hypothetical force, no source
/// workshop is assigned yet. Compare raw capability per reinforcement slot.
pub(crate) fn attacker_for(city: &OwnCity, directed: bool) -> Option<UnitKind> {
    legal(city, directed).max_by_key(|&k| {
        (
            field_power(k, directed),
            -k.stats().cost,
            Reverse(k.index()),
        )
    })
}

pub(super) fn travel(distance: i32, kind: UnitKind) -> i32 {
    let moves = kind.stats().moves.max(1);
    distance.saturating_add(moves - 1) / moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::CityId;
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
        assert!(near.rank(foot, false) > near.rank(mounted, false));
        assert!(far.rank(foot, false) < far.rank(mounted, false));
        assert_eq!(far.eta(mounted), 21);
        let funded = Workshop { stored: 70, ..near };
        assert!(funded.rank(mounted, false) > funded.rank(foot, false));
        assert!(is_strike_kind(UnitKind::Samurai));
        assert!(!is_strike_kind(UnitKind::Warrior));
        assert!(strike_value(UnitKind::MedievalInfantry) > strike_value(foot));
    }

    fn town(units: &[UnitKind]) -> OwnCity {
        OwnCity {
            id: CityId::new(4),
            x: 2,
            y: 2,
            size: 4,
            production: Production::Unit(units[0]),
            build_choices: units.iter().copied().map(Production::Unit).collect(),
        }
    }

    #[test]
    fn hybrid_attackers_can_muster_and_defend_without_promoting_basic_guards() {
        use UnitKind as U;
        let depot = Workshop {
            shields: 5,
            stored: 0,
            distance: 2,
        };
        for kind in [U::Bowman, U::JavelinThrower, U::Legionary] {
            let c = town(&[U::Spearman, kind]);
            assert!(!can_assault(kind, false));
            assert!(can_assault(kind, true));
            assert_eq!(attacker_for(&c, false), None);
            assert_eq!(attacker_for(&c, true), Some(kind));
            assert_eq!(depot.best_for(&c, 6, true), Some(kind));
            assert_eq!(depot.best_for(&c, 3, true), None);
            assert_eq!(defender_for(&c, true, false, 5), Some(kind));
        }
        for k in [
            U::Warrior,
            U::Spearman,
            U::Hoplite,
            U::Worker,
            U::Catapult,
            U::ManOWar,
        ] {
            assert!(!can_assault(k, true));
        }
        let c = town(&[U::Spearman, U::JavelinThrower]);
        assert_eq!(defender_for(&c, true, true, 6), Some(U::Spearman));
        assert_eq!(defender_for(&c, true, false, 1), Some(U::Spearman));
        assert_eq!(defender_for(&c, false, false, 10), Some(U::Spearman));
        let c = town(&[U::Spearman, U::Bowman]);
        assert_eq!(defender_for(&c, true, true, 6), Some(U::Bowman));
        let c = town(&[U::Bowman, U::Pikeman]);
        assert_eq!(defender_for(&c, true, false, 10), Some(U::Pikeman));
    }

    #[test]
    fn a_signature_needs_a_live_job_and_an_open_window() {
        use UnitKind as U;
        let mut memory = Memory::default();
        let depot = Workshop {
            shields: 10,
            stored: 0,
            distance: 1,
        };
        let c = town(&[U::Berserk, U::MedievalInfantry]);
        let mut prefer = |enabled, window| {
            memory.director.enabled = enabled;
            memory.director.window = window;
            memory.director.golden = true;
            memory.director.signature = Some(U::Berserk);
            depot.prefer_signature(&c, &memory, U::MedievalInfantry, 8)
        };
        assert_eq!(prefer(false, 80), U::MedievalInfantry);
        assert_eq!(prefer(true, 0), U::MedievalInfantry);
        assert_eq!(prefer(true, 80), U::Berserk);
        assert_eq!(
            depot.prefer_signature(&c, &memory, U::MedievalInfantry, 5),
            U::MedievalInfantry
        );
        assert_eq!(
            depot.prefer_signature(&c, &memory, U::Catapult, 8),
            U::Catapult
        );
        assert_eq!(
            depot.prefer_signature(&town(&[U::Knight]), &memory, U::Knight, 8),
            U::Knight
        );
        let outclassed = town(&[U::Berserk, U::Tank]);
        assert_eq!(
            depot.prefer_signature(&outclassed, &memory, U::Tank, 12),
            U::Tank
        );
    }

    #[test]
    fn a_golden_age_never_licenses_a_losing_exchange() {
        let mut m = Memory::default();
        m.director.enabled = true;
        m.director.signature = Some(UnitKind::Bowman);
        m.director.golden = true;
        m.director.window = 80;
        let policy = AssaultPolicy::launch(&m);
        assert_eq!(policy.rank(UnitKind::Bowman, 0.3), 0.3);
        assert!(policy.rank(UnitKind::Bowman, 0.7) > policy.rank(UnitKind::Archer, 0.7));
        assert!(policy.rank(UnitKind::Bowman, 0.7) < policy.rank(UnitKind::Swordsman, 0.8));
        m.director.golden = false;
        assert_eq!(AssaultPolicy::launch(&m).rank(UnitKind::Bowman, 0.7), 0.7);
    }

    #[test]
    fn forecasts_distinguish_landing_strength_ground_scouts_and_lethal_siege() {
        use UnitKind as U;
        assert!(landing_value(U::Berserk) > field_power(U::Berserk, true));
        assert_eq!(landing_value(U::Knight), field_power(U::Knight, true));
        assert!(scout_value(U::Conquistador) > scout_value(U::Knight));
        assert!(siege_value(U::Hwacha) > siege_value(U::Cannon));
        assert!(field_power(U::Cossack, true) > field_power(U::Cossack, false));
    }
}
