//! How a computer nation's attackers and Armies move on land
//! (`0x452860`, `0x457990`).

use crate::sim::escorts::EscortCall;
use crate::sim::military::fight::ODDS_SCALE;
use crate::sim::normal_paths::{GotoTask, NormalPaths};
use crate::sim::pf_actions::PfAction;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{BARBARIANS, Base, City, CityId, Simulation, Unit, UnitId, UnitState};
use std::collections::{BTreeSet, HashMap};

/// Targets are sought among this many of the nearest tiles.
const NEAR: usize = 290;
const NEAR_ARMY: usize = 289;
/// The odds, of 1024, that an attacker wants of an ordinary target, and those
/// that an Army or the city marched on needs; 8 more a point of aggression.
pub(super) const ODDS: i32 = 0x100;
pub(super) const GOOD_ODDS: i32 = 0x200;
const BUILT: i32 = 0x40;
const CITY: i32 = 0x80;
/// No target among the nearest tiles is a longer way than this, in moves.
pub(super) const NEAR_MOVES: i32 = 24;
/// An airlift to a landmass of fewer tiles counts twice as far.
const SMALL_LANDMASS: usize = 21;

/// An attacker walks this many turns to a ship before it looks for other
/// work, and any distance after.
const SHIP_TURNS: i32 = 4;

/// What the nation's attackers have settled between them this turn.
#[derive(Default)]
pub(in crate::sim) struct AttackersTurn {
    /// How many turns each was from its target, from where it stood.
    marches: HashMap<UnitId, (March, Option<i32>)>,
    /// Attackers and spare defenders exploring each landmass.
    explorers: HashMap<usize, i32>,
    /// No land target found by Explore (+0x1604 bit 1) this pass.
    exhausted: BTreeSet<usize>,
}

/// A unit's place and moves left, and the city it goes to.
type March = ((i32, i32), i32, CityId);

impl Simulation {
    /// Whether the unit moves by these rules: a computer nation's attacker or
    /// Army on land. One that can also defend is a defender.
    pub(in crate::sim) fn is_land_attacker(&self, unit: &Unit) -> bool {
        unit.owner != BARBARIANS
            && !unit.kind.is_naval()
            && !unit.kind.is_aircraft()
            && (unit.kind.has_ai_strategy(Role::Army)
                || unit.kind.has_ai_strategy(Role::Offense)
                    && !unit.kind.has_ai_strategy(Role::Defense))
    }

    /// The part of its turn before it has nothing to fight: board, attack,
    /// heal, march. `None` if none of it applies.
    pub(in crate::sim) fn attacker_goes_to_war(
        &mut self,
        unit: &Unit,
        turn: &mut AttackersTurn,
    ) -> Option<&'static str> {
        let army = unit.kind.has_ai_strategy(Role::Army);
        let at = (unit.x, unit.y);
        let land = self.landmass(unit.x, unit.y)?;
        self.cancel_goto_order(unit.id);
        if army && self.cargo_count(unit.id) < self.unit_transport_capacity(unit)
            || !Self::may_attack_again(unit)
        {
            self.retreats(unit);
            return Some("retreats");
        }
        let in_city = self.city_at(at.0, at.1).is_some();
        if in_city && self.garrison_weight(unit, None) <= 2 || !army && self.holds_outwork(unit) {
            self.fortify_unit(unit.id);
            return Some("city_defender");
        }
        if !army {
            if self.joins_army_here(unit) {
                return Some("joins_army");
            }
            if in_city {
                if self.boards_ship_here(unit) {
                    return Some("boards_ship");
                }
                if unit.hp < unit.max_hit_points() {
                    self.fortify_unit(unit.id);
                    return Some("heals");
                }
                if self.airlifts_to_war(unit) {
                    return Some("airlift");
                }
                if self.boards_helicopter(unit) {
                    return Some("boards_helicopter");
                }
            }
            if self.drops_behind_lines(unit) {
                return Some("paradrop");
            }
            if self.fills_thin_city(unit) {
                return Some("reinforce");
            }
        }
        if self.walks_into_empty_city(unit) || self.takes_outwork(unit, army) {
            return Some("ground_invasion");
        }
        if !army && self.escort_a_charge(unit, EscortCall::Second) {
            return Some("guard");
        }
        let damage = unit.max_hit_points() - unit.hp;
        let third = unit.max_hit_points() / 3;
        if army && damage > third && self.goes_to_heal(unit) {
            return Some("heals");
        }
        if self.attacks_nearby(unit, land, army, if army { GOOD_ODDS } else { ODDS }) {
            return Some("attack");
        }
        if damage > 0 && (!army || damage >= third) && self.goes_to_heal(unit) {
            return Some("heals");
        }
        if !army && self.waits_for_hurt_escorts(unit) {
            if !self.pillages_here(unit) {
                self.fortify_unit(unit.id);
            }
            return Some("awaits_escort");
        }
        if !army && self.walks_to_army(unit, land) {
            return Some("joins_army");
        }
        if let Some(label) = self.marches(unit, land, army, turn) {
            return Some(label);
        }
        if army && damage > 0 && self.goes_to_heal(unit) {
            return Some("heals");
        }
        if army {
            return None;
        }
        if self.pillages_here(unit) {
            return Some("pillages");
        }
        if self.goes_raiding(unit) {
            return Some("raids");
        }
        self.walks_to_ship(unit, Some(SHIP_TURNS))
            .then_some("walks_to_ship")
    }

    /// What it does with no city to march on and no ship near.
    pub(in crate::sim) fn attacker_without_target(
        &mut self,
        unit: &Unit,
        turn: &mut AttackersTurn,
    ) -> &'static str {
        let army = unit.kind.has_ai_strategy(Role::Army);
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return "idle";
        };
        if !army && self.explores(unit, land, turn) {
            return "fallback_explore";
        }
        if self.attacks_anywhere(unit, land, army) {
            return "ground_invasion";
        }
        if army && self.boards_ship_here(unit) {
            return "boards_ship";
        }
        if self.walks_to_ship(unit, None) {
            return "walks_to_ship";
        }
        self.retreats(unit);
        "retreats"
    }

    /// Follows a path while the turn lasts; false if it could not start.
    pub(super) fn goes_along(&mut self, unit: &Unit, path: Vec<(i32, i32)>) -> bool {
        if path.is_empty() {
            return false;
        }
        self.set_unit_state(unit.id, UnitState::Idle);
        self.follow_grid_path(unit.id, path)
    }

    /// Goes the cheapest way to whichever of these tiles is nearest.
    pub(super) fn goes_to_nearest(
        &mut self,
        unit: &Unit,
        mut routes: NormalPaths,
        tiles: &[(i32, i32)],
        limit: i32,
    ) -> bool {
        let mut best: Option<(i32, (i32, i32))> = None;
        for &(x, y) in tiles {
            let limit = best.map_or(limit, |(cost, _)| cost - 1);
            if let Some(cost) = routes.movement_cost_within(self, x, y, limit) {
                best = Some((cost, (x, y)));
            }
        }
        let Some((path, _)) = best.and_then(|(_, (x, y))| routes.path(self, x, y)) else {
            return false;
        };
        self.goes_along(unit, path)
    }

    pub(super) fn own_cities_on(&self, owner: usize, land: usize) -> impl Iterator<Item = &City> {
        self.cities_owned_by(owner)
            .filter(move |city| self.landmass(city.x, city.y) == Some(land))
    }

    /// Back to the nearest own city, or stays where it is (`0x468120`).
    pub(super) fn retreats(&mut self, unit: &Unit) {
        let cities: Vec<(i32, i32)> = match self.landmass(unit.x, unit.y) {
            Some(land) if self.city_at(unit.x, unit.y).is_none() => self
                .own_cities_on(unit.owner, land)
                .map(|city| (city.x, city.y))
                .collect(),
            _ => Vec::new(),
        };
        let left = !cities.is_empty() && {
            let routes = NormalPaths::goto_map(self, unit, GotoTask::None);
            self.goes_to_nearest(unit, routes, &cities, i32::MAX / 4)
        };
        if !left {
            self.fortify_unit(unit.id);
        }
    }

    /// Whether a colony on the road, an Airfield or a Radar Tower of its own
    /// keeps the unit: they want one fighter there, an Airfield two.
    pub(super) fn holds_outwork(&self, unit: &Unit) -> bool {
        let at = (unit.x, unit.y);
        let kept = if self.tile(at.0, at.1).road && self.is_colony_of(at.0, at.1, unit.owner) {
            1
        } else if self.structure_owner(at.0, at.1) == Some(unit.owner) {
            match self.tile(at.0, at.1).base {
                Some(Base::Airfield) => 2,
                Some(Base::RadarTower) => 1,
                _ => 0,
            }
        } else {
            0
        };
        kept > 0 && self.fighters_at(at, unit.owner) <= kept
    }

    fn fighters_at(&self, at: (i32, i32), owner: usize) -> i32 {
        self.free_units_at(at, owner, Role::Defense, None)
            + self.free_units_at(at, owner, Role::Offense, None)
    }

    /// The Army with most units on the tile that has room (`0x44f350`).
    pub(super) fn joins_army_here(&mut self, unit: &Unit) -> bool {
        let army = self
            .tile_units_ordered(unit.x, unit.y)
            .filter(|army| army.kind.has_ai_strategy(Role::Army) && self.can_board_ship(unit, army))
            .fold(None, |best: Option<(usize, UnitId)>, army| {
                let aboard = self.cargo_count(army.id);
                match best {
                    Some((most, _)) if aboard <= most => best,
                    _ => Some((aboard, army.id)),
                }
            });
        army.is_some_and(|(_, army)| self.board_specific_ship(unit.id, army))
    }

    /// The nearest own Army on the landmass that could take the unit.
    pub(super) fn walks_to_army(&mut self, unit: &Unit, land: usize) -> bool {
        let armies: Vec<(i32, i32)> = self
            .units_owned_by(unit.owner)
            .filter(|army| {
                army.kind.has_ai_strategy(Role::Army)
                    && self.landmass(army.x, army.y) == Some(land)
                    && self.can_board_ship(unit, army)
            })
            .map(|army| (army.x, army.y))
            .collect();
        if armies.is_empty() {
            return false;
        }
        let routes = NormalPaths::goto_map(self, unit, GotoTask::None);
        self.goes_to_nearest(unit, routes, &armies, i32::MAX / 4)
    }

    /// To the own Airport nearest to its landmass's target city.
    fn airlifts_to_war(&mut self, unit: &Unit) -> bool {
        let mut best: Option<(i32, CityId)> = None;
        for city in self.cities_owned_by(unit.owner) {
            let here = (city.x, city.y) == (unit.x, unit.y);
            if !here && !self.can_airlift(unit, city) {
                continue;
            }
            let Some((land, target)) = self
                .landmass(city.x, city.y)
                .and_then(|land| Some((land, self.land_target(unit.owner, land)?)))
            else {
                continue;
            };
            let mut away = self.map_distance(city.x, city.y, target.x, target.y);
            let labels = self.continent_labels();
            if labels.iter().filter(|&&label| label == land).count() < SMALL_LANDMASS {
                away *= 2;
            }
            if best.is_none_or(|(nearest, _)| away < nearest) {
                best = Some((away, city.id));
            }
        }
        best.is_some_and(|(_, city)| self.airlift(unit.id, city))
    }

    /// A defender flies to the own Airport on its landmass that another nation
    /// marches on and that has the fewest defenders (`0x454aa4`). It stays in
    /// one that will do.
    pub(super) fn airlifts_to_defend(&mut self, unit: &Unit) -> bool {
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return false;
        };
        let mut best: Option<((usize, i32), CityId)> = None;
        for nation in (0..self.players.len()).filter(|&nation| nation != unit.owner) {
            let Some(city) = self
                .land_target(nation, land)
                .filter(|city| city.owner == unit.owner && self.has_airlift_building(city))
            else {
                continue;
            };
            if (city.x, city.y) == (unit.x, unit.y) {
                return false;
            }
            let defenders = self
                .tile_units_ordered(city.x, city.y)
                .filter(|other| {
                    other.kind.conquests_rule().unit_type == 0 && other.kind.stats().defense > 0
                })
                .count();
            let away = self.map_distance(unit.x, unit.y, city.x, city.y);
            if best.is_none_or(|(least, _)| (defenders, away) < least) {
                best = Some(((defenders, away), city.id));
            }
        }
        best.is_some_and(|(_, city)| self.airlift(unit.id, city))
    }

    /// Stations itself in an own city within the turn that has no more than
    /// one attacker (`0x44f660`).
    fn fills_thin_city(&mut self, unit: &Unit) -> bool {
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return false;
        };
        let thin: Vec<(i32, i32)> = self
            .own_cities_on(unit.owner, land)
            .map(|city| (city.x, city.y))
            .filter(|&at| {
                let free = |role| self.free_units_at(at, unit.owner, role, None);
                at != (unit.x, unit.y)
                    && 2 * free(Role::Defense) + free(Role::Army) + free(Role::Offense) <= 1
            })
            .collect();
        if thin.is_empty() {
            return false;
        }
        let routes = NormalPaths::attack_map(self, unit);
        self.goes_to_nearest(unit, routes, &thin, unit.moves_left)
    }

    /// Enters a colony within the turn that nobody holds, an enemy's or one
    /// of its own, then an own structure without a garrison (`0x44f9e0`,
    /// `0x450120`, `0x450370`). An Army takes only the enemy's.
    pub(super) fn takes_outwork(&mut self, unit: &Unit, army: bool) -> bool {
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return false;
        };
        let reachable = |sim: &Self, &(x, y): &(i32, i32)| {
            sim.landmass(x, y) == Some(land) && (x, y) != (unit.x, unit.y)
        };
        let colonies: Vec<(i32, i32)> = self
            .colonies
            .iter()
            .filter(|colony| {
                let at = (colony.x, colony.y);
                if colony.owner == unit.owner {
                    !army && self.tile(at.0, at.1).road && self.fighters_at(at, unit.owner) == 0
                } else {
                    self.treats_as_enemy(unit.owner, colony.owner)
                        && !self.any_unit_at(at.0, at.1, |other| {
                            other.kind.conquests_rule().defense > 0
                        })
                }
            })
            .map(|colony| (colony.x, colony.y))
            .filter(|at| reachable(self, at))
            .collect();
        let structures: Vec<(i32, i32)> = if army {
            Vec::new()
        } else {
            self.structures
                .iter()
                .filter(|&(&(x, y), &owner)| {
                    owner == unit.owner
                        && self.structure_owner(x, y) == Some(owner)
                        && self.fighters_at((x, y), owner) == 0
                })
                .map(|(&at, _)| at)
                .filter(|at| reachable(self, at))
                .collect()
        };
        [colonies, structures].into_iter().any(|tiles| {
            !tiles.is_empty() && {
                let routes = NormalPaths::attack_map(self, unit);
                self.goes_to_nearest(unit, routes, &tiles, unit.moves_left)
            }
        })
    }

    /// Rests where it recovers. In danger it runs for a city first, if one is
    /// no more turns away than it has lost hit points (`0x467bf0`).
    pub(super) fn goes_to_heal(&mut self, unit: &Unit) -> bool {
        let here = self.recovers_here(unit);
        let Some(land) = self.landmass(unit.x, unit.y) else {
            return false;
        };
        if here && self.city_at(unit.x, unit.y).is_some() {
            return self.fortify_unit(unit.id);
        }
        let damage = unit.max_hit_points() - unit.hp;
        if damage > 1 || self.enemies_close_by(unit) {
            let cities: Vec<(i32, i32)> = self
                .own_cities_on(unit.owner, land)
                .map(|city| (city.x, city.y))
                .filter(|&at| at != (unit.x, unit.y))
                .collect();
            let reach = unit.moves_left + (damage - 1) * self.unit_move_rate(unit);
            let routes = NormalPaths::goto_map(self, unit, GotoTask::None);
            if !cities.is_empty() && self.goes_to_nearest(unit, routes, &cities, reach) {
                return true;
            }
        }
        if here {
            return self.fortify_unit(unit.id);
        }
        let mut routes = NormalPaths::goto_map(self, unit, GotoTask::None);
        let Some((x, y)) = routes
            .reachable_within(self, i32::MAX / 4)
            .find(|&(x, y, _)| self.stationary_unit_hp_recovery_at(unit, x, y) > 0)
            .map(|(x, y, _)| (x, y))
        else {
            return false;
        };
        let Some((path, _)) = routes.path(self, x, y) else {
            return false;
        };
        self.goes_along(unit, path)
    }

    /// Who holds a tile: its city's nation, its colony's or structure's, or
    /// that of the first unit there (`0x57a1b0`).
    pub(super) fn occupier(&self, x: i32, y: i32) -> Option<usize> {
        self.city_at_cached(x, y)
            .map(|city| city.owner)
            .or_else(|| {
                self.colonies
                    .iter()
                    .find(|colony| (colony.x, colony.y) == (x, y))
                    .map(|colony| colony.owner)
            })
            .or_else(|| self.structure_owner(x, y))
            .or_else(|| self.tile_units_ordered(x, y).next().map(|unit| unit.owner))
    }

    /// Whether the unit can fight at all (`0x579cc0`).
    pub(super) fn bears_arms(unit: &Unit) -> bool {
        let rule = unit.kind.conquests_rule();
        rule.attack > 0 || rule.defense > 0
    }

    fn has_works(&self, x: i32, y: i32) -> bool {
        self.has_colony_at(x, y)
            || self.structure_owner(x, y).is_some()
            || self.camps.iter().any(|camp| camp.at == (x, y))
    }

    /// The chance, of 1024, to beat whoever would defend the tile.
    pub(super) fn chance_at(&self, unit: &Unit, x: i32, y: i32) -> i32 {
        let Some(defender) = self
            .best_defender_id(unit, x, y)
            .and_then(|id| self.unit_by_id(id))
        else {
            return ODDS_SCALE;
        };
        self.fight(unit, defender, x, y)
            .reckoned_win(self.expects_defensive_hit(unit, defender))
    }

    /// Prey that cannot fight back is worth less: half if it can only
    /// bombard, a quarter if not even that.
    pub(super) fn prey_divisor(&self, x: i32, y: i32) -> i32 {
        if self.any_unit_at(x, y, Self::bears_arms) {
            1
        } else if self.any_unit_at(x, y, |unit| unit.kind.bombard_strength() > 0) {
            2
        } else {
            4
        }
    }

    /// The best target near enough. Past this turn only those beside its
    /// nation's own land count, and a better one is no use if it is farther
    /// than the best so far (`0x453135`, `0x457c20`).
    pub(super) fn attacks_nearby(
        &mut self,
        unit: &Unit,
        land: usize,
        army: bool,
        odds: i32,
    ) -> bool {
        if unit.kind.attack_strength() <= 0 && !army {
            return false;
        }
        let aggression = 8 * self.effective_aggression(unit.owner);
        let wanted = aggression + odds;
        let labels = self.continent_labels();
        let tiles: Vec<(i32, i32)> = self
            .tiles_round((unit.x, unit.y), if army { NEAR_ARMY } else { NEAR })
            .skip(1)
            .filter(|&(_, index)| labels[index] == land)
            .map(|(_, index)| self.map_wrap.position(index))
            .collect();
        let mut routes = None;
        let mut best: Option<(i32, i32, (i32, i32))> = None;
        for (x, y) in tiles {
            let city = self.city_at_cached(x, y).is_some();
            // Of a nation it only plans a war on, it goes for the cities here.
            let enemy = |owner| {
                owner != unit.owner
                    && (self.at_war(unit.owner, owner)
                        || city && self.treats_as_enemy(unit.owner, owner))
            };
            if !self.occupier(x, y).is_some_and(enemy) {
                continue;
            }
            let mut score = self.chance_at(unit, x, y);
            if city {
                score += CITY;
            } else if self.has_works(x, y) {
                score += BUILT;
            }
            if score < wanted {
                continue;
            }
            if !city {
                score /= self.prey_divisor(x, y);
            }
            if best.is_some_and(|(most, _, _)| score <= most) {
                continue;
            }
            let routes = routes.get_or_insert_with(|| NormalPaths::attack_map(self, unit));
            let Some(turns) = self.turns_to_attack(unit, routes, (x, y), Some(NEAR_MOVES)) else {
                continue;
            };
            if turns > best.map_or(i32::MAX, |(_, turns, _)| turns)
                || turns > 1 && !self.beside_own_land(unit.owner, x, y)
            {
                continue;
            }
            best = Some((score, turns, (x, y)));
        }
        let (Some((score, _, (x, y))), Some(mut routes)) = (best, routes) else {
            return false;
        };
        let marched_on = self
            .land_target(unit.owner, land)
            .is_some_and(|city| (city.x, city.y) == (x, y));
        if marched_on && score < GOOD_ODDS + aggression {
            return false;
        }
        let Some((path, _)) = routes.path(self, x, y) else {
            return false;
        };
        self.goes_along(unit, path)
    }

    pub(super) fn beside_own_land(&self, owner: usize, x: i32, y: i32) -> bool {
        std::iter::once((x, y))
            .chain(self.map_wrap.eight_way_neighbors(x, y))
            .any(|(x, y)| self.tile(x, y).owner == Some(owner))
    }

    /// The turn in which the unit would fight on the tile or enter it, this
    /// one being the first.
    pub(super) fn turns_to_attack(
        &self,
        unit: &Unit,
        routes: &mut NormalPaths,
        (x, y): (i32, i32),
        within: Option<i32>,
    ) -> Option<i32> {
        let rate = self.unit_move_rate(unit).max(1);
        // Our paths charge an attack a whole turn's moves; it needs only
        // some left.
        let attack = if self.best_defender_id(unit, x, y).is_some() {
            Self::pf_action_move_cost(unit.kind, PfAction::Attack, rate)
        } else {
            0
        };
        let cost = match within {
            Some(moves) => {
                let limit = moves * crate::sim::campaign_move_fragments() + attack;
                routes.movement_cost_within(self, x, y, limit)
            }
            None => routes.movement_cost(self, x, y),
        }?;
        let spent = cost + rate - unit.moves_left;
        Some(if attack > 0 {
            (spent - attack).max(0) / rate + 1
        } else {
            (spent - 1).max(0) / rate + 1
        })
    }

    /// Marches on the landmass's target city. An attacker waits while all the
    /// others are farther from a defended one than itself; an Army goes
    /// alone (`0x45374e`, `0x458064`).
    fn marches(
        &mut self,
        unit: &Unit,
        land: usize,
        army: bool,
        turn: &mut AttackersTurn,
    ) -> Option<&'static str> {
        let target = self.land_target(unit.owner, land)?;
        let (city, at) = (target.id, (target.x, target.y));
        let mut routes = NormalPaths::attack_map(self, unit);
        let turns = self.turns_to_attack(unit, &mut routes, at, None)?;
        let defended = self.any_unit_at(at.0, at.1, |other| {
            other.kind.conquests_rule().defense > 0
                && !other.kind.is_naval()
                && !other.kind.is_aircraft()
        });
        if defended && !army && self.leads_the_march(unit, land, city, turns, turn) {
            if !self.pillages_here(unit) {
                self.fortify_unit(unit.id);
            }
            return Some("awaits_attackers");
        }
        let (path, _) = routes.path(self, at.0, at.1)?;
        if !self.goes_along(unit, path) {
            return None;
        }
        if self.unit_by_id(unit.id).is_some() && self.city_by_id(city).is_some() {
            self.ai.memory.ground_targets.insert(unit.id, city);
        }
        Some("ground_invasion")
    }

    /// Whether there are other free attackers on the way to the city, and
    /// every one of them is more turns from it.
    fn leads_the_march(
        &self,
        unit: &Unit,
        land: usize,
        city: CityId,
        turns: i32,
        turn: &mut AttackersTurn,
    ) -> bool {
        let Some(target) = self.city_by_id(city) else {
            return false;
        };
        let at = (target.x, target.y);
        let mut behind = false;
        for other in self.units_owned_by(unit.owner) {
            if other.id == unit.id
                || !other.kind.has_ai_strategy(Role::Offense)
                || other.transport.is_some()
                || other.state == UnitState::Sentry
                || other.work_left > 0
                || self.escorts_a_unit(other.id)
                || self.landmass(other.x, other.y) != Some(land)
            {
                continue;
            }
            let from: March = ((other.x, other.y), other.moves_left, city);
            let away = match turn.marches.get(&other.id) {
                Some(&(known, away)) if known == from => away,
                _ => {
                    let mut routes = NormalPaths::attack_map(self, other);
                    let away = self.turns_to_attack(other, &mut routes, at, None);
                    turn.marches.insert(other.id, (from, away));
                    away
                }
            };
            match away {
                Some(away) if away <= turns => return false,
                Some(_) => behind = true,
                None => {}
            }
        }
        behind
    }

    /// With no enemy on its nation's land here and no city to march on, one
    /// land unit explores, or two in peace (0x453d64 and 0x455f28).
    pub(super) fn explores(&mut self, unit: &Unit, land: usize, turn: &mut AttackersTurn) -> bool {
        let at_war = (0..self.players.len()).any(|other| {
            other != BARBARIANS
                && other != unit.owner
                && self.player_alive(other)
                && self.diplomatic_at_war(unit.owner, other)
        });
        let wanted = if at_war || self.prepares_war(unit.owner) {
            1
        } else {
            2
        };
        if turn.explorers.get(&land).copied().unwrap_or(0) >= wanted
            || turn.exhausted.contains(&land)
            || self.land_target(unit.owner, land).is_some()
            || self.is_invaded(unit.owner, land)
        {
            return false;
        }
        // No target marks the region exhausted. A failed path to a
        // selected target (Paused) leaves it available for the next unit.
        if self.run_auto_explorer(unit.id) == super::exploration::ExploreResult::Done {
            turn.exhausted.insert(land);
        }
        let moved = self.unit_by_id(unit.id).is_none_or(|now| {
            (now.x, now.y) != (unit.x, unit.y) || now.moves_left != unit.moves_left
        });
        if moved {
            *turn.explorers.entry(land).or_default() += 1;
        }
        moved
    }

    /// Any enemy on the landmass it has some chance against: the nearest,
    /// unless a later one is both no worse and nearer still (`0x453e14`).
    /// Armies leave barbarians alone, and so do the rest with a war here.
    fn attacks_anywhere(&mut self, unit: &Unit, land: usize, army: bool) -> bool {
        let spares_barbarians = army || self.land_target(unit.owner, land).is_some();
        let enemy = |owner: usize| {
            owner != unit.owner
                && (self.at_war(unit.owner, owner) || self.treats_as_enemy(unit.owner, owner))
                && !(spares_barbarians && owner == BARBARIANS)
        };
        let held: BTreeSet<usize> = self
            .cities
            .iter()
            .map(|city| (city.owner, city.x, city.y))
            .chain(
                self.colonies
                    .iter()
                    .map(|colony| (colony.owner, colony.x, colony.y)),
            )
            .chain(
                self.structures
                    .iter()
                    .map(|(&(x, y), &owner)| (owner, x, y)),
            )
            .chain(
                self.units
                    .iter()
                    .filter(|other| other.transport.is_none())
                    .map(|other| (other.owner, other.x, other.y)),
            )
            .filter(|&(owner, x, y)| enemy(owner) && self.landmass(x, y) == Some(land))
            .map(|(_, x, y)| self.map_wrap.index(x, y))
            .collect();
        let mut routes = None;
        let mut best: Option<(i32, i32, (i32, i32))> = None;
        for index in held {
            let (x, y) = self.map_wrap.position(index);
            let Some(owner) = self.occupier(x, y).filter(|&owner| enemy(owner)) else {
                continue;
            };
            let city = self.city_at_cached(x, y).is_some();
            let mut score = self.chance_at(unit, x, y) / 64;
            if city {
                score += 2;
            } else {
                score += i32::from(self.has_works(x, y));
                if owner == BARBARIANS {
                    score /= 2;
                }
                score /= self.prey_divisor(x, y);
            }
            if score <= 0 || best.is_some_and(|(most, _, _)| score < most) {
                continue;
            }
            let limit = best.map_or(i32::MAX / 4, |(_, cost, _)| cost - 1);
            let routes = routes.get_or_insert_with(|| NormalPaths::attack_map(self, unit));
            if let Some(cost) = routes.movement_cost_within(self, x, y, limit) {
                best = Some((score, cost, (x, y)));
            }
        }
        let Some((path, _)) = best
            .zip(routes)
            .and_then(|((_, _, (x, y)), mut routes)| routes.path(self, x, y))
        else {
            return false;
        };
        self.goes_along(unit, path)
    }
}

#[cfg(test)]
mod tests;
