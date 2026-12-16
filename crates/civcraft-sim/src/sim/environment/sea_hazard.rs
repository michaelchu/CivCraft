//! Early ships lost at sea, as Civ III Conquests rules it.
//!
//! Conquests Civilopedia: Curraghs and Galleys "must end each turn in a
//! coastal square" or risk sinking in Sea or Ocean; a Caravel risks it only
//! in Ocean (the `SinksInSea` / `SinksInOcean` unit flags). The danger at sea
//! "vanishes" with Astronomy (`TERR_Coast`), the Great Lighthouse lets early
//! ships "move safely in and out of sea squares" (`BLDG_Lighthouse`), and
//! Navigation or Magnetism lets naval units "safely traverse ocean squares".
//! Coast is always safe.
//!
//! The chance is measured, not documented: 50% per turn ended in unsafe
//! water, 25% for a Seafaring civilization, whatever the ship, water or
//! difficulty (CivFanatics, "Sinking chances of Seafaring and non-Seafaring
//! civilizations", Conquests 1.22).

use crate::rules::unit_capabilities::Capability;
use crate::sim::{BARBARIANS, Building, Simulation, Tech, Terrain, UnitKind, lifecycle};

/// Percent chance an unsafe ship sinks at turn end.
const SINK_PERCENT: i32 = 50;
/// The same for a Seafaring civilization.
const SEAFARING_SINK_PERCENT: i32 = 25;

impl Simulation {
    /// Whether a `kind` ship of `owner` ending its turn on `terrain` risks
    /// being lost at sea.
    pub(in crate::sim) fn water_unsafe_for(
        &self,
        owner: usize,
        kind: UnitKind,
        terrain: Terrain,
    ) -> bool {
        let rule = kind.conquests_rule();
        let ocean_safe =
            || self.has_tech(owner, Tech::NAVIGATION) || self.has_tech(owner, Tech::MAGNETISM);
        match terrain {
            Terrain::Sea => {
                rule.has_capability(Capability::SinksInSea)
                    && !self.has_tech(owner, Tech::ASTRONOMY)
                    && !self.has_active_wonder(owner, Building::LIGHTHOUSE)
            }
            Terrain::Ocean => rule.has_capability(Capability::SinksInOcean) && !ocean_safe(),
            _ => false,
        }
    }

    /// Whether a `kind` ship of `owner` may end a turn at `(x, y)` without
    /// risk. Cities are harbours, so they are always safe.
    pub(in crate::sim) fn ship_safe_at(
        &self,
        owner: usize,
        kind: UnitKind,
        x: i32,
        y: i32,
    ) -> bool {
        !self.water_unsafe_for(owner, kind, self.tile(x, y).terrain) || self.city_at(x, y).is_some()
    }

    /// Rolls for each of `owner`'s ships ending its turn in unsafe water;
    /// a lost ship takes its cargo down with it.
    pub(in crate::sim) fn sink_ships_lost_at_sea(&mut self, owner: usize) {
        // Barbarian raiders arrive by sea; no source says they founder, and
        // sinking them would only thin out the landings.
        if owner == BARBARIANS {
            return;
        }
        let at_risk: Vec<_> = self
            .player_units_ordered(owner)
            .filter(|unit| {
                unit.kind.is_naval()
                    && unit.transport.is_none()
                    && !self.ship_safe_at(owner, unit.kind, unit.x, unit.y)
            })
            .map(|unit| (unit.id, unit.kind, unit.x, unit.y))
            .collect();
        if at_risk.is_empty() {
            return;
        }
        let chance = if self.ai_civilization(owner).is_some_and(|civ| civ.seafaring) {
            SEAFARING_SINK_PERCENT
        } else {
            SINK_PERCENT
        };
        for (id, kind, x, y) in at_risk {
            if self.rand_below(100) >= chance {
                continue;
            }
            self.remove_units_with_cargo_because(vec![id], lifecycle::UnitRemoval::LostAtSea);
            if self.is_viewer(owner) {
                self.add_event(format!("Your {} was lost at sea.", kind.name()));
                self.in_script_words("SHIPSUNK", &[("$UNIT0", kind.name().to_owned())]);
                self.caption_last_notice_at(x, y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    fn game_with_water(terrain: Terrain) -> (Simulation, (i32, i32)) {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        let at = (10, 20);
        game.tile_mut(at.0, at.1).terrain = terrain;
        (game, at)
    }

    #[test]
    fn early_ships_are_safe_on_coast_and_by_tech_or_lighthouse_at_sea() {
        let (mut game, _) = game_with_water(Terrain::Sea);
        let unsafe_for =
            |game: &Simulation, kind, terrain| game.water_unsafe_for(HUMAN, kind, terrain);
        game.players[HUMAN].known.clear();
        for kind in [UnitKind::Curragh, UnitKind::Galley] {
            assert!(!unsafe_for(&game, kind, Terrain::Coast));
            assert!(unsafe_for(&game, kind, Terrain::Sea));
            assert!(unsafe_for(&game, kind, Terrain::Ocean));
        }
        assert!(!unsafe_for(&game, UnitKind::Caravel, Terrain::Sea));
        assert!(unsafe_for(&game, UnitKind::Caravel, Terrain::Ocean));
        assert!(!unsafe_for(&game, UnitKind::Galleon, Terrain::Ocean));

        // Astronomy makes Sea safe, but not Ocean.
        game.players[HUMAN].known.push(Tech::ASTRONOMY);
        assert!(!unsafe_for(&game, UnitKind::Galley, Terrain::Sea));
        assert!(unsafe_for(&game, UnitKind::Galley, Terrain::Ocean));
        for crossing in [Tech::NAVIGATION, Tech::MAGNETISM] {
            game.players[HUMAN].known = vec![crossing];
            // Ocean travel alone does not grant the separate Sea flag.
            assert!(unsafe_for(&game, UnitKind::Galley, Terrain::Sea));
            assert!(!unsafe_for(&game, UnitKind::Galley, Terrain::Ocean));
            assert!(!unsafe_for(&game, UnitKind::Caravel, Terrain::Ocean));
        }

        // The Great Lighthouse makes Sea safe for its owner, but not Ocean.
        game.players[HUMAN].known.clear();
        game.tile_mut(30, 20).terrain = Terrain::Grassland;
        game.create_city(HUMAN, 30, 20);
        game.cities[0].buildings.push(Building::LIGHTHOUSE);
        assert!(!unsafe_for(&game, UnitKind::Galley, Terrain::Sea));
        assert!(unsafe_for(&game, UnitKind::Galley, Terrain::Ocean));
    }

    #[test]
    fn early_ships_may_enter_ocean() {
        let (game, at) = game_with_water(Terrain::Ocean);
        let class =
            crate::sim::movement_rules::MovementRules::campaign_unit_class(UnitKind::Galley);
        assert!(game.pf_movement_native_to_class(class, at.0, at.1));
    }

    /// Sinks `count` Galleys left on Ocean and returns how many went down.
    fn sunk_of(count: usize, civilization: Option<&str>) -> usize {
        let (mut game, at) = game_with_water(Terrain::Ocean);
        game.players[HUMAN].known.clear();
        game.players[HUMAN].civilization_id = civilization.map(Into::into);
        let ships: Vec<_> = (0..count)
            .map(|_| game.spawn_unit(HUMAN, UnitKind::Galley, at.0, at.1))
            .collect();
        game.sink_ships_lost_at_sea(HUMAN);
        ships
            .iter()
            .filter(|&&id| game.unit_by_id(id).is_none())
            .count()
    }

    #[test]
    fn half_of_unsafe_ships_sink_and_a_quarter_for_seafaring_civs() {
        let ordinary = crate::rules::native::civilizations()
            .civilizations
            .iter()
            .find(|civ| !civ.seafaring)
            .map(|civ| civ.id.as_str());
        let seafaring = crate::rules::native::civilizations()
            .civilizations
            .iter()
            .find(|civ| civ.seafaring)
            .map(|civ| civ.id.as_str());
        assert!(seafaring.is_some());
        let sunk = sunk_of(400, ordinary);
        assert!((160..=240).contains(&sunk), "{sunk} of 400 sank");
        let sunk = sunk_of(400, seafaring);
        assert!((60..=140).contains(&sunk), "{sunk} of 400 sank");
    }

    #[test]
    fn a_lost_ship_takes_its_cargo_and_safe_ships_never_roll() {
        let (mut game, at) = game_with_water(Terrain::Ocean);
        game.players[HUMAN].known.clear();
        // One ship per tile: a passenger beside another transport would be
        // rescued onto it.
        let ships: Vec<_> = (0..40)
            .map(|step| {
                let (x, y) = (2 + step % 30, 10 + 4 * (step / 30));
                game.tile_mut(x, y).terrain = Terrain::Ocean;
                let ship = game.spawn_unit(HUMAN, UnitKind::Galley, x, y);
                let cargo = game.spawn_unit(HUMAN, UnitKind::Warrior, x, y);
                game.units
                    .iter_mut()
                    .find(|unit| unit.id == cargo)
                    .unwrap()
                    .transport = Some(ship);
                (ship, cargo)
            })
            .collect();
        game.sink_ships_lost_at_sea(HUMAN);
        let mut sunk = 0;
        for (ship, cargo) in ships {
            let lost = game.unit_by_id(ship).is_none();
            assert_eq!(lost, game.unit_by_id(cargo).is_none());
            sunk += usize::from(lost);
        }
        assert!(sunk > 0);

        // With Navigation nothing is at risk and no random number is drawn.
        game.players[HUMAN].known.push(Tech::NAVIGATION);
        game.spawn_unit(HUMAN, UnitKind::Galley, at.0, at.1);
        let before = game.random_snapshot();
        game.sink_ships_lost_at_sea(HUMAN);
        assert_eq!(game.random_snapshot(), before);
    }
}
