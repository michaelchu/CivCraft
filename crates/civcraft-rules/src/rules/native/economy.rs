//! City economy settings. Resource bonuses live on world::Resource.

use super::OnceLock;

pub struct EconomyCatalog {
    pub city: NativeCityEconomy,
}

pub struct NativeCityEconomy {
    pub city_min_distance: i32,
    pub food_cost: i32,
    pub happy_cost: i32,
    /// Largest Town: conquests.biq RULE `maxCity1Size` (6).
    pub town_max_size: i32,
    /// Largest City; a larger city is a Metropolis: RULE `maxCity2Size` (12).
    pub city_max_size: i32,
    pub foodbox_percent: i32,
    pub output_granularity: i32,
    pub city_center_minimum: [i32; 3],
    pub no_trade_size: i32,
    pub full_trade_size: i32,
    pub celebrate_size_limit: i32,
}

impl NativeCityEconomy {
    /// A Town, City and Metropolis need one, two and three food boxes.
    pub fn granary_food(&self, size: i32) -> i32 {
        match size {
            ..=0 => 0,
            n if n <= self.town_max_size => 20,
            n if n <= self.city_max_size => 40,
            _ => 60,
        }
    }
}

pub fn economy() -> &'static EconomyCatalog {
    static CATALOG: OnceLock<EconomyCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        EconomyCatalog {
            city: NativeCityEconomy {
                city_min_distance: 3,
                food_cost: 2,
                happy_cost: 1,
                town_max_size: 6,
                city_max_size: 12,
                foodbox_percent: 100,
                output_granularity: 1,
                // Civ III city centres yield at least one shield (owner decision 2026-12-10).
                city_center_minimum: [0, 1, 0],
                no_trade_size: 0,
                full_trade_size: 1,
                celebrate_size_limit: 6,
            },
        }
    })
}
