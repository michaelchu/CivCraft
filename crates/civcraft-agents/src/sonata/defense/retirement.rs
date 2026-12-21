//! A paid surplus has to be real at the time of disbandment. No inferred
//! inactivity, forecast replacements or soldiers promised to a voyage.
use super::{Memory, OwnCity, OwnUnit, Role, Survey, holds_city, naval, outdated};
use crate::sonata::{campaigns, memory::Status, plans};
use civcraft_sim::agent_api::UnitSupport;

/// Shared with the last-resort insolvency guard. A wounded veteran cannot
/// be identified reliably, so keep the healing assignment as well as the
/// visible hit-point advantage.
pub(in crate::sonata) fn protected(memory: &Memory, unit: &OwnUnit) -> bool {
    memory.director.signature == Some(unit.kind)
        || unit.hp > unit.kind.stats().hp
        || naval::reserved(memory, unit.id)
        || memory.director.fronts.post(unit.id).is_some()
        || memory.assignment(unit.id).is_some_and(|job| {
            matches!(job.role, Role::Campaign | Role::Escort)
                || matches!(job.status, Status::Healing | Status::Moving)
        })
}

/// The candidate must already be an obsolete reserve in the city, with
/// no affordable upgrade. Require an actual stronger defense on the tile
/// after removal. Old assault troops must also leave a spare responder.
pub(super) fn saving(
    memory: &Memory,
    survey: &Survey,
    unit: &OwnUnit,
    city: &OwnCity,
    units: &[OwnUnit],
    slots: UnitSupport,
) -> Option<i32> {
    let pay = slots.gold_with(0) - slots.gold_with(-1);
    let stats = unit.kind.stats();
    let attacker = campaigns::can_assault(unit.kind, true);
    if pay <= 0
        || !unit.uses_support
        || !survey.support_constrained(pay)
        || protected(memory, unit)
        || unit.hp < stats.hp
        || stats.moves > 1
        || stats.bombard > 0
        || unit.kind.amphibious()
        || unit.kind.blitz()
        || stats.ignores_terrain
        || memory.city_lost
        || !memory.home_guard.is_empty()
        || memory.wartime.critical
        || memory.campaigns.demand.is_some()
        || (attacker && memory.strike.is_some_and(|s| !s.outmatched))
        || survey.threatened(city.id)
        || survey.at_risk(city.id)
        || memory.director.fronts.alerted((city.x, city.y))
    {
        return None;
    }
    let garrison = plans::garrison_plan(memory, city.id);
    let required = survey.need_of(city.id) + usize::from(attacker);
    let standing = units
        .iter()
        .filter(|u| u.id != unit.id && (u.x, u.y) == (city.x, city.y))
        .filter(|u| holds_city(memory, u, city, garrison))
        .filter(|u| {
            memory
                .assignment(u.id)
                .is_none_or(|job| job.status != Status::Moving)
        })
        .filter(|u| u.hp >= u.kind.stats().hp && outdated(unit.kind, Some(u.kind)))
        .take(required)
        .count();
    (standing >= required).then_some(pay)
}

#[cfg(test)]
mod tests {
    use super::*;
    use civcraft_sim::agent_api::{Building, CityId, Production, UnitId, UnitKind};

    #[test]
    fn only_paid_redundant_regulars_with_actual_local_cover_can_retire() {
        let mut m = Memory::default();
        m.director.enabled = true;
        let mut s = Survey::default();
        let city = OwnCity {
            id: CityId::new(1),
            x: 3,
            y: 4,
            size: 5,
            production: Production::Building(Building::LIBRARY),
            build_choices: vec![Production::Unit(UnitKind::Rifleman)],
        };
        let regular = |id, kind: UnitKind| OwnUnit {
            id: UnitId::new(id),
            kind,
            x: 3,
            y: 4,
            hp: kind.stats().hp,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        };
        let mut old = regular(1, UnitKind::Warrior);
        let guard = regular(2, UnitKind::Rifleman);
        m.assign(old.id, Role::Reserve, None);
        m.assign(guard.id, Role::Reserve, None);
        let slots = UnitSupport {
            free: Some(1),
            eligible: 2,
            price: 2,
        };
        let check = |m: &Memory, s: &Survey, old: &OwnUnit| {
            saving(m, s, old, &city, std::slice::from_ref(&guard), slots)
        };
        assert_eq!(check(&m, &s, &old), Some(2));
        let assault = regular(1, UnitKind::Swordsman);
        assert_eq!(check(&m, &s, &assault), None);
        let home = [guard.clone(), regular(3, UnitKind::Rifleman)];
        assert_eq!(saving(&m, &s, &assault, &city, &home, slots), Some(2));
        m.strike = Some(crate::sonata::memory::StrikeNote {
            rival: 1,
            target: CityId::new(2),
            staging: (city.x, city.y),
            wanted: 0,
            afford: 1,
            outmatched: false,
        });
        assert_eq!(saving(&m, &s, &assault, &city, &home, slots), None);
        m.strike = None;
        assert_eq!(saving(&m, &s, &old, &city, &[], slots), None);
        assert_eq!(
            saving(
                &m,
                &s,
                &old,
                &city,
                std::slice::from_ref(&guard),
                UnitSupport {
                    free: Some(2),
                    ..slots
                }
            ),
            None
        );
        old.uses_support = false;
        assert_eq!(check(&m, &s, &old), None);
        old.uses_support = true;
        old.hp += 1;
        assert_eq!(check(&m, &s, &old), None);
        old.hp -= 1;
        m.director.signature = Some(old.kind);
        assert_eq!(check(&m, &s, &old), None);
        m.director.signature = None;
        m.assign(guard.id, Role::Campaign, None);
        assert_eq!(check(&m, &s, &old), None);
        m.assign(guard.id, Role::Reserve, None);
        s.spare_gold = 2;
        assert_eq!(check(&m, &s, &old), None);
        s.spare_gold = 0;
        s.threats.push(super::super::CityThreat {
            city: city.id,
            threat: 1.,
            arrival: Some(1),
            war_arrival: Some(1),
            need: 1,
            front: 0,
            adjusted_garrison: false,
        });
        assert_eq!(check(&m, &s, &old), None);
    }
}
