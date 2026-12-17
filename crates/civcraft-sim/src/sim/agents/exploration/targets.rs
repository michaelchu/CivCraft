//! Conquests 0x466820. Candidate order and route cost are separate decisions.
use super::routes::{Mode, Routes};
use super::{BARBARIANS, Simulation, Terrain, Unit};
use crate::sim::escorts::Charge;
use crate::sim::military::fight::ODDS_SCALE;
use crate::sim::unit_catalog_data::UnitAiStrategy as Role;
use crate::sim::{Attitude, UnitKind};

pub(super) enum Priority {
    Guard,
    Escort,
    Attack(Vec<u8>),
}

impl Simulation {
    // 0x4691e0. Only the city and colony passes include planned wars.
    pub(super) fn explorer_enemy(&self, unit: &Unit, owner: usize, plans: bool) -> bool {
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
                || self.explorer_defended(unit.owner, x, y)
            {
                continue;
            }
            let limit = unit.moves_left + (turns - 1) * self.unit_move_rate(unit);
            let map = routes.get_or_insert_with(|| Routes::new(self, unit, Mode::Attack));
            if let Some(cost) = map.cost(self, unit, (x, y))
                && cost <= limit
                && cost < cheapest
            {
                priority = turns;
                cheapest = cost;
                best = Some((x, y));
            }
        }
        if let Some((x, y)) = best {
            return Some(Priority::Attack(routes?.path(self, (x, y))));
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
                .explorer_occupier(unit, x, y)
                .is_some_and(|other| self.explorer_enemy(unit, other, false))
                || self.chance_at(unit, x, y) != ODDS_SCALE
            {
                continue;
            }
            let map = routes.get_or_insert_with(|| Routes::new(self, unit, Mode::Attack));
            if map
                .cost(self, unit, (x, y))
                .is_some_and(|cost| cost <= unit.moves_left)
            {
                return Some(Priority::Attack(map.path(self, (x, y))));
            }
        }
        let mut camps = None;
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
            let map = camps.get_or_insert_with(|| Routes::new(self, unit, Mode::Camp));
            if map
                .cost(self, unit, (x, y))
                .is_some_and(|cost| cost <= unit.moves_left + 3 * self.unit_move_rate(unit))
            {
                high = score;
                best = Some((x, y));
            }
        }
        Some(Priority::Attack(camps?.path(self, best?)))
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

    #[cfg(test)]
    pub(super) fn explorer_target(&mut self, unit: &Unit) -> Option<(i32, i32)> {
        self.explorer_path(unit).map(|(goal, _)| goal)
    }

    pub(super) fn explorer_path(&mut self, unit: &Unit) -> Option<((i32, i32), Vec<u8>)> {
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
                && !sim.explorer_occupied(x, y)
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
            let routes = local.get_or_insert_with(|| Routes::new(self, unit, Mode::Explore));
            let at = self.map_wrap.position(index);
            if routes
                .cost(self, unit, at)
                .is_some_and(|cost| cost <= unit.moves_left)
            {
                high = score;
                best = Some(at);
            }
        }
        if let Some(at) = best {
            return Some((at, local?.path(self, at)));
        }

        // 0x4675b1–9bc. In map order, require a view of unknown ground
        // within two steps. A strict minimum keeps the first tied tile.
        if self.tiles.iter().all(|tile| tile.known_by[unit.owner]) {
            return None;
        }

        let mut cheapest = 9999;
        for index in 0..self.tiles.len() {
            if labels[index] != region || !self.tiles[index].known_by[unit.owner] {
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
                let routes = local.get_or_insert_with(|| Routes::new(self, unit, Mode::Explore));
                if let Some(cost) = routes.cost(self, unit, at)
                    && cost < cheapest
                {
                    cheapest = cost;
                    best = Some(at);
                }
            }
        }
        let at = best?;
        Some((at, local?.path(self, at)))
    }
}
