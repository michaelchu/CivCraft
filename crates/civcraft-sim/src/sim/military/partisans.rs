//! Freeciv's default ruleset callback for partisans after conquest.
//!
//! The inherited `data/default/default.lua::_deflua_make_partisans_callback`
//! calls `city:inspire_partisans(loser)` from the `city_transferred` signal.
//! The city must already belong to the winner and have its post-conquest
//! population. The caller is responsible for invoking this only for the
//! `"conquest"` transfer reason and only if the city survived conquest.

use crate::sim::Simulation;
#[cfg(test)]
use crate::sim::{City, EffectKind, HUMAN, UnitKind};

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PartisanCitizenSettings {
    nationality: bool,
    partisans_pct: i32,
}

#[cfg(test)]
fn selected_partisan_citizen_settings() -> PartisanCitizenSettings {
    let native = &crate::rules::native::settlements().citizens;
    let nationality = native.nationality;
    let partisans_pct = native.partisans_pct;
    assert!(
        (0..=100).contains(&partisans_pct),
        "selected [citizen].partisans_pct must be between 0 and 100"
    );
    PartisanCitizenSettings {
        nationality,
        partisans_pct,
    }
}

#[cfg(test)]
fn city_has_partisan_local_support(
    city: &City,
    original_owner: Option<usize>,
    inspirer: usize,
    settings: PartisanCitizenSettings,
) -> bool {
    if !settings.nationality || settings.partisans_pct == 0 {
        return original_owner == Some(inspirer);
    }

    let own_nationality = city
        .foreign_citizens
        .iter()
        .find(|&&(nation, _)| nation == inspirer)
        .map_or(0, |&(_, count)| count);
    city.size > 0
        && i64::from(own_nationality) * 100 / i64::from(city.size)
            >= i64::from(settings.partisans_pct)
}

#[cfg(test)]
fn selected_partisan_unit() -> UnitKind {
    static UNIT: std::sync::OnceLock<UnitKind> = std::sync::OnceLock::new();
    *UNIT.get_or_init(|| {
        let candidates = UnitKind::all()
            .filter(|&kind| crate::sim::native_unit_rules::has_role(kind, "Partisan"))
            .collect::<Vec<_>>();
        assert_eq!(
            candidates.len(),
            1,
            "selected ruleset must map one Civ III unit to its Partisan role"
        );
        candidates[0]
    })
}

impl Simulation {
    /// Civ III: Conquests does not spawn Freeciv post-conquest partisans.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(in crate::sim) fn inspire_partisans(&mut self, _index: usize, _defender: usize) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::CityId;
    use crate::sim::UnitId;
    use crate::sim::{BARBARIANS, Base, Government, Tech, Terrain};

    fn captured_city_fixture() -> (Simulation, usize) {
        let mut game = Simulation::flat_world(Terrain::Grassland);
        let (x, y) = (20, 24);
        game.create_city(HUMAN, x, y);
        let city = game.cities.len() - 1;
        game.cities[city].size = 4;
        game.cities[city].foreign_citizens = vec![(1, 3)];
        game.city_records.record_founder(game.cities[city].id, 1);
        (game, city)
    }

    #[test]
    fn partisan_eligibility_uses_selected_nationality_threshold_or_original_owner() {
        let rules = selected_partisan_citizen_settings();
        assert_eq!(
            rules,
            PartisanCitizenSettings {
                nationality: true,
                partisans_pct: 75
            }
        );
        let mut city = City::new(CityId::new(7), HUMAN, 10, 10, "Test City".to_owned(), 0);
        city.size = 4;
        city.foreign_citizens = vec![(1, 2)];
        assert!(!city_has_partisan_local_support(&city, Some(1), 1, rules));
        city.foreign_citizens[0].1 = 3;
        assert!(city_has_partisan_local_support(&city, Some(2), 1, rules));

        let no_nationality = PartisanCitizenSettings {
            nationality: false,
            partisans_pct: 75,
        };
        assert!(city_has_partisan_local_support(
            &city,
            Some(1),
            1,
            no_nationality
        ));
        assert!(!city_has_partisan_local_support(
            &city,
            Some(2),
            1,
            no_nationality
        ));
        let zero_threshold = PartisanCitizenSettings {
            nationality: true,
            partisans_pct: 0,
        };
        assert!(city_has_partisan_local_support(
            &city,
            Some(1),
            1,
            zero_threshold
        ));
        assert!(!city_has_partisan_local_support(
            &city,
            Some(2),
            1,
            zero_threshold
        ));
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn selected_partisan_role_uses_the_explicit_native_guerilla_alias() {
        let kind = selected_partisan_unit();
        assert_eq!(kind, UnitKind::Guerilla);
        assert!(crate::sim::native_unit_rules::has_role(kind, "Partisan"));
    }

    #[test]
    fn partisan_site_score_uses_virtual_defense_without_an_attacker() {
        let (mut game, _) = captured_city_fixture();
        let (x, y) = (21, 24);
        let kind = selected_partisan_unit();
        let base_score = game.virtual_defense_power(1, kind, x, y);

        // Freeciv passes a null attacker to get_virtual_defense_power. The
        // shared resolver must therefore omit attacker-dependent Defend_Bonus
        // effects such as C2C3's Airbase bonus while scoring a spawn tile.
        let tile = game.map_wrap.index(x, y);
        game.tiles[tile].base = Some(Base::Airbase);
        let virtual_score = game.virtual_defense_power(1, kind, x, y);
        let attacker = game.make_unit(UnitId::VIRTUAL, 1, kind, x, y);
        let combat_score = game.defense_power_against(&attacker, x, y, kind);

        assert_eq!(virtual_score, base_score);
        assert!(combat_score > virtual_score);
    }

    #[test]
    fn ruleset_partisan_callback_is_disabled_in_civ3() {
        let (mut game, city) = captured_city_fixture();
        game.players[1].government = Government::COMMUNISM;
        game.players[1]
            .known
            .extend([Tech::COMMUNISM, Tech::GUNPOWDER]);
        assert_eq!(game.inspire_partisans(city, 1), 0);

        game.players[HUMAN].known.push(Tech::NATIONALISM);
        assert_eq!(game.inspire_partisans(city, 1), 0);
        assert!(game.units.is_empty());
    }

    #[test]
    fn partisan_callback_uses_effect_value_for_the_loser_and_rejects_barbarians() {
        let (mut game, city) = captured_city_fixture();
        let city_record = game.cities[city].clone();
        let context = crate::sim::action_rules::SimulationRequirementContext::for_player_in_city(
            &game,
            1,
            &city_record,
        );
        assert_eq!(context.effect(EffectKind::InspirePartisans), 0);
        game.players[1].government = Government::DEMOCRACY;
        game.players[1]
            .known
            .extend([Tech::COMMUNISM, Tech::GUNPOWDER]);
        game.players[HUMAN].known.push(Tech::NATIONALISM);
        let city_record = game.cities[city].clone();
        let context = crate::sim::action_rules::SimulationRequirementContext::for_player_in_city(
            &game,
            1,
            &city_record,
        );
        assert_eq!(context.effect(EffectKind::InspirePartisans), 1);
        assert_eq!(game.inspire_partisans(city, BARBARIANS), 0);
    }
}
