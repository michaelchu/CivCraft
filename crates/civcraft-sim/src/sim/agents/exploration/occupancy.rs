//! Occupancy for Explore searches. Candidate scans use viewer −1, whereas
//! path queries resolve a stack from the moving player's perspective.
use super::{BARBARIANS, Simulation, Unit};
use crate::sim::UnitKind;

impl Simulation {
    /// 5CB230 exposes a member type only for a uniform Army.
    pub(super) fn explorer_army_kind(&self, unit: &Unit) -> Option<UnitKind> {
        if unit.kind != UnitKind::Army {
            return None;
        }
        let mut troops = self.army_members(unit);
        let kind = troops.next()?.kind;
        troops.all(|member| member.kind == kind).then_some(kind)
    }

    /// 5CA190. Cargo inherits its carrier's visibility. A detector must
    /// belong to the viewer and see this tile from offsets 1 through 24.
    pub(super) fn explorer_detects(&self, viewer: usize, target: &Unit) -> bool {
        let mut unit = target;
        while unit.owner != viewer {
            let Some(parent) = unit.transport.and_then(|id| self.unit_by_id(id)) else {
                break;
            };
            unit = parent;
        }
        if unit.owner == viewer
            || !(unit.kind.is_invisible()
                || self
                    .explorer_army_kind(unit)
                    .is_some_and(UnitKind::is_invisible))
        {
            return true;
        }
        let at = (unit.x, unit.y);
        self.tiles_round(at, 25).skip(1).any(|(_, index)| {
            let (x, y) = self.map_wrap.position(index);
            self.any_unit_at(x, y, |observer| {
                observer.owner == viewer
                    && (observer.kind.conquests_rule().detects_submarine()
                        || self
                            .explorer_army_kind(observer)
                            .is_some_and(|kind| kind.conquests_rule().detects_submarine()))
                    && self.lookout_sees(self.lookout(observer), at)
            })
        })
    }

    /// 579CC0 and 57A1B0 prefer the first nonzero owner. A Privateer
    /// appears as slot zero to a foreign civilization.
    fn explorer_stack_owner(&self, viewer: usize, x: i32, y: i32, armed: bool) -> Option<usize> {
        let mut fallback = None;
        for other in self.tile_units_ordered(x, y) {
            if (armed
                && self.unit_attack_strength(other) == 0
                && self.unit_defense_strength(other) == 0)
                || !self.explorer_detects(viewer, other)
            {
                continue;
            }
            if other.owner == BARBARIANS
                || (viewer != BARBARIANS && viewer != other.owner && other.kind.hides_nationality())
            {
                fallback = Some(BARBARIANS);
            } else {
                return Some(other.owner);
            }
        }
        fallback
    }

    fn explorer_site(&self, x: i32, y: i32) -> Option<usize> {
        self.colonies
            .iter()
            .find(|colony| (colony.x, colony.y) == (x, y))
            .map(|colony| colony.owner)
            .or_else(|| self.structure_owner(x, y))
            .or_else(|| {
                self.camps
                    .iter()
                    .any(|camp| camp.at == (x, y))
                    .then_some(BARBARIANS)
            })
    }

    pub(super) fn explorer_occupied(&self, x: i32, y: i32) -> bool {
        self.city_at_cached(x, y).is_some()
            || self.tile_units_ordered(x, y).next().is_some()
            || self.explorer_site(x, y).is_some()
    }

    pub(super) fn explorer_occupier(&self, actor: &Unit, x: i32, y: i32) -> Option<usize> {
        self.city_at_cached(x, y)
            .map(|city| city.owner)
            .or_else(|| {
                if self.is_classic(actor.owner)
                    || actor.automated
                    || self.seat_sees(actor.owner, self.map_wrap.index(x, y))
                {
                    self.explorer_stack_owner(actor.owner, x, y, false)
                } else {
                    None
                }
            })
            .or_else(|| self.explorer_site(x, y))
    }

    pub(super) fn explorer_threat_owner(&self, viewer: usize, index: usize) -> Option<usize> {
        let (x, y) = self.map_wrap.position(index);
        if !self.is_classic(viewer) {
            if !self.tiles[index].known_by[viewer] {
                return None;
            }
            if !self.seat_sees(viewer, index) {
                return self
                    .city_at_cached(x, y)
                    .map(|city| city.owner)
                    .or_else(|| self.explorer_site(x, y));
            }
        }
        self.explorer_stack_owner(viewer, x, y, true)
    }
}
