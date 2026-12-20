//! How many of each strategic resource a map gets, from the Conquests GOOD
//! ratios and TERR masks.
use crate::world::{Resource, Terrain};

pub(super) const RATIOS: [(Resource, usize); 8] = [
    (Resource::Horses, 160),
    (Resource::Iron, 160),
    (Resource::Saltpeter, 120),
    (Resource::Coal, 120),
    (Resource::Oil, 120),
    (Resource::Rubber, 120),
    (Resource::Aluminum, 120),
    (Resource::Uranium, 100),
];

/// Count compatible BIQ terrain records once each, independently of how
/// many tiles of each kind the generated map happens to contain.
pub(super) fn terrain_weight(resource: Resource) -> usize {
    Terrain::ALL
        .into_iter()
        .filter(|t| {
            !matches!(
                t,
                Terrain::GrasslandShield | Terrain::Lake | Terrain::Glacier
            )
        })
        .filter(|t| t.resource_options().contains(&resource))
        .map(|t| if t.is_water() { 5 } else { 1 })
        .sum()
}

pub(super) fn appearance_target(players: usize, ratio: usize, weight: usize) -> usize {
    // Conquests 0x60274d–0x602827 truncates *before* the habitat adjustment.
    let base = players * ratio / 100;
    match weight {
        0 => 0,
        1 => (base / 2).max(1),
        2 | 3 => (base * 3 / 4).max(1),
        _ => base.max(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_uses_catalog_habitats_and_truncates_before_the_discount() {
        assert_eq!(
            RATIOS.map(|(r, _)| terrain_weight(r)),
            [3, 2, 3, 3, 3, 3, 2, 2]
        );
        // Six civilizations: 9.6 becomes 9, then 6.75 becomes 6.
        assert_eq!(appearance_target(6, 160, 2), 6);
        assert_eq!(appearance_target(8, 160, 0), 0);
        assert_eq!(appearance_target(8, 160, 1), 6);
        assert_eq!(appearance_target(8, 160, 3), 9);
        assert_eq!(appearance_target(8, 160, 4), 12);
        assert_eq!(appearance_target(1, 50, 1), 1);
        assert_eq!(appearance_target(1, 50, 2), 1);
        assert_eq!(appearance_target(1, 50, 5), 2);
    }
}
