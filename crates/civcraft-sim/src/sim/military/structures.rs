//! What a Worker is used up to build and one civilization owns: Airfields,
//! Radar Towers and Outposts (Civilopedia `TFRM_Airfield`,
//! `TFRM_Radar_Tower`, `TFRM_Outpost`). Within two tiles of a Radar Tower its
//! owner attacks and defends 25% better; `environment/sight.rs` has what each
//! sees.

use crate::sim::state::war_damage::damage;
use crate::sim::{Base, Simulation, Tech, UnitId, UnitKind, lifecycle};

/// How far a tower reaches, in steps on the eight-way grid.
const RANGE: i32 = 2;
/// The percent one or more towers add. They do not stack.
const BONUS_PERCENT: i32 = 25;

impl Simulation {
    /// The percent `owner`'s towers add to its units in a fight for (x, y),
    /// whether they attack that tile or defend it. An agent `seat` counts
    /// only the towers it knows of.
    pub(in crate::sim) fn radar_tower_bonus(
        &self,
        owner: usize,
        x: i32,
        y: i32,
        seat: Option<usize>,
    ) -> i32 {
        let covered = self.structures.iter().any(|(&(tx, ty), &builder)| {
            builder == owner
                && self.map_wrap.step_distance(tx, ty, x, y) <= RANGE
                && self.tile(tx, ty).base == Some(Base::RadarTower)
                && seat
                    .is_none_or(|seat| seat == owner || self.seat_knows_radar_tower(seat, tx, ty))
        });
        if covered { BONUS_PERCENT } else { 0 }
    }

    /// Whether `seat` sees a tower on (x, y), or last saw one there.
    fn seat_knows_radar_tower(&self, seat: usize, x: i32, y: i32) -> bool {
        self.known_tile_for(seat, x, y)
            .is_some_and(|tile| tile.base == Some(Base::RadarTower))
    }

    /// Who owns the Airfield, Radar Tower or Outpost on (x, y).
    pub fn structure_owner(&self, x: i32, y: i32) -> Option<usize> {
        self.tile(x, y)
            .base
            .filter(|base| base.is_owned_structure())
            .and_then(|_| self.structures.get(&(x, y)).copied())
    }

    /// `builder` finished the structure on its tile: it is its owner's, and
    /// the Worker is gone.
    pub(in crate::sim) fn found_structure(&mut self, builder: UnitId) {
        let Some(unit) = self.unit_by_id(builder) else {
            return;
        };
        self.structures.insert((unit.x, unit.y), unit.owner);
        self.remove_units_with_cargo_because(vec![builder], lifecycle::UnitRemoval::Expended);
    }

    /// A unit of `owner` entered (x, y), at war or not (`0x5cc708` Airfield,
    /// `0x5cc822` Radar Tower, `0x5cc8a9` Outpost inside `0x5cbde0`): it takes
    /// another civilization's Airfield when its own knows Flight (except
    /// Barbarians, `0x5ea64c`), and destroys anything else of theirs there.
    pub(in crate::sim) fn overrun_structure(
        &mut self,
        kind: UnitKind,
        owner: usize,
        x: i32,
        y: i32,
    ) {
        if kind.is_aircraft() {
            return;
        }
        let Some(builder) = self.structure_owner(x, y).filter(|&it| it != owner) else {
            return;
        };
        // 0x5cc772–0x5cc78b: Airfield overrun records war damage 2 as well.
        self.diplomacy
            .record_war_damage(owner, builder, damage::STRUCTURE_TAKEN);
        self.pass_structure_to(owner, x, y);
    }

    /// (x, y) fell to the territory of `owner` (`0x5e2e50`). Another
    /// civilization's aircraft fly from an Airfield there to their nearest
    /// city, or are lost without one, before it changes hands.
    pub(in crate::sim) fn border_took_structure(&mut self, owner: usize, x: i32, y: i32) {
        let Some(builder) = self.structure_owner(x, y).filter(|&it| it != owner) else {
            return;
        };
        if self.tile(x, y).base == Some(Base::Airfield) {
            self.clear_airfield(builder, x, y);
        }
        self.pass_structure_to(owner, x, y);
    }

    /// An Airfield goes to `owner` if it is not Barbarians (`0x5ea64c`) and
    /// knows Flight. Everything else is destroyed.
    fn pass_structure_to(&mut self, owner: usize, x: i32, y: i32) {
        let keeps = self.tile(x, y).base == Some(Base::Airfield)
            && owner != crate::sim::BARBARIANS
            && self
                .players
                .get(owner)
                .is_some_and(|player| player.known.contains(&Tech::FLIGHT));
        if keeps {
            self.structures.insert((x, y), owner);
        } else {
            self.structures.remove(&(x, y));
            self.tile_mut(x, y).base = None;
        }
    }

    fn clear_airfield(&mut self, owner: usize, x: i32, y: i32) {
        // 0x5e32b4–0x5e3317: relocate or remove every air unit on the tile,
        // regardless of owner, using the old structure owner's nearest city.
        let aircraft: Vec<_> = self
            .tile_units_ordered(x, y)
            .filter(|unit| unit.kind.is_aircraft() && unit.transport.is_none())
            .map(|unit| unit.id)
            .collect();
        let refuge = self
            .cities
            .iter()
            .filter(|city| city.owner == owner)
            .min_by_key(|city| (self.map_wrap.step_distance(x, y, city.x, city.y), city.id))
            .map(|city| (city.x, city.y));
        let Some(refuge) = refuge else {
            self.remove_units_with_cargo_because(aircraft, lifecycle::UnitRemoval::Attrition);
            return;
        };
        for id in aircraft {
            let cargo: Vec<_> = self
                .units
                .iter()
                .filter(|unit| unit.transport == Some(id))
                .map(|unit| unit.id)
                .collect();
            for moved in std::iter::once(id).chain(cargo) {
                self.goto_orders.cancel(moved);
                if let Some(index) = self.unit_index_by_id(moved) {
                    let unit = &mut self.units[index];
                    (unit.x, unit.y) = refuge;
                    self.list_order.unit(unit);
                }
            }
        }
    }

    /// Drops the record of each structure that no longer stands, and destroys
    /// those whose owner is gone. One on land nobody claims stays its
    /// owner's.
    pub(in crate::sim) fn resolve_structures(&mut self) {
        let mut structures = std::mem::take(&mut self.structures);
        structures.retain(|&(x, y), &mut owner| {
            if !self.tile(x, y).base.is_some_and(Base::is_owned_structure) {
                return false;
            }
            let stands = self.player_alive(owner);
            if !stands {
                self.tile_mut(x, y).base = None;
            }
            stands
        });
        self.structures = structures;
    }

    /// A game saved before Airfields had owners: each goes to the nation
    /// whose land it is on, or else whose aircraft use it. Others are gone.
    pub(in crate::sim) fn give_airfields_owners(&mut self) {
        for index in 0..self.tiles.len() {
            let (x, y) = self.map_wrap.position(index);
            if self.tiles[index].base != Some(Base::Airfield)
                || self.structures.contains_key(&(x, y))
            {
                continue;
            }
            let owner = self.tiles[index].owner.or_else(|| {
                self.units
                    .iter()
                    .find(|unit| (unit.x, unit.y) == (x, y) && unit.kind.is_aircraft())
                    .map(|unit| unit.owner)
            });
            match owner {
                Some(owner) => {
                    self.structures.insert((x, y), owner);
                }
                None => self.tiles[index].base = None,
            }
        }
    }

    /// Puts `owner`'s structure on (x, y).
    #[cfg(test)]
    pub(in crate::sim) fn place_structure(&mut self, base: Base, owner: usize, at: (i32, i32)) {
        self.tile_mut(at.0, at.1).base = Some(base);
        self.structures.insert(at, owner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::diplomacy::record::Deed;
    use crate::sim::{
        BARBARIANS, Command, HUMAN, Pact, PillageTarget, Tech, Terrain, UnitState, WorkKind,
    };

    const TOWER: (i32, i32) = (10, 20);

    fn game() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.sign_pact(HUMAN, 1, Pact::War);
        // Both stay alive whatever happens to their other units.
        game.spawn_unit(HUMAN, UnitKind::Settler, 40, 40);
        game.spawn_unit(1, UnitKind::Settler, 44, 40);
        game
    }

    fn tower(game: &mut Simulation, owner: usize, at: (i32, i32)) {
        game.place_structure(Base::RadarTower, owner, at);
    }

    fn east(game: &Simulation, steps: i32) -> (i32, i32) {
        (0..steps).fold(TOWER, |at, _| {
            game.map_wrap.eight_way_neighbor(at.0, at.1, 2).unwrap()
        })
    }

    #[test]
    fn a_worker_builds_one_in_its_own_territory_and_is_used_up() {
        let mut game = game();
        let (x, y) = TOWER;
        let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
        let build = || Command::Work(worker, WorkKind::BuildBase(Base::RadarTower));
        game.players[HUMAN].known.clear();
        game.tile_mut(x, y).owner = Some(HUMAN);
        assert!(!game.apply(build()), "needs Advanced Flight");
        game.players[HUMAN].known.push(Tech::ADVANCED_FLIGHT);
        for owner in [None, Some(1)] {
            game.tile_mut(x, y).owner = owner;
            assert!(!game.apply(build()), "{owner:?}");
        }
        game.tile_mut(x, y).owner = Some(HUMAN);
        for base in [
            Base::Fortress,
            Base::Barricade,
            Base::Airfield,
            Base::Outpost,
        ] {
            game.tile_mut(x, y).base = Some(base);
            assert!(!game.apply(build()), "{base:?}");
        }
        game.tile_mut(x, y).base = None;
        let tile = game.tile_mut(x, y);
        (tile.road, tile.mine) = (true, true);
        assert!(game.apply(build()));
        game.update_activities_and_restore();
        let tile = game.tile(x, y);
        assert_eq!(tile.base, Some(Base::RadarTower));
        assert!(tile.road && tile.mine, "it replaces nothing");
        assert!(game.unit_by_id(worker).is_none());
        assert_eq!(game.structures.get(&TOWER), Some(&HUMAN));
    }

    /// Attack 4 against defense 3 on grassland: 400 v 330 without a tower.
    #[test]
    fn a_tower_adds_25_percent_to_its_owners_fights_for_the_tiles_around_it() {
        let mut game = game();
        let strengths = |game: &mut Simulation, steps: i32| {
            let at = east(game, steps);
            let beside = east(game, steps + 1);
            let attacker =
                game.make_unit(UnitId::VIRTUAL, HUMAN, UnitKind::Knight, beside.0, beside.1);
            let defender = game.make_unit(UnitId::VIRTUAL, 1, UnitKind::Pikeman, at.0, at.1);
            game.fight(&attacker, &defender, at.0, at.1).strengths()
        };
        assert_eq!(strengths(&mut game, 2), (400, 330));
        tower(&mut game, HUMAN, TOWER);
        assert_eq!(strengths(&mut game, 0), (500, 330));
        assert_eq!(strengths(&mut game, 2), (500, 330));
        assert_eq!(
            strengths(&mut game, 3),
            (400, 330),
            "the tile fought for decides"
        );
        let second = east(&game, 1);
        tower(&mut game, HUMAN, second);
        assert_eq!(strengths(&mut game, 2), (500, 330), "towers do not stack");
        game.structures.insert(TOWER, 1);
        assert_eq!(strengths(&mut game, 2), (500, 405), "each side by its own");
        game.tile_mut(TOWER.0, TOWER.1).base = None;
        assert_eq!(strengths(&mut game, 2), (500, 330));
    }

    #[test]
    fn a_tower_helps_to_bombard_units_but_nothing_else() {
        let mut game = game();
        let target = east(&game, 1);
        let gun = game.spawn_unit(HUMAN, UnitKind::Artillery, TOWER.0, TOWER.1);
        let victim = game.spawn_unit(1, UnitKind::Infantry, target.0, target.1);
        let gun = game.unit_by_id(gun).unwrap().clone();
        let victim = game.unit_by_id(victim).unwrap().clone();
        let strength = gun.kind.bombard_strength();
        let object = game.bombard_building_shots(gun.kind, target.0, target.1, None);
        let defense = game.defense_power_against(&victim, target.0, target.1, gun.kind);
        let added = |game: &Simulation| {
            game.bombard_strengths(&gun, &victim, target.0, target.1, None)
                .0
                - strength * crate::sim::POWER_FACTOR
        };
        assert_eq!(added(&game), 0);
        tower(&mut game, HUMAN, TOWER);
        assert_eq!(added(&game), 25 * strength);
        assert_eq!(
            game.bombard_building_shots(gun.kind, target.0, target.1, None),
            object
        );
        game.structures.insert(TOWER, 1);
        assert_eq!(
            game.defense_power_against(&victim, target.0, target.1, gun.kind),
            defense + 25 * victim.kind.stats().defense
        );
    }

    #[test]
    fn an_agent_seat_counts_only_the_towers_it_knows() {
        let mut game = game();
        tower(&mut game, 1, TOWER);
        for tile in &mut game.tiles {
            tile.known_by.fill(false);
        }
        assert_eq!(game.radar_tower_bonus(1, TOWER.0, TOWER.1, None), 25);
        assert_eq!(game.radar_tower_bonus(1, TOWER.0, TOWER.1, Some(1)), 25);
        assert_eq!(game.radar_tower_bonus(1, TOWER.0, TOWER.1, Some(2)), 0);
    }

    #[test]
    fn a_tower_is_lost_to_another_border_but_not_to_open_land() {
        let mut game = game();
        tower(&mut game, HUMAN, TOWER);
        for owner in [Some(HUMAN), None] {
            game.tile_mut(TOWER.0, TOWER.1).owner = owner;
            game.resolve_structures();
            assert_eq!(game.structures.get(&TOWER), Some(&HUMAN), "{owner:?}");
        }
        // Borders that grow over it destroy it at once.
        game.tile_mut(TOWER.0, TOWER.1).owner = None;
        let city = east(&game, 1);
        game.create_city(1, city.0, city.1);
        assert_eq!(game.tile(TOWER.0, TOWER.1).owner, Some(1));
        assert!(game.structures.is_empty());

        // A dead civilization's towers go too.
        tower(&mut game, 2, (60, 40));
        game.resolve_structures();
        assert!(game.structures.is_empty());
    }

    #[test]
    fn walking_onto_anothers_tower_destroys_it_for_2_war_damage() {
        let mut game = game();
        tower(&mut game, 1, TOWER);
        let from = east(&game, 1);
        let walker = game.spawn_unit(HUMAN, UnitKind::Warrior, from.0, from.1);
        assert!(game.apply(Command::MoveByDirection(walker, 6)));
        assert_eq!(game.tile(TOWER.0, TOWER.1).base, None);
        assert!(game.structures.is_empty());
        assert_eq!(game.diplomacy.record(1, HUMAN)[Deed::Damage], 2);
        // Ours stands when we walk on it.
        tower(&mut game, HUMAN, from);
        game.overrun_structure(UnitKind::Warrior, HUMAN, from.0, from.1);
        assert_eq!(game.structures.len(), 1);
        game.overrun_structure(UnitKind::Warrior, BARBARIANS, from.0, from.1);
        assert!(game.structures.is_empty());
    }

    #[test]
    fn a_pillaged_tower_is_gone_and_stops_counting() {
        let mut game = game();
        tower(&mut game, HUMAN, TOWER);
        let unit = game.spawn_unit(HUMAN, UnitKind::Warrior, TOWER.0, TOWER.1);
        game.units.iter_mut().find(|u| u.id == unit).unwrap().state = UnitState::Idle;
        let target = PillageTarget::Base(Base::RadarTower);
        assert!(game.apply(Command::Work(unit, WorkKind::Pillage(target))));
        assert_eq!(game.tile(TOWER.0, TOWER.1).base, None);
        assert_eq!(game.radar_tower_bonus(HUMAN, TOWER.0, TOWER.1, None), 0);
        game.resolve_structures();
        assert!(game.structures.is_empty());
    }

    /// Civilopedia `TFRM_Airfield` and `TFRM_Outpost`: neutral or own land,
    /// after Flight and Masonry. An Airfield shares its tile with roads only,
    /// an Outpost with mines and irrigation too.
    #[test]
    fn an_outpost_needs_one_point_per_terrain_move() {
        for (terrain, points) in [
            (Terrain::Grassland, 1),
            (Terrain::Hills, 2),
            (Terrain::Mountains, 3),
        ] {
            let mut game = game();
            let (x, y) = TOWER;
            game.tile_mut(x, y).terrain = terrain;
            game.players[HUMAN].known = vec![Tech::MASONRY];
            let id = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
            assert!(game.apply(Command::Work(id, WorkKind::BuildBase(Base::Outpost))));
            let worker = game.unit_by_id(id).unwrap();
            assert_eq!(worker.work_left, points * (crate::sim::ACTIVITY_FACTOR / 2));
            let ticks = game.work_turns_left(worker);
            for _ in 1..ticks {
                game.update_activities_and_restore();
                assert!(game.unit_by_id(id).is_some());
            }
            game.update_activities_and_restore();
            assert!(game.unit_by_id(id).is_none());
            assert_eq!(game.tile(x, y).base, Some(Base::Outpost));
        }
    }

    #[test]
    fn airfields_and_outposts_use_up_their_worker_on_neutral_or_own_land() {
        for (base, tech, beside_mine, on_marsh) in [
            (Base::Airfield, Tech::FLIGHT, false, false),
            (Base::Outpost, Tech::MASONRY, true, true),
        ] {
            let mut game = game();
            let (x, y) = TOWER;
            let worker = game.spawn_unit(HUMAN, UnitKind::Worker, x, y);
            let can = |game: &Simulation| {
                game.base_work_time(game.unit_by_id(worker).unwrap(), base)
                    .is_some()
            };
            game.players[HUMAN].known.clear();
            assert!(!can(&game), "{base:?} needs {tech:?}");
            game.players[HUMAN].known.push(tech);
            for (owner, allowed) in [(None, true), (Some(HUMAN), true), (Some(1), false)] {
                game.tile_mut(x, y).owner = owner;
                assert_eq!(can(&game), allowed, "{base:?} {owner:?}");
            }
            game.tile_mut(x, y).owner = None;
            for (terrain, allowed) in [(Terrain::Marsh, on_marsh), (Terrain::Volcano, false)] {
                game.tile_mut(x, y).terrain = terrain;
                assert_eq!(can(&game), allowed, "{base:?} {terrain:?}");
            }
            game.tile_mut(x, y).terrain = Terrain::Grassland;
            for other in Base::ALL {
                game.tile_mut(x, y).base = Some(other);
                assert!(!can(&game), "{base:?} on {other:?}");
            }
            game.tile_mut(x, y).base = None;
            game.tile_mut(x, y).mine = true;
            assert_eq!(can(&game), beside_mine, "{base:?}");
            game.tile_mut(x, y).mine = false;
            game.tile_mut(x, y).road = true;
            assert!(game.apply(Command::Work(worker, WorkKind::BuildBase(base))));
            game.update_activities_and_restore();
            assert_eq!(game.tile(x, y).base, Some(base));
            assert!(game.tile(x, y).road);
            assert!(game.unit_by_id(worker).is_none());
            assert_eq!(game.structure_owner(x, y), Some(HUMAN));
        }
    }

    #[test]
    fn only_its_owners_aircraft_use_an_airfield() {
        let mut game = game();
        game.place_structure(Base::Airfield, 1, TOWER);
        let kind = UnitKind::Fighter;
        assert!(game.refuel_site(1, kind, TOWER.0, TOWER.1));
        assert!(!game.refuel_site(HUMAN, kind, TOWER.0, TOWER.1));
    }

    /// A border takes an Airfield for a nation with Flight. Its old owner's
    /// aircraft fly to their nearest city, or are lost without one.
    #[test]
    fn a_border_takes_an_airfield_and_sends_its_aircraft_home() {
        for (flight, has_city) in [(true, true), (true, false), (false, true)] {
            let mut game = game();
            game.place_structure(Base::Airfield, HUMAN, TOWER);
            game.players[1].known.clear();
            if flight {
                game.players[1].known.push(Tech::FLIGHT);
            }
            let home = (40, 40);
            if has_city {
                game.create_city(HUMAN, home.0, home.1);
            }
            let fighter = game.spawn_unit(HUMAN, UnitKind::Fighter, TOWER.0, TOWER.1);
            let city = east(&game, 1);
            game.create_city(1, city.0, city.1);
            assert_eq!(game.structure_owner(TOWER.0, TOWER.1), flight.then_some(1));
            assert_eq!(
                game.tile(TOWER.0, TOWER.1).base,
                flight.then_some(Base::Airfield)
            );
            let at = game.unit_by_id(fighter).map(|unit| (unit.x, unit.y));
            assert_eq!(at, has_city.then_some(home));
        }
    }

    #[test]
    fn walking_onto_an_airfield_takes_it_with_flight_and_destroys_an_outpost() {
        for (base, flight, left) in [
            (Base::Airfield, true, Some(HUMAN)),
            (Base::Airfield, false, None),
            (Base::Outpost, true, None),
        ] {
            let mut game = game();
            game.place_structure(base, 1, TOWER);
            game.players[HUMAN].known.clear();
            if flight {
                game.players[HUMAN].known.push(Tech::FLIGHT);
            }
            let from = east(&game, 1);
            let walker = game.spawn_unit(HUMAN, UnitKind::Warrior, from.0, from.1);
            assert!(game.apply(Command::MoveByDirection(walker, 6)));
            assert_eq!(game.structure_owner(TOWER.0, TOWER.1), left, "{base:?}");
            assert_eq!(game.tile(TOWER.0, TOWER.1).base, left.map(|_| base));
            game.resolve_structures();
            assert_eq!(game.structure_owner(TOWER.0, TOWER.1), left);
        }
    }

    /// The Civilopedia's ranges, whatever stands between.
    #[test]
    fn an_outpost_sees_two_tiles_three_on_hills_and_four_on_mountains() {
        for (base, terrain, steps) in [
            (Base::Outpost, Terrain::Grassland, 2),
            (Base::Outpost, Terrain::Hills, 3),
            (Base::Outpost, Terrain::Mountains, 4),
            (Base::Airfield, Terrain::Grassland, 1),
            (Base::RadarTower, Terrain::Hills, 2),
        ] {
            let mut game = Simulation::flat_world(Terrain::Mountains);
            game.tile_mut(TOWER.0, TOWER.1).terrain = terrain;
            game.place_structure(base, HUMAN, TOWER);
            assert_eq!(
                game.structure_lookouts().collect::<Vec<_>>(),
                [(HUMAN, TOWER, steps)]
            );
            game.refresh_visibility();
            let near = east(&game, steps);
            let far = east(&game, steps + 1);
            assert!(game.tile(near.0, near.1).known_by[HUMAN], "{base:?}");
            assert!(!game.tile(far.0, far.1).known_by[HUMAN], "{base:?}");
        }
    }

    #[test]
    fn an_older_games_airfields_go_to_the_land_they_are_on_or_their_aircraft() {
        let mut game = game();
        let (used, unused) = ((20, 20), (30, 20));
        for at in [TOWER, used, unused] {
            game.tile_mut(at.0, at.1).base = Some(Base::Airfield);
        }
        game.tile_mut(TOWER.0, TOWER.1).owner = Some(1);
        game.spawn_unit(HUMAN, UnitKind::Fighter, used.0, used.1);
        game.give_airfields_owners();
        assert_eq!(game.structure_owner(TOWER.0, TOWER.1), Some(1));
        assert_eq!(game.structure_owner(used.0, used.1), Some(HUMAN));
        assert_eq!(game.tile(unused.0, unused.1).base, None);
    }
}
