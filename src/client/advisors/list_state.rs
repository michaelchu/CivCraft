//! Scroll positions and picks of the city, unit, culture and trade lists, and
//! the paging helpers those scrolled lists share.

use super::{Color, Rect, Vec2, draw_rectangle};

/// Wash over the list row under the pointer.
const HOVERED_ROW: Color = Color::new(1.0, 0.9, 0.6, 0.35);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(in crate::client) enum CitySortColumn {
    #[default]
    Founded,
    Name,
    Food,
    Shields,
    Gold,
    Maintenance,
    Science,
    Luxury,
    Culture,
    Happy,
    Population,
    Producing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::client) struct CitySort {
    pub(in crate::client) column: CitySortColumn,
    pub(in crate::client) ascending: bool,
}

impl Default for CitySort {
    fn default() -> Self {
        Self {
            column: CitySortColumn::Founded,
            ascending: true,
        }
    }
}

#[derive(Default)]
pub(in crate::client) struct ListState {
    /// First city shown in the city list.
    pub(in crate::client) city_scroll: usize,
    /// Active sort column and direction in the city list.
    pub(in crate::client) city_sort: CitySort,
    /// First rows shown on each side of the unit list.
    pub(in crate::client) unit_scroll: [usize; 2],
    /// The rival shown on the unit list's second side.
    pub(in crate::client) unit_rival: usize,
    /// Rows scrolled past in the culture list and the building panel.
    pub(in crate::client) culture_scroll: [usize; 2],
    pub(in crate::client) culture_city: Option<crate::sim::CityId>,
    pub(in crate::client) trade_scroll: [usize; 3],
}

/// The largest first row of a `len`-row list showing `rows` at a time: the
/// offset at which its last page is in view.
pub(in crate::client) fn last_first_row(len: usize, rows: usize) -> usize {
    len.saturating_sub(rows)
}

/// Steps a list's first visible row by one, toward the top when `up`, clamped
/// to `0..=last`.
pub(in crate::client) fn step_scroll(offset: &mut usize, up: bool, last: usize) {
    *offset = if up {
        offset.saturating_sub(1)
    } else {
        *offset + 1
    }
    .min(last);
}

/// The page of `items` in view: the first row shown, after clamping a stale
/// `offset` to the list's current length, and up to `rows` items numbered
/// from the top of the page.
pub(in crate::client) fn visible_page<T>(
    items: &[T],
    offset: usize,
    rows: usize,
) -> (usize, impl Iterator<Item = (usize, &T)>) {
    let first = offset.min(last_first_row(items.len(), rows));
    (first, items[first..].iter().take(rows).enumerate())
}

/// Washes a list row when the pointer is over it.
pub(in crate::client) fn highlight_hovered_row(hit: Rect, mouse: Vec2) {
    if hit.contains(mouse) {
        draw_rectangle(hit.x, hit.y, hit.w, hit.h, HOVERED_ROW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_stays_between_the_top_and_the_last_page() {
        let mut offset = 0;
        step_scroll(&mut offset, true, 3);
        assert_eq!(offset, 0);
        for _ in 0..5 {
            step_scroll(&mut offset, false, 3);
        }
        assert_eq!(offset, 3);
        // A list that shrank pulls a stale offset back to its last page.
        offset = 9;
        step_scroll(&mut offset, true, 3);
        assert_eq!(offset, 3);
    }

    #[test]
    fn a_page_clamps_a_stale_offset_and_numbers_rows_from_its_top() {
        let items = [10, 11, 12, 13, 14];
        let (first, page) = visible_page(&items, 9, 2);
        assert_eq!(first, 3);
        assert_eq!(page.collect::<Vec<_>>(), [(0, &13), (1, &14)]);
        let (first, page) = visible_page(&items[..1], 4, 3);
        assert_eq!(first, 0);
        assert_eq!(page.count(), 1);
        let (first, mut page) = visible_page::<i32>(&[], 2, 3);
        assert_eq!(first, 0);
        assert!(page.next().is_none());
    }
}
