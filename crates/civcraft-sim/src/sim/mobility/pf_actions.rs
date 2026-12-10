//! Shared default PF action policy from common/aicore/pf_tools.c. Planning
//! capabilities deliberately differ from legal action execution.
mod cache;
pub(in crate::sim) use cache::MovementCache;

use super::movement_rules::{MovementRules, MovementTile, campaign_move_fragments};
use super::{Base, Simulation, Tile, Unit, UnitKind};

impl UnitKind {
    // IgZOC and absence of UCF_ZOC are separate native exemptions.
    #[cfg(test)]
    pub(in crate::sim) fn ignores_zoc(self) -> bool {
        super::native_unit_rules::get(self).ignores_zoc
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sim) enum PfAction {
    None,
    Attack,
    Impossible,
}

impl Simulation {
    pub(in crate::sim) fn cached_movement_native_to_class(
        &self,
        tile: MovementTile,
        class: super::unit_catalog::UnitClass,
    ) -> bool {
        self.caches.movement().native_to_class(tile, class)
    }

    fn pf_class_can_occupy_city(kind: UnitKind) -> bool {
        MovementRules::campaign_unit_movement_data(kind)
            .1
            .can_occupy_city
    }

    // tile_move_cost_ptrs: cost only; scopes/action callbacks decide legality.
    pub(in crate::sim) fn raw_move_cost_for(&self, unit: &Unit, x: i32, y: i32) -> i32 {
        let kind = unit.kind;
        let class = MovementRules::campaign_unit_class(kind);
        let ignores = super::native_unit_rules::get(kind).ignores_terrain;
        self.raw_move_cost_for_class(unit, x, y, class, ignores)
    }

    pub(in crate::sim) fn raw_move_cost_for_class(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
        class: super::unit_catalog::UnitClass,
        ignores: bool,
    ) -> i32 {
        let source = self.tile(unit.x, unit.y);
        let dest = self.tile(x, y);
        let restricted = [source.owner, dest.owner]
            .into_iter()
            .flatten()
            .any(|owner| self.at_war(unit.owner, owner));
        let mut cost =
            self.raw_move_cost_for_tiles((unit.x, unit.y), (x, y), restricted, class, ignores);
        if self.river_crossing_penalty_applies(unit, (unit.x, unit.y), (x, y), restricted, ignores)
        {
            cost = cost.max(unit.moves_left);
        }
        cost
    }

    /// The cost of a step whose tile indices and direction the caller already
    /// has, as a path search does.
    pub(in crate::sim) fn raw_move_cost_for_step_with_war_mask(
        &self,
        from: usize,
        to: usize,
        direction: usize,
        war_mask: u64,
        class: super::unit_catalog::UnitClass,
        ignores: bool,
    ) -> i32 {
        let source = &self.tiles[from];
        let dest = &self.tiles[to];
        let hostile = |owner: Option<usize>| {
            owner.is_some_and(|owner| owner < 64 && (war_mask >> owner) & 1 != 0)
        };
        self.caches.movement().step_cost(
            MovementTile::from(source),
            MovementTile::from(dest),
            class,
            Self::movement_direction_is_cardinal(direction),
            hostile(source.owner) || hostile(dest.owner),
            ignores,
        )
    }

    fn raw_move_cost_for_tiles(
        &self,
        from: (i32, i32),
        to: (i32, i32),
        restricted: bool,
        class: super::unit_catalog::UnitClass,
        ignores: bool,
    ) -> i32 {
        let source = self.tile(from.0, from.1);
        let dest = self.tile(to.0, to.1);
        let source_movement = MovementTile::from(source);
        let destination_movement = MovementTile::from(dest);
        let cardinal = self.pf_move_is_cardinal(from, to);
        self.caches.movement().step_cost(
            source_movement,
            destination_movement,
            class,
            cardinal,
            restricted,
            ignores,
        )
    }

    pub(in crate::sim) fn pf_native_tile(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        self.pf_native_tile_data(kind, self.tile(x, y))
    }

    pub(in crate::sim) fn pf_native_tile_data(&self, kind: UnitKind, tile: &Tile) -> bool {
        let rules = MovementRules::campaign();
        let class = MovementRules::campaign_unit_class(kind);
        match rules.tile_native_to_class(
            tile.terrain,
            tile.road,
            tile.railroad,
            tile.river,
            tile.base,
            class,
        ) {
            Ok(native) => native,
            // Volcano has no C2C3 terrain identity. Its Mountains adaptation
            // applies only to movement cost, not native/action requirements.
            Err(super::movement_rules::MovementRulesError::UnsupportedTerrain(_)) => false,
            Err(error) => panic!("campaign C2C3 native-tile data is invalid: {error:?}"),
        }
    }

    /// Movement scope uses its explicit Volcano→Mountains adapter; generic PF
    /// action/native requirements continue to use `pf_native_tile` above.
    #[cfg(test)]
    pub(in crate::sim) fn pf_movement_native_tile(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        self.pf_movement_native_to_class(MovementRules::campaign_unit_class(kind), x, y)
    }

    pub(in crate::sim) fn pf_movement_native_to_class(
        &self,
        class: super::unit_catalog::UnitClass,
        x: i32,
        y: i32,
    ) -> bool {
        let tile = self.tile(x, y);
        self.cached_movement_native_to_class(
            MovementTile::new(
                tile.terrain,
                tile.road,
                tile.railroad,
                tile.river,
                tile.base,
            ),
            class,
        )
    }

    /// Freeciv `is_move_cardinal`: the step crosses a shared tile edge (four of
    /// CivCraft's eight steps; see `movement_direction_is_cardinal`). Delegate
    /// to movement's shared topology adapter so direct, observed, and PF path
    /// costs classify X-wrap and bounded-Y steps alike.
    fn pf_move_is_cardinal(&self, from: (i32, i32), to: (i32, i32)) -> bool {
        self.movement_is_cardinal(from, to)
    }

    pub(in crate::sim) fn pf_main_sight(&self, observer: usize, x: i32, y: i32) -> bool {
        self.has_main_sight_at(observer, x, y)
    }

    fn pf_attack_possible(&self, kind: UnitKind, owner: usize, x: i32, y: i32, seen: bool) -> bool {
        // can_attack_non_native checks actual action capabilities as well
        // as Sea's flag. Carrier attack0 does NOT permit shore attacks,
        // even though the PF default flags can attack native sea targets.
        let shore = kind.is_naval()
            && !matches!(kind, UnitKind::Galley | UnitKind::Submarine)
            && kind.attack_strength() > 0;
        if !shore && !self.pf_native_tile(kind, x, y) {
            return false;
        }
        if !seen {
            return true;
        }
        let city = self
            .city_at_cached(x, y)
            .is_some_and(|city| owner != city.owner);
        if self.any_unit_at(x, y, |unit| !self.at_war(owner, unit.owner)) {
            return false;
        }
        self.any_unit_at(x, y, |unit| {
            let native_base = unit.kind.is_aircraft()
                && matches!(self.tile(x, y).base, Some(Base::Airstrip | Base::Airbase));
            !unit.kind.unit_class().is_unreachable()
                || kind.can_attack_aircraft()
                || native_base
                || city
        })
    }

    pub(in crate::sim) fn pf_default_action(
        &self,
        kind: UnitKind,
        owner: usize,
        position: (i32, i32),
        known: bool,
        seen: bool,
        city_attack: bool,
    ) -> PfAction {
        self.trace.count_operation("pf_actions.calls", 1);
        let (x, y) = position;
        if !known {
            return PfAction::None;
        }
        let key = (
            kind.index(),
            owner,
            self.map_wrap.index(x, y),
            known,
            seen,
            city_attack,
        );
        if self.ai.advisor_cache.active()
            && let Some(action) = self.ai.advisor_cache.memos().pf_action(key)
        {
            self.trace.count_operation("pf_actions.cache_hits", 1);
            return action;
        }
        let city = self
            .city_at_cached(x, y)
            .is_some_and(|city| owner != city.owner);
        let action = if city && kind == UnitKind::Explorer {
            PfAction::None
        } else {
            let units = self.any_unit_at(x, y, |unit| owner != unit.owner);
            if units && !kind.is_civilian() {
                if self.pf_attack_possible(kind, owner, x, y, seen) {
                    PfAction::Attack
                } else {
                    PfAction::Impossible
                }
            } else if city && city_attack && !kind.is_civilian() {
                if Self::pf_class_can_occupy_city(kind)
                    || self.pf_attack_possible(kind, owner, x, y, false)
                {
                    PfAction::Attack
                } else {
                    PfAction::Impossible
                }
            } else {
                PfAction::None
            }
        };
        if self.ai.advisor_cache.active() {
            self.ai
                .advisor_cache
                .memos()
                .remember_pf_action(key, action);
        }
        action
    }

    pub(in crate::sim) fn pf_action_step_possible(&self, actor: &Unit, action: PfAction) -> bool {
        if action == PfAction::Attack {
            self.pf_native_tile(actor.kind, actor.x, actor.y)
                || actor.kind.has_marine_attack()
                || (actor.kind.is_naval() && actor.kind.attack_strength() > 0)
        } else {
            // Units can act from transport scope; native/city scope also permits actions.
            self.pf_native_tile(actor.kind, actor.x, actor.y)
                || self.any_city_at(actor.x, actor.y, |city| {
                    actor.owner == city.owner || Self::pf_class_can_occupy_city(actor.kind)
                })
                || actor.transport.is_some()
                || self.boarding_target(actor, actor.x, actor.y).is_some()
        }
    }

    pub(in crate::sim) fn pf_extra_class_defense(&self, kind: UnitKind, x: i32, y: i32) -> i32 {
        // Forts/bases use Defend_Bonus effects, NOT extra.defense_bonus.
        // River is the only provided extra with that attribute. Read it, and
        // its native classes, from the ruleset extra exactly as combat's
        // defense_power_with_attacker does (Conquests BIQ RULE
        // riverDefensiveBonus 25).
        if self.tile(x, y).river {
            MovementRules::campaign()
                .extra_class_defense_bonus("River", MovementRules::campaign_unit_class(kind))
                .expect("campaign C2C3 river defense data is valid")
        } else {
            0
        }
    }

    pub(in crate::sim) fn pf_physical_attack(
        &self,
        enemy: &Unit,
        target: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        if enemy.kind.attack_strength() <= 0
            || !self.pf_action_step_possible(enemy, PfAction::Attack)
        {
            return false;
        }
        let shore =
            enemy.kind.is_naval() && !matches!(enemy.kind, UnitKind::Submarine | UnitKind::Galley);
        if !shore && !self.pf_native_tile(enemy.kind, x, y) {
            return false;
        }
        !target.is_aircraft()
            || enemy.kind.can_attack_aircraft()
            || self.any_city_at_cached(x, y)
            || matches!(self.tile(x, y).base, Some(Base::Airstrip | Base::Airbase))
    }

    pub(in crate::sim) fn pf_action_move_cost(kind: UnitKind, action: PfAction, rate: i32) -> i32 {
        let fragments = campaign_move_fragments();
        let (_, class) = MovementRules::campaign_unit_movement_data(kind);
        let one_attack = super::native_unit_rules::get(kind).one_attack;
        // C2C3's Attack consumes the full move rate for OneAttack units and
        // Missile-class units (the latter can use Suicide Attack). Bombard is
        // a separate C2C3 action with its own move-cost effect; CivCraft PF
        // does not model that action yet.
        if action == PfAction::Attack && (one_attack || class.missile) {
            rate
        } else {
            fragments
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::movement_rules::{RoadMoveMode, RoadType};
    use super::super::{HUMAN, Terrain};
    use super::*;

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn unit_zoc_exemptions_use_ruleset_flags_and_native_extras() {
        for kind in [
            UnitKind::Chariot,
            UnitKind::Catapult,
            UnitKind::Cannon,
            UnitKind::Galley,
        ] {
            assert!(!kind.ignores_zoc(), "{kind:?}");
        }
        assert!(!UnitKind::Explorer.ignores_zoc());
        // The native Guerilla profile deliberately inherits the selected
        // Partisan archetype's IgZOC capability.
        assert!(!UnitKind::Guerilla.ignores_zoc());
        assert!(!UnitKind::Leader.ignores_zoc());
        assert!(!UnitKind::Carrier.ignores_zoc());
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        for terrain in [Terrain::Jungle, Terrain::Mountains, Terrain::Marsh] {
            let tile = sim.tile_mut(10, 20);
            tile.terrain = terrain;
            tile.road = false;
            tile.railroad = false;
            tile.base = None;
            tile.river = true;
            assert!(!sim.pf_native_tile(UnitKind::Chariot, 10, 20));
            assert!(sim.pf_native_tile(UnitKind::Warrior, 10, 20));
            sim.tile_mut(10, 20).base = Some(Base::Fort);
            assert!(sim.pf_native_tile(UnitKind::Chariot, 10, 20));
            sim.tile_mut(10, 20).base = None;
            sim.tile_mut(10, 20).road = true;
            assert!(sim.pf_native_tile(UnitKind::Chariot, 10, 20));
        }
    }

    #[test]
    fn pf_flags_use_civilian_and_military_campaign_actions() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        sim.tile_mut(10, 20).terrain = Terrain::Grassland;
        sim.spawn_unit(1, UnitKind::Warrior, 10, 20);
        {
            let kind = UnitKind::Settler;
            assert_eq!(
                sim.pf_default_action(kind, HUMAN, (10, 20), true, true, true),
                PfAction::None
            );
        }
        assert_eq!(
            sim.pf_default_action(UnitKind::Explorer, HUMAN, (10, 20), true, true, true),
            PfAction::None
        );
        assert_eq!(
            sim.pf_default_action(UnitKind::Carrier, HUMAN, (10, 20), true, true, true),
            PfAction::Attack
        );
        sim.tile_mut(10, 20).terrain = Terrain::Sea;
        sim.units.clear();
        sim.spawn_unit(1, UnitKind::Caravel, 10, 20);
        assert_eq!(
            sim.pf_default_action(UnitKind::Carrier, HUMAN, (10, 20), true, true, true),
            PfAction::Attack
        );
        sim.tile_mut(10, 20).terrain = Terrain::Grassland;
        sim.create_city(1, 10, 20);
    }

    fn clear_movement_tile(sim: &mut Simulation, position: (i32, i32), terrain: Terrain) {
        let tile = sim.tile_mut(position.0, position.1);
        tile.terrain = terrain;
        tile.owner = None;
        tile.road = false;
        tile.railroad = false;
        tile.river = false;
        tile.base = None;
    }

    #[test]
    fn pf_terrain_costs_use_campaign_terrain_records_and_move_fragments() {
        let rules = MovementRules::campaign();
        let fragments = rules.move_fragments();
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        let from = (10, 20);
        let to = sim.map_wrap.eight_way_neighbor(from.0, from.1, 1).unwrap();
        sim.spawn_unit(HUMAN, UnitKind::Warrior, from.0, from.1);
        let actor = sim.units[0].clone();

        for terrain in [
            Terrain::Grassland,
            Terrain::Hills,
            Terrain::Mountains,
            Terrain::Forest,
        ] {
            clear_movement_tile(&mut sim, from, Terrain::Grassland);
            clear_movement_tile(&mut sim, to, terrain);
            let expected = rules.terrain_movement_cost(terrain).unwrap() * fragments;
            assert_eq!(
                sim.raw_move_cost_for(&actor, to.0, to.1),
                expected,
                "{terrain:?}"
            );
        }
        assert_eq!(fragments, 6);
        // The explicit Volcano movement adapter borrows Mountain movement
        // cost/nativity, while generic native/action requirements stay unsupported.
        assert_eq!(rules.terrain_movement_cost(Terrain::Volcano).unwrap(), 3);
        clear_movement_tile(&mut sim, to, Terrain::Volcano);
        assert!(!sim.pf_native_tile(UnitKind::Warrior, to.0, to.1));
        assert!(sim.pf_movement_native_tile(UnitKind::Warrior, to.0, to.1));
        assert_eq!(
            sim.raw_move_cost_for(&actor, to.0, to.1),
            rules.terrain_movement_cost(Terrain::Volcano).unwrap() * fragments
        );
    }

    #[test]
    fn river_road_mode_is_cardinal_while_regular_roads_are_fast_always() {
        let rules = MovementRules::campaign();
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        let from = (10, 20);
        let cardinal = sim.map_wrap.eight_way_neighbor(from.0, from.1, 1).unwrap();
        let diagonal = sim.map_wrap.eight_way_neighbor(from.0, from.1, 2).unwrap();
        sim.spawn_unit(HUMAN, UnitKind::Warrior, from.0, from.1);
        let actor = sim.units[0].clone();
        let base_cost =
            rules.terrain_movement_cost(Terrain::Grassland).unwrap() * rules.move_fragments();
        let river_cost = rules.road_move_cost(RoadType::River).unwrap();
        let road_cost = rules.road_move_cost(RoadType::Road).unwrap();
        assert_eq!(
            rules.road_move_mode(RoadType::River).unwrap(),
            RoadMoveMode::FastAlways
        );
        assert_eq!(
            rules.road_move_mode(RoadType::Road).unwrap(),
            RoadMoveMode::FastAlways
        );

        clear_movement_tile(&mut sim, from, Terrain::Grassland);
        clear_movement_tile(&mut sim, cardinal, Terrain::Grassland);
        sim.tile_mut(from.0, from.1).river = true;
        sim.tile_mut(cardinal.0, cardinal.1).river = true;
        assert!(sim.pf_move_is_cardinal(from, cardinal));
        assert_eq!(river_cost, -1);
        assert_eq!(
            sim.raw_move_cost_for(&actor, cardinal.0, cardinal.1),
            base_cost
        );
        sim.spawn_unit(HUMAN, UnitKind::Chariot, from.0, from.1);
        let big_land_actor = sim.units[1].clone();
        assert_eq!(
            sim.raw_move_cost_for(&big_land_actor, cardinal.0, cardinal.1),
            base_cost,
            "C2C3 River native_to excludes Big Land units"
        );

        clear_movement_tile(&mut sim, diagonal, Terrain::Grassland);
        sim.tile_mut(diagonal.0, diagonal.1).river = true;
        assert!(!sim.pf_move_is_cardinal(from, diagonal));
        assert_eq!(
            sim.raw_move_cost_for(&actor, diagonal.0, diagonal.1),
            base_cost
        );

        sim.tile_mut(from.0, from.1).river = false;
        sim.tile_mut(diagonal.0, diagonal.1).river = false;
        sim.tile_mut(from.0, from.1).road = true;
        sim.tile_mut(diagonal.0, diagonal.1).road = true;
        assert_eq!(
            sim.raw_move_cost_for(&actor, diagonal.0, diagonal.1),
            base_cost.min(road_cost)
        );

        // X-wrap seam adjacency keeps the four-edge cardinal classification;
        // the north/south edges remain bounded.
        let seam_from = (0, 20);
        let seam_cardinal = sim
            .map_wrap
            .eight_way_neighbor(seam_from.0, seam_from.1, 7)
            .unwrap();
        let seam_diagonal = sim
            .map_wrap
            .eight_way_neighbor(seam_from.0, seam_from.1, 6)
            .unwrap();
        assert_eq!(seam_cardinal.0, sim.map_wrap.width() - 1);
        assert_eq!(seam_diagonal.0, sim.map_wrap.width() - 1);
        assert!(sim.pf_move_is_cardinal(seam_from, seam_cardinal));
        assert!(!sim.pf_move_is_cardinal(seam_from, seam_diagonal));
        assert!(sim.map_wrap.eight_way_neighbor(10, 0, 0).is_none());
    }

    /// The PF danger estimate's river bonus is the one combat applies: the
    /// ruleset River extra's defense_bonus (conquests.biq RULE
    /// riverDefensiveBonus 25) for its native classes only. Compared against
    /// real combat defense on a river tile, so a second hand-written class
    /// list cannot creep back in.
    #[test]
    fn pf_river_defense_matches_combat_for_every_unit() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        let at = (10, 20);
        clear_movement_tile(&mut sim, at, Terrain::Grassland);
        let mut bonused = 0;
        for kind in UnitKind::all() {
            sim.tile_mut(at.0, at.1).river = false;
            let class = MovementRules::campaign_unit_class(kind);
            let dry_native = sim.pf_movement_native_to_class(class, at.0, at.1);
            let dry = sim.virtual_defense_power(HUMAN, kind, at.0, at.1);
            assert_eq!(sim.pf_extra_class_defense(kind, at.0, at.1), 0);
            sim.tile_mut(at.0, at.1).river = true;
            let bonus = sim.pf_extra_class_defense(kind, at.0, at.1);
            assert!(bonus == 0 || bonus == 25, "{kind:?}");
            bonused += usize::from(bonus > 0);
            // River nativity can also lift a non-native defense penalty;
            // only compare where the river leaves nativity unchanged.
            if sim.pf_movement_native_to_class(class, at.0, at.1) != dry_native {
                continue;
            }
            assert_eq!(
                sim.virtual_defense_power(HUMAN, kind, at.0, at.1),
                dry + dry * bonus / 100,
                "{kind:?}"
            );
        }
        assert!(bonused > 0);
        assert_eq!(
            sim.pf_extra_class_defense(UnitKind::Spearman, at.0, at.1),
            25
        );
        assert_eq!(sim.pf_extra_class_defense(UnitKind::Chariot, at.0, at.1), 0);
        // The old hand-written list covered only the Galley among Trireme
        // class ships; combat gives every Trireme-class ship the bonus.
        assert_eq!(
            MovementRules::campaign_unit_class(UnitKind::Caravel),
            super::super::unit_catalog::UnitClass::Trireme
        );
        assert_eq!(
            sim.pf_extra_class_defense(UnitKind::Caravel, at.0, at.1),
            25
        );
    }

    /// Freeciv `common/map.c::is_cardinal_dir`: a cardinal step crosses a
    /// shared edge. On the staggered Civ III grid that is a neighbour one
    /// column and one row away; the (0, ±2) and (±2, 0) neighbours touch only
    /// a corner. The earlier six-way rule was civ2civ3's ISO|HEX default.
    #[test]
    fn cardinal_steps_are_the_four_edge_sharing_neighbors() {
        let sim = Simulation::new(crate::test_support::seeded_map());
        let from = (10, 20);
        let mut cardinal = Vec::new();
        for (direction, &(dx, dy)) in super::super::topology::EIGHT_WAY_DIRS.iter().enumerate() {
            let shares_edge = dx.abs() == 1 && dy.abs() == 1;
            assert_eq!(
                Simulation::movement_direction_is_cardinal(direction),
                shares_edge,
                "direction {direction}"
            );
            let to = sim
                .map_wrap
                .eight_way_neighbor(from.0, from.1, direction)
                .unwrap();
            assert_eq!(sim.pf_move_is_cardinal(from, to), shares_edge);
            if shares_edge {
                cardinal.push(direction);
            }
        }
        assert_eq!(cardinal, [1, 3, 5, 7]);
    }

    /// Mirrors the civ2civ3 ruleset behavior.
    #[test]
    fn attack_move_cost_uses_ruleset_one_attack_and_missile_rules() {
        let fragments = MovementRules::campaign().move_fragments();
        let rate = 3 * fragments;
        assert_eq!(
            Simulation::pf_action_move_cost(UnitKind::Warrior, PfAction::Attack, rate),
            fragments
        );
        assert_eq!(
            Simulation::pf_action_move_cost(UnitKind::Catapult, PfAction::Attack, rate),
            fragments,
            "Bombarder is a separate action and does not change PF Attack cost"
        );
        assert_eq!(
            Simulation::pf_action_move_cost(UnitKind::CruiseMissile, PfAction::Attack, rate),
            rate,
            "the selected Missile class can perform Suicide Attack"
        );
        assert_eq!(
            Simulation::pf_action_move_cost(UnitKind::Warrior, PfAction::None, rate),
            fragments
        );
    }
}
