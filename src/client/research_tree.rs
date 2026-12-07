//! Card placement on the Civ III science screens, one screen per era.

use crate::rules::{Tech, TechEra};
use macroquad::prelude::*;

/// Native size of the Civ III science screens.
pub(crate) const SCREEN_SIZE: Vec2 = vec2(1024.0, 768.0);

pub(crate) const RESEARCH_AGES: [(&str, TechEra); 4] = [
    ("Ancient Times", TechEra::Ancient),
    ("Middle Ages", TechEra::MiddleAges),
    ("Industrial Age", TechEra::Industrial),
    ("Modern Times", TechEra::Modern),
];

/// Where Future Tech sits on the modern screen, which has no slot for it.
const FUTURE_POSITION: Vec2 = vec2(858.0, 270.0);

#[derive(Clone, Copy, Debug)]
pub(crate) struct TechCard {
    pub(crate) tech: Tech,
    /// Column of sizes in `techboxes.pcx`, 0 (`a`) to 3 (`d`).
    pub(crate) size: usize,
    /// Bounds in screen coordinates.
    pub(crate) rect: Rect,
}

/// Drawn width and height of each card size.
const CARD_SIZES: [Vec2; 4] = [
    vec2(100.0, 64.0),
    vec2(159.0, 70.0),
    vec2(160.0, 101.0),
    vec2(187.0, 70.0),
];

/// The most unlock icons any card shows, including the advance's own.
pub(crate) const MAX_CARD_ICONS: usize = 8;

impl TechCard {
    /// The card widened to hold `icons`, never below its painted footprint.
    /// Returns the size and its bounds in screen coordinates.
    pub(crate) fn fitted(&self, icons: usize) -> (usize, Rect) {
        let needed = match icons {
            0..=2 => 0,
            3..=4 => 1,
            5 => 3,
            _ => 2,
        };
        // Sizes by how much they hold: a, b, d, then the two-row c.
        let rank = |size: usize| [0, 1, 3, 2][size];
        let size = if rank(needed) > rank(self.size) {
            needed
        } else {
            self.size
        };
        let extent = CARD_SIZES[size];
        (
            size,
            Rect::new(self.rect.x, self.rect.y, extent.x, extent.y),
        )
    }
}

pub(crate) struct ResearchTree {
    pub(crate) cards: Vec<TechCard>,
}

impl ResearchTree {
    pub(crate) fn new() -> Self {
        let mut cards: Vec<_> = Tech::all()
            .filter(|tech| tech.is_researchable_advance())
            .map(catalog_card)
            .collect();
        cards.push(card(Tech::FUTURE, 0, FUTURE_POSITION));
        Self { cards }
    }

    #[cfg(test)]
    pub(crate) fn card(&self, tech: Tech) -> Option<&TechCard> {
        self.cards.iter().find(|card| card.tech == tech)
    }

    pub(crate) fn age(&self, tech: Tech) -> usize {
        tech.era().index()
    }

    /// The goal and everything that must be known before it.
    pub(crate) fn ancestors(&self, goal: Tech) -> Vec<Tech> {
        if goal == Tech::UNSET {
            return Vec::new();
        }
        if goal == Tech::FUTURE {
            return self.cards.iter().map(|card| card.tech).collect();
        }
        let mut found = vec![goal];
        let mut cursor = 0;
        while cursor < found.len() {
            let node = found[cursor];
            let era_gate =
                Tech::all().filter(|tech| tech.era() < node.era() && tech.is_required_for_era());
            for required in era_gate.chain(node.prerequisites().iter().copied()) {
                if !found.contains(&required) {
                    found.push(required);
                }
            }
            cursor += 1;
        }
        found
    }
}

fn card(tech: Tech, size: usize, at: Vec2) -> TechCard {
    let extent = CARD_SIZES[size];
    TechCard {
        tech,
        size,
        rect: Rect::new(at.x, at.y, extent.x, extent.y),
    }
}

fn catalog_card(tech: Tech) -> TechCard {
    let definition = crate::rules::technologies::catalog()
        .technologies
        .iter()
        .find(|definition| definition.runtime_index == tech.0);
    let Some([x, y]) = definition.and_then(|d| d.position) else {
        panic!("{} has no research screen card", tech.name());
    };
    // `card` is only given where the painted arrows need a minimum size.
    let size = match definition.and_then(|d| d.card) {
        None | Some('a') => 0,
        Some('b') => 1,
        Some('c') => 2,
        Some('d') => 3,
        Some(other) => panic!("{} has unknown card size {other}", tech.name()),
    };
    card(tech, size, vec2(x as f32, y as f32))
}

pub(super) fn shared_tree() -> &'static ResearchTree {
    static TREE: std::sync::OnceLock<ResearchTree> = std::sync::OnceLock::new();
    TREE.get_or_init(ResearchTree::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_stay_on_screen_without_overlapping() {
        let tree = ResearchTree::new();
        for (i, a) in tree.cards.iter().enumerate() {
            assert!(a.rect.right() <= SCREEN_SIZE.x && a.rect.bottom() <= SCREEN_SIZE.y);
            for b in &tree.cards[i + 1..] {
                if a.tech.era() == b.tech.era() {
                    assert!(
                        !a.rect.overlaps(&b.rect),
                        "{} overlaps {}",
                        a.tech.name(),
                        b.tech.name()
                    );
                }
            }
        }
    }
}
