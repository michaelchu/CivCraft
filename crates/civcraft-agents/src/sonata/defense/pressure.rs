//! Reuse the assault walk for concentrated attacks against our cities.
//! Only the strongest twelve attackers and eight defenders enter the
//! quadratic walk. The ordinary threat estimate still counts every unit.
use super::{Building, OwnCity, OwnUnit, SeatView, SeenUnit, odds, wrapped_distance};
use std::cmp::Reverse;

pub(super) fn adjustment(
    view: &SeatView<'_>,
    city: &OwnCity,
    defenders: &[&OwnUnit],
    mut wave: Vec<(&SeenUnit, f64)>,
    guns: &[&SeenUnit],
) -> f64 {
    if wave.len() < 3 || defenders.is_empty() {
        return 0.;
    }
    wave.sort_by_key(|(u, _)| (Reverse(u.hp * u.kind.stats().attack), u.id));
    wave.truncate(12);
    let mut guards = defenders.to_vec();
    guards.sort_by_key(|u| (Reverse(u.hp * u.kind.stats().defense), u.id));
    guards.truncate(8);
    // Enemy weapons cannot use the own-unit bombard API. Estimate expected
    // damage from visible in-range firepower, spread over the garrison.
    // Allow for a wall absorbing the first volley. Keep at least one HP.
    let defense = f64::from(guards[0].kind.stats().defense.max(1));
    let mut hits = 0.;
    for gun in guns {
        let stats = gun.kind.stats();
        if wrapped_distance(view, (gun.x, gun.y), (city.x, city.y)) <= stats.bombard_range {
            let attack = f64::from(stats.bombard);
            hits += f64::from(stats.rate_of_fire.max(1)) * attack / (attack + defense);
        }
    }
    if hits > 0.
        && view
            .city_details(city.id)
            .is_some_and(|d| d.buildings.contains(&Building::CITY_WALLS))
    {
        hits = (hits - 1.).max(0.);
    }
    let damage = hits / defenders.len() as f64;
    let starts = guards
        .iter()
        .map(|u| soften(u.hp, damage))
        .collect::<Vec<_>>();
    // Cache each matchup. The walk can revisit it through many HP states.
    let fights = wave
        .iter()
        .map(|(a, _)| {
            guards
                .iter()
                .map(|d| {
                    view.combat_odds(a.id, d.id).map_or_else(
                        || odds::Fight {
                            attack: f64::from(a.kind.stats().attack),
                            defence: f64::from(d.kind.stats().defense),
                            attacker_hp: a.hp,
                        },
                        |f| odds::Fight {
                            attack: f64::from(f.attack),
                            defence: f64::from(f.defense),
                            attacker_hp: f.attacker_hp,
                        },
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let order = (0..wave.len()).collect::<Vec<_>>();
    let kills = odds::assault(&order, &starts, |a, d| fights[a][d]).kills;
    // Add only attrition beyond what independent duels already predict.
    // Limit the extra claim on the regional reserve to two defenders.
    (kills - wave.iter().map(|(_, chance)| *chance).sum::<f64>()).clamp(0., 2.)
}

fn soften(hp: i32, damage: f64) -> Vec<f64> {
    odds::softened_hp(hp, damage.min(f64::from((hp - 1).max(0))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn siege_and_repeated_assault_raise_the_loss_estimate() {
        let duel = odds::p_win(2., 4., 3, 4);
        let losses = |damage| {
            odds::assault(&[0, 1, 2], &[soften(4, damage)], |_, _| odds::Fight {
                attack: 2.,
                defence: 4.,
                attacker_hp: 3,
            })
            .kills
        };
        assert!(losses(0.) > 3. * duel);
        assert!(losses(1.) > losses(0.));
        assert_eq!(soften(4, 20.), soften(4, 3.));
    }
}
