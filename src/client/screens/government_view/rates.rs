//! How dragging the science or luxury slider shares out trade.

/// Where the treasury's share sits among the rates: science, tax, luxury.
const TREASURY: usize = 1;

/// Moves the slider `rates[index]` toward `target` in steps of ten, keeping the
/// total at 100 and every share within `0..=max`. As in Civ III, the treasury
/// gets whatever the two sliders leave: the other slider moves only when the
/// treasury has nothing left to give, or no room to take.
pub(in crate::client) fn rebalanced_rates(
    mut rates: [i32; 3],
    max: i32,
    index: usize,
    target: i32,
) -> [i32; 3] {
    let target = target.clamp(0, max);
    // The treasury first, then the other slider.
    let others = [TREASURY, 2 - index];
    while rates[index] < target {
        let Some(donor) = others.into_iter().find(|&other| rates[other] >= 10) else {
            break;
        };
        rates[donor] -= 10;
        rates[index] += 10;
    }
    while rates[index] > target {
        let Some(receiver) = others.into_iter().find(|&other| rates[other] + 10 <= max) else {
            break;
        };
        rates[receiver] += 10;
        rates[index] -= 10;
    }
    rates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slider_trades_with_the_treasury_and_leaves_the_other_alone() {
        assert_eq!(rebalanced_rates([50, 20, 30], 100, 0, 60), [60, 10, 30]);
        assert_eq!(rebalanced_rates([50, 20, 30], 100, 0, 10), [10, 60, 30]);
        assert_eq!(rebalanced_rates([50, 40, 10], 100, 2, 0), [50, 50, 0]);
    }

    #[test]
    fn both_sliders_can_reach_zero() {
        let rates = rebalanced_rates([60, 0, 40], 100, 0, 0);
        assert_eq!(rates, [0, 60, 40]);
        assert_eq!(rebalanced_rates(rates, 100, 2, 0), [0, 100, 0]);
    }

    #[test]
    fn an_empty_treasury_makes_the_other_slider_give_way() {
        assert_eq!(rebalanced_rates([60, 10, 30], 100, 0, 90), [90, 0, 10]);
        assert_eq!(rebalanced_rates([100, 0, 0], 100, 2, 40), [60, 0, 40]);
    }

    #[test]
    fn the_target_is_clamped_to_the_cap_and_the_total_stays_100() {
        assert_eq!(rebalanced_rates([40, 40, 20], 60, 0, 100), [60, 20, 20]);
        for index in [0, 2] {
            for target in (0..=100).step_by(10) {
                let rates = rebalanced_rates([40, 40, 20], 60, index, target);
                assert_eq!(rates.iter().sum::<i32>(), 100);
                assert!(rates.iter().all(|&rate| (0..=60).contains(&rate)));
            }
        }
    }

    #[test]
    fn a_treasury_at_its_cap_passes_the_share_to_the_other_slider() {
        assert_eq!(rebalanced_rates([30, 60, 10], 60, 0, 10), [10, 60, 30]);
    }
}
