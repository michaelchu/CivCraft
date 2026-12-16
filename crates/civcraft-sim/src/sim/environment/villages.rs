//! Village discovery outcomes and rewards.

use crate::rules::TechEra;
use crate::rules::game_rules::{Barbarians, Difficulty};
use crate::rules::native::{CivTrait, NativeVillageReward};
use crate::sim::UnitId;
use crate::sim::{
    BARBARIANS, EIGHT_WAY_DIRS, Production, Simulation, Tech, Terrain, UnitKind, VisualEvent,
    research_observation,
};

impl Simulation {
    pub(in crate::sim) fn enter_village(&mut self, unit_id: UnitId, x: i32, y: i32) {
        if !self.tile(x, y).hut {
            return;
        }
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return;
        };
        let owner = unit.owner;
        if owner == BARBARIANS {
            return;
        }
        self.tile_mut(x, y).hut = false;
        let villages = &crate::rules::native::settlements().villages;
        let expansionist = self
            .ai_civilization(owner)
            .is_some_and(|civ| civ.has_trait(CivTrait::Expansionist));
        let difficulty = if self.is_computer_controlled(owner) {
            Difficulty::Regent
        } else {
            self.game_rules.difficulty
        };
        // The map outcome is always eligible and has at least one draw per row.
        let (reward, mercenary) = loop {
            let reward = villages.reward_at(difficulty, expansionist, self.rand_below(20));
            if !self.village_reward_eligible(owner, x, y, unit.kind, reward) {
                continue;
            }
            if reward == NativeVillageReward::Barbarians && !self.village_barbarians(x, y) {
                continue;
            }
            let mercenary = if reward == NativeVillageReward::Reinforcements {
                let start = self.rand_below(141);
                let Some(kind) = self.village_mercenary(owner, x, y, start) else {
                    continue;
                };
                Some(kind)
            } else {
                None
            };
            break (reward, mercenary);
        };
        let gold = reward == NativeVillageReward::Gold;
        self.publish_visual_event(VisualEvent::EnterHut { unit, gold });
        let (message, tag, values): (String, &str, Vec<(&str, String)>) = match reward {
            NativeVillageReward::Gold => {
                let amount = if self.turn < 50 { 25 } else { 50 };
                (
                    self.village_gold(owner, amount),
                    "GOODY_MONEY",
                    vec![("$NUM0", amount.to_string())],
                )
            }
            NativeVillageReward::Technology => {
                let tech = self.village_tech(owner);
                (
                    format!("The village shared ancient knowledge of {}.", tech.name()),
                    "GOODY_TECH",
                    vec![("$LINK0", tech.name().to_owned())],
                )
            }
            NativeVillageReward::Reinforcements => {
                let kind = mercenary.expect("mercenary chosen before accepting the reward");
                self.spawn_unit(owner, kind, x, y);
                (
                    format!("Friendly {} joined your expedition.", kind.name()),
                    "GOODY_MERCENARIES",
                    vec![("$UNIT1", kind.name().to_owned())],
                )
            }
            NativeVillageReward::Barbarians => (
                "The village unleashed a horde of barbarians!".into(),
                "GOODY_BARBARIANS",
                vec![("$UNIT1", UnitKind::Warrior.name().to_owned())],
            ),
            NativeVillageReward::Deserted => {
                ("The village was abandoned.".into(), "GOODY_NOTHING", vec![])
            }
            NativeVillageReward::City => {
                let city_id = self.create_city(owner, x, y);
                let name = self
                    .city_by_id(city_id)
                    .expect("create_city adds the city it returns")
                    .name
                    .clone();
                (
                    format!("The friendly city of {name} joined your civilization."),
                    "GOODY_CITY",
                    vec![],
                )
            }
            NativeVillageReward::Settler => {
                self.spawn_unit(owner, UnitKind::Settler, x, y);
                (
                    "Friendly nomads joined your expedition as Settlers.".into(),
                    "GOODY_SETTLERS",
                    vec![
                        ("$UNIT1", UnitKind::Settler.name().to_owned()),
                        (
                            "$GOVERNMENT2",
                            self.players[owner].government.name().to_owned(),
                        ),
                    ],
                )
            }
            NativeVillageReward::Map => {
                self.reveal_village_map(owner, x, y);
                (
                    "The village shared a map of the surrounding terrain.".into(),
                    "GOODY_MAPS",
                    vec![],
                )
            }
        };
        let tribe = if reward == NativeVillageReward::Barbarians {
            self.hostile_village_tribe(owner)
        } else {
            self.village_tribe()
        };
        if self.is_viewer(owner) {
            self.add_event(message);
            let mut values = values;
            values.insert(0, ("$BARBARIAN0", tribe));
            self.in_script_words(tag, &values);
        }
        self.check_game_over();
    }

    fn village_reward_eligible(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        entrant: UnitKind,
        reward: NativeVillageReward,
    ) -> bool {
        let is_expansionist = self
            .ai_civilization(owner)
            .is_some_and(|civ| civ.has_trait(CivTrait::Expansionist));
        match reward {
            NativeVillageReward::Gold => self.tile(x, y).resource.is_none(),
            NativeVillageReward::Technology => {
                self.research_era(owner) == TechEra::Ancient
                    && Tech::all().any(|tech| self.village_advance_eligible(owner, tech))
            }
            NativeVillageReward::Settler | NativeVillageReward::City => {
                let active = (0..self.civilization_count)
                    .filter(|&player| self.player_alive(player))
                    .count()
                    .max(1);
                let own = self
                    .cities
                    .iter()
                    .filter(|city| city.owner == owner)
                    .count();
                if own > self.cities.len() / active {
                    return false;
                }
                if reward == NativeVillageReward::City {
                    return is_expansionist
                        && own > 0
                        && self.can_found_at(x, y)
                        && self
                            .cities
                            .iter()
                            .all(|city| self.civ3_distance(x, y, city.x, city.y) > 3);
                }
                !self
                    .units
                    .iter()
                    .any(|unit| unit.owner == owner && unit.kind == UnitKind::Settler)
                    && !self.cities.iter().any(|city| {
                        city.owner == owner
                            && city.production == Production::Unit(UnitKind::Settler)
                    })
            }
            NativeVillageReward::Barbarians => {
                let has_city = self.cities.iter().any(|city| city.owner == owner);
                let has_military = self
                    .units
                    .iter()
                    .any(|unit| unit.owner == owner && unit.kind.is_military());
                let city_within_one = self
                    .cities
                    .iter()
                    .any(|city| self.map_distance(x, y, city.x, city.y) <= 1);
                self.game_rules.barbarians != Barbarians::None
                    && !matches!(entrant, UnitKind::Explorer | UnitKind::Conquistador)
                    && !is_expansionist
                    && has_city
                    && has_military
                    && !city_within_one
            }
            NativeVillageReward::Reinforcements
            | NativeVillageReward::Map
            | NativeVillageReward::Deserted => true,
        }
    }

    // 0x56b840. Of 141 PRTO records only Warrior (6) and Horseman (11)
    // have Available_To bit zero. Both are Ancient, land and non-wheeled.
    fn village_mercenary(&self, owner: usize, x: i32, y: i32, start: i32) -> Option<UnitKind> {
        if self.tile(x, y).terrain.is_water() || self.research_era(owner) != TechEra::Ancient {
            return None;
        }
        let noun = self.ai_civilization(owner)?.noun.as_str();
        let mut candidates = [
            (6, UnitKind::Warrior, "Sumerians"),
            (11, UnitKind::Horseman, "Iroquois"),
        ];
        // The 141-entry roster uses stride one and wraps at the end.
        candidates.sort_by_key(|(index, _, _)| (*index - start).rem_euclid(141));
        let living: Vec<_> = (0..self.civilization_count)
            .filter(|&p| self.player_alive(p))
            .collect();
        if living.is_empty() {
            return None;
        }
        candidates.into_iter().find_map(|(_, kind, excluded)| {
            if noun == excluded {
                return None;
            }
            let mut total = 0;
            for &player in &living {
                let count = self
                    .units
                    .iter()
                    .filter(|unit| unit.owner == player && unit.kind == kind)
                    .count();
                total += if count > 0 {
                    count
                } else {
                    usize::from(
                        self.cities
                            .iter()
                            .any(|city| city.owner == player && self.unit_buildable(city, kind)),
                    )
                };
            }
            (total >= living.len()).then_some(kind)
        })
    }

    fn village_gold(&mut self, owner: usize, gold: i32) -> String {
        self.players[owner].gold += gold;
        format!("The village gave your expedition {gold} gold.")
    }

    fn village_advance_eligible(&self, owner: usize, tech: Tech) -> bool {
        // 0x56d780 counts the advance itself and all ancestors, even known ones.
        fn fits(tech: Tech, levels: u8) -> bool {
            levels > 0
                && tech
                    .prerequisites()
                    .iter()
                    .all(|&pre| fits(pre, levels - 1))
        }
        tech.is_researchable_advance()
            && self.tech_available(owner, tech)
            && (tech == self.players[owner].researching || fits(tech, 4))
    }

    fn village_tech(&mut self, owner: usize) -> Tech {
        // Current research is the fallback. Ranking the other available
        // advances by cost remains an approximation of the original score.
        let mut tech = self.players[owner].researching;
        let mut cheapest = i32::MAX;
        let mut ties = 0;
        for candidate in Tech::all() {
            if candidate == self.players[owner].researching
                || !self.village_advance_eligible(owner, candidate)
            {
                continue;
            }
            let cost = self.target_cost(owner, candidate);
            if cost < cheapest {
                cheapest = cost;
                ties = 1;
                tech = candidate;
            } else if cost == cheapest {
                ties += 1;
                if self.rand_below(ties) == 0 {
                    tech = candidate;
                }
            }
        }
        let was_researching = self.players[owner].researching == tech;
        self.discover_with_source(
            owner,
            tech,
            research_observation::TechnologySource::Village,
            None,
        );
        if was_researching && !self.is_classic(owner) {
            let next = self.next_research_target(owner);
            self.choose_research_tech(owner, next);
        }
        tech
    }

    /// A tribe for a village, drawn at random from Civ III's Barbarian
    /// Chiefdom names (script.txt's `$BARBARIAN` comment). Owner decision
    /// (AGENTS.md): no source says how Civ III picks one.
    pub(in crate::sim) fn village_tribe(&mut self) -> String {
        let tribes = &crate::rules::native::civilizations().barbarian_tribes;
        if tribes.is_empty() {
            return String::new();
        }
        tribes[self.rand_below(tribes.len() as i32) as usize].clone()
    }

    fn hostile_village_tribe(&mut self, owner: usize) -> String {
        let Some(civ) = self.ai_civilization(owner) else {
            return self.village_tribe();
        };
        let base = civ.culture_group_index as usize * 15;
        let tribes = &crate::rules::native::civilizations().barbarian_tribes;
        let Some(group) = tribes.get(base..base + 15) else {
            return self.village_tribe();
        };
        let first = self.rand_below(15) as usize;
        (0..15)
            .map(|i| &group[(first + i) % 15])
            .find(|tribe| !self.camps.iter().any(|camp| &camp.tribe == *tribe))
            .unwrap_or(&group[first])
            .clone()
    }

    fn village_barbarians(&mut self, x: i32, y: i32) -> bool {
        let mut spawned = 0;
        // 0x568531. Original direction 1 is NE. Our direction 0 is N.
        for i in 1..=8 {
            let dir = (self.turn + i + 1).rem_euclid(8) as usize;
            let (dx, dy) = EIGHT_WAY_DIRS[dir];
            let Some((nx, ny)) = self.map_wrap.eight_way_offset(x, y, dx, dy) else {
                continue;
            };
            if self.tile(nx, ny).terrain.is_water()
                || self.city_at(nx, ny).is_some()
                || self.units.iter().any(|u| (u.x, u.y) == (nx, ny))
            {
                continue;
            }
            if self.rand_below(4 - spawned) != 0 {
                self.spawn_unit(BARBARIANS, UnitKind::Warrior, nx, ny);
                spawned += 1;
                if spawned == 3 {
                    break;
                }
            }
        }
        spawned > 0
    }

    fn reveal_village_map(&mut self, owner: usize, x: i32, y: i32) {
        let labels = self.continent_labels();
        let home = labels[self.map_wrap.index(x, y)];
        let mut indices = Vec::new();
        for (dx, dy) in village_map_offsets() {
            let Some((nx, ny)) = self.map_wrap.offset(x, y, dx, dy) else {
                continue;
            };
            let index = self.map_wrap.index(nx, ny);
            if (labels[index] == home
                || matches!(self.tile(nx, ny).terrain, Terrain::Coast | Terrain::Lake))
                && self.rand_below(4) != 0
            {
                indices.push(index);
            }
        }
        self.reveal_map_indices(owner, indices);
    }
}

/// Offsets 1 through 76 in Conquests order (0x5f66a0). One clockwise
/// circuit, then the sides of each square before its four corners.
fn village_map_offsets() -> Vec<(i32, i32)> {
    let mut offsets = Vec::with_capacity(76);
    for r in 1..=4 {
        for side in 0..4 {
            for t in 1 - r..r {
                offsets.push([(t, -r), (r, t), (-t, r), (-r, -t)][side]);
            }
            if r == 1 {
                offsets.push([(r, -r), (r, r), (-r, r), (-r, -r)][side]);
            }
        }
        if r == 2 || r == 3 {
            offsets.extend([(-r, -r), (r, -r), (r, r), (-r, r)]);
        }
    }
    offsets
}

#[cfg(test)]
mod tests;
