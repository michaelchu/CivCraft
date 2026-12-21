//! The same window informs diplomacy, military demand and technology choice.
//! The city menu is authoritative for production. A resource at the capital
//! is only evidence for planning ahead, never proof that a city can train.
use super::{Director, forecast::Outlook};
use crate::sonata::constants::STRIKE_TECH_VALUE;
use civcraft_sim::agent_api::{OwnCity, Production, SeatView, Tech, UnitKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum State {
    #[default]
    None,
    NoPort,
    Locked,
    MissingInput,
    Superseded,
    NoWorkshop,
    Late,
    Outclassed,
    Available,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Opportunity {
    pub(super) kind: Option<UnitKind>,
    pub(super) window: u8,
    pub(super) golden: bool,
    pub(super) obsolete: bool,
    pub(super) state: State,
}

fn edge(kind: UnitKind, base: UnitKind) -> i32 {
    let a = kind.stats();
    let b = base.stats();
    ((a.attack - b.attack).max(0)
        + (a.defense - b.defense).max(0)
        + (a.moves - b.moves).max(0)
        + (a.bombard - b.bombard).max(0)
        + i32::from(kind.blitz() && !base.blitz())
        + i32::from(kind.amphibious() && !base.amphibious())
        + i32::from(a.ignores_terrain && !b.ignores_terrain)
        + i32::from(a.cost < b.cost)
        + i32::from(
            kind.has_lethal_bombard_against(UnitKind::Warrior)
                && !base.has_lethal_bombard_against(UnitKind::Warrior),
        ))
    .min(4)
}

// A better attacker alone doesn't supersede a flexible guard, a fast
// explorer, a bombard unit, a carrier or an amphibious landing force.
fn outclassed(kind: UnitKind, alternative: UnitKind) -> bool {
    let a = kind.stats();
    let b = alternative.stats();
    kind.is_naval() == alternative.is_naval()
        && kind.is_fixed_wing_aircraft() == alternative.is_fixed_wing_aircraft()
        && (!kind.amphibious() || alternative.amphibious())
        && (!kind.blitz() || alternative.blitz())
        && (!a.ignores_terrain || b.ignores_terrain)
        && alternative.transport_capacity() >= kind.transport_capacity()
        && b.moves >= a.moves
        && b.defense >= a.defense
        && b.attack >= a.attack
        && b.bombard * b.rate_of_fire >= a.bombard * a.rate_of_fire
        && (b.attack > a.attack || b.defense > a.defense || b.bombard > a.bombard)
        && b.cost <= a.cost * 2
}

fn timing(edge: i32, eta: i32, golden: bool, surpassed: bool, war: bool, deployed: usize) -> u8 {
    let delay = (eta - 10).clamp(0, 18);
    let benefit = 53 + 6 * edge + 11 * i32::from(golden) + 9 * i32::from(war)
        - 30 * i32::from(surpassed)
        - 2 * delay
        - 4 * (deployed.min(4) as i32);
    benefit.clamp(0, 100) as u8
}

pub(super) fn opportunity(view: &SeatView<'_>, cities: &[OwnCity], o: &Outlook) -> Opportunity {
    let Some((kind, base, golden)) = view.signature_unit() else {
        return Opportunity::default();
    };
    let mut result = Opportunity {
        kind: Some(kind),
        golden,
        ..Default::default()
    };
    let build = Production::Unit(kind);
    let legal = |c: &OwnCity| c.build_choices.contains(&build);
    result.state = if kind.is_naval() && o.ports == 0 {
        State::NoPort
    } else if !cities.iter().any(legal) {
        if view.signature_superseded() {
            result.obsolete = true;
            State::Superseded
        } else if kind.required_tech().is_some_and(|t| !view.knows_advance(t)) {
            State::Locked
        } else if view
            .unit_inputs(kind)
            .iter()
            .any(|&r| !view.has_resource(r))
        {
            State::MissingInput
        } else {
            State::NoWorkshop
        }
    } else {
        let cost = kind.stats().cost;
        let eta = cities
            .iter()
            .filter(|c| legal(c))
            .filter_map(|c| {
                let details = view.city_details(c.id)?;
                let shields = details.shield_surplus;
                if shields <= 0 {
                    return None;
                }
                // Do not assume the shields in another project's box transfer.
                let invested = if c.production == build {
                    details.shields_stored
                } else {
                    0
                };
                Some((cost - invested).max(1).saturating_add(shields - 1) / shields)
            })
            .min();
        if let Some(eta) = eta.filter(|&t| t < o.left as i32) {
            let units = view.units();
            let deployed = units.iter().filter(|u| u.kind == kind).count()
                + cities.iter().filter(|c| c.production == build).count();
            let surpassed = units.iter().any(|u| outclassed(kind, u.kind))
                || cities
                    .iter()
                    .flat_map(|c| &c.build_choices)
                    .any(|&b| matches!(b, Production::Unit(other) if outclassed(kind,other)));
            result.window = timing(edge(kind, base), eta, golden, surpassed, o.war, deployed);
            if surpassed {
                State::Outclassed
            } else {
                State::Available
            }
        } else {
            State::Late
        }
    };
    result
}

pub(super) fn research(view: &SeatView<'_>, d: &Director) -> Option<(Tech, f64)> {
    let (kind, base, golden) = view.signature_unit()?;
    let tech = kind.required_tech()?;
    let p = d.priorities;
    if d.obsolete || view.knows_advance(tech) || (kind.is_naval() && p.maritime == 0) {
        return None;
    }
    let mut uncertain = false;
    for resource in view.unit_inputs(kind) {
        if resource
            .visibility_tech()
            .is_some_and(|t| !view.knows_advance(t))
        {
            uncertain = true;
        } else if !view.has_resource(resource) {
            return None;
        }
    }
    let priority = if kind.is_naval() {
        p.maritime
    } else if kind.stats().attack < kind.stats().defense {
        p.defense
    } else if kind.stats().attack == kind.stats().defense {
        p.offense.max(p.defense)
    } else {
        p.offense
    };
    let value = STRIKE_TECH_VALUE
        * (1.0 + f64::from(edge(kind, base)) / 3.0 + if golden { 0.5 } else { 0. })
        * f64::from(priority)
        / 60.;
    Some((tech, if uncertain { value * 0.4 } else { value }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signature_priority_changes_with_reach_army_and_golden_age() {
        assert!(edge(UnitKind::Bowman, UnitKind::Archer) > 0);
        assert!(edge(UnitKind::JavelinThrower, UnitKind::Archer) > 0);
        assert!(edge(UnitKind::Panzer, UnitKind::Tank) > 0);
        assert!(!outclassed(UnitKind::Bowman, UnitKind::Longbowman));
        assert!(outclassed(UnitKind::Bowman, UnitKind::Swordsman));
        assert!(!outclassed(UnitKind::Berserk, UnitKind::Cavalry));
        let timely = timing(1, 6, true, false, false, 0);
        assert!(timely >= 60);
        assert!(timely > timing(1, 6, false, false, false, 0));
        assert!(timely > timing(1, 6, true, false, false, 2));
        assert!(timely > timing(1, 20, true, false, false, 0));
        assert!(timely > timing(1, 6, true, true, true, 0));
    }
}
