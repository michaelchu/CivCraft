//! The one definition of where a fuel-limited unit refuels.
//!
//! Freeciv `server/unittools.c::is_refuel_tile` accepts an allied city or a
//! tile holding one of the class's `refuel_extras`, and `is_unit_being_refueled`
//! adds any transport. CivCraft narrows these to the recorded aircraft
//! exception (AGENTS.md "Recorded exception: aircraft"): fixed-wing aircraft
//! base in their own cities, known airfields, or their own carriers. The Civ III
//! treaty ladder gives no refuelling to allies, so "allied city" is an owned
//! city here. Which bases refuel which unit classes is ruleset data
//! (`MovementRules::campaign_base_refuels_class`), not a list of base kinds.
//!
//! Every caller that asks "can this unit refuel here" (end-of-turn fuel,
//! rebasing, PF fuel bases, AI airfield search, survival) goes through these
//! predicates.

use super::super::movement_rules::MovementRules;
use super::{Base, Simulation, Unit, UnitKind};

impl Simulation {
    /// Freeciv `tile_has_refuel_extra` over a base value: the base's extra has
    /// the `Refuel` flag and is native to the unit's class.
    pub(in crate::sim) fn base_refuels_kind(base: Option<Base>, kind: UnitKind) -> bool {
        base.is_some_and(|base| {
            MovementRules::campaign_base_refuels_class(
                base,
                MovementRules::campaign_unit_class(kind),
            )
        })
    }

    /// Freeciv `tile_has_refuel_extra(ptile, uclass)` for the live tile.
    pub(in crate::sim) fn tile_has_refuel_extra(&self, kind: UnitKind, x: i32, y: i32) -> bool {
        Self::base_refuels_kind(self.tile(x, y).base, kind)
    }

    /// The city half of `is_refuel_tile`: an owned city refuels every unit.
    pub(in crate::sim) fn refuel_city_at(&self, owner: usize, x: i32, y: i32) -> bool {
        self.city_at_cached(x, y)
            .is_some_and(|city| owner == city.owner)
    }

    /// `is_refuel_tile` for `owner`'s `kind`: an owned city, or a refuel base
    /// the owner knows about.
    pub(in crate::sim) fn refuel_site(&self, owner: usize, kind: UnitKind, x: i32, y: i32) -> bool {
        self.refuel_city_at(owner, x, y)
            || (self.tile_has_refuel_extra(kind, x, y) && self.tile(x, y).known_by[owner])
    }

    /// Whether `carrier` refuels a `passenger_kind` unit of `passenger_owner`
    /// riding on it: an owned carrier whose ruleset transport pair accepts the
    /// passenger (`ruleset_transport_pair_allowed_fail_closed`). Capacity is a
    /// separate question for callers that plan a landing.
    pub(in crate::sim) fn carrier_refuels(
        &self,
        carrier: &Unit,
        passenger_owner: usize,
        passenger_kind: UnitKind,
    ) -> bool {
        passenger_owner == carrier.owner
            && self.ruleset_transport_pair_allowed_fail_closed(carrier.kind, passenger_kind)
    }

    /// Freeciv `is_unit_being_refueled`'s transport half.
    pub(in crate::sim) fn aboard_refueling_transport(&self, unit: &Unit) -> bool {
        unit.transport.is_some_and(|id| {
            self.unit_by_id(id)
                .is_some_and(|ship| self.carrier_refuels(ship, unit.owner, unit.kind))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::unit_catalog::UnitClass;
    use super::*;
    use crate::sim::HUMAN;
    use crate::world::Terrain;

    /// The refuel set is the ruleset's: every base whose extra has `Refuel`
    /// and lists the class in `native_to` (C2C3 `[extra_airstrip]` and
    /// `[extra_airbase]`: Air, Helicopter, Missile).
    #[test]
    fn base_refuel_follows_the_extra_flag_and_native_classes() {
        for base in Base::ALL {
            let record = crate::rules::engine_rules::extra_by_name(base.extra_rule_name()).unwrap();
            for &(class, name) in &UnitClass::RULE_NAMES {
                let expected = record.has_flag(crate::rules::engine_rules::ExtraFlag::Refuel)
                    && record
                        .native_to
                        .unwrap_or_default()
                        .iter()
                        .any(|native| native.eq_ignore_ascii_case(name));
                assert_eq!(
                    MovementRules::campaign_base_refuels_class(base, class),
                    expected,
                    "{base:?} {name}"
                );
            }
        }
        assert!(
            Base::ALL
                .iter()
                .any(|&base| MovementRules::campaign_base_is_refuel_extra(base))
        );
        assert!(!MovementRules::campaign_base_is_refuel_extra(
            Base::Fortress
        ));
        assert!(Simulation::base_refuels_kind(
            Some(Base::Airstrip),
            UnitKind::Fighter
        ));
        assert!(Simulation::base_refuels_kind(
            Some(Base::Airbase),
            UnitKind::Helicopter
        ));
        assert!(!Simulation::base_refuels_kind(
            Some(Base::Airbase),
            UnitKind::Warrior
        ));
        assert!(!Simulation::base_refuels_kind(
            Some(Base::Fort),
            UnitKind::Fighter
        ));
    }

    /// Every "can refuel here" consumer agrees with `refuel_site`,
    /// `tile_has_refuel_extra` and `carrier_refuels`: the end-of-turn check,
    /// rebase targets, the AI airfield index, PF fuel bases and survival.
    /// A copy that drifts back to its own base or carrier list fails here.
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
        game.tile_mut(8, 20).base = Some(Base::Airstrip);
        game.tile_mut(8, 28).base = Some(Base::Airbase);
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
            .filter(|(_, tile)| {
                tile.base
                    .is_some_and(MovementRules::campaign_base_is_refuel_extra)
            })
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
                game.ruleset_transport_pair_allowed_fail_closed(UnitKind::Carrier, kind),
                "{kind:?} aboard a Carrier"
            );
            assert!(!game.carrier_refuels(&carrier_unit, 1, kind));
            for (x, y) in [(6, 24), (8, 20), (8, 28), (10, 24), (12, 24)] {
                assert_eq!(
                    game.refuel_site(HUMAN, kind, x, y),
                    game.refuel_city_at(HUMAN, x, y) || game.tile_has_refuel_extra(kind, x, y),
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

        // Survival uses the same refuel bases (and Freeciv's any-city rule).
        let mut bomber = unit.clone();
        bomber.kind = UnitKind::Bomber;
        for (x, y) in [(8, 20), (8, 28), (10, 24), (12, 24)] {
            assert_eq!(
                game.unit_can_survive_at_tile(&bomber, x, y),
                game.tile_has_refuel_extra(UnitKind::Bomber, x, y),
                "{x},{y}"
            );
        }

        // PF fuel bases: the owned city, both airfields and the carrier.
        let map = super::super::super::fuel_paths::FuelPaths::new(&game, &unit, true).unwrap();
        for (x, y) in [(6, 24), (8, 20), (8, 28), (16, 24)] {
            assert!(map.possible_base(&game, x, y), "PF base {x},{y}");
        }
        for (x, y) in [(10, 24), (12, 24), (18, 24)] {
            assert!(!map.possible_base(&game, x, y), "PF non-base {x},{y}");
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
            ("fuel_paths.rs", include_str!("../fuel_paths.rs")),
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
                "Airstrip | Base::Airbase",
                "Airbase | Base::Airstrip",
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
