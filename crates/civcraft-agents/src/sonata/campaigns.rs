//! Land campaigns (design E2, E4–E6, E18 and "Planning ahead in
//! campaigns"): choosing a rival city to take, mustering a force, marching,
//! sieging, assaulting and withdrawing.
//!
//! - **Target (E4, E5).** Every known city of a rival we are at war with that
//!   our land reaches is scored `V_city / (1 + ETA / ETA_SCALE) ·
//!   hold_factor`; a target is launched on when the expected kills `K` of the
//!   reserve's attackers reach `UNSEEN_MARGIN · defenders_est`. Too few
//!   attackers for the best target asks the cities for more (E9's campaign
//!   demand), within E9's affordability.
//! - **Phases.** Muster at our city nearest the target (wave 7A: every
//!   unit gathers there), march to the tile beside the target as one
//!   stack, then
//!   siege: bombard first (E18), then assault while E2 allows, or wait a turn
//!   when an imagined comparison says waiting is worth more
//!   (`SIEGE_IMAGINING`).
//! - **End (E6).** Captured; aborted for losses or for odds that fell below
//!   the defenders; ended at the expiry turn; or ended by peace or the target
//!   changing hands. The units go back to the reserve, which walks them to
//!   the nearest city.
//!
//! [`opportunity`] is what the war decision (E13) reads.

mod capability;
mod execution;
mod forecast;
mod fronts;
mod muster;
mod planning;
mod reinforcement;
mod targeting;

pub(crate) use capability::{
    AssaultPolicy, Workshop, attacker_for, can_assault, defender_for, is_strike_kind,
    landing_value, scout_value, strike_value,
};
pub(crate) use execution::{bombard_outside, end_from_sea, execute, landing_check, own, stand};
pub(crate) use forecast::{Attacker, city_value, defenders_of, forecast as estimate};
pub(crate) use fronts::{Fronts, observe_fronts};
pub(crate) use muster::{Delivery, Muster, ground_destination};
pub(crate) use planning::{readiness, review};
pub(crate) use reinforcement::{
    attacker_order, best_siege, strike_staging, strike_unit, wanted_kind,
};
pub(crate) use targeting::{Target, eta, free_force, opportunity};

use super::constants::VETERAN_BONUS;
use super::geometry::{Grid, TileGrid};
use civcraft_sim::agent_api::{OwnUnit, Pact, SeatView, TilePos, UnitKind};

/// A campaign's phases, kept in its plan's `phase`.
pub(crate) const MUSTER: u8 = 0;
pub(crate) const MARCH: u8 = 1;
pub(crate) const SIEGE: u8 = 2;
/// Wave 10 (E20): an amphibious campaign's force boards and sails, between
/// its muster in the port and its march from the landing.
pub(crate) const SAIL: u8 = 3;

fn phase_name(phase: u8) -> &'static str {
    match phase {
        MUSTER => "muster",
        MARCH => "march",
        SAIL => "sail",
        _ => "siege",
    }
}

// --- Unit classes ---

/// A land unit that fights: it has attack and can hold a city.
pub(crate) fn is_attacker(kind: UnitKind) -> bool {
    land_military(kind) && kind.stats().attack > 0
}

/// A land unit that can take a city (Civ III: a land unit with attack;
/// zero-attack bombard units cannot), as the game's rules say.
pub(crate) fn can_take(kind: UnitKind) -> bool {
    is_attacker(kind) && kind.stats().can_take_city
}

pub(crate) fn land_military(kind: UnitKind) -> bool {
    kind.is_military() && !kind.is_naval() && !kind.is_fixed_wing_aircraft()
}

/// A siege unit (E18): a land unit that bombards and cannot take a city
/// (Catapult, Cannon, Artillery). Missiles and aircraft are left out (they
/// fly), and so are ships. It softens defenders before an assault and
/// needs an escort, having little or no defence of its own.
pub(crate) fn is_siege(kind: UnitKind) -> bool {
    let stats = kind.stats();
    kind.can_bombard()
        && !kind.is_naval()
        && kind.fuel_capacity() == 0
        && stats.attack == 0
        && !stats.can_take_city
}

/// A unit a campaign or strike force is made of: an attacker or a siege
/// unit.
fn is_force(kind: UnitKind) -> bool {
    is_attacker(kind) || is_siege(kind)
}

/// E6's strength of one unit: attack × hp / max hp.
fn unit_strength(kind: UnitKind, hp: i32) -> f64 {
    let stats = kind.stats();
    f64::from(stats.attack) * f64::from(hp) / f64::from(stats.hp.max(hp).max(1))
}

fn own_strength(unit: &OwnUnit) -> f64 {
    unit_strength(unit.kind, unit.hp)
}

/// E6's strength of one living campaign unit at full health (wave 7A): its
/// attack, so that only units lost lower a campaign's strength.
fn full_strength(unit: &OwnUnit) -> f64 {
    f64::from(unit.kind.stats().attack)
}

/// E2's `V_self`: the unit's cost × hp / max hp, plus `VETERAN_BONUS` of its
/// cost per rank. The view gives no rank; hit points above the regular
/// figure are read as ranks.
pub(crate) fn value_self(kind: UnitKind, hp: i32) -> f64 {
    let stats = kind.stats();
    let cost = f64::from(stats.cost);
    let max = stats.hp.max(hp).max(1);
    let ranks = f64::from((hp - stats.hp).max(0));
    cost * f64::from(hp) / f64::from(max) + VETERAN_BONUS * cost * ranks
}

/// E2: attack when the expected value is positive and the chance at least
/// `theta`.
pub(crate) fn should_attack(p_win: f64, v_target: f64, v_self: f64, theta: f64) -> bool {
    let ev = p_win * v_target - (1.0 - p_win) * v_self;
    ev > 0.0 && p_win >= theta
}

// --- The map as the seat knows it ---

/// Known land, by component: two tiles share a component when known land
/// joins them. Unknown tiles count as water.
pub(crate) struct Land {
    component: TileGrid<u32>,
}

impl Land {
    pub(crate) fn new(view: &SeatView<'_>) -> Self {
        let land = TileGrid::from_known_tiles(view, false, |tile| !tile.terrain.is_water());
        Self::from_land_grid(&land)
    }

    fn from_land_grid(land: &TileGrid<bool>) -> Self {
        let mut component = TileGrid::with_grid(land.grid(), land.width(), land.height(), 0u32);
        let mut next = 0u32;
        for start in 0..land.len() {
            if !*land.get_index(start) || *component.get_index(start) != 0 {
                continue;
            }
            next += 1;
            component.set_index(start, next);
            let mut stack = vec![start];
            while let Some(at) = stack.pop() {
                let position = component.position(at);
                for neighbour in component.neighbors(position) {
                    if let Some(index) = component.raw_index(neighbour)
                        && *land.get_index(index)
                        && *component.get_index(index) == 0
                    {
                        component.set_index(index, next);
                        stack.push(index);
                    }
                }
            }
        }
        Self { component }
    }

    pub(crate) fn grid(&self) -> Grid {
        self.component.grid()
    }

    /// Only the reserve able to reach the muster by known land can
    /// contribute to the launch forecast, even when an invasion later sails.
    fn staged<'u>(&self, force: &[&'u OwnUnit], staging: (i32, i32)) -> Vec<&'u OwnUnit> {
        let home = self.component(staging);
        force
            .iter()
            .copied()
            .filter(|u| home != 0 && self.component((u.x, u.y)) == home)
            .collect()
    }

    pub(crate) fn component(&self, position: (i32, i32)) -> u32 {
        self.component.get(position).copied().unwrap_or(0)
    }
}

/// The direction from `from` to the adjacent tile `to`, across the seam of a
/// wrapping map; `None` when they are not neighbours.
pub(crate) fn direction(view: &SeatView<'_>, from: (i32, i32), to: (i32, i32)) -> Option<usize> {
    let size = view.map_size();
    let wrap_width = (size.wraps_horizontally && size.width > 0).then_some(size.width);
    civcraft_sim::agent_api::eight_way_direction_between(
        TilePos::new(from.0, from.1),
        TilePos::new(to.0, to.1),
        wrap_width,
    )
    .map(civcraft_sim::agent_api::EightWayDirection::index)
}

// --- What the seat knows of rivals ---

pub(crate) fn at_war_with(view: &SeatView<'_>, rival: usize) -> bool {
    view.relations()
        .iter()
        .any(|relation| relation.rival == rival && relation.pact == Pact::War)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attack_needs_positive_value_and_the_odds() {
        // Even odds against a unit worth as much: no gain, no attack.
        assert!(!should_attack(0.5, 10.0, 10.0, 0.4));
        // Good odds and value.
        assert!(should_attack(0.7, 10.0, 10.0, 0.6));
        // Good value but odds below the threshold.
        assert!(!should_attack(0.5, 40.0, 10.0, 0.6));
        // A siege accepts worse odds when the prize is worth it.
        assert!(should_attack(0.45, 40.0, 10.0, 0.4));
        assert!(!should_attack(0.45, 5.0, 10.0, 0.4));
    }

    #[test]
    fn a_units_value_follows_its_health_and_rank() {
        let kind = UnitKind::Swordsman;
        let stats = kind.stats();
        let full = value_self(kind, stats.hp);
        assert!((full - f64::from(stats.cost)).abs() < 1e-9);
        let hurt = value_self(kind, 1);
        assert!(hurt < full);
        // One hit point over the regular figure reads as a veteran rank.
        let veteran = value_self(kind, stats.hp + 1);
        assert!((veteran - f64::from(stats.cost) * (1.0 + VETERAN_BONUS)).abs() < 1e-9);
    }

    #[test]
    fn siege_units_are_land_guns_that_cannot_take_a_city() {
        for kind in [
            UnitKind::Catapult,
            UnitKind::Trebuchet,
            UnitKind::Cannon,
            UnitKind::Artillery,
            UnitKind::RadarArtillery,
        ] {
            assert!(is_siege(kind), "{kind:?}");
            assert!(is_force(kind) && !can_take(kind) && !is_strike_kind(kind));
        }
        for kind in [
            UnitKind::Archer,
            UnitKind::Swordsman,
            UnitKind::Frigate,
            UnitKind::Bomber,
            UnitKind::CruiseMissile,
            UnitKind::Worker,
        ] {
            assert!(!is_siege(kind), "{kind:?}");
        }
        assert!(can_take(UnitKind::Swordsman) && is_force(UnitKind::Archer));
    }

    #[test]
    fn directions_follow_the_games_eight_way_order() {
        // Each direction's step on the doubled grid, from an even and an odd
        // row, as `geometry::offset` names the neighbours.
        use super::super::geometry::offset;
        for from in [(5, 6), (5, 7)] {
            let steps = [
                (offset(from, -1, -1), 0),
                (offset(from, 0, -1), 1),
                (offset(from, 1, -1), 2),
                (offset(from, 1, 0), 3),
                (offset(from, 1, 1), 4),
                (offset(from, 0, 1), 5),
                (offset(from, -1, 1), 6),
                (offset(from, -1, 0), 7),
            ];
            for (to, expected) in steps {
                assert_eq!(
                    civcraft_sim::agent_api::eight_way_direction_between(
                        TilePos::new(from.0, from.1),
                        TilePos::new(to.0, to.1),
                        None,
                    )
                    .map(civcraft_sim::agent_api::EightWayDirection::index),
                    Some(expected)
                );
            }
        }
    }

    #[test]
    fn land_components_number_wrapped_continents_and_islands_deterministically() {
        let grid = Grid::wrapping(6, 6);
        let mut tiles = TileGrid::with_grid(grid, 6, 6, false);
        // Continent 1 wraps across the horizontal seam (columns 0 and 5 on row 1).
        assert!(tiles.set((0, 1), true));
        assert!(tiles.set((5, 1), true));
        // Disconnected island at (3, 4).
        assert!(tiles.set((3, 4), true));

        let land = Land::from_land_grid(&tiles);
        assert_eq!(land.component((0, 1)), 1);
        assert_eq!(land.component((5, 1)), 1);
        assert_eq!(land.component((-1, 1)), 1);
        assert_eq!(land.component((3, 4)), 2);
        let soldier = |id, x, y| OwnUnit {
            id: civcraft_sim::agent_api::UnitId::new(id),
            kind: UnitKind::Legionary,
            x,
            y,
            hp: 3,
            moves_left: 1,
            busy: false,
            uses_support: true,
            can_attack: true,
        };
        let army = soldier(1, 5, 1);
        let distant = soldier(2, 3, 4);
        let force = [&army, &distant];
        assert_eq!(land.staged(&force, (0, 1)), [&army]);
        assert_eq!(land.staged(&force, (3, 4)), [&distant]);
        assert!(land.staged(&force, (2, 2)).is_empty());
        // Unknown / water / off-map tiles report 0.
        assert_eq!(land.component((2, 2)), 0);
        assert_eq!(land.component((0, -1)), 0);
        assert_eq!(land.component((0, 6)), 0);

        // Empty map has all zero components.
        let empty = Land::from_land_grid(&TileGrid::with_grid(Grid::wrapping(3, 3), 3, 3, false));
        assert_eq!(empty.component((0, 0)), 0);
    }
}
