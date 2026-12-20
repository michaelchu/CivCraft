//! How good each unit is for its roles (`0x432aaf-0x435716`).

use super::facts::{Facts, Roles};
use crate::rules::unit_capabilities::Capability;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{City, Production, Simulation, UnitKind};

const ROLES: [Role; 20] = [
    Role::Offense,
    Role::Defense,
    Role::Artillery,
    Role::Explore,
    Role::Army,
    Role::CruiseMissile,
    Role::AirBombard,
    Role::AirDefense,
    Role::NavalPower,
    Role::AirTransport,
    Role::NavalTransport,
    Role::NavalCarrier,
    Role::Terraform,
    Role::Settle,
    Role::Leader,
    Role::TacticalNuke,
    Role::Icbm,
    Role::NavalMissileTransport,
    Role::Flag,
    Role::King,
];

/// The best attack, defense and bombard strength among the units a city can
/// build for land, for sea and for air.
pub(super) struct Best([[i32; 3]; 3]);

impl Best {
    pub(super) fn among(kinds: &[UnitKind]) -> Self {
        let mut best = [[1; 3]; 3];
        for kind in kinds {
            let rule = kind.conquests_rule();
            let strengths = [rule.attack, rule.defense, rule.bombard_strength];
            for role in ROLES.into_iter().filter(|&role| kind.has_ai_strategy(role)) {
                let Some(domain) = domain(role) else { continue };
                for (best, strength) in best[domain].iter_mut().zip(strengths) {
                    *best = strength.max(*best);
                }
            }
        }
        Self(best)
    }
}

/// The domain whose best strengths a fighting role is compared with.
fn domain(role: Role) -> Option<usize> {
    match role {
        Role::Offense | Role::Defense | Role::Artillery => Some(0),
        Role::NavalPower
        | Role::NavalTransport
        | Role::NavalCarrier
        | Role::NavalMissileTransport => Some(1),
        Role::AirBombard | Role::AirDefense | Role::AirTransport => Some(2),
        _ => None,
    }
}

/// The unit types' governor categories, as RACE "build often" numbers them
/// (`0x4453e0`).
pub(super) fn role_categories(role: Role) -> u32 {
    match role {
        Role::Offense => 0x2001,
        Role::Defense => 0x2002,
        Role::Explore => 0x2000,
        Role::Army => 1,
        Role::Artillery | Role::CruiseMissile | Role::TacticalNuke | Role::Icbm => 4,
        Role::AirBombard | Role::AirDefense | Role::AirTransport => 0x40,
        Role::NavalPower | Role::NavalTransport => 0x2020,
        Role::NavalCarrier => 0x60,
        Role::Terraform => 0x1d90,
        Role::Settle => 0x88,
        Role::NavalMissileTransport => 0x24,
        Role::Leader | Role::Flag | Role::King => 0,
    }
}

/// Stock PRTO appends records 124..140 after every primary strategy, in
/// base type order. Both the two luck draws and the last tie depend on it.
pub(super) fn production_records(kinds: &[UnitKind]) -> impl Iterator<Item = (UnitKind, Role)> {
    let roles = |kind: UnitKind| {
        ROLES
            .into_iter()
            .filter(move |&role| kind.has_ai_strategy(role))
    };
    kinds
        .iter()
        .filter_map(move |&kind| roles(kind).next().map(|role| (kind, role)))
        .chain(
            kinds
                .iter()
                .flat_map(move |&kind| roles(kind).skip(1).map(move |role| (kind, role))),
        )
}

impl Simulation {
    /// Every unit the city can order, with its score. A unit with two roles
    /// is two records in the BIQ, each scored on its own.
    pub(super) fn unit_scores(
        &mut self,
        city: &City,
        facts: &Facts,
        wants: &Roles,
    ) -> Vec<(i32, UnitKind, Role)> {
        let kinds: Vec<UnitKind> = self
            .buildable_units(city, UnitKind::all())
            .into_iter()
            .filter(|&kind| self.can_produce(city, Production::Unit(kind)))
            .collect();
        let best = Best::among(&kinds);
        let defender = self.best_city_defender(city);
        let site_here = wants[Role::Settle] > 0
            && self
                .city_sites(facts.owner, self.landmass(city.x, city.y))
                .here;
        production_records(&kinds)
            .map(|(kind, role)| {
                let score = if wants[role] > 0 {
                    let quality = unit_quality(kind, role, &best, facts);
                    let score = wants[role] * quality + self.score_luck();
                    let up_to_date = defender == Some(kind) && role == Role::Defense;
                    self.adjusted_unit_score(city, facts, kind, role, up_to_date, site_here, score)
                } else {
                    0
                };
                (score, kind, role)
            })
            .collect()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The steps of one score share everything the loop knows."
    )]
    fn adjusted_unit_score(
        &self,
        city: &City,
        facts: &Facts,
        kind: UnitKind,
        role: Role,
        best_defender: bool,
        site_here: bool,
        score: i32,
    ) -> i32 {
        let order = Production::Unit(kind);
        let shields = facts.forecast.shield_surplus();
        let mut score = (score - self.order_delay(city, shields, order)).max(0);
        let settled = facts.known > 0 && facts.cities > 2;
        if best_defender {
            score = match (facts.defenders(), settled) {
                (..=0, true) => score * 4,
                (..=0, false) => score * 2,
                (1, true) if facts.capital => score * 3,
                (1, true) => score * 2,
                (1, false) => score * 3 / 2,
                _ if facts.missing < facts.desired => score,
                (_, true) => score * 3 / 2,
                (_, false) => score * 5 / 4,
            };
        }
        if role == Role::Settle {
            let few =
                facts.cities + facts.nation[Role::Settle] <= if facts.cities > 1 { 3 } else { 2 };
            if site_here && (few || facts.defenders() > 0) {
                score *= 2;
            }
        }
        if self.starts_golden_age(facts.owner, kind)
            && facts.cities > 2
            && (facts.defenders() > 1 || role == Role::Defense)
            && self.units_of_kind(facts.owner, kind) < (facts.cities + 1) / 2
        {
            score = score * 5 / 4;
        }
        let citizens = kind.stats().pop_cost;
        if citizens > 0 && city.size <= citizens {
            let enough = if self.grows_fast(city) { 1 } else { 2 };
            score = if facts.food_surplus < enough {
                0
            } else if city.size < citizens {
                score * 3 / 4
            } else {
                score * 7 / 8
            };
        }
        // The veto tests this PRTO row, not its alternate strategy.
        if facts.unit_budget_veto && !matches!(role, Role::Offense | Role::Defense | Role::Settle) {
            score = 0;
        }
        self.preferred(facts, role_categories(role), score)
    }

    /// A Granary, or borders that have not grown yet.
    pub(super) fn grows_fast(&self, city: &City) -> bool {
        self.city_has_effect(city, crate::rules::city_build::Effect::Granary)
            || self.city_border_radius(city) == 1
    }

    fn units_of_kind(&self, owner: usize, kind: UnitKind) -> i32 {
        self.units
            .iter()
            .filter(|unit| unit.owner == owner && unit.kind == kind)
            .count() as i32
    }

    /// Whether a victory of `kind` would start its nation's Golden Age.
    pub(super) fn starts_golden_age(&self, owner: usize, kind: UnitKind) -> bool {
        let rule = kind.conquests_rule();
        !self.players[owner].had_golden_age
            && rule.category == "unique"
            && self
                .ai_civilization(owner)
                .is_some_and(|nation| rule.unique_civilization == nation.noun)
    }

    /// The value of a wonder's free units (`0x42dbb0`), for one turn.
    pub(super) fn free_unit_value(&self, owner: usize, kind: UnitKind) -> i32 {
        let rule = kind.conquests_rule();
        let price = self.production_cost(owner, Production::Unit(kind)) / 10;
        let gold = self.players[owner].gold;
        let weight = if price >= gold {
            10
        } else if 10 * price >= 3 * gold {
            5
        } else {
            1
        };
        5 * (rule.attack + rule.defense + rule.moves)
            + rule.operational_range / 3
            + i32::from(rule.zone_of_control > 0)
            + perks(kind)
            + rule.hit_point_bonus
            + price * weight
    }
}

/// Radar, invisibility, a hidden nationality and detection, which every role
/// values alike.
fn perks(kind: UnitKind) -> i32 {
    let rule = kind.conquests_rule();
    i32::from(rule.has_capability(Capability::Radar))
        + 9 * i32::from(rule.has_capability(Capability::Submarine))
        + i32::from(rule.has_capability(Capability::HiddenNationality))
        + 3 * i32::from(rule.detects_submarine())
}

/// How well `kind` fills `role`, each strength a share of the best.
pub(super) fn unit_quality(kind: UnitKind, role: Role, best: &Best, facts: &Facts) -> i32 {
    let rule = kind.conquests_rule();
    let can = |capability| rule.has_capability(capability);
    let [most_attack, most_defense, most_bombard] = best.0[match rule.unit_type {
        1 => 1,
        2 => 2,
        _ => 0,
    }];
    let attack = |weight: i32| weight * rule.attack / most_attack;
    let defense = |weight: i32| weight * rule.defense / most_defense;
    let bombard = |weight: i32| weight * rule.bombard_strength / most_bombard;
    let moves = rule.moves * if can(Capability::IgnoreTerrain) { 3 } else { 1 };
    let guns = rule.bombard_range + rule.rate_of_fire;
    let zone = i32::from(rule.zone_of_control > 0);
    let lethal = i32::from(rule.has_lethal_land_bombard() || rule.has_lethal_sea_bombard());
    let stealth = i32::from(can(Capability::Stealth));
    let flies =
        i32::from(facts.trains_aircraft && (can(Capability::Airlift) || can(Capability::Paradrop)));
    let lands = i32::from(can(Capability::Amphibious) && facts.here[Role::NavalTransport] > 0);
    let seaworthy =
        i32::from(!can(Capability::SinksInSea)) + i32::from(!can(Capability::SinksInOcean));
    let captures = if rule.enslave_result.is_empty() {
        0
    } else {
        rule.attack
    };
    let body = moves + perks(kind) + rule.hit_point_bonus;
    match role {
        Role::Offense => {
            defense(3)
                + attack(7)
                + rule.operational_range / 3
                + zone
                + lands
                + flies
                + captures
                + body
                + 5
        }
        Role::Defense => {
            defense(7) + attack(3) + zone + lands + flies + captures * 2 / 3 + body + 6
        }
        Role::Artillery => bombard(7) + defense(3) + guns + zone + lethal + body + 6,
        Role::Explore => defense(7) + attack(3) + zone + body + 9,
        Role::Army => moves + perks(kind) + 19,
        Role::CruiseMissile => bombard(8) + defense(2) + guns + body + 7,
        Role::AirBombard => {
            let precise = i32::from(matches!(
                kind,
                UnitKind::StealthBomber | UnitKind::StealthFighter | UnitKind::F15
            ));
            bombard(7)
                + defense(3)
                + rule.operational_range
                + rule.rate_of_fire
                + stealth
                + precise
                + lethal
                + body
                + 5
        }
        Role::AirDefense => {
            attack(7)
                + defense(2)
                + bombard(1)
                + rule.operational_range
                + rule.rate_of_fire
                + stealth
                + lethal
                + body
                + 6
        }
        Role::NavalPower => {
            bombard(3)
                + defense(3)
                + attack(4)
                + guns
                + zone
                + seaworthy
                + lethal
                + captures
                + body
                + 4
        }
        Role::AirTransport => defense(10) + rule.operational_range + stealth + body + 8,
        Role::NavalTransport | Role::NavalCarrier | Role::NavalMissileTransport => {
            defense(7)
                + attack(2)
                + bombard(1)
                + guns
                + zone
                + seaworthy
                + lethal
                + captures
                + body
                + 5
        }
        Role::Terraform | Role::Settle | Role::Leader | Role::Flag | Role::King => {
            moves + perks(kind) + 20
        }
        Role::TacticalNuke => moves + rule.bombard_range + perks(kind) + 18,
        Role::Icbm => moves + perks(kind) + 381,
    }
}
