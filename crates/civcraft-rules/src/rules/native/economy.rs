//! City economy and resource yield overrides.

use super::OnceLock;

pub struct EconomyCatalog {
    pub city: NativeCityEconomy,
    pub resources: Vec<NativeResource>,
}

pub struct NativeResource {
    pub id: String,
    pub food: i32,
    pub shield: i32,
    pub trade: i32,
}

/// Who pays gold upkeep: each city, the nation, or a mix of both.
#[allow(
    dead_code,
    reason = "complete Freeciv option set; the campaign data selects Mixed"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeGoldUpkeepStyle {
    City,
    Mixed,
    Nation,
}

pub struct NativeCityEconomy {
    pub city_min_distance: i32,
    pub food_cost: i32,
    pub happy_cost: i32,
    /// Freeciv `granary_food_ini`: the food box for a city of size `n` is
    /// entry `n - 1`; sizes past the end use the last entry plus
    /// `granary_food_increment` per extra citizen. The Town, City and
    /// Metropolis steps fall after [`Self::town_max_size`] and
    /// [`Self::city_max_size`].
    pub granary_food_initial: Vec<i32>,
    pub granary_food_increment: i32,
    /// Largest Town: conquests.biq RULE `maxCity1Size` (6).
    pub town_max_size: i32,
    /// Largest City; a larger city is a Metropolis: RULE `maxCity2Size` (12).
    pub city_max_size: i32,
    pub foodbox_percent: i32,
    pub output_granularity: i32,
    pub city_center_minimum: [i32; 3],
    pub no_trade_size: i32,
    pub full_trade_size: i32,
    pub gold_upkeep_style: NativeGoldUpkeepStyle,
    pub celebrate_size_limit: i32,
}

impl NativeCityEconomy {
    /// Food needed to grow from `size`: the granary table entry for that size,
    /// before the `foodbox_percent` scaling. Zero for an empty city.
    pub fn granary_food(&self, size: i32) -> i32 {
        let Ok(size) = usize::try_from(size) else {
            return 0;
        };
        if size == 0 {
            return 0;
        }
        let table = &self.granary_food_initial;
        match table.get(size - 1) {
            Some(&food) => food,
            None => {
                let last = *table.last().expect("granary table is not empty");
                let extra = i32::try_from(size - table.len()).unwrap_or(i32::MAX);
                last.saturating_add(self.granary_food_increment.saturating_mul(extra))
            }
        }
    }
}

pub fn economy() -> &'static EconomyCatalog {
    static CATALOG: OnceLock<EconomyCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let res = |id: &str, food, shield, trade| NativeResource {
            id: id.to_owned(),
            food,
            shield,
            trade,
        };
        EconomyCatalog {
            city: NativeCityEconomy {
                city_min_distance: 3,
                food_cost: 2,
                happy_cost: 1,
                granary_food_initial: vec![20, 20, 20, 20, 20, 20, 40, 40, 40, 40, 40, 40, 60],
                granary_food_increment: 0,
                town_max_size: 6,
                city_max_size: 12,
                foodbox_percent: 100,
                output_granularity: 1,
                // Civ III: a city square yields at least one shield, in place
                // of C2C3's additive `city_shield` effect (owner decision
                // 2026-12-10, from community testing).
                city_center_minimum: [0, 1, 0],
                no_trade_size: 0,
                full_trade_size: 1,
                gold_upkeep_style: NativeGoldUpkeepStyle::Mixed,
                celebrate_size_limit: 6,
            },
            resources: vec![
                res("Gold", 0, 0, 6),
                res("Iron", 0, 3, 0),
                res("Game", 2, 1, 0),
                res("Furs", 1, 0, 3),
                res("Coal", 0, 2, 0),
                res("Fish", 2, 0, 0),
                res("Fruit", 3, 0, 1),
                res("Gems", 0, 0, 4),
                res("Buffalo", 0, 2, 0),
                res("Wheat", 2, 0, 0),
                res("Oasis", 3, 0, 0),
                res("Peat", 0, 4, 0),
                res("Pheasant", 2, 0, 0),
                res("Resources", 0, 1, 0),
                res("icy_ivory", 1, 1, 4),
                res("Silk", 0, 0, 3),
                res("Spice", 1, 0, 4),
                res("Whales", 1, 1, 0),
                res("Wine", 0, 0, 4),
                res("Oil", 0, 3, 0),
            ],
        }
    })
}
