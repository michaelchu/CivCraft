//! Conquests 0x466820. Candidate order and route cost are separate decisions.
use super::{BARBARIANS, Simulation, Terrain, Unit};
use crate::sim::escorts::Charge;
use crate::sim::military::fight::ODDS_SCALE;
use crate::sim::normal_paths::NormalPaths;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{Attitude, UnitKind};

pub(super) enum Priority {
    Guard,
    Escort,
    Attack(Vec<(i32, i32)>),
}

impl Simulation {
    // 0x4691e0. Only the city and colony passes include planned wars.
    fn explorer_enemy(&self, unit: &Unit, owner: usize, plans: bool) -> bool {
        owner != unit.owner
            && (owner == BARBARIANS
                || self.diplomatic_at_war(unit.owner, owner)
                || (plans && self.plans_war_on(unit.owner, owner))
                || (unit.kind.hides_nationality()
                    && self.attitude_towards(unit.owner, owner) != Attitude::Gracious))
    }

    /// A computer land attacker checks undefended cities and colonies,
    /// then certain wins this turn and the best camp within four turns.
    pub(super) fn explorer_priority(&mut self, unit: &Unit) -> Option<Priority> {
        if !self.is_classic(unit.owner)
            || !unit.kind.unit_class().is_ground()
            || self.unit_attack_strength(unit) <= 0
        {
            return None;
        }
        let here = (unit.x, unit.y);
        // 0x466a13. This count includes the explorer itself.
        let defensive = unit.kind.has_ai_strategy(Role::Defense);
        if self.unit_defense_strength(unit) > 0
            && self.city_at_cached(unit.x, unit.y).is_some()
            && if defensive {
                self.free_units_at(here, unit.owner, Role::Defense, None) <= 1
            } else {
                self.garrison_weight(unit, None) <= 2
            }
        {
            return Some(Priority::Guard);
        }
        let labels = self.continent_labels();
        let land = labels[self.map_wrap.index(unit.x, unit.y)];
        let mut routes = None;
        // 0x44f660 then 0x44f9e0. The caller disables reinforcement of
        // friendly sites. A city outranks even a closer colony.
        let cities = self.cities.iter().map(|c| (12, c.owner, c.x, c.y));
        let colonies = self.colonies.iter().map(|c| (6, c.owner, c.x, c.y));
        let mut best = None;
        let mut cheapest = 9999;
        let mut priority = 0;
        for (turns, owner, x, y) in cities.chain(colonies) {
            if turns < priority {
                break;
            }
            if !self.explorer_enemy(unit, owner, true)
                || labels[self.map_wrap.index(x, y)] != land
                || self.any_unit_at(x, y, |other| {
                    other.kind.unit_class().is_ground()
                        && self.unit_defense_strength(other) > 0
                        && (!other.kind.is_invisible()
                            || self.seat_detects_stealth_at(unit.owner, x, y))
                })
            {
                continue;
            }
            let limit = unit.moves_left + (turns - 1) * self.unit_move_rate(unit);
            let map = routes.get_or_insert_with(|| NormalPaths::attack_map(self, unit));
            if let Some(cost) = map.movement_cost_within(self, x, y, limit.min(cheapest - 1)) {
                priority = turns;
                cheapest = cost;
                best = Some((x, y));
            }
        }
        if let Some((x, y)) = best {
            return routes?
                .path(self, x, y)
                .map(|(path, _)| Priority::Attack(path));
        }
        // 0x466b87 asks for a Settler only, with no speed condition.
        if (defensive || unit.kind.has_ai_strategy(Role::Offense))
            && !unit.kind.is_invisible()
            && self.take_charge(unit, &[Charge::Settler])
        {
            return Some(Priority::Escort);
        }
        let nearby = || {
            self.tiles_round(here, 81)
                .skip(1)
                .filter(|&(_, index)| labels[index] == land)
                .map(|(_, index)| self.map_wrap.position(index))
        };
        for (x, y) in nearby() {
            if !self
                .occupier(x, y)
                .is_some_and(|other| self.explorer_enemy(unit, other, false))
                || self.chance_at(unit, x, y) != ODDS_SCALE
            {
                continue;
            }
            let map = routes.get_or_insert_with(|| NormalPaths::attack_map(self, unit));
            if self.turns_to_attack(unit, map, (x, y), None) == Some(1) {
                return map.path(self, x, y).map(|(path, _)| Priority::Attack(path));
            }
        }
        let threshold = 256 + 8 * self.effective_aggression(unit.owner);
        let mut high = 0;
        for (x, y) in nearby() {
            if !self.camps.iter().any(|camp| camp.at == (x, y)) {
                continue;
            }
            let score = self.chance_at(unit, x, y);
            if score < threshold || score <= high {
                continue;
            }
            let map = routes.get_or_insert_with(|| NormalPaths::attack_map(self, unit));
            if self
                .turns_to_attack(unit, map, (x, y), None)
                .is_some_and(|turns| turns <= 4)
            {
                high = score;
                best = Some((x, y));
            }
        }
        let (x, y) = best?;
        routes?
            .path(self, x, y)
            .map(|(path, _)| Priority::Attack(path))
    }

    /// 0x46722f–469. Only candidates with a positive base draw from the
    /// game RNG. A later failed path check still consumes this draw.
    pub(super) fn frontier_score(&mut self, unit: &Unit, order: usize, index: usize) -> i32 {
        let at = self.map_wrap.position(index);
        let land = unit.kind.unit_class().is_ground();
        let terrain = self.tiles[index].terrain;
        let mut score = if land && self.tiles[index].hut {
            256
        } else {
            0
        };
        let mut shore = false;
        for (_, near) in self.tiles_round(at, 9).skip(1) {
            let neighbor = &self.tiles[near];
            shore |= neighbor.terrain.is_water();
            if land && neighbor.hut {
                score += 32;
            }
            if !neighbor.known_by[unit.owner] {
                score += 1;
            }
        }
        if score == 0 {
            return 0;
        }
        score += self.rand_below(4);
        score += match terrain {
            Terrain::Hills => 1,
            Terrain::Mountains => 2,
            _ => 0,
        };
        if !terrain.is_water() && shore {
            score += 4;
        }
        score
            + match order {
                1..=8 => 16,
                9..=24 => 8,
                _ => 0,
            }
    }

    pub(super) fn explorer_target(&mut self, unit: &Unit) -> Option<(i32, i32)> {
        let here = (unit.x, unit.y);
        let (region, labels) = if unit.kind.is_naval() {
            (self.ship_sea(unit)?, self.ocean_labels())
        } else {
            (self.landmass(unit.x, unit.y)?, self.continent_labels())
        };
        let eligible = |sim: &Self, index: usize| {
            let tile = &sim.tiles[index];
            let (x, y) = sim.map_wrap.position(index);
            labels[index] == region
                && tile.known_by[unit.owner]
                && (x, y) != here
                && tile
                    .owner
                    .is_none_or(|owner| owner == unit.owner || owner == BARBARIANS)
                && (!unit.kind.is_naval() || sim.ship_safe_at(unit.owner, unit.kind, x, y))
                && sim.occupier(x, y).is_none()
        };
        let mut best = None;
        let mut high = 0;
        let mut local = None;
        for (order, index) in self.tiles_round(here, 49).skip(1) {
            if !eligible(self, index) {
                continue;
            }
            self.trace
                .count_operation("exploration.desirability_evaluations", 1);
            let score = self.frontier_score(unit, order, index);
            if score <= high {
                continue;
            }
            let routes =
                local.get_or_insert_with(|| self.explorer_routes(unit, None, unit.moves_left));
            if routes.costs[index].0 <= unit.moves_left {
                high = score;
                best = Some(self.map_wrap.position(index));
            }
        }
        if best.is_some() {
            return best;
        }
        drop(local);

        // 0x4675b1–9bc. In map order, require a view of unknown ground
        // within two steps. A strict minimum keeps the first tied tile.
        if self.tiles.iter().all(|tile| tile.known_by[unit.owner]) {
            return None;
        }
        let routes = self.explorer_routes(unit, None, 9999);
        let mut cheapest = 9999;
        for (index, &(cost, _)) in routes.costs.iter().enumerate() {
            if cost >= cheapest {
                continue;
            }
            let at = self.map_wrap.position(index);
            // Tile +68 is the terrain sight mask, independent of unit radar.
            if self
                .tiles_round(at, 25)
                .skip(1)
                .any(|(_, near)| !self.tiles[near].known_by[unit.owner])
                && eligible(self, index)
                && self
                    .tiles_in_sight(self.lookout_of_kind(UnitKind::Warrior, at))
                    .iter()
                    .any(|&(x, y)| !self.tile(x, y).known_by[unit.owner])
            {
                cheapest = cost;
                best = Some(at);
            }
        }
        best
    }
}
