//! Conquests movement costs in campaign fragments.
use crate::rules::engine_rules::{MOVE_FRAGMENTS, ROAD_STEP};
use crate::sim::unit_catalog::UnitClass;
use crate::sim::{Base, Terrain, UnitKind};

use std::sync::OnceLock;

/// `cost` of entering `terrain`, for the units whose `conquests.biq` PRTO
/// `ignoreMovementCost` names it: a Keshik or Chasqui Scout crosses Hills and
/// Mountains as open ground.
pub(in crate::sim) fn easy_terrain_cost(kind: UnitKind, terrain: Terrain, cost: i32) -> i32 {
    if matches!(kind, UnitKind::Keshik | UnitKind::ChasquiScout)
        && matches!(terrain, Terrain::Hills | Terrain::Mountains)
    {
        cost.min(campaign_move_fragments())
    } else {
        cost
    }
}

pub(in crate::sim) const fn campaign_move_fragments() -> i32 {
    MOVE_FRAGMENTS
}

#[derive(Clone, Copy)]
pub(in crate::sim) struct MovementRules;

impl MovementRules {
    pub(in crate::sim) fn campaign() -> Self {
        Self
    }

    pub(in crate::sim) fn campaign_unit_class(kind: UnitKind) -> UnitClass {
        kind.unit_class()
    }

    /// A lower bound for any allowed step, including moves that use only the
    /// remaining fragments this turn. Zero-cost terrain or roads disable it.
    pub(in crate::sim) fn campaign_steps_cost_at_least_one() -> bool {
        static POSITIVE: OnceLock<bool> = OnceLock::new();
        *POSITIVE.get_or_init(|| {
            let rules = Self::campaign();
            Terrain::ALL
                .into_iter()
                .all(|terrain| rules.terrain_movement_cost(terrain) > 0)
                && [RoadType::Road, RoadType::Railroad]
                    .into_iter()
                    .all(|road| rules.road_move_cost(road) != 0)
        })
    }

    pub(in crate::sim) fn terrain_movement_cost(&self, terrain: Terrain) -> i32 {
        // Conquests movement cost, defined for every terrain including
        // Volcano (`rules::civ3_terrain`).
        terrain.movement_cost()
    }

    /// Movement-point fragments per whole movement point; road `move_cost`
    /// values are already expressed in these fragments.
    pub(in crate::sim) const fn move_fragments(&self) -> i32 {
        MOVE_FRAGMENTS
    }

    /// Cost applied to unit types that ignore terrain movement costs.
    pub(in crate::sim) const fn igter_cost(&self) -> i32 {
        ROAD_STEP
    }

    #[cfg(test)]
    fn movement_tile_native_to_class(
        &self,
        terrain: Terrain,
        road: bool,
        railroad: bool,
        _river: bool,
        _base: Option<Base>,
        class: UnitClass,
    ) -> bool {
        if class == UnitClass::Air {
            return true;
        }
        if terrain.is_water() {
            return matches!(class, UnitClass::Sea | UnitClass::Trireme);
        }
        if matches!(class, UnitClass::Sea | UnitClass::Trireme) {
            return false;
        }
        if class == UnitClass::BigLand
            && matches!(
                terrain,
                Terrain::Volcano | Terrain::Jungle | Terrain::Mountains | Terrain::Marsh
            )
        {
            return road || railroad;
        }
        true
    }

    /// Pure PF-style step cost over observed/source tile data. Road costs are
    /// already in `move_fragments`; terrain costs are whole movement points.
    /// Legality, city access, and transport scopes stay with the caller.
    #[cfg(test)]
    pub(in crate::sim) fn step_cost(
        &self,
        source: MovementTile,
        destination: MovementTile,
        class: UnitClass,
        restricted_infra: bool,
        ignores_terrain: bool,
    ) -> i32 {
        let move_fragments = self.move_fragments();
        let igter_cost = self.igter_cost();
        if !class.is_ground() && class != UnitClass::Missile {
            return move_fragments;
        }
        if !self.movement_tile_native_to_class(
            source.terrain,
            source.road,
            source.railroad,
            source.river,
            source.base,
            class,
        ) || !self.movement_tile_native_to_class(
            destination.terrain,
            destination.road,
            destination.railroad,
            destination.river,
            destination.base,
            class,
        ) {
            return if ignores_terrain {
                igter_cost
            } else {
                move_fragments
            };
        }

        let mut cost = self.terrain_movement_cost(destination.terrain) * move_fragments;
        if !restricted_infra {
            for (road, connected) in [
                (RoadType::Railroad, source.railroad && destination.railroad),
                (RoadType::Road, source.road && destination.road),
            ] {
                if connected {
                    cost = cost.min(self.road_move_cost(road));
                }
            }
        }
        if ignores_terrain {
            cost.min(igter_cost)
        } else {
            cost
        }
    }

    /// Estimate unseen ground as one ordinary step, as in the route
    /// preview. Never inspect hidden terrain or assume roads.
    pub(in crate::sim) fn unknown_tile_move_cost(&self) -> i32 {
        self.move_fragments()
    }

    pub(in crate::sim) fn road_move_cost(&self, road: RoadType) -> i32 {
        match road {
            RoadType::Railroad => 0,
            RoadType::Road => ROAD_STEP,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::sim) struct MovementTile {
    pub(in crate::sim) terrain: Terrain,
    pub(in crate::sim) road: bool,
    pub(in crate::sim) railroad: bool,
    pub(in crate::sim) river: bool,
    pub(in crate::sim) base: Option<Base>,
}

impl From<&crate::sim::Tile> for MovementTile {
    fn from(tile: &crate::sim::Tile) -> Self {
        Self::new(
            tile.terrain,
            tile.road,
            tile.railroad,
            tile.river,
            tile.base,
        )
    }
}

impl MovementTile {
    pub(in crate::sim) const fn new(
        terrain: Terrain,
        road: bool,
        railroad: bool,
        river: bool,
        base: Option<Base>,
    ) -> Self {
        Self {
            terrain,
            road,
            railroad,
            river,
            base,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum RoadType {
    Road,
    Railroad,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::UnitId;

    #[test]
    fn ordinary_surface_units_pay_terrain_costs() {
        for kind in UnitKind::all() {
            let ground = kind.conquests_rule().unit_type == 0 && !kind.is_missile();
            assert_eq!(kind.unit_class().is_ground(), ground, "{kind:?}");
        }
    }

    #[test]
    fn unseen_ground_costs_one_unimproved_step() {
        assert_eq!(
            MovementRules::campaign().unknown_tile_move_cost(),
            campaign_move_fragments()
        );
    }

    #[test]
    fn unit_classes_come_directly_from_native_prto() {
        for kind in UnitKind::all() {
            assert_eq!(kind.unit_class(), kind.conquests_rule().unit_class());
        }
    }

    #[test]
    fn wheeled_volcano_access_requires_a_road() {
        let adapter = MovementRules::campaign();
        assert!(adapter.movement_tile_native_to_class(
            Terrain::Volcano,
            false,
            false,
            false,
            None,
            UnitClass::SmallLand
        ));
        assert!(!adapter.movement_tile_native_to_class(
            Terrain::Volcano,
            false,
            false,
            false,
            None,
            UnitClass::BigLand
        ));
        assert!(adapter.movement_tile_native_to_class(
            Terrain::Volcano,
            true,
            false,
            false,
            None,
            UnitClass::BigLand
        ));
    }

    #[test]
    fn volcano_uses_its_conquests_record_without_a_terrain_identity_mapping() {
        let adapter = MovementRules::campaign();
        assert_eq!(adapter.terrain_movement_cost(Terrain::Volcano), 3);
        assert_eq!(Terrain::Volcano.defense_bonus(), 80);
    }

    #[test]
    fn road_steps_and_all_terrain_moves_use_thirds() {
        let adapter = MovementRules::campaign();
        assert_eq!(adapter.move_fragments(), 6);
        assert_eq!(adapter.igter_cost(), 2);
    }

    #[test]
    fn configured_movement_scale_reaches_starting_units_path_cost_and_tired_attack() {
        use crate::sim::{HUMAN, Simulation, Unit};

        let rules = MovementRules::campaign();
        let scale = rules.move_fragments();
        let game = Simulation::new(crate::test_support::seeded_map());
        assert!(!game.units().is_empty());
        assert!(
            game.units()
                .iter()
                .all(|unit| { unit.moves_left == unit.kind.stats().moves * scale })
        );

        let kind = UnitKind::Warrior;
        let class = kind.unit_class();
        let tile = MovementTile::new(Terrain::Hills, false, false, false, None);
        assert_eq!(
            rules.step_cost(tile, tile, class, false, false),
            scale * rules.terrain_movement_cost(Terrain::Hills)
        );
        let mut unit = Unit::new(UnitId::new(1), HUMAN, kind, 0, 0);
        unit.moves_left = scale;
        let full_power = Simulation::attack_power(&unit);
        unit.moves_left = scale - 1;
        assert_eq!(Simulation::attack_power(&unit), full_power);
    }

    #[test]
    fn road_costs_distinguish_roads_and_rails() {
        let adapter = MovementRules::campaign();
        for (road, expected) in [(RoadType::Road, 2), (RoadType::Railroad, 0)] {
            assert_eq!(adapter.road_move_cost(road), expected, "{road:?}");
        }
    }

    #[test]
    fn pure_step_cost_combines_native_tiles_terrain_cost_and_infrastructure() {
        let rules = MovementRules::campaign();
        let ground = MovementTile::new(Terrain::Grassland, false, false, false, None);
        let hills = MovementTile::new(Terrain::Hills, false, false, false, None);
        let base_cost = rules.terrain_movement_cost(Terrain::Hills) * rules.move_fragments();
        assert_eq!(
            rules.step_cost(ground, hills, UnitClass::SmallLand, false, false),
            base_cost
        );

        let river = MovementTile::new(Terrain::Grassland, false, false, true, None);
        let grassland_cost =
            rules.terrain_movement_cost(Terrain::Grassland) * rules.move_fragments();
        assert_eq!(
            rules.step_cost(river, river, UnitClass::SmallLand, false, false),
            grassland_cost
        );
        let rail = MovementTile::new(Terrain::Grassland, true, true, false, None);
        assert_eq!(
            rules.step_cost(rail, rail, UnitClass::SmallLand, false, false),
            0
        );
        assert_eq!(
            rules.step_cost(river, river, UnitClass::SmallLand, true, false),
            rules.terrain_movement_cost(Terrain::Grassland) * rules.move_fragments()
        );
        assert_eq!(
            rules.step_cost(ground, hills, UnitClass::SmallLand, false, true),
            rules.igter_cost()
        );
    }
}
