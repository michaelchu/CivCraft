//! Pure movement facts keyed by complete tile, class and policy descriptors.
//! Rule data is immutable; a changed tile or relationship produces a different key.
use crate::sim::fast_hash::FastHashMap;
use crate::sim::{
    Base, Terrain,
    movement_rules::{MovementRules, MovementTile},
    unit_catalog::UnitClass,
};
use std::{cell::RefCell, sync::OnceLock};

/// Zero-sized handle to process-wide static movement tables and thread-local
/// step-cost memoization. Cloning `Simulation` copies nothing.
#[derive(Clone, Copy, Default)]
pub(in crate::sim) struct MovementCache;

impl MovementCache {
    pub(super) fn native_to_class(&self, tile: MovementTile, class: UnitClass) -> bool {
        static TABLE: OnceLock<Box<[bool]>> = OnceLock::new();
        let table = TABLE.get_or_init(|| {
            let cache_len = (UnitClass::Missile as usize + 1) << MovementTile::CACHE_BITS;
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

    pub(in crate::sim) fn step_cost(
        &self,
        source_movement: MovementTile,
        destination_movement: MovementTile,
        class: UnitClass,
        cardinal: bool,
        restricted: bool,
        ignores: bool,
    ) -> i32 {
        const CLASS_BITS: u32 = 3;
        const FLAG_BITS: u32 = 3;
        const { assert!((UnitClass::Missile as u32) < 1 << CLASS_BITS) };
        let tiles = (source_movement.cache_index() << MovementTile::CACHE_BITS)
            | destination_movement.cache_index();
        let key = (tiles << (CLASS_BITS + FLAG_BITS))
            | ((class as u32) << FLAG_BITS)
            | (u32::from(cardinal) << 2)
            | (u32::from(restricted) << 1)
            | u32::from(ignores);
        thread_local! {
            static STEP_COSTS: RefCell<FastHashMap<u32, i32>> = RefCell::new(FastHashMap::default());
        }
        STEP_COSTS.with(|cache| {
            if let Some(cost) = cache.borrow().get(&key).copied() {
                return cost;
            }
            let cost = MovementRules::campaign()
                .step_cost(
                    source_movement,
                    destination_movement,
                    class,
                    cardinal,
                    restricted,
                    ignores,
                )
                .expect("campaign C2C3 step movement data");
            cache.borrow_mut().insert(key, cost);
            cost
        })
    }
}
