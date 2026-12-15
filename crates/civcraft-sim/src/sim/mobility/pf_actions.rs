//! Shared default PF action policy from common/aicore/pf_tools.c. Planning
//! capabilities deliberately differ from legal action execution.
mod cache;
pub(in crate::sim) use cache::MovementCache;

use crate::sim::movement_rules::{MovementRules, MovementTile, campaign_move_fragments};
use crate::sim::{Simulation, Tile, Unit, UnitKind};

impl UnitKind {
    // IgZOC and absence of UCF_ZOC are separate native exemptions.
    #[cfg(test)]
    pub(in crate::sim) fn ignores_zoc(self) -> bool {
        crate::sim::native_unit_rules::get(self).ignores_zoc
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
        class: crate::sim::unit_catalog::UnitClass,
    ) -> bool {
        MovementCache.native_to_class(tile, class)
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
        let ignores = crate::sim::native_unit_rules::get(kind).ignores_terrain;
        self.raw_move_cost_for_class(unit, x, y, class, ignores)
    }

    pub(in crate::sim) fn raw_move_cost_for_class(
        &self,
        unit: &Unit,
        x: i32,
        y: i32,
        class: crate::sim::unit_catalog::UnitClass,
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
        class: crate::sim::unit_catalog::UnitClass,
        ignores: bool,
    ) -> i32 {
        let source = &self.tiles[from];
        let dest = &self.tiles[to];
        let hostile = |owner: Option<usize>| {
            owner.is_some_and(|owner| owner < 64 && (war_mask >> owner) & 1 != 0)
        };
        MovementCache.step_cost(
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
        class: crate::sim::unit_catalog::UnitClass,
        ignores: bool,
    ) -> i32 {
        let source = self.tile(from.0, from.1);
        let dest = self.tile(to.0, to.1);
        let source_movement = MovementTile::from(source);
        let destination_movement = MovementTile::from(dest);
        let cardinal = self.pf_move_is_cardinal(from, to);
        MovementCache.step_cost(
            source_movement,
            destination_movement,
            class,
            cardinal,
            restricted,
            ignores,
        )
    }

    // Unit-on-tile nativity has exactly two entry points, both answered from
    // the precomputed `MovementCache` table (campaign C2C3 data; invalid data
    // panics once, when the table is built):
    //
    // - movement semantics, `pf_movement_native_to_class` /
    //   `pf_movement_native_tile`: Civ III Volcano borrows Mountains
    //   nativity (`MovementRules::movement_tile_native_to_class`). Movement,
    //   PF scope, existence, combat defense and attack destinations use it.
    // - action semantics, `pf_native_tile` / `pf_native_tile_data`: Volcano
    //   has no C2C3 terrain identity, so action and requirement nativity
    //   (`MovementRules::tile_native_to_class`) keep rejecting it, whatever
    //   extras the tile carries. Every other terrain answers exactly as the
    //   movement table does.

    /// Action-semantics nativity of `kind` at `(x, y)`; see the note above.
    pub(in crate::sim) fn pf_native_tile(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        self.pf_native_tile_data(kind, self.tile(x, y))
    }

    /// Action-semantics nativity of `kind` on `tile`: the movement table with
    /// Volcano excluded (the Mountains adaptation is movement-only).
    pub(in crate::sim) fn pf_native_tile_data(&self, kind: UnitKind, tile: &Tile) -> bool {
        tile.terrain != crate::sim::Terrain::Volcano
            && self.cached_movement_native_to_class(
                MovementTile::from(tile),
                MovementRules::campaign_unit_class(kind),
            )
    }

    /// Movement-semantics nativity of `kind` at `(x, y)`; see the note above.
    pub(in crate::sim) fn pf_movement_native_tile(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        self.pf_movement_native_to_class(MovementRules::campaign_unit_class(kind), x, y)
    }

    /// Movement-semantics nativity of `class` at `(x, y)`; see the note above.
    pub(in crate::sim) fn pf_movement_native_to_class(
        &self,
        class: crate::sim::unit_catalog::UnitClass,
        x: i32,
        y: i32,
    ) -> bool {
        self.cached_movement_native_to_class(MovementTile::from(self.tile(x, y)), class)
    }

    /// Whether the base on `(x, y)`, if any, is native to `kind`'s class
    /// (the base extra's `native_to`). A native base is a port for the
    /// transport and a reachable target for attackers that cannot otherwise
    /// target the class.
    pub(in crate::sim) fn base_native_to(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        self.tile(x, y).base.is_some_and(|base| {
            MovementRules::campaign()
                .extra_is_native_to_class(
                    base.extra_rule_name(),
                    MovementRules::campaign_unit_class(kind),
                )
                .expect("campaign C2C3 base extra nativity")
        })
    }

    /// The city clause of Freeciv `common/movement.c::can_exist_at_tile`
    /// (and the PF city scope built on it): a city on `(x, y)` admits a class
    /// that is BuildAnywhere or native on one of the eight adjacent tiles.
    /// `native_near` is the caller's nativity test for those neighbors.
    /// Callers check the city tile itself: existence ORs in its own
    /// nativity, while PF scope records it separately as NATIVE.
    pub(in crate::sim) fn city_admits_class(
        &self,
        build_anywhere: bool,
        x: i32,
        y: i32,
        mut native_near: impl FnMut(i32, i32) -> bool,
    ) -> bool {
        build_anywhere
            || self
                .map_wrap
                .eight_way_neighbors(x, y)
                .any(|(nx, ny)| native_near(nx, ny))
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

    /// `common/aicore/pf_tools.c::pf_attack_possible`, decided by the combat
    /// executor's own rules: the destination test (`attack_destination_allowed`
    /// plus an attack action, i.e. `can_attack_non_native`) and, for a seen
    /// stack, the executor's whole-stack reachability policy
    /// (`physical_attack_stack_allowed_for_kind`: target classes, native
    /// bases, cities, `unreachable_protects` and NeverProtects).
    fn pf_attack_possible(&self, kind: UnitKind, owner: usize, x: i32, y: i32, seen: bool) -> bool {
        if !self.pf_attack_destination_possible(kind, x, y) {
            return false;
        }
        if !seen {
            return true;
        }
        if self.any_unit_at(x, y, |unit| !self.at_war(owner, unit.owner)) {
            return false;
        }
        self.physical_attack_stack_allowed_for_kind(kind, x, y)
    }

    /// Freeciv `can_attack_non_native(utype) || is_native_tile(utype, ptile)`
    /// with the executor's nativity and class flags. A zero-attack unit
    /// (Carrier) has no attack action, so it cannot shore-attack.
    pub(in crate::sim) fn pf_attack_destination_possible(
        &self,
        kind: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        self.pf_movement_native_tile(kind, x, y)
            || crate::sim::native_unit_rules::can_attack_non_native(kind)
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

    /// Whether `enemy` can physically attack a `target` unit at `(x, y)`, as
    /// AI danger and hunting predict it: the enemy can launch an attack from
    /// where it stands, and the executor's per-defender rule
    /// (`attack_physically_possible`) allows the target.
    pub(in crate::sim) fn pf_physical_attack(
        &self,
        enemy: &Unit,
        target: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        enemy.kind.attack_strength() > 0
            && self.pf_action_step_possible(enemy, PfAction::Attack)
            && self.attack_physically_possible(enemy.kind, target, x, y)
    }

    pub(in crate::sim) fn pf_action_move_cost(kind: UnitKind, action: PfAction, rate: i32) -> i32 {
        let fragments = campaign_move_fragments();
        let (_, class) = MovementRules::campaign_unit_movement_data(kind);
        let one_attack = crate::sim::native_unit_rules::get(kind).one_attack;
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
    use super::*;
    use crate::sim::movement_rules::{RoadMoveMode, RoadType};
    use crate::sim::{Base, HUMAN, Terrain};

    /// AI and PF attack predictions read the executor's rules, so for every
    /// attacker that can make a move-attack, each target class and each kind
    /// of destination (open land, an airbase, open sea, an enemy city), they
    /// agree with what the move executor actually does. A hand-written copy
    /// (say `is_naval() && !matches!(Galley | Submarine)`, or an
    /// `Airstrip | Airbase` list) disagrees on at least one cell.
    #[test]
    fn ai_and_pf_attack_legality_agree_with_the_executor() {
        use crate::sim::{MoveResult, Pact};
        let source = (10, 20);
        let target = (11, 20);
        let mut base = Simulation::flat_world(Terrain::Grassland);
        let direction = (0..8)
            .find(|&d| base.map_wrap.eight_way_neighbor(source.0, source.1, d) == Some(target))
            .unwrap();
        base.sign_pact(HUMAN, 1, Pact::War);
        for x in 8..16 {
            for y in 16..25 {
                base.tile_mut(x, y).known_by.set(HUMAN, true);
            }
        }
        let attackers: Vec<_> = UnitKind::all()
            .filter(|kind| {
                kind.attack_strength() > 0
                    && !kind.is_nuclear_weapon()
                    && !kind.is_fixed_wing_aircraft()
                    && *kind != UnitKind::Army
            })
            .collect();
        let defenders = [
            UnitKind::Warrior,
            UnitKind::Worker,
            UnitKind::Galley,
            UnitKind::Destroyer,
            UnitKind::Submarine,
            UnitKind::Carrier,
            UnitKind::Helicopter,
            UnitKind::CruiseMissile,
        ];
        #[derive(Clone, Copy, Debug)]
        enum Destination {
            Land,
            Airbase,
            Sea,
            City,
        }
        let mut disagreements = Vec::new();
        let mut outcomes = std::collections::HashMap::new();
        for destination in [
            Destination::Land,
            Destination::Airbase,
            Destination::Sea,
            Destination::City,
        ] {
            let mut world = base.clone();
            match destination {
                Destination::Land => {}
                Destination::Airbase => {
                    world.tile_mut(target.0, target.1).base = Some(Base::Airbase)
                }
                Destination::Sea => world.tile_mut(target.0, target.1).terrain = Terrain::Sea,
                Destination::City => {
                    world.create_city(1, target.0, target.1);
                }
            }
            for &attacker in &attackers {
                let mut staged = world.clone();
                if attacker.is_naval() {
                    staged.tile_mut(source.0, source.1).terrain = Terrain::Sea;
                }
                if !staged.pf_native_tile(attacker, source.0, source.1) {
                    continue;
                }
                let attacker_id = staged.spawn_unit(HUMAN, attacker, source.0, source.1);
                for defender in defenders {
                    // Skip placements the game never produces: a unit off its
                    // native terrain, or a ship in this inland city.
                    let placeable = if matches!(destination, Destination::City) {
                        !defender.is_naval()
                    } else {
                        staged.pf_native_tile(defender, target.0, target.1)
                    };
                    if !placeable {
                        continue;
                    }
                    let mut game = staged.clone();
                    let defender_id = game.spawn_unit(1, defender, target.0, target.1);
                    let actor = game.unit_by_id(attacker_id).unwrap().clone();
                    let pf = game.pf_action_step_possible(&actor, PfAction::Attack)
                        && game.pf_default_action(attacker, HUMAN, target, true, true, true)
                            == PfAction::Attack;
                    let danger = game.pf_physical_attack(&actor, defender, target.0, target.1);
                    let offense = game.offensive_can_attack(attacker, target.0, target.1);
                    let result = game.try_move_unit(attacker_id, direction);
                    let executed = result == MoveResult::Fought
                        || (result == MoveResult::Moved && game.unit_by_id(defender_id).is_none());
                    outcomes.insert((attacker, defender, format!("{destination:?}")), executed);
                    if pf != executed || danger != executed || (executed && !offense) {
                        disagreements.push(format!(
                            "{} vs {} on {destination:?}: executor {result:?}, pf {pf}, \
                             danger {danger}, offense {offense}",
                            attacker.name(),
                            defender.name(),
                        ));
                    }
                }
            }
        }
        assert!(disagreements.is_empty(), "{}", disagreements.join("\n"));
        // Cells the old hand-written copies got wrong, pinned to the executor:
        // a Galley may shore-attack (Sea/Trireme `AttackNonNative`), the
        // Submarine may not (`Only_Native_Attack`), and air-type targets
        // (Helicopter, Cruise Missile) are reachable without `AttackAir` only
        // in a city or on a base native to their class.
        for (attacker, defender, destination, expected) in [
            (UnitKind::Galley, UnitKind::Warrior, "Land", true),
            (UnitKind::Battleship, UnitKind::Warrior, "Land", true),
            (UnitKind::Submarine, UnitKind::Warrior, "Land", false),
            (UnitKind::NuclearSubmarine, UnitKind::Warrior, "Land", true),
            (UnitKind::Warrior, UnitKind::CruiseMissile, "Land", false),
            (UnitKind::Warrior, UnitKind::CruiseMissile, "Airbase", true),
            (UnitKind::Warrior, UnitKind::Helicopter, "Land", false),
            (UnitKind::Warrior, UnitKind::Helicopter, "Airbase", true),
            (UnitKind::Warrior, UnitKind::Helicopter, "City", true),
        ] {
            assert_eq!(
                outcomes.get(&(attacker, defender, destination.to_owned())),
                Some(&expected),
                "{} vs {} on {destination}",
                attacker.name(),
                defender.name()
            );
        }
        assert!(outcomes.len() > 500, "{} cells", outcomes.len());
    }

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

    /// The cached action-semantics nativity answers exactly what the
    /// uncached `tile_native_to_class` does, with Volcano (no C2C3 terrain
    /// identity, `UnsupportedTerrain`) non-native whatever its extras.
    #[test]
    fn action_nativity_matches_uncached_rules_and_rejects_volcano() {
        let rules = MovementRules::campaign();
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        let bases = [
            None,
            Some(Base::Fort),
            Some(Base::Fortress),
            Some(Base::Airstrip),
            Some(Base::Airbase),
        ];
        for kind in UnitKind::all() {
            let class = MovementRules::campaign_unit_class(kind);
            for terrain in Terrain::ALL {
                for (road, railroad, river) in [
                    (false, false, false),
                    (true, false, false),
                    (true, true, false),
                    (false, false, true),
                    (true, true, true),
                ] {
                    for base in bases {
                        let tile = sim.tile_mut(x, y);
                        tile.terrain = terrain;
                        tile.road = road;
                        tile.railroad = railroad;
                        tile.river = river;
                        tile.base = base;
                        let expected = match rules
                            .tile_native_to_class(terrain, road, railroad, river, base, class)
                        {
                            Ok(native) => native,
                            Err(
                                crate::sim::movement_rules::MovementRulesError::UnsupportedTerrain(
                                    unsupported,
                                ),
                            ) => {
                                assert_eq!(unsupported, Terrain::Volcano);
                                false
                            }
                            Err(error) => panic!("{error:?}"),
                        };
                        assert_eq!(
                            sim.pf_native_tile(kind, x, y),
                            expected,
                            "{kind:?} {terrain:?} road={road} rail={railroad} river={river} {base:?}"
                        );
                    }
                }
            }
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
        tile.river_edges = 0;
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
        // Follow a bank. With no edge mask the legacy river flag means
        // every exit crosses water and consumes the Chariot's full move.
        sim.tile_mut(from.0, from.1).river_edges = 1 << 7;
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
        // No ship class is River-native (owner decision: ships never sail
        // rivers), so Trireme-class ships get no river bonus either.
        assert_eq!(
            MovementRules::campaign_unit_class(UnitKind::Caravel),
            crate::sim::unit_catalog::UnitClass::Trireme
        );
        assert_eq!(sim.pf_extra_class_defense(UnitKind::Caravel, at.0, at.1), 0);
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
        for (direction, &(dx, dy)) in crate::sim::topology::EIGHT_WAY_DIRS.iter().enumerate() {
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
