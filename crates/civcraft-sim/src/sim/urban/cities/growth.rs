//! City growth: the food box, what stays in store, and when a city is held
//! back (Conquests `0x4b8fb0`).

use super::{Building, City, Simulation, percent_of};
use crate::sim::MapWrap;

/// The largest city: the original keeps the size in a byte (`0x4b930b`).
const MAX_CITY_SIZE: i32 = 255;

/// What turns a city's stored food into citizens, its food surplus aside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GrowthRules {
    /// The box against a human's 20, 40 and 60, in percent.
    box_percent: i32,
    granary: bool,
    /// Longevity: a second citizen each time.
    longevity: bool,
    /// The size the city cannot pass.
    pub size_limit: i32,
}

impl GrowthRules {
    /// Food a city of `size` needs to grow.
    pub fn food_box(self, size: i32) -> i32 {
        percent_of(Simulation::growth_box(size), self.box_percent)
    }

    /// Food a Granary keeps: half the box of the class of `size`.
    fn granary_food(self, size: i32) -> i32 {
        if self.granary {
            self.food_box(size) / 2
        } else {
            0
        }
    }

    /// The size and store after one turn's growth, or `None` when the box is
    /// not full or the city is held back. The box empties: what does not fit
    /// is lost.
    fn grow(self, size: i32, food: i32) -> Option<(i32, i32)> {
        if food < self.food_box(size) || size >= self.size_limit {
            return None;
        }
        Some((self.grown_size(size), self.granary_food(size)))
    }

    fn grown_size(self, size: i32) -> i32 {
        let second = self.longevity && size + 1 < self.size_limit;
        size + 1 + i32::from(second)
    }

    /// The size after `turns` with a steady food `surplus` of 0 or more.
    pub fn size_after(self, mut size: i32, mut food: i32, surplus: i32, turns: i32) -> i32 {
        for _ in 0..turns {
            food += surplus;
            if let Some(grown) = self.grow(size, food) {
                (size, food) = grown;
            }
        }
        size
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Growth {
    Unchanged,
    Grew,
    Starved,
    Destroyed,
}

impl City {
    /// Food the citizens eat each turn. Resisters eat nothing (`0x4b7500`).
    pub(crate) fn food_eaten(&self) -> i32 {
        (self.size - self.resisting()) * Simulation::citizen_food_cost()
    }

    pub(super) fn resolve_growth(
        &mut self,
        wrap: MapWrap,
        surplus: i32,
        rules: GrowthRules,
        starving_unit: bool,
        rapture_growth: bool,
    ) -> Growth {
        self.food += surplus;
        let before = self.size;
        if let Some((size, food)) = rules.grow(self.size, self.food) {
            self.size = size;
            self.food = food;
        } else if rapture_growth && self.size < rules.size_limit {
            // city_increase_size() retains the old food stock on rapture,
            // capped only by the new food box; a Granary guarantees its half.
            self.size = rules.grown_size(self.size);
            self.food = self
                .food
                .max(rules.granary_food(before))
                .min(rules.food_box(self.size));
        }
        if self.size > before {
            // Native default specialist before growth CM.
            *self.entertainers_mut() += self.size - before;
            return Growth::Grew;
        }
        if self.food >= 0 {
            self.food = self.food.min(rules.food_box(self.size));
            return Growth::Unchanged;
        }
        self.food = 0;
        if starving_unit {
            return Growth::Unchanged;
        }
        if self.size == 1 {
            return Growth::Destroyed;
        }
        self.size -= 1;
        self.remove_citizen_assignments(1, wrap);
        Growth::Starved
    }
}

impl Simulation {
    /// The food box of a human's city of `size`: 20, 40 or 60 by town, city or
    /// metropolis (conquests.biq RULE `maxCity1Size`/`maxCity2Size`). A city's
    /// own box is [`Self::city_growth_box`].
    pub fn growth_box(size: i32) -> i32 {
        if size <= 0 {
            return 0;
        }
        let settings = crate::sim::economy::ruleset::CityEconomySettings::campaign();
        let base = crate::rules::native::economy().city.granary_food(size);
        percent_of(base, settings.foodbox_percent).max(1)
    }

    /// The box of `owner`'s cities against a human's, in percent: a computer
    /// player's has the difficulty's cost factor (`0x572460`).
    fn food_box_percent(&self, owner: usize) -> i32 {
        self.ai_handicaps(owner)
            .map_or(100, |handicaps| handicaps.ai_cost_percent)
    }

    /// The food a city of `size` needs to grow under `owner`.
    pub(in crate::sim) fn food_box(&self, owner: usize, size: i32) -> i32 {
        percent_of(Self::growth_box(size), self.food_box_percent(owner))
    }

    /// The food `city` needs to grow from its current size.
    pub fn city_growth_box(&self, city: &City) -> i32 {
        self.food_box(city.owner, city.size)
    }

    pub(crate) fn growth_rules(&self, city: &City) -> GrowthRules {
        GrowthRules {
            box_percent: self.food_box_percent(city.owner),
            granary: self.city_has_granary(city),
            longevity: self.has_active_wonder(city.owner, Building::LONGEVITY),
            size_limit: self.city_size_limit(city),
        }
    }

    /// Whether `city` has a working Granary. This is the one place that says
    /// so; a granted Granary (a wonder acting as one on its continent) belongs
    /// here too.
    pub(crate) fn city_has_granary(&self, city: &City) -> bool {
        let own = city.has_building(Building::GRANARY)
            && crate::sim::unit::action_rules::selected_building_is_obsolete(
                self,
                city,
                Building::GRANARY,
                None,
            ) != Some(true);
        // conquests.biq BLDG Pyramids `gain_on_continent` = Granary: the wonder
        // acts as a Granary in each of its owner's cities on its continent.
        own || self.has_active_wonder_on_continent(city.owner, Building::PYRAMIDS, city.x, city.y)
    }

    /// The food `city` still stores after shrinking from `size_before`
    /// (`0x4c18a0`): all of it within a size class. A smaller class leaves at
    /// most half its box with a Granary, and nothing without.
    pub(in crate::sim) fn food_after_shrinking(&self, city: &City, size_before: i32) -> i32 {
        if Self::growth_box(city.size) == Self::growth_box(size_before) {
            city.food
        } else if self.city_has_granary(city) {
            city.food.min(self.city_growth_box(city) / 2)
        } else {
            0
        }
    }

    /// Civ III size limits (`0x4b8d50`): past 6 a city needs an Aqueduct or
    /// fresh water, and past 12 a Hospital or Shakespeare's Theater as well.
    pub(crate) fn city_size_limit(&self, city: &City) -> i32 {
        if !city.has_building(Building::AQUEDUCT) && !self.has_fresh_water(city.x, city.y) {
            6
        } else if !city.has_building(Building::HOSPITAL)
            && !city.has_building(Building::SHAKESPEARES_THEATER)
        {
            12
        } else {
            MAX_CITY_SIZE
        }
    }

    /// Whether a city at (`x`, `y`) never needs an Aqueduct.
    pub(in crate::sim) fn has_fresh_water(&self, x: i32, y: i32) -> bool {
        crate::world::has_fresh_water(self.map_wrap, (x, y), |x, y| Some(self.tile(x, y).into()))
    }
}
