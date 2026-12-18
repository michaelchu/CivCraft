//! Pure movement facts keyed by complete tile, class and policy descriptors.
//! Rule data is immutable; static tables are initialized once per process.
use crate::sim::{
    Terrain,
    movement_rules::{MovementRules, MovementTile, RoadType},
    unit_catalog::UnitClass,
};
use std::sync::OnceLock;

const TERRAIN_COUNT: usize = Terrain::ALL.len();

struct StaticStepCostTables {
    move_fragments: i32,
    igter_cost: i32,
    terrain_cost: [i32; TERRAIN_COUNT],
    railroad_cost: i32,
    road_cost: i32,
}

impl StaticStepCostTables {
    fn get() -> &'static Self {
        static TABLES: OnceLock<StaticStepCostTables> = OnceLock::new();
        TABLES.get_or_init(|| {
            let rules = MovementRules::campaign();
            let move_fragments = rules.move_fragments();
            let igter_cost = rules.igter_cost();
            let railroad_cost = rules.road_move_cost(RoadType::Railroad);
            let road_cost = rules.road_move_cost(RoadType::Road);
            let mut terrain_cost = [0; TERRAIN_COUNT];
            for terrain in Terrain::ALL {
                terrain_cost[terrain as usize] =
                    rules.terrain_movement_cost(terrain) * move_fragments;
            }
            Self {
                move_fragments,
                igter_cost,
                terrain_cost,
                railroad_cost,
                road_cost,
            }
        })
    }
}

/// Zero-sized handle to process-wide static movement tables. It holds no
/// per-campaign state, so callers use the unit value `MovementCache` directly.
#[derive(Clone, Copy, Default)]
pub(in crate::sim) struct MovementCache;

impl MovementCache {
    pub(super) fn native_to_class(&self, tile: MovementTile, class: UnitClass) -> bool {
        // MOV-07. A road admits wheels on rough ground. The edge
        // check separately requires a connection from the source.
        match class {
            UnitClass::Sea | UnitClass::Trireme => tile.terrain.is_water(),
            UnitClass::Air => true,
            UnitClass::BigLand => {
                !tile.terrain.is_water()
                    && (tile.road
                        || tile.railroad
                        || !matches!(
                            tile.terrain,
                            Terrain::Mountains
                                | Terrain::Volcano
                                | Terrain::Jungle
                                | Terrain::Marsh
                        ))
            }
            UnitClass::Land | UnitClass::SmallLand | UnitClass::Missile => !tile.terrain.is_water(),
        }
    }

    #[inline]
    pub(in crate::sim) fn step_cost(
        &self,
        source_movement: MovementTile,
        destination_movement: MovementTile,
        class: UnitClass,
        restricted: bool,
        ignores: bool,
    ) -> i32 {
        let t = StaticStepCostTables::get();
        if !class.is_ground() && class != UnitClass::Missile {
            return t.move_fragments;
        }
        if !self.native_to_class(source_movement, class)
            || !self.native_to_class(destination_movement, class)
        {
            return if ignores {
                t.igter_cost
            } else {
                t.move_fragments
            };
        }
        let mut cost = t.terrain_cost[destination_movement.terrain as usize];
        if !restricted {
            if source_movement.railroad && destination_movement.railroad {
                cost = cost.min(t.railroad_cost);
            }
            if source_movement.road && destination_movement.road {
                cost = cost.min(t.road_cost);
            }
        }
        if ignores {
            cost.min(t.igter_cost)
        } else {
            cost
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Base;

    #[test]
    fn terrain_access_uses_domain_and_wheels_even_with_improvements() {
        for terrain in Terrain::ALL {
            for base in std::iter::once(None).chain(Base::ALL.map(Some)) {
                for road in [false, true] {
                    let tile = MovementTile::new(terrain, road, false, true, base);
                    let allowed = |class| MovementCache.native_to_class(tile, class);
                    assert_eq!(allowed(UnitClass::Sea), terrain.is_water());
                    assert_eq!(allowed(UnitClass::Missile), !terrain.is_water());
                    assert_eq!(allowed(UnitClass::Land), !terrain.is_water());
                    assert!(allowed(UnitClass::Air));
                    if matches!(
                        terrain,
                        Terrain::Mountains | Terrain::Jungle | Terrain::Marsh | Terrain::Volcano
                    ) {
                        assert_eq!(allowed(UnitClass::BigLand), road);
                    }
                }
            }
        }
    }

    #[test]
    fn static_step_cost_matches_movement_rules_exhaustively() {
        let cache = MovementCache;
        let rules = MovementRules::campaign();
        let bases = [None, Some(Base::Fortress), Some(Base::Airfield)];
        for (class, _) in UnitClass::RULE_NAMES {
            for src_t in [
                Terrain::Grassland,
                Terrain::Hills,
                Terrain::Mountains,
                Terrain::Coast,
                Terrain::Ocean,
                Terrain::Volcano,
            ] {
                for dst_t in Terrain::ALL {
                    for (src_infra, dst_infra) in [
                        ((false, false, false), (false, false, false)),
                        ((true, false, false), (true, false, false)),
                        ((false, true, false), (false, true, false)),
                        ((false, false, true), (false, false, true)),
                        ((true, true, true), (true, true, true)),
                    ] {
                        for base in bases {
                            let src = MovementTile::new(
                                src_t,
                                src_infra.0,
                                src_infra.1,
                                src_infra.2,
                                base,
                            );
                            let dst = MovementTile::new(
                                dst_t,
                                dst_infra.0,
                                dst_infra.1,
                                dst_infra.2,
                                None,
                            );
                            for restricted in [false, true] {
                                for ignores in [false, true] {
                                    let expected =
                                        rules.step_cost(src, dst, class, restricted, ignores);
                                    let actual =
                                        cache.step_cost(src, dst, class, restricted, ignores);
                                    assert_eq!(
                                        actual, expected,
                                        "mismatch for {class:?} {src_t:?}->{dst_t:?} restricted={restricted} ignores={ignores}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
