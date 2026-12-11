//! Zones of control: which tiles an enemy controls and which steps and route
//! searches a zone blocks.

use super::{
    MovementRules, OnceLock, PathZone, Simulation, Terrain, Unit, UnitKind,
    WorkerRouteMovementProfile, WorkerRouteZoneCache,
};

impl Simulation {
    pub(in crate::sim) fn under_foreign_control(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        observer: Option<usize>,
    ) -> bool {
        self.enemy_zoc_controls_tile(owner, x, y, observer)
    }

    pub(in crate::sim) fn enemy_zoc_controls_tile(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        observer: Option<usize>,
    ) -> bool {
        // The memo keeps two layers per owner: live, and the viewer's
        // observations. Another observer's view is not memoized.
        let visibility = match observer {
            None => Some(0),
            Some(seat) if self.is_viewer(seat) => Some(1),
            Some(_) => None,
        };
        if let Some(visibility) = visibility
            && self.ai.advisor_cache.active()
        {
            let index = self.map_wrap.index(x, y);
            if let Some(controlled) = self
                .ai
                .advisor_cache
                .memos()
                .zone_control(owner, visibility, index)
            {
                self.trace
                    .count_operation("movement.route_zoc_cache_hits", 1);
                return controlled;
            }
            self.trace
                .count_operation("movement.route_zoc_cache_misses", 1);
            let controlled = self.enemy_zoc_controls_tile_uncached(owner, x, y, observer);
            self.ai.advisor_cache.memos().remember_zone_control(
                owner,
                visibility,
                index,
                self.tiles.len(),
                controlled,
            );
            return controlled;
        }
        self.enemy_zoc_controls_tile_uncached(owner, x, y, observer)
    }

    fn enemy_zoc_controls_tile_uncached(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        observer: Option<usize>,
    ) -> bool {
        std::iter::once((x, y))
            .chain(self.map_wrap.eight_way_neighbors(x, y))
            .any(|(tx, ty)| {
                let tile = if let Some(seat) = observer {
                    self.observed_route_tile(seat, tx, ty)
                } else {
                    Some(self.live_route_tile(tx, ty))
                };
                let Some(tile) = tile else {
                    // The client ignores unknown terrain and units under fog.
                    return false;
                };
                if Self::terrain_has_no_zoc(tile.terrain) {
                    return false;
                }

                if tile
                    .city_owner
                    .is_some_and(|city_owner| !self.diplomacy.military_access(owner, city_owner))
                {
                    if let Some(seat) = observer {
                        // Freeciv exposes an occupied bit for visible enemy
                        // cities and assumes fogged cities are occupied. The
                        // app does not persist that bit, so recover only the
                        // boolean from a live stack when the city is visible.
                        return !self.seat_sees_at(seat, tx, ty)
                            || self.any_unit_at(tx, ty, |_| true);
                    }
                    return self.any_unit_at(tx, ty, |_| true);
                }

                // Freeciv can also source ZOC from extras and their owners.
                // CivCraft's tile model has no generic extra-owner or ZOC
                // extra collection, so those ruleset sources are not yet
                // representable here.
                self.any_unit_at(tx, ty, |unit| {
                    observer.is_none_or(|seat| self.unit_visible_to_seat(seat, unit))
                        && !self.diplomacy.military_access(owner, unit.owner)
                        && unit.transport.is_none()
                        && Self::unit_projects_zoc(unit.kind)
                })
            })
    }

    pub(in crate::sim) fn unit_projects_zoc(kind: UnitKind) -> bool {
        Self::unit_class_uses_zoc(kind) && !crate::sim::native_unit_rules::get(kind).has_no_zoc
    }

    pub(in crate::sim) fn terrain_has_no_zoc(terrain: Terrain) -> bool {
        const TERRAIN_COUNT: usize = Terrain::GrasslandShield as usize + 1;
        static NO_ZOC: [OnceLock<bool>; TERRAIN_COUNT] = [const { OnceLock::new() }; TERRAIN_COUNT];
        *NO_ZOC[terrain as usize].get_or_init(|| {
            match MovementRules::campaign()
                .terrain_has_flag(terrain, crate::sim::movement_rules::TerrainFlag::NoZoc)
            {
                Ok(flag) => flag,
                // Volcano has no C2C3 terrain record. Its movement-cost mapping
                // does not imply any other terrain flags.
                Err(crate::sim::movement_rules::MovementRulesError::UnsupportedTerrain(_)) => false,
                Err(error) => panic!("campaign C2C3 terrain NoZoc data is invalid: {error:?}"),
            }
        })
    }

    fn unit_class_uses_zoc(kind: UnitKind) -> bool {
        MovementRules::campaign_unit_movement_data(kind).1.zoc
    }

    fn allied_unit_at(&self, owner: usize, x: i32, y: i32, observer: Option<usize>) -> bool {
        self.any_unit_at(x, y, |other| {
            observer.is_none_or(|seat| self.unit_visible_to_seat(seat, other))
                && self.diplomacy.military_access(owner, other.owner)
        })
    }

    pub(in crate::sim) fn unit_ignores_zoc(kind: UnitKind) -> bool {
        !Self::unit_class_uses_zoc(kind) || crate::sim::native_unit_rules::get(kind).ignores_zoc
    }

    pub(in crate::sim) fn live_path_zone(&self, owner: usize, x: i32, y: i32) -> PathZone {
        if self.city_at_cached(x, y).is_some()
            || Self::terrain_has_no_zoc(self.tile(x, y).terrain)
            || !self.enemy_zoc_controls_tile(owner, x, y, None)
        {
            PathZone::Unrestricted
        } else if self.allied_unit_at(owner, x, y, None) {
            PathZone::AlliedStack
        } else {
            PathZone::Hostile
        }
    }

    fn zone_blocks_step_with_observation(
        &self,
        _unit: &Unit,
        _from: (i32, i32),
        _to: (i32, i32),
        _observer: Option<usize>,
    ) -> bool {
        // Civ III Zone of Control does not block movement between enemy-ZOC
        // tiles; instead it triggers a free defensive potshot in `resolve_zoc_attacks`.
        false
    }

    pub(in crate::sim) fn zone_blocks_step(
        &self,
        unit: &Unit,
        from: (i32, i32),
        to: (i32, i32),
    ) -> bool {
        self.zone_blocks_step_with_observation(unit, from, to, None)
    }

    #[allow(dead_code)]
    fn enemy_zoc_controls_tile_for_worker_route(
        &self,
        owner: usize,
        position: (i32, i32),
        cache: &mut WorkerRouteZoneCache,
    ) -> bool {
        let index = self.map_wrap.index(position.0, position.1);
        if let Some(controlled) = cache.enemy_zoc[index] {
            cache.enemy_zoc_hits += 1;
            return controlled;
        }
        // The live test of `enemy_zoc_controls_tile_uncached`, answered from
        // the search's own stack index.
        cache.stacks(self, owner);
        let stacks = cache.stacks.as_ref().expect("route stacks were just built");
        let controlled = std::iter::once(position)
            .chain(self.map_wrap.eight_way_neighbors(position.0, position.1))
            .any(|(tx, ty)| {
                let tile = self.map_wrap.index(tx, ty);
                if Self::terrain_has_no_zoc(self.tiles[tile].terrain) {
                    false
                } else if cache.foreign_city_at(self, owner, tile) {
                    stacks.occupied[tile]
                } else {
                    stacks.zoc_source[tile]
                }
            });
        cache.enemy_zoc[index] = Some(controlled);
        controlled
    }

    #[cfg(test)]
    pub(in crate::sim) fn zone_blocks_worker_route_step(
        &self,
        unit: &Unit,
        from: (i32, i32),
        to: (i32, i32),
        cache: &mut WorkerRouteZoneCache,
    ) -> bool {
        let profile = self.worker_route_movement_profile(unit.kind);
        self.zone_blocks_worker_route_step_with_profile(unit, from, to, cache, &profile)
    }

    pub(in crate::sim) fn zone_blocks_worker_route_step_with_profile(
        &self,
        _unit: &Unit,
        _from: (i32, i32),
        _to: (i32, i32),
        _cache: &mut WorkerRouteZoneCache,
        _profile: &WorkerRouteMovementProfile,
    ) -> bool {
        false
    }

    pub(in crate::sim) fn zone_blocks_route(
        &self,
        unit: &Unit,
        from: (i32, i32),
        to: (i32, i32),
        observer: Option<usize>,
    ) -> bool {
        self.zone_blocks_step_with_observation(unit, from, to, observer)
    }
}
