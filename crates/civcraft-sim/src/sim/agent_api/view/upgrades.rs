//! Unit upgrades as the city screen offers them to a person: the unit a
//! seat's own unit standing in one of its cities would become, and the gold
//! the game asks for it (`Simulation::paid_upgrade`).

use super::SeatView;
use crate::sim::{UnitId, UnitKind};

impl SeatView<'_> {
    /// The signature unit has a producible successor throughout our
    /// empire. A missing resource or locked queue alone is not obsolescence.
    pub fn signature_superseded(&self) -> bool {
        let Some((kind, _, _)) = self.signature_unit() else {
            return false;
        };
        let mut own = self
            .sim
            .cities
            .iter()
            .filter(|c| c.owner == self.seat)
            .peekable();
        own.peek().is_some() && own.all(|c| self.sim.production_successor(c, kind).is_some())
    }

    /// What upgrading the seat's own `unit` would give and cost now: the
    /// unit it would become and the price in gold, the same pair
    /// `Command::UpgradeUnit` must quote. `None` for another nation's unit,
    /// a unit outside the seat's cities, or one with no successor the seat
    /// can field. The treasury is not checked.
    pub fn upgrade_quote(&self, unit: UnitId) -> Option<(UnitKind, i32)> {
        let _profile = self.profile();
        let unit = self.sim.unit_by_id(unit)?;
        if unit.owner != self.seat {
            return None;
        }
        self.sim.paid_upgrade(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::super::SeatView;
    use super::super::tests::{AGENT, HOME, RIVAL, fogged_world};
    use crate::sim::{Command, Resource, Tech, Terrain, UnitKind};

    #[test]
    fn successor_must_be_unlocked_for_our_own_cities() {
        let mut sim = fogged_world();
        sim.players[AGENT].civilization_id = Some("babylon".into());
        sim.players[AGENT].known.clear();
        sim.players[RIVAL].known.push(Tech::FEUDALISM);
        assert!(!SeatView::new(&sim, AGENT).signature_superseded());
        sim.create_city(AGENT, HOME.0, HOME.1);
        assert!(!SeatView::new(&sim, AGENT).signature_superseded());
        sim.players[AGENT].known.extend(Tech::all());
        assert!(SeatView::new(&sim, AGENT).signature_superseded());
    }

    #[test]
    fn an_upgrade_is_quoted_for_own_units_in_own_cities_only() {
        let mut sim = fogged_world();
        sim.create_city(AGENT, HOME.0, HOME.1);
        let index = sim.city_index_at(HOME.0, HOME.1).unwrap();
        sim.cities[index]
            .buildings
            .push(crate::sim::Building::BARRACKS);
        sim.players[AGENT]
            .known
            .extend([Tech::BRONZE_WORKING, Tech::FEUDALISM]);
        sim.players[AGENT].gold = 500;
        let tile = sim.tile_mut(HOME.0, HOME.1);
        (tile.terrain, tile.resource) = (Terrain::Hills, Some(Resource::Iron));
        let inside = sim.spawn_unit(AGENT, UnitKind::Spearman, HOME.0, HOME.1);
        let away = sim.east_by(HOME, 2);
        let outside = sim.spawn_unit(AGENT, UnitKind::Spearman, away.0, away.1);
        let theirs = sim.spawn_unit(RIVAL, UnitKind::Spearman, HOME.0, HOME.1);
        let view = SeatView::new(&sim, AGENT);
        let quote = view.upgrade_quote(inside);
        assert_eq!(quote, sim.paid_upgrade(sim.unit_by_id(inside).unwrap()));
        let (target, price) = quote.expect("a Spearman at home can become a Pikeman");
        assert!(target.stats().defense > UnitKind::Spearman.stats().defense);
        assert!(price > 0);
        assert_eq!(view.upgrade_quote(outside), None);
        assert_eq!(view.upgrade_quote(theirs), None);
        // The quote is the one the command accepts.
        assert!(sim.apply_for(
            AGENT,
            Command::UpgradeUnit {
                unit_id: inside,
                target,
                price,
            }
        ));
        assert_eq!(sim.unit_by_id(inside).unwrap().kind, target);
        assert_eq!(sim.players[AGENT].gold, 500 - price);
    }
}
