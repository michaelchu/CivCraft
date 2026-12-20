//! Route edges use campaign movement costs, observer contacts and combat
//! eligibility. Execution checks the actual occupants when the unit arrives.
mod cache;
pub(in crate::sim) use cache::MovementCache;

use crate::sim::mobility::aviation::missile_hits_place;
use crate::sim::movement_rules::{MovementRules, MovementTile};
use crate::sim::{Simulation, Tile, Unit, UnitKind};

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

    // Entry and attack checks run separately from movement pricing.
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
            .any(|owner| self.roads_closed_to(unit.owner, owner));
        let restricted = restricted
            || self.unbridged_crossing(unit.owner, source, dest, || {
                self.river_direction((unit.x, unit.y), (x, y))
            });
        let mut cost =
            self.raw_move_cost_for_tiles((unit.x, unit.y), (x, y), restricted, class, ignores);
        cost = crate::sim::movement_rules::easy_terrain_cost(unit.kind, dest.terrain, cost);
        if self.step_ends_moves(unit.owner, unit.kind, source, dest) {
            cost = cost.max(unit.moves_left);
        }
        cost
    }

    /// The cost of a step whose tile indices the caller already
    /// has, as a path search does.
    pub(in crate::sim) fn raw_move_cost_for_step(
        &self,
        from: usize,
        to: usize,
        (closed_roads, unbridged): (u64, bool),
        class: crate::sim::unit_catalog::UnitClass,
        ignores: bool,
    ) -> i32 {
        let source = &self.tiles[from];
        let dest = &self.tiles[to];
        let closed = |owner: Option<usize>| {
            owner.is_some_and(|owner| owner < 64 && (closed_roads >> owner) & 1 != 0)
        };
        MovementCache.step_cost(
            MovementTile::from(source),
            MovementTile::from(dest),
            class,
            unbridged || closed(source.owner) || closed(dest.owner),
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
        MovementCache.step_cost(
            source_movement,
            destination_movement,
            class,
            restricted,
            ignores,
        )
    }

    /// Actions exclude Volcano even when a unit can cross it.
    pub(in crate::sim) fn pf_native_tile(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        self.pf_native_tile_data(kind, self.tile(x, y))
    }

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

    /// Decide from the same movement class and combat permissions as an
    /// executed step. Only observed targets may force an attack stop.
    fn approach_action(
        &self,
        kind: UnitKind,
        owner: usize,
        at: (i32, i32),
        seen: bool,
        city_attack: bool,
    ) -> PfAction {
        let (x, y) = at;
        if kind.is_civilian() {
            return PfAction::None;
        }
        let city = self.city_at_cached(x, y).is_some_and(|c| c.owner != owner);
        if city && kind == UnitKind::Explorer {
            return PfAction::None;
        }
        let contact = |unit: &Unit| unit.owner != owner && self.spots(owner, unit);
        if !self.any_unit_at(x, y, contact) {
            if !city || !city_attack {
                return PfAction::None;
            }
            return if kind.can_occupy_city() || self.pf_movement_native_tile(kind, x, y) {
                PfAction::Attack
            } else {
                PfAction::Impossible
            };
        }
        if !self.pf_movement_native_tile(kind, x, y)
            || self.any_unit_at(x, y, |u| contact(u) && !self.may_fight((owner, kind), u))
        {
            return PfAction::Impossible;
        }
        let defended = self.any_unit_at(x, y, |u| contact(u) && self.guards_its_tile(u));
        if !defended && !kind.is_aircraft() && !kind.is_missile() {
            if city && !kind.can_occupy_city() {
                return PfAction::Impossible;
            }
        } else if seen
            && (kind.is_aircraft() || kind.is_missile())
            && !self.bombard_contact_at(kind, x, y, contact)
        {
            return PfAction::Impossible;
        }
        PfAction::Attack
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
        let action = self.approach_action(kind, owner, position, seen, city_attack);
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
                    actor.owner == city.owner || actor.kind.can_occupy_city()
                })
                || actor.transport.is_some()
                || self.boarding_target(actor, actor.x, actor.y).is_some()
        }
    }

    /// Whether `enemy` can physically attack a `target` unit at `(x, y)`, as
    /// the threat assessment predicts it: the enemy can launch an attack from
    /// where it stands, and the executor's per-defender rule
    /// (`attack_physically_possible`) allows the target. A target without a
    /// defense is taken by walking in, so only where the enemy can enter; a
    /// missile bombards, and only hits what it stands beside.
    pub(in crate::sim) fn pf_physical_attack(
        &self,
        enemy: &Unit,
        target: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        enemy.kind.attack_strength() > 0
            && self.pf_action_step_possible(enemy, PfAction::Attack)
            && if enemy.kind.is_missile() && target.stats().defense <= 0 {
                missile_hits_place(self, x, y)
            } else if target.stats().defense > 0 || enemy.kind.is_aircraft() {
                self.attack_physically_possible(enemy.kind, target, x, y)
            } else {
                self.pf_movement_native_tile(enemy.kind, x, y)
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::movement_rules::RoadType;
    use crate::sim::{Base, HUMAN, Terrain};

    /// AI and PF attack predictions read the executor's rules, so for every
    /// attacker that can make a move-attack, each target class and each kind
    /// of destination (open land, an airfield, open sea, an enemy city), they
    /// agree with what the move executor actually does. A hand-written copy
    /// (say `is_naval() && !matches!(Galley | Submarine)`, or an
    /// base list) disagrees on at least one cell.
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
            UnitKind::CruiseMissile,
        ];
        #[derive(Clone, Copy, Debug)]
        enum Destination {
            Land,
            Airfield,
            Sea,
            City,
        }
        let mut disagreements = Vec::new();
        let mut outcomes = std::collections::HashMap::new();
        for destination in [
            Destination::Land,
            Destination::Airfield,
            Destination::Sea,
            Destination::City,
        ] {
            let mut world = base.clone();
            match destination {
                Destination::Land => {}
                Destination::Airfield => {
                    world.tile_mut(target.0, target.1).base = Some(Base::Airfield)
                }
                Destination::Sea => {
                    world.tile_mut(target.0, target.1).terrain = Terrain::Sea;
                    // Water beside the corner lets a ship through.
                    let flank = world
                        .map_wrap
                        .eight_way_neighbor(source.0, source.1, (direction + 1) % 8)
                        .unwrap();
                    world.tile_mut(flank.0, flank.1).terrain = Terrain::Sea;
                }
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
                    // A missile bombards what it sees, so not a submarine.
                    if !placeable || (attacker.is_missile() && defender == UnitKind::Submarine) {
                        continue;
                    }
                    let mut game = staged.clone();
                    let defender_id = game.spawn_unit(1, defender, target.0, target.1);
                    let actor = game.unit_by_id(attacker_id).unwrap().clone();
                    let pf = game.pf_action_step_possible(&actor, PfAction::Attack)
                        && game.pf_default_action(attacker, HUMAN, target, true, true, true)
                            == PfAction::Attack;
                    let danger = game.pf_physical_attack(&actor, defender, target.0, target.1);
                    let offense = attacker.attack_strength() > 0
                        && game.pf_movement_native_tile(attacker, target.0, target.1);
                    let visible = matches!(destination, Destination::City)
                        || game.spots(HUMAN, game.unit_by_id(defender_id).unwrap());
                    let result = game.try_move_unit(attacker_id, direction);
                    let executed = result == MoveResult::Fought
                        || (result == MoveResult::Moved && game.unit_by_id(defender_id).is_none());
                    outcomes.insert((attacker, defender, format!("{destination:?}")), executed);
                    // A hidden submarine can be encountered during a step,
                    // but pathfinding must not disclose it as an attack.
                    if pf != (executed && visible) || danger != executed || (executed && !offense) {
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
        // no ship attacks onto land. A Cruise Missile has no defense:
        // walking in takes it.
        for (attacker, defender, destination, expected) in [
            (UnitKind::Galley, UnitKind::Warrior, "Land", false),
            (UnitKind::Battleship, UnitKind::Warrior, "Land", false),
            (UnitKind::Submarine, UnitKind::Warrior, "Land", false),
            (UnitKind::NuclearSubmarine, UnitKind::Warrior, "Land", false),
            (UnitKind::Warrior, UnitKind::CruiseMissile, "Land", true),
            (UnitKind::Warrior, UnitKind::CruiseMissile, "Airfield", true),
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

    #[test]
    fn wheeled_units_need_roads_on_restricted_ground() {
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
            sim.tile_mut(10, 20).base = Some(Base::Fortress);
            assert!(!sim.pf_native_tile(UnitKind::Chariot, 10, 20));
            sim.tile_mut(10, 20).base = None;
            sim.tile_mut(10, 20).road = true;
            assert!(sim.pf_native_tile(UnitKind::Chariot, 10, 20));
        }
    }

    #[test]
    fn action_access_uses_the_unit_domain_and_rejects_volcano() {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let (x, y) = (10, 20);
        let bases = [
            None,
            Some(Base::Fortress),
            Some(Base::Fortress),
            Some(Base::Airfield),
        ];
        for kind in UnitKind::all() {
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
                        use crate::rules::unit_capabilities::Capability;
                        let wheels = kind.conquests_rule().has_capability(Capability::Wheeled);
                        let rough = matches!(
                            terrain,
                            Terrain::Jungle | Terrain::Mountains | Terrain::Marsh
                        );
                        let expected = terrain != Terrain::Volcano
                            && (kind.is_air_domain()
                                || (kind.is_naval() == terrain.is_water()
                                    && (!wheels || !rough || road || railroad)));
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
        sim.spawn_unit(HUMAN, UnitKind::Warrior, 11, 20);
        sim.sign_pact(HUMAN, 1, crate::sim::Pact::War);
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
            PfAction::Impossible
        );
        sim.tile_mut(10, 20).terrain = Terrain::Sea;
        sim.units.clear();
        sim.spawn_unit(1, UnitKind::Caravel, 10, 20);
        sim.spawn_unit(HUMAN, UnitKind::Warrior, 11, 20);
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
            let expected = rules.terrain_movement_cost(terrain) * fragments;
            assert_eq!(
                sim.raw_move_cost_for(&actor, to.0, to.1),
                expected,
                "{terrain:?}"
            );
        }
        assert_eq!(fragments, 6);
        // The explicit Volcano movement adapter borrows Mountain movement
        // cost/nativity, while generic native/action requirements stay unsupported.
        assert_eq!(rules.terrain_movement_cost(Terrain::Volcano), 3);
        clear_movement_tile(&mut sim, to, Terrain::Volcano);
        assert!(!sim.pf_native_tile(UnitKind::Warrior, to.0, to.1));
        assert!(sim.pf_movement_native_tile(UnitKind::Warrior, to.0, to.1));
        assert_eq!(
            sim.raw_move_cost_for(&actor, to.0, to.1),
            rules.terrain_movement_cost(Terrain::Volcano) * fragments
        );
    }

    #[test]
    fn rivers_give_no_movement_bonus_and_roads_work_on_diagonals() {
        let rules = MovementRules::campaign();
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        sim.units.clear();
        sim.cities.clear();
        let from = (10, 20);
        let cardinal = sim.map_wrap.eight_way_neighbor(from.0, from.1, 1).unwrap();
        let diagonal = sim.map_wrap.eight_way_neighbor(from.0, from.1, 2).unwrap();
        sim.spawn_unit(HUMAN, UnitKind::Warrior, from.0, from.1);
        let actor = sim.units[0].clone();
        let base_cost = rules.terrain_movement_cost(Terrain::Grassland) * rules.move_fragments();
        let road_cost = rules.road_move_cost(RoadType::Road);
        clear_movement_tile(&mut sim, from, Terrain::Grassland);
        clear_movement_tile(&mut sim, cardinal, Terrain::Grassland);
        sim.tile_mut(from.0, from.1).river = true;
        sim.tile_mut(cardinal.0, cardinal.1).river = true;
        // Follow a bank. With no edge mask the legacy river flag means
        // every exit crosses water and consumes the Chariot's full move.
        sim.tile_mut(from.0, from.1).river_edges = 1 << 7;
        assert!(sim.movement_is_cardinal(from, cardinal));
        assert_eq!(
            sim.raw_move_cost_for(&actor, cardinal.0, cardinal.1),
            base_cost
        );
        sim.spawn_unit(HUMAN, UnitKind::Chariot, from.0, from.1);
        let big_land_actor = sim.units[1].clone();
        assert_eq!(
            sim.raw_move_cost_for(&big_land_actor, cardinal.0, cardinal.1),
            base_cost,
            "Following a river gives wheeled units no road discount"
        );

        clear_movement_tile(&mut sim, diagonal, Terrain::Grassland);
        sim.tile_mut(diagonal.0, diagonal.1).river = true;
        assert!(!sim.movement_is_cardinal(from, diagonal));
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
        assert!(sim.movement_is_cardinal(seam_from, seam_cardinal));
        assert!(!sim.movement_is_cardinal(seam_from, seam_diagonal));
        assert!(sim.map_wrap.eight_way_neighbor(10, 0, 0).is_none());
    }

    /// A cardinal step crosses a
    /// shared edge. On the staggered Civ III grid that is a neighbour one
    /// column and one row away; the (0, ±2) and (±2, 0) neighbours touch only
    /// a corner.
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
            assert_eq!(sim.movement_is_cardinal(from, to), shares_edge);
            if shares_edge {
                cardinal.push(direction);
            }
        }
        assert_eq!(cardinal, [1, 3, 5, 7]);
    }
}
