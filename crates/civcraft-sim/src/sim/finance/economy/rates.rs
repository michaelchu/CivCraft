//! Slider shares are percentages. Allocated trade is an amount after rounding.
use crate::sim::{Simulation, TradeShare};

/// A complete science, tax and luxury split in ten-percent steps.
/// The government cap and revolution lock are checked at the point of use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EconomicRates([i32; 3]);

impl EconomicRates {
    pub fn new(science: i32, tax: i32, luxury: i32) -> Option<Self> {
        let shares = [science, tax, luxury];
        // Bound the components before adding untrusted command values.
        (shares.iter().all(|n| (0..=100).contains(n) && n % 10 == 0)
            && shares.iter().sum::<i32>() == 100)
            .then_some(Self(shares))
    }

    pub fn from_tax_and_luxury(tax: i32, luxury: i32) -> Option<Self> {
        Self::new(100_i32.checked_sub(tax)?.checked_sub(luxury)?, tax, luxury)
    }

    pub fn from_array([science, tax, luxury]: [i32; 3]) -> Option<Self> {
        Self::new(science, tax, luxury)
    }

    pub fn within_cap(self, max: i32) -> bool {
        self.0.iter().all(|&share| share <= max)
    }
    pub fn science(self) -> i32 {
        self.0[TradeShare::Science]
    }
    pub fn tax(self) -> i32 {
        self.0[TradeShare::Tax]
    }
    pub fn luxury(self) -> i32 {
        self.0[TradeShare::Lux]
    }
    pub fn as_array(self) -> [i32; 3] {
        self.0
    }

    /// Splits one city's commerce as city accounting does.
    pub fn allocate(self, trade: i32) -> Option<TradeAllocation> {
        if !(0..=i32::MAX / 100).contains(&trade) {
            return None;
        }
        let [science, tax, luxury] = Simulation::distribute_trade(trade, self.0);
        Some(TradeAllocation {
            science,
            tax,
            luxury,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeAllocation {
    pub science: i32,
    pub tax: i32,
    pub luxury: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn science_and_luxury_round_to_the_nearest_and_gold_takes_the_rest() {
        // Conquests `0x4b77ec`, as [science, tax, luxury].
        let split = Simulation::distribute_trade;
        assert_eq!(split(3, [50, 50, 0]), [2, 1, 0]);
        assert_eq!(split(7, [60, 40, 0]), [4, 3, 0]);
        assert_eq!(split(4, [10, 90, 0]), [0, 4, 0]);
        // Science comes first when both round up past the whole.
        assert_eq!(split(5, [50, 0, 50]), [3, 0, 2]);
        assert_eq!(split(0, [50, 0, 50]), [0, 0, 0]);
    }

    #[test]
    fn economic_rates_cover_every_split_and_preserve_trade_rounding() {
        let mut valid = 0;
        for science in (0..=100).step_by(10) {
            for tax in (0..=100).step_by(10) {
                for luxury in (0..=100).step_by(10) {
                    let shares = [science, tax, luxury];
                    let rates = EconomicRates::from_array(shares);
                    assert_eq!(rates.is_some(), science + tax + luxury == 100);
                    let Some(rates) = rates else { continue };
                    valid += 1;
                    assert_eq!(rates.as_array(), shares);
                    assert_eq!(EconomicRates::from_tax_and_luxury(tax, luxury), Some(rates));
                    assert_eq!(rates.within_cap(60), shares.iter().all(|&n| n <= 60));
                    for trade in [0, 1, 3, 7, 19, i32::MAX / 100] {
                        let out = rates.allocate(trade).unwrap();
                        assert_eq!(
                            [out.science, out.tax, out.luxury],
                            Simulation::distribute_trade(trade, shares)
                        );
                    }
                }
            }
        }
        assert_eq!(valid, 66);
        for invalid in [
            [i32::MAX; 3],
            [i32::MIN, 0, 100],
            [-10, 100, 10],
            [5, 5, 90],
        ] {
            assert!(EconomicRates::from_array(invalid).is_none());
        }
        assert!(EconomicRates::from_tax_and_luxury(i32::MIN, i32::MAX).is_none());
    }
}
