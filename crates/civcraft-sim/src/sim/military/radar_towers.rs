//! Radar Towers (Civilopedia `TFRM_Radar_Tower`): a Worker builds one in its
//! own territory and is used up. Within two tiles of it, everyone of its
//! owner's attacks and defends 25% better.

use super::war_weariness::damage;
use crate::sim::{Base, Simulation, Unit, UnitId, UnitKind, lifecycle};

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
        let covered = self.radar_towers.iter().any(|(&(tx, ty), &builder)| {
            builder == owner
                && self.map_wrap.step_distance(tx, ty, x, y) <= RANGE
                && self.tile(tx, ty).base == Some(Base::RadarTower)
                && seat
                    .is_none_or(|seat| seat == owner || self.seat_knows_radar_tower(seat, tx, ty))
        });
        if covered { BONUS_PERCENT } else { 0 }
    }

    /// What a tower adds to a bombardment of a unit on (x, y). Shots at
    /// citizens, buildings and improvements get nothing (`0x4a90a0`).
    pub(in crate::sim) fn radar_bombard_power(
        &self,
        attacker: &Unit,
        x: i32,
        y: i32,
        seat: Option<usize>,
    ) -> i32 {
        attacker.kind.bombard_strength() * self.radar_tower_bonus(attacker.owner, x, y, seat)
    }

    /// Whether `seat` sees a tower on (x, y), or last saw one there.
    pub(in crate::sim) fn seat_knows_radar_tower(&self, seat: usize, x: i32, y: i32) -> bool {
        self.known_tile_for(seat, x, y)
            .is_some_and(|tile| tile.base == Some(Base::RadarTower))
    }

    /// `builder` finished the tower on its tile: the tower is its owner's,
    /// and the Worker is gone.
    pub(in crate::sim) fn found_radar_tower(&mut self, builder: UnitId) {
        let Some(unit) = self.unit_by_id(builder) else {
            return;
        };
        self.radar_towers.insert((unit.x, unit.y), unit.owner);
        self.remove_units_with_cargo_because(vec![builder], lifecycle::UnitRemoval::Expended);
    }

    /// A unit of `owner` entered (x, y): another civilization's tower there
    /// is destroyed (`0x5cc83e`, at war or not).
    pub(in crate::sim) fn overrun_radar_tower(
        &mut self,
        kind: UnitKind,
        owner: usize,
        x: i32,
        y: i32,
    ) {
        if kind.is_aircraft() || self.tile(x, y).base != Some(Base::RadarTower) {
            return;
        }
        let Some(&builder) = self.radar_towers.get(&(x, y)) else {
            return;
        };
        if builder != owner {
            self.radar_towers.remove(&(x, y));
            self.tile_mut(x, y).base = None;
            self.diplomacy
                .record_war_damage(owner, builder, damage::RADAR_TOWER_TAKEN);
        }
    }

    /// A tower whose tile falls to another civilization is destroyed, as is
    /// one whose owner is gone. On land nobody claims it stays its owner's
    /// (`0x5e2e50`).
    pub(in crate::sim) fn resolve_radar_towers(&mut self) {
        let mut towers = std::mem::take(&mut self.radar_towers);
        towers.retain(|&(x, y), &mut builder| {
            let tile = self.tile(x, y);
            if tile.base != Some(Base::RadarTower) {
                return false;
            }
            let stands =
                tile.owner.is_none_or(|owner| owner == builder) && self.player_alive(builder);
            if !stands {
                self.tile_mut(x, y).base = None;
            }
            stands
        });
        self.radar_towers = towers;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{
        BARBARIANS, Command, HUMAN, Pact, PillageTarget, Tech, Terrain, UnitState, WorkKind,
    };

    const TOWER: (i32, i32) = (10, 20);

    fn game() -> Simulation {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        game.sign_pact(HUMAN, 1, Pact::War);
        // Both stay alive whatever happens to their other units.
        game.spawn_unit(HUMAN, UnitKind::Warrior, 40, 40);
        game.spawn_unit(1, UnitKind::Warrior, 44, 40);
        game
    }

    fn tower(game: &mut Simulation, owner: usize, at: (i32, i32)) {
        game.tile_mut(at.0, at.1).base = Some(Base::RadarTower);
        game.radar_towers.insert(at, owner);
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
        for base in [Base::Fortress, Base::Barricade, Base::Airstrip] {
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
        assert_eq!(game.radar_towers.get(&TOWER), Some(&HUMAN));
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
        game.radar_towers.insert(TOWER, 1);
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
        let object = game.bombard_attack_power(&gun, target.0, target.1);
        let defense = game.defense_power_against(&victim, target.0, target.1, gun.kind);
        let added = |game: &Simulation| game.radar_bombard_power(&gun, target.0, target.1, None);
        assert_eq!(added(&game), 0);
        tower(&mut game, HUMAN, TOWER);
        assert_eq!(added(&game), 25 * strength);
        assert_eq!(game.bombard_attack_power(&gun, target.0, target.1), object);
        game.radar_towers.insert(TOWER, 1);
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
            game.resolve_radar_towers();
            assert_eq!(game.radar_towers.get(&TOWER), Some(&HUMAN), "{owner:?}");
        }
        game.tile_mut(TOWER.0, TOWER.1).owner = Some(1);
        game.resolve_radar_towers();
        assert!(game.radar_towers.is_empty());
        assert_eq!(game.tile(TOWER.0, TOWER.1).base, None);

        // Borders that grow over it do the same at once.
        tower(&mut game, HUMAN, TOWER);
        let city = east(&game, 1);
        game.create_city(1, city.0, city.1);
        assert_eq!(game.tile(TOWER.0, TOWER.1).owner, Some(1));
        assert!(game.radar_towers.is_empty());

        // A dead civilization's towers go too.
        tower(&mut game, 2, (60, 40));
        game.resolve_radar_towers();
        assert!(game.radar_towers.is_empty());
    }

    #[test]
    fn walking_onto_anothers_tower_destroys_it_for_2_war_damage() {
        let mut game = game();
        tower(&mut game, 1, TOWER);
        let from = east(&game, 1);
        let walker = game.spawn_unit(HUMAN, UnitKind::Warrior, from.0, from.1);
        assert!(game.apply(Command::MoveByDirection(walker, 6)));
        assert_eq!(game.tile(TOWER.0, TOWER.1).base, None);
        assert!(game.radar_towers.is_empty());
        let damage = &game.diplomacy.weariness.damage;
        assert_eq!(damage.get(&(1, HUMAN)), Some(&2));
        // Ours stands when we walk on it.
        tower(&mut game, HUMAN, from);
        game.overrun_radar_tower(UnitKind::Warrior, HUMAN, from.0, from.1);
        assert_eq!(game.radar_towers.len(), 1);
        game.overrun_radar_tower(UnitKind::Warrior, BARBARIANS, from.0, from.1);
        assert!(game.radar_towers.is_empty());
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
        game.resolve_radar_towers();
        assert!(game.radar_towers.is_empty());
    }
}
