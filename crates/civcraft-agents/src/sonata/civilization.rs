//! Own capabilities, never guesses based on a leader or civilization name.
//! Context-sensitive decisions stay with the planners that know local costs.
use super::builds::Category;
use civcraft_sim::agent_api::{CivTrait, SeatView, Tech};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Strategy {
    pub(super) agricultural: bool,
    pub(super) commercial: bool,
    pub(super) expansionist: bool,
    pub(super) industrious: bool,
    pub(super) militaristic: bool,
    pub(super) religious: bool,
    pub(super) scientific: bool,
    pub(super) seafaring: bool,
}

impl Strategy {
    pub(super) fn read(view: &SeatView<'_>) -> Self {
        view.civilization(view.seat())
            .map_or_else(Self::default, |c| Self::from_traits(&c.traits))
    }

    fn from_traits(traits: &[CivTrait]) -> Self {
        use CivTrait::*;
        Self {
            agricultural: traits.contains(&Agricultural),
            commercial: traits.contains(&Commercial),
            expansionist: traits.contains(&Expansionist),
            industrious: traits.contains(&Industrious),
            militaristic: traits.contains(&Militaristic),
            religious: traits.contains(&Religious),
            scientific: traits.contains(&Scientific),
            seafaring: traits.contains(&Seafaring),
        }
    }

    // Only weight existing positive unlock value. The real city build
    // estimate already pays the discounted price when the advance arrives.
    pub(super) fn unlock(self, category: Category, safe: bool, coastal: bool) -> f64 {
        use Category::*;
        let relevant = match category {
            Science => self.scientific && safe,
            Growth => self.agricultural && safe,
            Gold => self.commercial,
            Production => self.industrious,
            Culture | Happiness => self.religious && safe,
            Military => self.militaristic,
            Defence | Wonder => false,
        };
        let maritime = self.seafaring && coastal && matches!(category, Gold | Growth);
        if relevant || maritime { 1.12 } else { 1.0 }
    }

    /// Value reaching the era boundary without predicting the free advance.
    pub(super) fn era_steps(self, unknown: &[Tech], safe: bool) -> Vec<Tech> {
        if !self.scientific || !safe {
            return vec![];
        }
        let required = unknown.iter().copied().filter(|t| t.is_required_for_era());
        let Some(era) = required.clone().map(|t| t.era()).min() else {
            return vec![];
        };
        if !required.clone().any(|t| t.era() > era) {
            return vec![];
        }
        let steps: Vec<_> = required.filter(|t| t.era() == era).take(3).collect();
        if steps.len() <= 2 { steps } else { vec![] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_pair_is_distinct_and_order_independent() {
        let mut pairs = Vec::new();
        for (i, a) in CivTrait::ALL.into_iter().enumerate() {
            for b in CivTrait::ALL.into_iter().skip(i + 1) {
                let pair = Strategy::from_traits(&[a, b]);
                assert_eq!(pair, Strategy::from_traits(&[b, a]));
                assert!(!pairs.contains(&pair));
                pairs.push(pair);
            }
        }
        assert_eq!(pairs.len(), 28);
        assert_eq!(Strategy::from_traits(&[]), Strategy::default());
    }

    #[test]
    fn coastal_and_science_opportunities_can_disappear() {
        let s = Strategy::from_traits(&[CivTrait::Seafaring, CivTrait::Scientific]);
        assert!(s.unlock(Category::Gold, true, true) > s.unlock(Category::Gold, true, false));
        assert_eq!(s.unlock(Category::Science, false, true), 1.);
        let all: Vec<_> = Tech::all().filter(|t| t.is_required_for_era()).collect();
        let first = all.iter().map(|t| t.era()).min().unwrap();
        let last = all.iter().map(|t| t.era()).max().unwrap();
        let steps = [
            *all.iter().find(|t| t.era() == first).unwrap(),
            *all.iter().find(|t| t.era() == last).unwrap(),
        ];
        assert!(s.era_steps(&all, true).is_empty());
        assert_eq!(s.era_steps(&steps, true), steps[..1]);
        assert!(s.era_steps(&steps, false).is_empty());
        assert!(s.era_steps(&steps[1..], true).is_empty());
    }
}
