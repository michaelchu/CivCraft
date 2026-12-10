//! Pure movement facts keyed by complete tile, class and policy descriptors.
//! Rule data is immutable; static tables are initialized once per process.
use crate::sim::{
    Base, Terrain,
    movement_rules::{MovementRules, MovementTile, RoadType},
    unit_catalog::UnitClass,
};
use std::sync::OnceLock;

const CLASS_COUNT: usize = UnitClass::Missile as usize + 1;
const TERRAIN_COUNT: usize = Terrain::ALL.len();

struct StaticStepCostTables {
    move_fragments: i32,
    igter_cost: i32,
    terrain_speed: [bool; CLASS_COUNT],
    terrain_cost: [i32; TERRAIN_COUNT],
    railroad_cost: [i32; CLASS_COUNT * 2],
    road_cost: [i32; CLASS_COUNT * 2],
    river_cost: [i32; CLASS_COUNT * 2],
}

impl StaticStepCostTables {
    fn get() -> &'static Self {
        static TABLES: OnceLock<StaticStepCostTables> = OnceLock::new();
        TABLES.get_or_init(|| {
            let rules = MovementRules::campaign();
            let move_fragments = rules.move_fragments();
            let igter_cost = rules.igter_cost();
            let mut terrain_speed = [false; CLASS_COUNT];
            let mut railroad_cost = [i32::MAX; CLASS_COUNT * 2];
            let mut road_cost = [i32::MAX; CLASS_COUNT * 2];
            let mut river_cost = [i32::MAX; CLASS_COUNT * 2];
            for (class, _) in UnitClass::RULE_NAMES {
                let c = class as usize;
                terrain_speed[c] = rules.unit_class_movement_data(class).terrain_speed;
                for cardinal in [false, true] {
                    let rk = (c << 1) | usize::from(cardinal);
                    railroad_cost[rk] =
                        rules.effective_road_move_cost(RoadType::Railroad, class, cardinal);
                    road_cost[rk] = rules.effective_road_move_cost(RoadType::Road, class, cardinal);
                    river_cost[rk] =
                        rules.effective_road_move_cost(RoadType::River, class, cardinal);
                }
            }
            let mut terrain_cost = [0; TERRAIN_COUNT];
            for terrain in Terrain::ALL {
                terrain_cost[terrain as usize] = rules
                    .terrain_movement_cost(terrain)
                    .expect("campaign C2C3 terrain movement cost")
                    * move_fragments;
            }
            Self {
                move_fragments,
                igter_cost,
                terrain_speed,
                terrain_cost,
                railroad_cost,
                road_cost,
                river_cost,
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
        static TABLE: OnceLock<Box<[bool]>> = OnceLock::new();
        let table = TABLE.get_or_init(|| {
            let cache_len = CLASS_COUNT << MovementTile::CACHE_BITS;
            let mut entries = vec![false; cache_len].into_boxed_slice();
            let rules = MovementRules::campaign();
            let bases = [
                None,
                Some(Base::Fort),
                Some(Base::Fortress),
                Some(Base::Airstrip),
                Some(Base::Airbase),
            ];
            for (class, _) in UnitClass::RULE_NAMES {
                for terrain in Terrain::ALL {
                    for road in [false, true] {
                        for railroad in [false, true] {
                            for river in [false, true] {
                                for base in bases {
                                    let mt =
                                        MovementTile::new(terrain, road, railroad, river, base);
                                    let index = ((class as usize) << MovementTile::CACHE_BITS)
                                        | mt.cache_index() as usize;
                                    entries[index] = rules
                                        .movement_tile_native_to_class(
                                            terrain, road, railroad, river, base, class,
                                        )
                                        .expect("campaign C2C3 movement native_to data");
                                }
                            }
                        }
                    }
                }
            }
            entries
        });
        let index = ((class as usize) << MovementTile::CACHE_BITS) | tile.cache_index() as usize;
        table[index]
    }

    #[inline]
    pub(in crate::sim) fn step_cost(
        &self,
        source_movement: MovementTile,
        destination_movement: MovementTile,
        class: UnitClass,
        cardinal: bool,
        restricted: bool,
        ignores: bool,
    ) -> i32 {
        let t = StaticStepCostTables::get();
        let c = class as usize;
        if !t.terrain_speed[c] {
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
            let rk = (c << 1) | usize::from(cardinal);
            if source_movement.railroad && destination_movement.railroad {
                cost = cost.min(t.railroad_cost[rk]);
            }
            if source_movement.road && destination_movement.road {
                cost = cost.min(t.road_cost[rk]);
            }
            if source_movement.river && destination_movement.river {
                cost = cost.min(t.river_cost[rk]);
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

    /// Combat defense, existence and PF scope read nativity and class data
    /// through these caches; they must answer exactly what the uncached
    /// MovementRules lookups do.
    #[test]
    fn cached_nativity_and_class_data_match_movement_rules() {
        let cache = MovementCache;
        let rules = MovementRules::campaign();
        let bases = [
            None,
            Some(Base::Fort),
            Some(Base::Fortress),
            Some(Base::Airstrip),
            Some(Base::Airbase),
        ];
        for (class, _) in UnitClass::RULE_NAMES {
            assert_eq!(
                *MovementRules::campaign_class_data(class),
                rules.unit_class_movement_data(class),
                "{class:?}"
            );
            for terrain in Terrain::ALL {
                for (road, railroad, river) in [
                    (false, false, false),
                    (true, false, false),
                    (true, true, false),
                    (false, false, true),
                    (true, true, true),
                ] {
                    for base in bases {
                        let tile = MovementTile::new(terrain, road, railroad, river, base);
                        assert_eq!(
                            cache.native_to_class(tile, class),
                            rules
                                .movement_tile_native_to_class(
                                    terrain, road, railroad, river, base, class,
                                )
                                .unwrap(),
                            "{class:?} {terrain:?} road={road} rail={railroad} river={river} {base:?}"
                        );
                    }
                }
            }
        }
        for kind in crate::sim::UnitKind::all() {
            let (class, data) = MovementRules::campaign_unit_movement_data(kind);
            assert_eq!(*class, rules.unit_class_for_kind(kind).unwrap(), "{kind:?}");
            assert_eq!(MovementRules::campaign_unit_class(kind), *class);
            let class_data = rules.unit_class_movement_data(*class);
            assert_eq!(data.terrain_defense, class_data.terrain_defense, "{kind:?}");
            assert_eq!(data.non_native_def_pct, class_data.non_native_def_pct);
            assert_eq!(data.build_anywhere, class_data.build_anywhere, "{kind:?}");
        }
    }

    #[test]
    fn static_step_cost_matches_movement_rules_exhaustively() {
        let cache = MovementCache;
        let rules = MovementRules::campaign();
        let bases = [None, Some(Base::Fort), Some(Base::Airbase)];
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
                            for cardinal in [false, true] {
                                for restricted in [false, true] {
                                    for ignores in [false, true] {
                                        let expected = rules
                                            .step_cost(
                                                src, dst, class, cardinal, restricted, ignores,
                                            )
                                            .unwrap();
                                        let actual = cache.step_cost(
                                            src, dst, class, cardinal, restricted, ignores,
                                        );
                                        assert_eq!(
                                            actual, expected,
                                            "mismatch for {class:?} {src_t:?}->{dst_t:?} cardinal={cardinal} restricted={restricted} ignores={ignores}"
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
}
