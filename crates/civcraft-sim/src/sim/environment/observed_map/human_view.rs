//! The human seat's view of the live map: what it has seen, what it sees now,
//! where it detects stealth units, and the border owner it last saw.
//!
//! HUMAN is the only viewer with live-sight state today. That state is not a
//! fact about the world, so it is kept here in [`HumanView`], keyed by tile
//! index, rather than on the shared [`Tile`](super::Tile) (AD-8).
//!
//! "Seen" is not stored: it is `known_by[HUMAN]`. [`Simulation::mark_known`]
//! is the knowledge writer, and [`Simulation::grant_human_sight`] goes through
//! it, because current sight implies the tile is known.
use super::{HUMAN, Simulation};

/// The human view of one tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct HumanTileView {
    /// The human, or a player sharing vision with it, sees the tile now.
    visible: bool,
    /// Current sight also detects units on a stealth vision layer.
    stealth_visible: bool,
    /// Border owner as of the human's last look.
    last_seen_owner: Option<usize>,
}

/// Current human sight and remembered border owners, keyed by tile index.
///
/// The vector grows to the map's tile count on the first write. A missing
/// entry reads as the default (not in sight, no remembered owner), so a fresh
/// campaign and a fixture that never touches the view need no setup.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct HumanView {
    tiles: Vec<HumanTileView>,
}

impl HumanView {
    #[inline]
    fn get(&self, index: usize) -> HumanTileView {
        self.tiles.get(index).copied().unwrap_or_default()
    }

    #[inline]
    fn get_mut(&mut self, index: usize, tile_count: usize) -> &mut HumanTileView {
        if index >= self.tiles.len() {
            self.tiles
                .resize(tile_count.max(index + 1), HumanTileView::default());
        }
        &mut self.tiles[index]
    }

    /// A loaded view fits the map and names only real players.
    pub(in crate::sim) fn is_valid(&self, tile_count: usize, players: usize) -> bool {
        self.tiles.len() <= tile_count
            && self.tiles.iter().all(|tile| {
                tile.last_seen_owner.is_none_or(|owner| owner < players)
                    && (!tile.stealth_visible || tile.visible)
            })
    }
}

impl Simulation {
    /// The human has seen this tile at some point (`known_by[HUMAN]`).
    #[inline]
    pub(in crate::sim) fn human_has_seen(&self, index: usize) -> bool {
        self.tiles[index].known_by[HUMAN]
    }

    #[inline]
    pub(in crate::sim) fn human_has_seen_at(&self, x: i32, y: i32) -> bool {
        self.tile(x, y).known_by[HUMAN]
    }

    /// The human (or a player sharing vision with it) sees this tile now.
    #[inline]
    pub(in crate::sim) fn human_sees(&self, index: usize) -> bool {
        self.human_view.get(index).visible
    }

    #[inline]
    pub(in crate::sim) fn human_sees_at(&self, x: i32, y: i32) -> bool {
        self.human_sees(self.map_wrap.index(x, y))
    }

    /// Current sight also detects units on a stealth vision layer here.
    #[inline]
    pub(in crate::sim) fn human_detects_stealth_at(&self, x: i32, y: i32) -> bool {
        self.human_view
            .get(self.map_wrap.index(x, y))
            .stealth_visible
    }

    /// Border owner as of the human's last look at this tile.
    #[inline]
    pub(in crate::sim) fn human_last_seen_owner_at(&self, x: i32, y: i32) -> Option<usize> {
        self.human_view
            .get(self.map_wrap.index(x, y))
            .last_seen_owner
    }

    /// Drop all current human sight before a visibility refresh.
    pub(in crate::sim) fn clear_human_sight(&mut self) {
        for tile in &mut self.human_view.tiles {
            tile.visible = false;
            tile.stealth_visible = false;
        }
    }

    /// Grant current human sight of a tile; `stealth` adds stealth detection
    /// (it never removes it). Sight means the human knows the tile, so this
    /// goes through [`Simulation::mark_known`].
    #[inline]
    pub(in crate::sim) fn grant_human_sight(&mut self, index: usize, stealth: bool) {
        self.mark_known(index, HUMAN);
        let view = self.human_view.get_mut(index, self.tiles.len());
        view.visible = true;
        view.stealth_visible |= stealth;
    }

    /// `player` now knows this tile.
    #[inline]
    pub(in crate::sim) fn mark_known(&mut self, index: usize, player: usize) {
        self.tiles[index].known_by.set(player, true);
    }

    /// Record the live border owner as the one the human last saw here.
    #[inline]
    pub(in crate::sim) fn remember_human_owner(&mut self, index: usize) {
        let owner = self.tiles[index].owner;
        self.set_human_last_seen_owner(index, owner);
    }

    /// Record a border owner the human learned from another player's memory.
    #[inline]
    pub(in crate::sim) fn set_human_last_seen_owner(&mut self, index: usize, owner: Option<usize>) {
        let tile_count = self.tiles.len();
        self.human_view.get_mut(index, tile_count).last_seen_owner = owner;
    }
}

/// Fixture setters for tests and UI-review scenes. They write one view fact
/// at a time, so a fixture can build states the live refresh never produces.
#[cfg(any(test, feature = "desktop"))]
#[cfg_attr(not(test), allow(dead_code))]
impl Simulation {
    /// Current sight of this tile also detects stealth units.
    pub(in crate::sim) fn human_detects_stealth(&self, index: usize) -> bool {
        self.human_view.get(index).stealth_visible
    }

    /// Set whether the human has seen this tile (`known_by[HUMAN]`).
    pub(in crate::sim) fn set_human_seen(&mut self, index: usize, seen: bool) {
        self.tiles[index].known_by.set(HUMAN, seen);
    }

    /// Set current human sight of this tile, without touching `seen`.
    pub(in crate::sim) fn set_human_visible(&mut self, index: usize, visible: bool) {
        let tile_count = self.tiles.len();
        self.human_view.get_mut(index, tile_count).visible = visible;
    }

    /// Set current human stealth detection on this tile.
    pub(in crate::sim) fn set_human_stealth_visible(&mut self, index: usize, stealth: bool) {
        let tile_count = self.tiles.len();
        self.human_view.get_mut(index, tile_count).stealth_visible = stealth;
    }

    pub(in crate::sim) fn set_human_seen_at(&mut self, x: i32, y: i32, seen: bool) {
        let index = self.map_wrap.index(x, y);
        self.set_human_seen(index, seen);
    }

    pub(in crate::sim) fn set_human_visible_at(&mut self, x: i32, y: i32, visible: bool) {
        let index = self.map_wrap.index(x, y);
        self.set_human_visible(index, visible);
    }

    /// Set both `seen` and current sight of one tile.
    pub(in crate::sim) fn set_human_view_at(&mut self, x: i32, y: i32, seen: bool, visible: bool) {
        let index = self.map_wrap.index(x, y);
        self.set_human_seen(index, seen);
        self.set_human_visible(index, visible);
    }

    pub(in crate::sim) fn set_human_last_seen_owner_at(
        &mut self,
        x: i32,
        y: i32,
        owner: Option<usize>,
    ) {
        let index = self.map_wrap.index(x, y);
        self.set_human_last_seen_owner(index, owner);
    }

    /// Set `seen` and current sight on every tile. Stealth detection and
    /// last-seen owners are left alone.
    pub(in crate::sim) fn set_human_view_everywhere(&mut self, seen: bool, visible: bool) {
        for index in 0..self.tiles.len() {
            self.set_human_seen(index, seen);
            self.set_human_visible(index, visible);
        }
    }

    /// Forget every border owner the human remembers.
    pub(in crate::sim) fn clear_human_last_seen_owners(&mut self) {
        for tile in &mut self.human_view.tiles {
            tile.last_seen_owner = None;
        }
    }

    /// Forget everything the human view holds: nothing seen, nothing in
    /// sight, no stealth detection and no remembered border owners.
    pub(in crate::sim) fn clear_human_view(&mut self) {
        for tile in &mut self.tiles {
            tile.known_by.set(HUMAN, false);
        }
        self.human_view = HumanView::default();
    }
}
