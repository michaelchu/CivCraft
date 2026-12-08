//! The Military Advisor: the human's army and the armies embassies reveal.

use super::super::{BARBARIANS, Simulation, UnitKind};

pub(crate) struct ListedUnit {
    pub(crate) id: u32,
    pub(crate) x: i32,
    pub(crate) y: i32,
}

pub(crate) struct UnitGroup {
    pub(crate) name: &'static str,
    pub(crate) units: Vec<ListedUnit>,
}

pub(crate) struct ArmyView {
    pub(crate) owner: usize,
    pub(crate) civilization: String,
    pub(crate) government: &'static str,
    pub(crate) groups: Vec<UnitGroup>,
}

impl ArmyView {
    pub(crate) fn total(&self) -> usize {
        self.groups.iter().map(|group| group.units.len()).sum()
    }
}

pub(crate) struct MilitaryView {
    pub(crate) army: ArmyView,
    /// Civilizations the human has a working embassy with. Their unit
    /// positions are zeroed: an embassy tells numbers, not whereabouts.
    pub(crate) rivals: Vec<ArmyView>,
    /// `None` when the government supports any number of units.
    pub(crate) free_units: Option<i64>,
    pub(crate) support_cost: i32,
    pub(crate) leader: Option<&'static str>,
    pub(crate) era: usize,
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
        for unit in units {
            let listed = if reveal_positions {
                ListedUnit {
                    id: unit.id,
                    x: unit.x,
                    y: unit.y,
                }
            } else {
                ListedUnit { id: 0, x: 0, y: 0 }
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
        }
    }

    pub(crate) fn military_view(&self, owner: usize) -> MilitaryView {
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
            support_cost: self
                .national_unit_gold_upkeep(owner)
                .paid
                .iter()
                .map(|&(_, cost)| cost)
                .sum(),
            leader: self
                .units
                .iter()
                .find(|unit| unit.owner == owner && unit.kind == UnitKind::Leader)
                .map(|unit| {
                    if unit.scientific {
                        "Scientific Leader"
                    } else {
                        "Great Leader"
                    }
                }),
            era: self.advisor_era(owner),
        }
    }
}
