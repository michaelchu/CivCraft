//! Village discovery outcomes and rewards.

use crate::rules::TechEra;
use crate::rules::native::{CivTrait, NativeVillageReward};
use crate::sim::UnitId;
use crate::sim::environment::camps::Camp;
use crate::sim::{
    BARBARIANS, EIGHT_WAY_DIRS, MoveResult, Production, Simulation, Tech, UnitKind, VisualEvent,
    lifecycle, research_observation,
};

// Freeciv common/game.h::GAME_DEFAULT_ONSETBARBARIAN. C2C3 does not override
// the engine setting, so uprisings start on turn 60. Villages have no onset
// turn (owner decision 2026-12-11).
pub(in crate::sim) const BARBARIAN_ONSET: i32 = 60;

impl Simulation {
    pub(in crate::sim) fn enter_village(&mut self, unit_id: UnitId, x: i32, y: i32) {
        if !self.tile(x, y).hut {
            return;
        }
        self.tile_mut(x, y).hut = false;
        let Some(unit) = self.unit_by_id(unit_id).cloned() else {
            return;
        };
        let owner = unit.owner;
        if owner == BARBARIANS {
            return;
        }
        let villages = &crate::rules::native::settlements().villages;
        let eligible: Vec<_> = villages
            .outcomes
            .iter()
            .filter(|outcome| self.village_reward_eligible(owner, x, y, &outcome.reward))
            .collect();
        let total_weight: i32 = eligible.iter().map(|outcome| outcome.weight).sum();
        let mut roll = self.rand_below(total_weight);
        let reward = eligible
            .iter()
            .find_map(|outcome| {
                if roll < outcome.weight {
                    Some(&outcome.reward)
                } else {
                    roll -= outcome.weight;
                    None
                }
            })
            .expect("eligible village roll must be below total eligible weight");
        let gold = matches!(reward, NativeVillageReward::Gold { .. });
        self.publish_visual_event(VisualEvent::EnterHut { unit, gold });
        // The barbarians that came out of the village: its camp, until all die.
        let mut camp_units: Vec<UnitId> = Vec::new();
        let (message, tag, values): (String, &str, Vec<(&str, String)>) = match reward {
            NativeVillageReward::Gold { amount } => (
                self.village_gold(owner, *amount),
                "GOODY_MONEY",
                vec![("$NUM0", amount.to_string())],
            ),
            NativeVillageReward::Technology => {
                let tech = self.village_tech(owner);
                (
                    format!("The village shared ancient knowledge of {}.", tech.name()),
                    "GOODY_TECH",
                    vec![("$LINK0", tech.name().to_owned())],
                )
            }
            NativeVillageReward::Reinforcements => {
                let kind = if self.has_tech(owner, Tech::CHIVALRY) {
                    UnitKind::Knight
                } else if self.has_tech(owner, Tech::GUNPOWDER) {
                    UnitKind::Musketman
                } else {
                    UnitKind::Archer
                };
                self.spawn_unit(owner, kind, x, y);
                (
                    format!("Friendly {} joined your expedition.", kind.name()),
                    "GOODY_MERCENARIES",
                    vec![("$UNIT1", kind.name().to_owned())],
                )
            }
            NativeVillageReward::Barbarians => match self.village_barbarians(x, y) {
                (message, VillageBarbarians::Raiders(raider, ids)) => {
                    camp_units = ids;
                    (
                        message,
                        "GOODY_BARBARIANS",
                        vec![("$UNIT1", raider.name().to_owned())],
                    )
                }
                (message, VillageBarbarians::Deserted) => (message, "GOODY_NOTHING", vec![]),
                // No raider is left to name: Civ III's ambush by the tribe.
                (message, VillageBarbarians::Ambush) => (message, "BARBARIAN_ATTACK", vec![]),
            },
            NativeVillageReward::Settlement if self.can_found_at(x, y) => {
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
            NativeVillageReward::Settlement => {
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
                self.reveal_map_circle(owner, x, y, villages.map_reveal_radius_squared);
                (
                    "The village shared a map of the surrounding terrain.".into(),
                    "GOODY_MAPS",
                    vec![],
                )
            }
        };
        // Civ III says which tribe a village belongs to ($BARBARIAN0). Drawn
        // after the reward so the reward's own draws are unchanged.
        let tribe = self.village_tribe();
        if !camp_units.is_empty() {
            self.camps.push(Camp {
                tribe: tribe.clone(),
                units: camp_units,
            });
        }
        if self.is_viewer(owner) {
            self.add_event(message);
            let mut values = values;
            if !tag.is_empty() {
                values.insert(0, ("$BARBARIAN0", tribe));
                self.in_script_words(tag, &values);
                // The map goes to the tile where the raiders sprang out.
                if tag == "BARBARIAN_ATTACK" {
                    self.caption_last_notice_at(x, y);
                }
            }
        }
        self.check_game_over();
    }

    fn village_reward_eligible(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        reward: &NativeVillageReward,
    ) -> bool {
        let is_expansionist = self
            .ai_civilization(owner)
            .is_some_and(|civ| civ.has_trait(CivTrait::Expansionist));
        match reward {
            NativeVillageReward::Gold { .. } => self
                .tile(x, y)
                .active_resource()
                .is_none_or(|resource| resource.is_strategic()),
            NativeVillageReward::Technology => self.research_era(owner) == TechEra::Ancient,
            NativeVillageReward::Settlement => {
                let has_active_settler = self
                    .units
                    .iter()
                    .any(|unit| unit.owner == owner && unit.kind == UnitKind::Settler);
                let has_settler_in_production = self.cities.iter().any(|city| {
                    city.owner == owner && city.production == Production::Unit(UnitKind::Settler)
                });
                let active_players = (0..self.civilization_count)
                    .filter(|&player| self.player_alive(player))
                    .count()
                    .max(1);
                let player_cities = self
                    .cities
                    .iter()
                    .filter(|city| city.owner == owner)
                    .count();
                let total_cities = self.cities.len();
                !has_active_settler
                    && !has_settler_in_production
                    && player_cities < total_cities / active_players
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
                !is_expansionist && has_city && has_military && !city_within_one
            }
            NativeVillageReward::Reinforcements | NativeVillageReward::Map => true,
        }
    }

    fn village_gold(&mut self, owner: usize, gold: i32) -> String {
        self.players[owner].gold += gold;
        format!("The village gave your expedition {gold} gold.")
    }

    fn village_tech(&mut self, owner: usize) -> Tech {
        // Civ2Civ3 grants the cheapest available advance, breaking ties
        // randomly. Existing bulbs carry over because freecost is zero.
        let mut tech = Tech::FUTURE;
        let mut cheapest = i32::MAX;
        let mut ties = 0;
        for candidate in Tech::all() {
            if !self.tech_available(owner, candidate) {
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
            let free = self.players[owner].research;
            let next = self.next_research_target(owner);
            self.choose_research_tech(owner, next, free);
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

    /// What became of the expedition at a village of angry barbarians.
    fn village_barbarians(&mut self, x: i32, y: i32) -> (String, VillageBarbarians) {
        if self
            .cities
            .iter()
            .any(|city| self.map_distance(x, y, city.x, city.y) <= 1)
        {
            return (
                "The village was abandoned.".into(),
                VillageBarbarians::Deserted,
            );
        }
        if self.game_rules.barbarians == crate::rules::game_rules::Barbarians::None {
            return (
                "The village was abandoned.".into(),
                VillageBarbarians::Deserted,
            );
        }

        // No onset turn: a village's barbarians appear from turn one (owner
        // decision 2026-12-11; uprisings keep BARBARIAN_ONSET).
        let first: Option<UnitKind>;
        let mut camp_ids: Vec<UnitId> = Vec::new();
        {
            let (land, water): (Vec<_>, Vec<_>) = self
                .map_wrap
                .eight_way_neighbors(x, y)
                .filter(|&(nx, ny)| {
                    self.units
                        .iter()
                        .all(|unit| (unit.x, unit.y) != (nx, ny) || unit.owner == BARBARIANS)
                })
                .partition(|&(nx, ny)| !self.tile(nx, ny).terrain.is_water());

            // Advanced roles replace the basic roster once at least three
            // civilizations can build them. Each raider is drawn separately.
            let advanced: Vec<_> = [
                (UnitKind::Musketman, Tech::GUNPOWDER),
                (UnitKind::Guerilla, Tech::NATIONALISM),
                (UnitKind::Knight, Tech::CHIVALRY),
                (UnitKind::Cannon, Tech::METALLURGY),
            ]
            .into_iter()
            .filter_map(|(kind, tech)| {
                (self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(owner, _)| self.has_tech(*owner, tech))
                    .count()
                    >= 3)
                    .then_some(kind)
            })
            .collect();
            let roster = if advanced.is_empty() {
                &[UnitKind::Horseman][..]
            } else {
                &advanced
            };
            let count = 3 + self.rand_below(4);
            let raiders: Vec<(UnitId, UnitKind)> = (0..count)
                .map(|_| {
                    let kind = roster[self.rand_below(roster.len() as i32) as usize];
                    (self.spawn_unit(BARBARIANS, kind, x, y), kind)
                })
                .collect();
            first = raiders.first().map(|&(_, kind)| kind);
            camp_ids.extend(raiders.iter().map(|&(id, _)| id));

            let boat = if land.len() < 3 && !water.is_empty() {
                let (nx, ny) = water[self.rand_below(water.len() as i32) as usize];
                let kind = [UnitKind::Caravel, UnitKind::Galleon][self.rand_below(2) as usize];
                Some((self.spawn_unit(BARBARIANS, kind, nx, ny), kind, nx, ny))
            } else {
                None
            };
            camp_ids.extend(boat.map(|(boat_id, ..)| boat_id));
            let mut loaded = 0;
            let mut stayed = false;
            for (id, _) in raiders {
                let raider = self.unit_by_id(id).unwrap();
                if let Some((boat_id, kind, nx, ny)) = boat
                    && loaded < kind.transport_capacity()
                    && kind.can_carry(raider.kind)
                {
                    let raider = self.units.iter_mut().find(|unit| unit.id == id).unwrap();
                    raider.transport = Some(boat_id);
                    raider.x = nx;
                    raider.y = ny;
                    raider.moves_left = 0;
                    loaded += 1;
                    continue;
                }

                let mut exits = land.clone();
                let mut escaped = false;
                while !exits.is_empty() {
                    let direction = self.rand_below(exits.len() as i32) as usize;
                    let (nx, ny) = exits.remove(direction);
                    let direction = EIGHT_WAY_DIRS.iter().position(|&(dx, dy)| {
                        self.map_wrap.eight_way_offset(x, y, dx, dy) == Some((nx, ny))
                    });
                    if direction.is_some_and(|direction| {
                        self.try_move_unit(id, direction) == MoveResult::Moved
                    }) {
                        escaped = true;
                        break;
                    }
                }
                stayed |= !escaped;
            }
            if !stayed {
                let message = if loaded > 0 {
                    "The village unleashed barbarians, some aboard a transport!"
                } else {
                    "The village unleashed a horde of barbarians!"
                };
                let raider = first.expect("an uprising draws at least three raiders");
                return (message.into(), VillageBarbarians::Raiders(raider, camp_ids));
            }
            first
        };
        let losses = self
            .units
            .iter()
            .filter(|unit| (unit.x, unit.y) == (x, y) && unit.owner != BARBARIANS)
            .map(|unit| unit.id)
            .collect();
        self.remove_units_with_cargo_because(losses, lifecycle::UnitRemoval::HutBarbarians);
        let outcome = first.map_or(VillageBarbarians::Ambush, |kind| {
            VillageBarbarians::Raiders(kind, camp_ids)
        });
        ("Barbarians killed your expedition.".into(), outcome)
    }
}

/// How a village of angry barbarians turned out.
enum VillageBarbarians {
    /// Nobody was home (a city stands close, or barbarians are off).
    Deserted,
    /// Raiders of this kind came out, among these units.
    Raiders(UnitKind, Vec<UnitId>),
    /// The expedition was lost before raiders could be drawn.
    Ambush,
}

#[cfg(test)]
mod tests;
