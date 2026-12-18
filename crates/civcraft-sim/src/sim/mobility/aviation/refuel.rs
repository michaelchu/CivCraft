//! Conquests aircraft operate from owned cities, Airfields and compatible carriers.
use super::{Base, Simulation, Unit, UnitKind};

impl Simulation {
    pub(in crate::sim) fn is_airfield(base: Base) -> bool {
        base == Base::Airfield
    }

    pub(in crate::sim) fn base_refuels_kind(base: Option<Base>, kind: UnitKind) -> bool {
        kind.is_air_domain() && base.is_some_and(Self::is_airfield)
    }

    pub(in crate::sim) fn airfield_for(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        Self::base_refuels_kind(self.tile(x, y).base, kind)
    }

    pub(in crate::sim) fn refuel_city_at(&self, owner: usize, x: i32, y: i32) -> bool {
        self.city_at_cached(x, y)
            .is_some_and(|city| owner == city.owner)
    }

    /// `is_refuel_tile` for `owner`'s `kind`: an owned city or Airfield. The
    /// Civilopedia makes an Airfield "solely useable" by its owner.
    pub(in crate::sim) fn refuel_site(&self, owner: usize, kind: UnitKind, x: i32, y: i32) -> bool {
        self.refuel_city_at(owner, x, y)
            || (self.airfield_for(kind, x, y) && self.structure_owner(x, y) == Some(owner))
    }

    /// Whether `carrier` refuels a `passenger_kind` unit of `passenger_owner`
    /// riding on it: an owned carrier whose ruleset transport pair accepts the
    /// passenger (`UnitKind::can_carry`). Capacity is a
    /// separate question for callers that plan a landing.
    pub(in crate::sim) fn carrier_refuels(
        &self,
        carrier: &Unit,
        passenger_owner: usize,
        passenger_kind: UnitKind,
    ) -> bool {
        passenger_owner == carrier.owner && carrier.kind.can_carry(passenger_kind)
    }

    /// A carrier must belong to the aircraft owner and accept its type.
    pub(in crate::sim) fn aboard_refueling_transport(&self, unit: &Unit) -> bool {
        unit.transport.is_some_and(|id| {
            self.unit_by_id(id)
                .is_some_and(|ship| self.carrier_refuels(ship, unit.owner, unit.kind))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    use crate::world::Terrain;

    #[test]
    fn airfields_host_air_domain_units_only() {
        for base in Base::ALL {
            for kind in UnitKind::all() {
                assert_eq!(
                    Simulation::base_refuels_kind(Some(base), kind),
                    base == Base::Airfield && kind.is_air_domain()
                );
            }
        }
        assert!(Simulation::base_refuels_kind(
            Some(Base::Airfield),
            UnitKind::Fighter
        ));
        assert!(Simulation::base_refuels_kind(
            Some(Base::Airfield),
            UnitKind::Helicopter
        ));
        assert!(!Simulation::base_refuels_kind(
            Some(Base::Airfield),
            UnitKind::Warrior
        ));
        assert!(!Simulation::base_refuels_kind(
            Some(Base::Fortress),
            UnitKind::Fighter
        ));
    }

    /// Rebase targets, the AI airfield index and survival agree.
    #[test]
    fn refuel_consumers_share_one_definition() {
        let mut game = crate::sim::Simulation::new(crate::test_support::seeded_map());
        game.units.clear();
        game.cities.clear();
        game.flatten_terrain(Terrain::Grassland);
        for x in 14..22 {
            for y in 18..30 {
                game.tile_mut(x, y).terrain = Terrain::Sea;
            }
        }
        game.create_city(HUMAN, 6, 24);
        game.place_structure(Base::Airfield, HUMAN, (8, 20));
        game.place_structure(Base::Airfield, HUMAN, (8, 28));
        game.tile_mut(10, 24).base = Some(Base::Fortress);
        for (x, y) in [(8, 20), (8, 28), (10, 24), (16, 24), (18, 24)] {
            game.tile_mut(x, y).known_by.set(HUMAN, true);
        }
        let carrier = game.spawn_unit(HUMAN, UnitKind::Carrier, 16, 24);
        let transport = game.spawn_unit(HUMAN, UnitKind::Transport, 18, 24);
        let fighter = game.spawn_unit(HUMAN, UnitKind::Fighter, 6, 24);

        let index = game
            .ai
            .planning
            .airfields(&game.tiles, game.map_wrap)
            .into_owned();
        let expected_index: Vec<_> = game
            .tiles
            .iter()
            .enumerate()
            .filter(|(_, tile)| tile.base.is_some_and(Simulation::is_airfield))
            .map(|(i, _)| game.map_wrap.position(i))
            .collect();
        assert_eq!(index, expected_index);
        assert!(index.contains(&(8, 20)) && index.contains(&(8, 28)));
        assert!(!index.contains(&(10, 24)));

        let carrier_unit = game.unit_by_id(carrier).unwrap().clone();
        let transport_unit = game.unit_by_id(transport).unwrap().clone();
        for kind in UnitKind::all() {
            assert_eq!(
                game.carrier_refuels(&carrier_unit, HUMAN, kind),
                UnitKind::Carrier.can_carry(kind),
                "{kind:?} aboard a Carrier"
            );
            assert!(!game.carrier_refuels(&carrier_unit, 1, kind));
            for (x, y) in [(6, 24), (8, 20), (8, 28), (10, 24), (12, 24)] {
                assert_eq!(
                    game.refuel_site(HUMAN, kind, x, y),
                    game.refuel_city_at(HUMAN, x, y) || game.airfield_for(kind, x, y),
                    "{kind:?} at {x},{y}"
                );
            }
        }
        assert!(game.carrier_refuels(&carrier_unit, HUMAN, UnitKind::Fighter));
        assert!(!game.carrier_refuels(&transport_unit, HUMAN, UnitKind::Fighter));

        // Rebase targets: the city, both airfields and the carrier, not the
        // Fortress or the troop Transport.
        let unit = game.unit_by_id(fighter).unwrap().clone();
        let bases = game.rebaseable_bases_in_range(unit.unit_id());
        for (x, y) in [(8, 20), (8, 28), (16, 24)] {
            assert!(bases.contains(&(x, y)), "rebase to {x},{y}: {bases:?}");
            assert!(game.aircraft_base_at(&unit, x, y));
        }
        assert!(!bases.contains(&(10, 24)) && !bases.contains(&(18, 24)));
        assert!(!game.aircraft_base_at(&unit, 10, 24));

        // Survival requires an owned aircraft base.
        let mut bomber = unit.clone();
        bomber.kind = UnitKind::Bomber;
        for (x, y) in [(8, 20), (8, 28), (10, 24), (12, 24)] {
            assert_eq!(
                game.unit_can_survive_at_tile(&bomber, x, y),
                game.refuel_site(HUMAN, UnitKind::Bomber, x, y),
                "{x},{y}"
            );
        }
    }

    /// The refuel consumers hold no private copy of the rule: no hardcoded
    /// airfield pair, no `Refuel` flag lookup and no carrier compatibility
    /// test of their own. A reintroduced copy fails here even while it still
    /// happens to agree with today's ruleset.
    #[test]
    fn refuel_consumers_hold_no_private_copy() {
        for (file, source) in [
            ("aviation.rs", include_str!("../aviation.rs")),
            (
                "agents/aircraft_ai.rs",
                include_str!("../../agents/aircraft_ai.rs"),
            ),
            ("aviation/bombard.rs", include_str!("bombard.rs")),
            (
                "military/combat.rs",
                include_str!("../../military/combat.rs"),
            ),
            (
                "agents/ai/planning.rs",
                include_str!("../../agents/ai/planning.rs"),
            ),
            ("pf_actions.rs", include_str!("../pf_actions.rs")),
        ] {
            for copy in [
                "== Some(Base::Airfield)",
                "\"Refuel\"",
                "can_carry(",
                "ruleset_transport_pair_allowed",
            ] {
                assert!(
                    !source.contains(copy),
                    "{file} re-derives refuel with `{copy}`"
                );
            }
        }
    }
}
