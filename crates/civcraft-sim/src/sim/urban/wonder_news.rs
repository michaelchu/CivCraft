//! Great wonders as news, in Civ III's words: a rival begins one
//! (`SUMMARY_TRAVELERS_REPORT`) or completes one (`WONDERPRODUCE`), and our
//! city building the same wonder is switched to another (`WONDERCHANGE`).

use crate::rules::{Building, Genus};
use crate::sim::{BARBARIANS, CityId, Production, Simulation};

impl Simulation {
    /// After `owner` completes `wonder` in `city_id`: the viewer hears of a
    /// rival's, and every other city building it, short of a computer
    /// seat's, whose brain chooses again on its own turn, is switched to
    /// another great wonder.
    pub(in crate::sim) fn wonder_completed(
        &mut self,
        city_id: CityId,
        owner: usize,
        wonder: Building,
    ) {
        let name = wonder.data().name.to_owned();
        if !self.is_viewer(owner)
            && let Some(city) = self.city_by_id(city_id)
        {
            let (city, adjective) = (city.name.clone(), self.civilization_adjective(owner));
            self.add_event(format!(
                "We have information that the {adjective} city of {city} has completed {name}."
            ));
            self.in_script_words(
                "WONDERPRODUCE",
                &[
                    ("$CITY0", city),
                    ("$CIVADJ1", adjective),
                    ("$LINK0", name.clone()),
                ],
            );
        }
        let building = Production::Building(wonder);
        let racing: Vec<usize> = (0..self.cities.len())
            .filter(|&index| {
                let city = &self.cities[index];
                city.id != city_id
                    && city.production == building
                    && !self.is_computer_controlled(city.owner)
            })
            .collect();
        for index in racing {
            let city = &self.cities[index];
            let other = Building::all()
                .filter(|other| other.data().genus == Genus::GreatWonder)
                .map(Production::Building)
                .find(|&other| self.can_change_production(city, other));
            let (id, owner, city_name) = (city.id, city.owner, city.name.clone());
            let next = other.unwrap_or_else(|| self.replacement_production(owner, id));
            self.cities[index].production = next;
            if self.is_viewer(owner) {
                self.add_event(format!(
                    "Because {city_name} can no longer work on {name}, production has been switched to {}.",
                    next.name()
                ));
                self.in_script_words(
                    "WONDERCHANGE",
                    &[
                        ("$CITY0", city_name),
                        ("$LINK0", name.clone()),
                        ("$LINK1", next.name().to_owned()),
                    ],
                );
            }
        }
    }

    /// Tells the viewer of each great wonder a rival it has met has begun
    /// since the last look.
    pub(in crate::sim) fn announce_wonders_begun(&mut self, owner: usize) {
        if owner != self.viewer() {
            return;
        }
        let building: Vec<(CityId, Building, usize)> = self
            .cities
            .iter()
            .filter(|city| city.owner != owner && city.owner != BARBARIANS)
            .filter(|city| self.viewer_knows(city.owner))
            .filter_map(|city| match city.production {
                Production::Building(wonder) if wonder.data().genus == Genus::GreatWonder => {
                    Some((city.id, wonder, city.owner))
                }
                _ => None,
            })
            .collect();
        let before = self.players[owner].wonders_heard_of.replace(
            building
                .iter()
                .map(|&(city, wonder, _)| (city, wonder))
                .collect(),
        );
        let Some(before) = before else {
            return;
        };
        for (city, wonder, builder) in building {
            if !before.contains(&(city, wonder)) {
                let noun = self.civilization_noun(builder);
                let name = wonder.data().name.to_owned();
                self.add_event(format!(
                    "Travelers report that the {noun} are building {name}."
                ));
                self.in_script_words(
                    "SUMMARY_TRAVELERS_REPORT",
                    &[("$CIVNOUN0", noun), ("$WONDER1", name)],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
