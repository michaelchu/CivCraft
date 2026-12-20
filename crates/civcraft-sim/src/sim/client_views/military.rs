//! The Military Advisor: the human's army and the armies embassies reveal.

use super::super::{BARBARIANS, Simulation, UnitId, UnitKind};

/// Which kind of Leader a nation has available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderRole {
    Great,
    Scientific,
}

pub struct ListedUnit {
    pub id: UnitId,
    pub x: i32,
    pub y: i32,
}

pub struct UnitGroup {
    pub name: &'static str,
    pub units: Vec<ListedUnit>,
}

pub struct ArmyView {
    pub owner: usize,
    pub civilization: String,
    pub government: &'static str,
    pub groups: Vec<UnitGroup>,
    /// Weighted military power matching Civ III's Military Advisor (`0x42b57e`).
    pub power: i64,
}

impl ArmyView {
    pub fn total(&self) -> usize {
        self.groups.iter().map(|group| group.units.len()).sum()
    }
}

pub struct MilitaryView {
    pub army: ArmyView,
    /// Civilizations the human has a working embassy with. Their unit
    /// positions are zeroed: an embassy tells numbers, not whereabouts.
    pub rivals: Vec<ArmyView>,
    /// `None` when the government supports any number of units.
    pub free_units: Option<i64>,
    /// Units that count against `free_units`: not those taken from others.
    pub supported_units: usize,
    pub support_cost: i32,
    pub leader: Option<LeaderRole>,
    pub era: usize,
}

impl Simulation {
    fn army_view(&self, owner: usize, reveal_positions: bool) -> ArmyView {
        let mut groups: Vec<UnitGroup> = Vec::new();
        let mut units: Vec<_> = self
            .units
            .iter()
            .filter(|unit| unit.owner == owner)
            .collect();
        units.sort_by_key(|unit| (unit.kind.name(), unit.id));
        let mut power = 0i64;
        for unit in units {
            let stats = unit.kind.stats();
            let hp = i64::from(unit.hp.clamp(0, 9999));
            let attack = i64::from(self.unit_attack_strength(unit));
            let defense = i64::from(if unit.kind == UnitKind::Army {
                self.army_defense_value(unit).unwrap_or(stats.defense)
            } else {
                stats.defense
            });
            let bombard = i64::from(stats.bombard);
            let cost = i64::from(stats.cost);
            let ad_part = (((attack + 100) * defense * hp) / 100) * 2;
            power += cost + bombard * hp * 3 + ad_part;
            let listed = if reveal_positions {
                ListedUnit {
                    id: unit.unit_id(),
                    x: unit.x,
                    y: unit.y,
                }
            } else {
                ListedUnit {
                    id: UnitId::VIRTUAL,
                    x: 0,
                    y: 0,
                }
            };
            match groups.last_mut() {
                Some(group) if group.name == unit.kind.name() => group.units.push(listed),
                _ => groups.push(UnitGroup {
                    name: unit.kind.name(),
                    units: vec![listed],
                }),
            }
        }
        let player = &self.players[owner];
        ArmyView {
            owner,
            civilization: player.name.clone(),
            government: player.government.name(),
            groups,
            power,
        }
    }

    pub fn military_view(&self, owner: usize) -> MilitaryView {
        let rivals = (0..self.players.len())
            .filter(|&other| {
                other != owner
                    && other != BARBARIANS
                    && self.player_alive(other)
                    && !self.at_war(owner, other)
                    && self.has_embassy(owner, other)
            })
            .map(|other| self.army_view(other, false))
            .collect();
        MilitaryView {
            army: self.army_view(owner, true),
            rivals,
            free_units: self.free_unit_support(owner, self.players[owner].government),
            supported_units: self
                .units
                .iter()
                .filter(|unit| unit.owner == owner && unit.uses_support())
                .count(),
            support_cost: self.national_unit_gold(owner),
            leader: self
                .units
                .iter()
                .find(|unit| unit.owner == owner && unit.kind == UnitKind::Leader)
                .map(|unit| {
                    if unit.scientific {
                        super::LeaderRole::Scientific
                    } else {
                        super::LeaderRole::Great
                    }
                }),
            era: self.advisor_era(owner),
        }
    }
}
