//! Scroll positions and picks of the city, unit, culture and trade lists.

#[derive(Default)]
pub(super) struct ListState {
    /// First city shown in the city list.
    pub(super) city_scroll: usize,
    /// First rows shown on each side of the unit list.
    pub(super) unit_scroll: [usize; 2],
    /// The rival shown on the unit list's second side.
    pub(super) unit_rival: usize,
    /// Rows scrolled past in the culture list and the building panel.
    pub(super) culture_scroll: [usize; 2],
    pub(super) culture_city: Option<u32>,
    pub(super) trade_scroll: [usize; 3],
}

/// Steps a list's first visible row by one mouse-wheel tick, clamped to `0..=last`.
pub(super) fn step_scroll(offset: &mut usize, wheel: f32, last: usize) {
    *offset = if wheel < 0.0 {
        (*offset + 1).min(last)
    } else {
        offset.saturating_sub(1).min(last)
    };
}
