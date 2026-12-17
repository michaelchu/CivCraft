//! Combat and animation fixtures.

use super::{
    Command, HUMAN, Pact, ReviewFixture, Terrain, UnitKind, VisualEvent, offset_native_by_map,
};
use crate::sim::UnitId;
use crate::world::topology::TilePos;

impl ReviewFixture<'_> {
    pub fn clear_animation_events(&mut self) {
        self.0.take_visual_events();
    }

    /// Real commands drive both cases; only their initial battle/map is staged.
    pub fn animation_setup(&mut self, combat: bool) -> (UnitId, (i32, i32)) {
        let sim = &mut *self.0;
        sim.units.clear();
        sim.cities.clear();
        for tile in &mut sim.tiles {
            tile.terrain = Terrain::Grassland;
            tile.owner = None;
            tile.base = None;
            tile.river = false;
            tile.resource = None;
            tile.hut = false;
            tile.pollution = false;
            tile.fallout = false;
            tile.road = false;
            tile.railroad = false;
        }
        sim.set_viewer_view_everywhere(true, true);
        let target = offset_native_by_map(20, 24, 1, 0);
        let id = sim.spawn_unit(
            HUMAN,
            if combat {
                UnitKind::Rifleman
            } else {
                UnitKind::Warrior
            },
            20,
            24,
        );
        if combat {
            sim.create_city(1, target.0, target.1);
            sim.cities.last_mut().unwrap().name = "Battlefield".into();
            sim.spawn_unit(1, UnitKind::Warrior, target.0, target.1);
            sim.cancel_pact(HUMAN, 1);
        }
        // Keep an independent rival settlement so this visual battle does
        // not trigger the game's victory modal before it can be inspected.
        sim.create_city(1, 40, 40);
        sim.spawn_unit(1, UnitKind::Warrior, 40, 40);
        sim.enable_visual_events();
        (id, target)
    }

    /// Our Rifleman beside a rival's Warrior in open country, at peace with
    /// them; each side has a city far away.
    pub fn peaceful_neighbour(&mut self) -> (UnitId, (i32, i32)) {
        let (id, target) = self.animation_setup(false);
        let sim = &mut *self.0;
        sim.units.retain(|unit| unit.id != id);
        let id = sim.spawn_unit(HUMAN, UnitKind::Rifleman, 20, 24);
        sim.create_city(HUMAN, 4, 8);
        sim.spawn_unit(1, UnitKind::Warrior, target.0, target.1);
        sim.sign_pact(HUMAN, 1, Pact::Peace);
        (id, target)
    }

    /// The same, at war, with a Worker in our Rifleman's place.
    pub fn worker_beside_an_enemy(&mut self) -> (UnitId, (i32, i32)) {
        let (id, target) = self.peaceful_neighbour();
        let sim = &mut *self.0;
        sim.units.retain(|unit| unit.id != id);
        let id = sim.spawn_unit(HUMAN, UnitKind::Worker, 20, 24);
        sim.sign_pact(HUMAN, 1, Pact::War);
        (id, target)
    }

    /// At war, our Submarine beside a rival's Transport and its Destroyer.
    pub fn submarine_beside_ships(&mut self) -> (UnitId, (i32, i32)) {
        let (id, target) = self.peaceful_neighbour();
        let sim = &mut *self.0;
        sim.units
            .retain(|unit| unit.id != id && (unit.x, unit.y) != target);
        sim.tile_mut(20, 24).terrain = crate::sim::Terrain::Ocean;
        sim.tile_mut(target.0, target.1).terrain = crate::sim::Terrain::Ocean;
        let id = sim.spawn_unit(HUMAN, UnitKind::Submarine, 20, 24);
        sim.spawn_unit(1, UnitKind::Transport, target.0, target.1);
        sim.spawn_unit(1, UnitKind::Destroyer, target.0, target.1);
        sim.sign_pact(HUMAN, 1, Pact::War);
        sim.refresh_visibility();
        (id, target)
    }

    /// A mixed Army loses its three wounded members in turn. Both sides retain an
    /// independent city so the battle can be reviewed without a victory overlay.
    pub fn army_combat_setup(&mut self, attacking: bool) -> (UnitId, (i32, i32), UnitId) {
        let sim = &mut *self.0;
        let (_, target) = ReviewFixture::new(sim).animation_setup(true);
        sim.units.clear();
        sim.create_city(HUMAN, 10, 40);
        sim.sign_pact(HUMAN, 1, Pact::War);
        let owner = if attacking { HUMAN } else { 1 };
        let at = if attacking { (20, 24) } else { target };
        let army = sim.spawn_unit(owner, UnitKind::Army, at.0, at.1);
        for kind in [UnitKind::Swordsman, UnitKind::Horseman, UnitKind::Spearman] {
            let id = sim.spawn_unit(owner, kind, at.0, at.1);
            sim.units.iter_mut().find(|unit| unit.id == id).unwrap().hp = 1;
            assert!(sim.board_specific_ship(id, army));
        }
        let opponent_at = if attacking { target } else { (20, 24) };
        let opponent = sim.spawn_unit(
            if attacking { 1 } else { HUMAN },
            UnitKind::ModernArmor,
            opponent_at.0,
            opponent_at.1,
        );
        let unit = sim
            .units
            .iter_mut()
            .find(|unit| unit.id == opponent)
            .unwrap();
        unit.set_experience_rank(3);
        unit.hp = unit.max_hit_points();
        sim.random.native = None;
        sim.random.legacy = 42;
        sim.refresh_visibility();
        ReviewFixture::new(sim).record_knowledge();
        sim.enable_visual_events();
        (if attacking { army } else { opponent }, target, army)
    }

    /// A human Bomber strikes a nearby enemy city, either landing a bombing run or
    /// being intercepted by the city's SAM Battery.
    pub fn air_combat_setup(&mut self, with_sam: bool) -> (UnitId, (i32, i32)) {
        let sim = &mut *self.0;
        let (_, _) = ReviewFixture::new(sim).animation_setup(false);
        sim.units.clear();
        sim.cities.clear();
        let base = (20, 24);
        let target = (22, 24);
        for dx in -2..=4 {
            for dy in -2..=2 {
                if let Some((x, y)) = sim.map_wrap.offset(base.0, base.1, dx, dy) {
                    let tile = sim.tile_mut(x, y);
                    tile.terrain = Terrain::Grassland;
                    sim.set_viewer_view_at(x, y, true, true);
                }
            }
        }
        sim.create_city(HUMAN, base.0, base.1);
        sim.create_city(1, target.0, target.1);
        sim.sign_pact(HUMAN, 1, Pact::War);
        if with_sam && let Some(city) = sim.cities.iter_mut().find(|c| (c.x, c.y) == target) {
            city.buildings.push(crate::rules::Building::SAM_BATTERY);
        }
        let bomber = sim.spawn_unit(HUMAN, UnitKind::Bomber, base.0, base.1);
        sim.spawn_unit(1, UnitKind::Infantry, target.0, target.1);
        // Pick a deterministic RNG state that guarantees SAM fire when `with_sam` is true.
        sim.random.native = None;
        if with_sam {
            for seed in 0..100_u64 {
                let mut probe = sim.clone();
                probe.random.legacy = seed;
                probe.enable_visual_events();
                let _ = probe.apply(Command::Bombard(bomber, TilePos::new(target.0, target.1)));
                if probe.take_visual_events().into_iter().any(|event| {
                    matches!(
                        event,
                        VisualEvent::AirMission(m)
                            if matches!(
                                m.kind,
                                crate::sim::presentation::AirMissionVisualKind::SamIntercept {
                                    shot_down: true
                                }
                            )
                    )
                }) {
                    sim.random.legacy = seed;
                    break;
                }
            }
        } else {
            sim.random.legacy = 42;
        }
        sim.refresh_visibility();
        ReviewFixture::new(sim).record_knowledge();
        sim.enable_visual_events();
        (bomber, target)
    }

    /// A human ICBM strikes an enemy city, either detonating a mushroom cloud that
    /// leaves nuclear fallout around the target or being intercepted by SDI Defense.
    pub fn nuclear_setup(&mut self, with_sdi: bool) -> (UnitId, (i32, i32)) {
        let sim = &mut *self.0;
        let (_, _) = ReviewFixture::new(sim).animation_setup(false);
        sim.units.clear();
        sim.cities.clear();
        let base = (19, 24);
        let target = (22, 24);
        for dx in -3..=5 {
            for dy in -3..=3 {
                if let Some((x, y)) = sim.map_wrap.offset(base.0, base.1, dx, dy) {
                    let tile = sim.tile_mut(x, y);
                    tile.terrain = Terrain::Grassland;
                    tile.fallout = false;
                    tile.pollution = false;
                    sim.set_viewer_view_at(x, y, true, true);
                }
            }
        }
        sim.create_city(HUMAN, base.0, base.1);
        sim.create_city(1, target.0, target.1);
        sim.sign_pact(HUMAN, 1, Pact::War);
        if let Some(city) = sim.cities.iter_mut().find(|c| (c.x, c.y) == target) {
            city.size = 10;
            if with_sdi {
                city.buildings.push(crate::rules::Building::SDI_DEFENSE);
            }
        }
        let icbm = sim.spawn_unit(HUMAN, UnitKind::ICBM, base.0, base.1);
        // Place friendly observers outside the 3x3 blast radius so the blast ring
        // stays brightly visible before and after detonation. Civ III Conquests
        // units and cities see one step, and the target's own neighbours are all
        // inside the blast, so (20, 23) and (20, 25) are needed to see the two
        // western diagonal tiles (21, 23) and (21, 25); the enemy city tile itself
        // can only be observed from inside the blast and stays remembered.
        sim.spawn_unit(HUMAN, UnitKind::Explorer, 24, 24);
        sim.spawn_unit(HUMAN, UnitKind::Explorer, 22, 21);
        sim.spawn_unit(HUMAN, UnitKind::Explorer, 22, 27);
        sim.spawn_unit(HUMAN, UnitKind::Explorer, 20, 23);
        sim.spawn_unit(HUMAN, UnitKind::Explorer, 20, 25);
        sim.spawn_unit(1, UnitKind::Infantry, target.0, target.1);
        sim.random.native = None;
        sim.refresh_visibility();
        ReviewFixture::new(sim).record_knowledge();
        sim.enable_visual_events();
        // The roll is chosen last, on the finished setup, so that nothing
        // else draws from it before the strike.
        let mut chosen = 42;
        if with_sdi {
            for seed in 0..40_u64 {
                let mut probe = sim.clone();
                probe.random.legacy = seed;
                let _ = probe.apply(Command::NuclearStrike(icbm, target.0, target.1));
                if probe.take_visual_events().into_iter().any(|event| {
                    matches!(
                        event,
                        VisualEvent::AirMission(m)
                            if matches!(
                                m.kind,
                                crate::sim::presentation::AirMissionVisualKind::NuclearStrike {
                                    intercepted_by_sdi: true
                                }
                            )
                    )
                }) {
                    chosen = seed;
                    break;
                }
            }
        }
        sim.take_visual_events();
        sim.random.legacy = chosen;
        (icbm, target)
    }
}
