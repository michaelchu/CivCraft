//! Civ III deals that keep flowing: gold and resources per turn.
// Callers arrive task by task; removed once the stage is wired up.
#![allow(dead_code)]
use super::*;

impl Simulation {
    /// The city holding the owner's Palace.
    pub(crate) fn capital_of(&self, owner: usize) -> Option<&City> {
        self.cities_owned_by(owner)
            .find(|city| city.has_building(Building::PALACE))
    }

    /// Whether goods can travel between the two capitals.
    pub(crate) fn capitals_connected(&self, a: usize, b: usize) -> bool {
        let (Some(a), Some(b)) = (self.capital_of(a), self.capital_of(b)) else {
            return false;
        };
        let (a, b) = (a.id, b.id);
        let components = self.connected_trade_city_components();
        components.contains_key(&a) && components.get(&a) == components.get(&b)
    }

    /// Tiles of `resource` on the capital's own network.
    pub(crate) fn resource_copies(&self, owner: usize, resource: Resource) -> i32 {
        self.capital_of(owner).map_or(0, |capital| {
            self.city_resource_flood(capital)
                .into_iter()
                .find(|&(known, _)| known == resource)
                .map_or(0, |(_, copies)| copies)
        })
    }
}

#[cfg(test)]
mod tests;
