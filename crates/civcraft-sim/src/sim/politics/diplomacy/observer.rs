//! Diplomatic observation and evaluation of other players.

use super::{Simulation, Unit};

impl Simulation {
    pub(super) fn diplomatic_military_force(&self, observer: usize, owner: usize) -> i64 {
        self.units
            .iter()
            .filter(|u| {
                u.owner == owner
                    && u.kind.is_military()
                    && (observer == owner || self.unit_visible_to(observer, u))
            })
            .map(|u| {
                i64::from(u.kind.stats().attack.max(u.kind.stats().defense))
                    * i64::from(u.hp.max(0))
            })
            .sum()
    }

    // common/player.c:can_player_see_unit_at. known_by is remembered map
    // knowledge, not current sight; reconstruct the observer's live layers.
    /// Whether `observer` takes the unit into account: a computer nation knows
    /// where every unit is that is not Invisible (`0x5ca190`).
    pub(in crate::sim) fn spots(&self, observer: usize, unit: &Unit) -> bool {
        self.is_classic(observer) && unit.transport.is_none() && !unit.kind.is_invisible()
            || self.unit_visible_to(observer, unit)
    }

    pub fn unit_visible_to(&self, observer: usize, unit: &Unit) -> bool {
        if observer >= self.players.len() {
            return false;
        }
        if unit.transport.is_some() && observer != unit.owner {
            return false;
        }
        if self.cities.iter().any(|city| {
            (city.x, city.y) == (unit.x, unit.y)
                && !self.diplomacy.military_access(observer, city.owner)
        }) {
            return false;
        }
        self.unit_is_visible_from_sources(observer, unit)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HUMAN, Pact};
    use super::*;
    use crate::sim::{Terrain, UnitKind};

    fn observers() -> Simulation {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        for (owner, (x, y)) in [(HUMAN, (8, 24)), (1, (18, 24)), (2, (28, 24))] {
            game.tile_mut(x, y).terrain = Terrain::Grassland;
            game.create_city(owner, x, y);
        }
        game
    }

    #[test]
    fn remembered_tiles_do_not_reveal_units_and_foreign_cities_conceal_garrisons() {
        let mut game = observers();
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 26, 24);
        game.tile_mut(26, 24).known_by.set(1, true);
        assert!(!game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
        let id = game.spawn_unit(HUMAN, UnitKind::Warrior, 18, 24);
        assert!(game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
        let city = game.cities.iter_mut().find(|city| city.owner == 1).unwrap();
        city.owner = 2;
        game.spawn_unit(1, UnitKind::Warrior, 17, 23);
        assert!(!game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
    }

    #[test]
    fn stealth_needs_detection_and_cargo_stays_hidden_even_from_allies() {
        let mut game = observers();
        let id = game.spawn_unit(HUMAN, UnitKind::Submarine, 22, 24);
        assert!(!game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
        game.spawn_unit(1, UnitKind::Destroyer, 21, 23);
        assert!(game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
        let transport = game.spawn_unit(HUMAN, UnitKind::Transport, 22, 24);
        game.units
            .iter_mut()
            .find(|u| u.id == id)
            .unwrap()
            .transport = Some(transport);
        assert!(!game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
        // Civ III alliances share no sight.
        game.sign_pact(HUMAN, 1, Pact::Peace);
        game.ally_for_test(HUMAN, 1);
        assert!(!game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
    }

    #[test]
    fn source_city_concealment_precedes_even_own_unit_exemption() {
        let mut game = observers();
        let id = game.spawn_unit(1, UnitKind::Warrior, 8, 24);
        // common/player.c checks city visibility before its allied-unit return.
        assert!(!game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
        // An alliance opens no foreign city to view.
        game.sign_pact(HUMAN, 1, Pact::Peace);
        game.ally_for_test(HUMAN, 1);
        assert!(!game.unit_visible_to(1, game.unit_by_id(id).unwrap()));
    }
}
