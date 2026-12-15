//! Civ III river junctions on the staggered map grid.

use macroquad::prelude::Rect;

/// Civ III river sprite sheet cell size.
const RIVER_CELL_W: usize = 128;
/// Civ III river sprite sheet cell size.
const RIVER_CELL_H: usize = 64;

/// OpenCiv3's junction sheet uses north, east, south, and west tile states.
/// Edge bits follow Civ III's N, NE, E, SE, S, SW, W, NW order.
///
/// Uses the Civ III river sprite sheet layout.
pub(in crate::client) fn river_junction_index(
    north: u8,
    east: u8,
    south: u8,
    west: u8,
) -> Option<usize> {
    let bit = |edges: u8, direction: usize| edges & (1 << direction) != 0;
    let mut index = 0;
    if bit(north, 5) || bit(west, 1) {
        index |= 1;
    }
    if bit(east, 7) || bit(north, 3) {
        index |= 2;
    }
    if bit(west, 3) || bit(south, 7) {
        index |= 4;
    }
    if bit(south, 1) || bit(east, 5) {
        index |= 8;
    }
    let point = bit(north, 4) || bit(east, 6) || bit(west, 2) || bit(south, 0);
    (index != 0 || point).then_some(index)
}

/// A shoreline edge records the outlet. Its landward junction contains
/// the incoming channel(s), while the far end has only the shoreline arm.
/// Consume the marker here without drawing a second segment into the sea.
/// Banks are north, east, south, west, as in river_junction_index.
pub(in crate::client) fn river_cell(
    index: usize,
    water: [Option<bool>; 4],
    pass: RiverSheet,
) -> Option<usize> {
    if index == 0 {
        return None;
    }
    let mut shore: usize = 0;
    let mut inland: usize = 0;
    for (arm, a, b) in [(1, 0, 3), (2, 0, 1), (4, 2, 3), (8, 2, 1)] {
        if index & arm == 0 {
            continue;
        }
        match (water[a], water[b]) {
            (Some(false), Some(false)) => inland |= arm,
            (Some(true), Some(false)) | (Some(false), Some(true)) => {
                shore |= arm;
            }
            _ => {}
        }
    }
    if !shore.is_power_of_two() || (shore | inland) != index {
        return (pass == RiverSheet::Mountain).then_some(index);
    }
    if inland == 0 {
        return None;
    }
    // A confined shoreline or an older save may still have a fork.
    // Use its full native three-arm cell instead of stacking a bend on a fan.
    let cell = if inland.is_power_of_two() {
        inland
    } else {
        index
    };
    (pass == RiverSheet::Delta).then_some(cell)
}

/// Civ III river sprite sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::client) enum RiverSheet {
    Delta,
    Mountain,
}

/// Uses the Civ III river sprite sheet layout.
pub(in crate::client) fn river_sprite(index: usize) -> Rect {
    Rect::new(
        (index % 4 * RIVER_CELL_W) as f32,
        (index / 4 * RIVER_CELL_H) as f32,
        RIVER_CELL_W as f32,
        RIVER_CELL_H as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mirrors Civ III behavior.
    #[test]
    fn native_junction_uses_reciprocal_edge_flags() {
        assert_eq!(river_junction_index(1 << 5, 0, 0, 0), Some(1));
        assert_eq!(river_junction_index(0, 1 << 7, 0, 0), Some(2));
        assert_eq!(river_junction_index(0, 0, 0, 1 << 3), Some(4));
        assert_eq!(river_junction_index(0, 0, 1 << 1, 0), Some(8));
        assert_eq!(river_junction_index(0, 0, 0, 0), None);
        assert_eq!(river_junction_index(1 << 4, 0, 0, 0), Some(0));
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn native_river_masks_select_full_128_by_64_atlas_cells() {
        assert_eq!(river_sprite(0), Rect::new(0.0, 0.0, 128.0, 64.0));
        assert_eq!(river_sprite(3), Rect::new(384.0, 0.0, 128.0, 64.0));
        assert_eq!(river_sprite(12), Rect::new(0.0, 192.0, 128.0, 64.0));
        assert_eq!(river_sprite(15), Rect::new(384.0, 192.0, 128.0, 64.0));
    }

    #[test]
    fn shore_marks_a_single_landward_fan_in_every_direction() {
        use RiverSheet::*;
        for (incoming, exit, sea) in [(1, 8, 2), (2, 4, 3), (4, 2, 0), (8, 1, 0)] {
            let mut banks = [Some(false); 4];
            banks[sea] = Some(true);
            assert_eq!(river_cell(incoming | exit, banks, Delta), Some(incoming));
            assert_eq!(river_cell(incoming | exit, banks, Mountain), None);
            assert_eq!(river_cell(exit, banks, Delta), None);
            assert_eq!(river_cell(exit, banks, Mountain), None);
            banks[sea] = None;
            assert_eq!(river_cell(incoming | exit, banks, Delta), None);
        }
    }
    #[test]
    fn inlet_turns_follow_the_land_channel_even_when_the_marker_bends() {
        let banks = [Some(false), Some(false), Some(true), Some(false)];
        // NW channel turning SW to water. The fan starts at the NW bank.
        assert_eq!(river_cell(5, banks, RiverSheet::Delta), Some(1));
        assert_eq!(river_cell(5, banks, RiverSheet::Mountain), None);
        assert_eq!(river_cell(1, banks, RiverSheet::Delta), None);
    }

    #[test]
    fn confined_confluence_uses_one_native_three_arm_cell() {
        use RiverSheet::*;
        // West tile (55,34) has land on both southern arms and Coast north.
        let banks = [Some(true), Some(false), Some(false), Some(false)];
        assert_eq!(river_cell(14, banks, Mountain), None);
        assert_eq!(river_cell(14, banks, Delta), Some(14));
        assert_eq!(river_cell(14, [Some(false); 4], Mountain), Some(14));
        assert_eq!(river_cell(14, [Some(false); 4], Delta), None);
    }
}
