//! Vassal sight and diplomatic map knowledge.

use super::{Simulation, TreatyMap, Unit};
use crate::sim::CityId;

impl crate::sim::diplomacy::DiplomacyState {
    pub(in crate::sim) fn vision_recipients(&self, giver: usize) -> Vec<usize> {
        let mut recipients = vec![giver];
        let mut next = 0;
        while let Some(&source) = recipients.get(next) {
            if let Some(master) = self.vassal_master(source)
                && !recipients.contains(&master)
            {
                recipients.push(master);
            }
            next += 1;
        }
        recipients
    }
    pub(in crate::sim) fn vision_safe(&self, giver: usize, receiver: usize) -> bool {
        self.vision_recipients(receiver).into_iter().all(|third| {
            third == giver
                || third == receiver
                || self.allied(giver, third)
                || !self
                    .relations
                    .contains_key(&Self::relation_key(giver, third))
        })
    }
}

impl Simulation {
    /// Freeciv's server/diplhand.c shares the requester's map with the
    /// counterpart when a new City clause is added and the counterpart is not
    /// currently seeing the city center.
    pub(in crate::sim) fn share_treaty_city_map(&mut self, other: usize, city_id: CityId) -> bool {
        if !self.computer_answers_for(other) || !self.can_negotiate(other) {
            return false;
        }
        let receiver = other;
        let Some(city) = self.cities.iter().find(|city| city.id == city_id).cloned() else {
            return false;
        };
        if !self
            .treaty_trade_cities(city.owner, self.actor())
            .contains(&city_id)
            && !self
                .treaty_trade_cities(city.owner, other)
                .contains(&city_id)
        {
            return false;
        }
        if self.has_main_sight_at(receiver, city.x, city.y) {
            return true;
        }

        // C2C3's init_city_radius_sq is 5. city_work_radius_sq adds any
        // City_Radius_Sq effect and applies the ruleset's legal bounds.
        // In Freeciv's ISO|HEX topology, map_vector_to_sq_distance uses the
        // squared real distance; the integer radius is therefore floor(sqrt).
        let radius_sq = self.city_work_radius_sq(&city).max(0);
        let radius = (radius_sq as f64).sqrt().floor() as i32;
        let scope: std::collections::BTreeSet<_> = self
            .map_wrap
            .square_radius_in_source_order(city.x, city.y, radius)
            .into_iter()
            .map(|(x, y)| self.map_wrap.index(x, y))
            .collect();
        // Freeciv uses the packet sender's private map for a city clause.
        for recipient in self.diplomacy.vision_recipients(receiver) {
            self.transfer_map_observations(self.actor(), recipient, TreatyMap::World, |index| {
                scope.contains(&index)
            });
        }
        true
    }

    pub(in crate::sim) fn transfer_treaty_map(
        &mut self,
        giver: usize,
        receiver: usize,
        map: TreatyMap,
    ) {
        for recipient in self.diplomacy.vision_recipients(receiver) {
            self.transfer_map_observations(giver, recipient, map, |_| true);
        }
    }

    pub(crate) fn unit_visible_to_viewer(&self, unit: &Unit) -> bool {
        self.unit_visible_to_seat(self.viewer(), unit)
    }

    /// Whether `seat`'s map shows this unit: its own units always, others
    /// under its current sight (city defenders included) unless carried or,
    /// on a stealth layer, undetected.
    pub(crate) fn unit_visible_to_seat(&self, seat: usize, unit: &Unit) -> bool {
        unit.owner == seat
            || (self.seat_sees_at(seat, unit.x, unit.y)
                && unit.transport.is_none()
                && (!self.unit_vision_layer_for(unit.kind).requires_detection()
                    || self.seat_detects_stealth_at(seat, unit.x, unit.y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::HUMAN;

    #[test]
    fn territory_map_transfers_the_sellers_last_observation() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.map_snapshot_test();
    }

    #[test]
    fn added_city_clause_shares_only_requester_known_tiles_in_city_radius() {
        let mut game = crate::sim::diplomacy::war_planning_game();
        let city = game
            .cities
            .iter()
            .find(|city| city.owner == HUMAN)
            .unwrap()
            .clone();
        game.cities
            .iter_mut()
            .find(|candidate| candidate.id == city.id)
            .unwrap()
            .buildings
            .retain(|&building| {
                building != crate::rules::Building::PALACE
                    && building != crate::rules::Building::FORBIDDEN_PALACE
            });
        let radius = game
            .map_wrap
            .square_radius_in_source_order(city.x, city.y, 2);
        let inside = *radius
            .iter()
            .find(|&&(x, y)| (x, y) != (city.x, city.y))
            .unwrap();
        let outside = game.map_wrap.offset(city.x, city.y, 3, 0).unwrap();
        assert!(!radius.contains(&outside));

        for tile in &mut game.tiles {
            tile.known_by.fill(false);
        }
        for index in 0..game.tiles.len() {
            game.set_viewer_seen(index, false);
        }
        game.tile_mut(city.x, city.y).known_by.set(1, true);
        game.tile_mut(city.x, city.y).known_by.set(HUMAN, true);
        game.tile_mut(inside.0, inside.1).known_by.set(HUMAN, true);
        game.tile_mut(outside.0, outside.1)
            .known_by
            .set(HUMAN, true);
        game.tile_mut(outside.0, outside.1).known_by.set(1, false);

        assert!(game.share_treaty_city_map(1, city.id));
        assert!(game.tile(inside.0, inside.1).known_by[1]);
        assert!(!game.tile(outside.0, outside.1).known_by[1]);
    }
}
