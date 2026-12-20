//! The order every production list offers a city's choices in.

use super::super::urban::governor_production::{ProductionKind, unit_role};
use super::city::CityManagerView;
use super::{Building, Production, UnitKind};
use crate::rules::Genus;

/// The blocks of a production list, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BuildSection {
    Units,
    Improvements,
    /// Small Wonders, Great Wonders and spaceship parts.
    Wonders,
    Wealth,
}

/// Something the city could build.
#[derive(Clone, Debug)]
pub struct BuildChoice {
    pub production: Production,
    pub name: &'static str,
    pub cost: i32,
    /// The city can switch to it now.
    pub can_change: bool,
    pub can_queue: bool,
    pub section: BuildSection,
}

impl CityManagerView {
    /// Everything the city could build: units by role and then strongest
    /// first, improvements and wonders cheapest first, and Wealth last.
    pub fn build_choices(&self) -> Vec<BuildChoice> {
        let units = self
            .units
            .iter()
            .filter(|unit| unit.available)
            .map(|unit| BuildChoice {
                production: Production::Unit(unit.kind),
                name: unit.kind.name(),
                cost: unit.cost,
                can_change: unit.can_change,
                can_queue: unit.can_queue,
                section: BuildSection::Units,
            });
        let buildings = self
            .buildings
            .iter()
            .filter(|item| !item.built && item.blocker.is_none())
            .map(|item| BuildChoice {
                production: Production::Building(item.building),
                name: item.name,
                cost: item.cost,
                can_change: item.can_change,
                can_queue: item.can_queue,
                section: building_place(item.building).0,
            });
        let mut choices: Vec<_> = units.chain(buildings).collect();
        choices.sort_by_key(sort_key);
        choices
    }
}

/// Section, place within it, then strength (strongest first) or cost, then name.
fn sort_key(choice: &BuildChoice) -> (BuildSection, u8, i32, &'static str) {
    let (place, weight) = match choice.production {
        Production::Unit(kind) => {
            let (place, strength) = unit_place(kind);
            (place, -strength)
        }
        Production::Building(building) => (building_place(building).1, choice.cost),
    };
    (choice.section, place, weight, choice.name)
}

fn building_place(building: Building) -> (BuildSection, u8) {
    match building.data().genus {
        Genus::Improvement => (BuildSection::Improvements, 0),
        Genus::SmallWonder => (BuildSection::Wonders, 0),
        Genus::GreatWonder => (BuildSection::Wonders, 1),
        Genus::Special => (BuildSection::Wonders, 2),
        Genus::Convert => (BuildSection::Wealth, 0),
    }
}

/// A unit's place among units, and its strength in that role.
fn unit_place(kind: UnitKind) -> (u8, i32) {
    use ProductionKind as Role;
    if let Some((role, strength)) = unit_role(kind) {
        let place = match role {
            Role::Settlers => 0,
            Role::Workers => 1,
            Role::Exploration => 2,
            Role::Defense => 3,
            Role::Offense => 4,
            Role::Artillery => 5,
            Role::Naval => 7,
            Role::Air => 8,
            _ => 6,
        };
        return (place, strength);
    }
    let stats = kind.stats();
    let place = if kind.is_nuclear_weapon() {
        10
    } else if kind.is_missile() {
        9
    } else {
        6
    };
    (
        place,
        stats.attack + stats.defense + kind.bombard_strength(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::super::{HUMAN, Simulation};
    use super::*;

    /// The review city, which knows every advance, so most things are offered.
    fn choices() -> Vec<BuildChoice> {
        let mut sim = Simulation::new(crate::test_support::seeded_map());
        let city = crate::sim::ui_review::ReviewFixture::new(&mut sim)
            .fixture()
            .0;
        assert_eq!(sim.city(city).unwrap().owner, HUMAN);
        sim.city_manager_view(city).unwrap().build_choices()
    }

    #[test]
    fn sections_run_units_improvements_wonders_then_wealth_alone_at_the_end() {
        let choices = choices();
        assert!(choices.is_sorted_by_key(|choice| choice.section));
        for section in [
            BuildSection::Units,
            BuildSection::Improvements,
            BuildSection::Wonders,
        ] {
            assert!(choices.iter().any(|choice| choice.section == section));
        }
        let wealth = Production::Building(Building::COINAGE);
        assert_eq!(choices.last().unwrap().production, wealth);
        let sections = choices.iter().filter(|c| c.section == BuildSection::Wealth);
        assert_eq!(sections.count(), 1);
    }

    #[test]
    fn improvements_go_cheapest_first_and_small_wonders_before_great() {
        let choices = choices();
        let costs = |genus: Genus| -> Vec<(usize, i32)> {
            choices
                .iter()
                .enumerate()
                .filter(|(_, choice)| {
                    matches!(choice.production, Production::Building(b) if b.data().genus == genus)
                })
                .map(|(index, choice)| (index, choice.cost))
                .collect()
        };
        for genus in [Genus::Improvement, Genus::SmallWonder, Genus::GreatWonder] {
            assert!(
                costs(genus).is_sorted_by_key(|&(_, cost)| cost),
                "{genus:?}"
            );
        }
        if let (Some(small), Some(great)) = (
            costs(Genus::SmallWonder).last(),
            costs(Genus::GreatWonder).first(),
        ) {
            assert!(small.0 < great.0);
        }
    }

    #[test]
    fn units_go_by_role_then_strongest_first() {
        let place = |kind| unit_place(kind).0;
        let order = [
            UnitKind::Settler,
            UnitKind::Worker,
            UnitKind::Scout,
            UnitKind::Spearman,
            UnitKind::Swordsman,
            UnitKind::Catapult,
            UnitKind::Army,
            UnitKind::Galley,
            UnitKind::Fighter,
            UnitKind::CruiseMissile,
            UnitKind::ICBM,
        ];
        assert!(order.map(place).is_sorted_by(|a, b| a < b));
        assert!(unit_place(UnitKind::Infantry).1 > unit_place(UnitKind::Spearman).1);

        let units: Vec<_> = choices()
            .into_iter()
            .filter(|choice| choice.section == BuildSection::Units)
            .collect();
        assert!(units.is_sorted_by_key(|choice| {
            let Production::Unit(kind) = choice.production else {
                unreachable!()
            };
            let (place, strength) = unit_place(kind);
            (place, -strength)
        }));
    }
}
