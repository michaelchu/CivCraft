//! The human seat's view of the live map: what it has seen, what it sees now,
//! where it detects stealth units, and the border owner it last saw.
//!
//! HUMAN is the only viewer with live-sight state today, and that state is
//! still stored on the shared [`Tile`](super::Tile) as `seen`, `visible`,
//! `stealth_visible` and `last_seen_owner` (AD-8). Production code reads and
//! writes it only through these methods, so a later pass can move the storage
//! into the observation layer without touching call sites.
//!
//! `seen` is a copy of `known_by[HUMAN]`. [`Simulation::mark_known`] writes
//! both together; [`Simulation::grant_human_sight`] also sets `seen`, because
//! current sight implies the tile is known.
//!
//! The raw fields may still be touched directly only by state/model/terrain.rs
//! (the struct and its memory-snapshot helpers), this file, io/save* (the
//! serialization owner), sim/ui_review/* fixtures and `#[cfg(test)]` code.
use super::{HUMAN, Simulation};

impl Simulation {
    /// The human has seen this tile at some point (`known_by[HUMAN]`).
    #[inline]
    pub(in crate::sim) fn human_has_seen(&self, index: usize) -> bool {
        self.tiles[index].seen
    }

    #[inline]
    pub(in crate::sim) fn human_has_seen_at(&self, x: i32, y: i32) -> bool {
        self.tile(x, y).seen
    }

    /// The human (or a player sharing vision with it) sees this tile now.
    #[inline]
    pub(in crate::sim) fn human_sees(&self, index: usize) -> bool {
        self.tiles[index].visible
    }

    #[inline]
    pub(in crate::sim) fn human_sees_at(&self, x: i32, y: i32) -> bool {
        self.tile(x, y).visible
    }

    /// Current sight also detects units on a stealth vision layer here.
    #[inline]
    pub(in crate::sim) fn human_detects_stealth_at(&self, x: i32, y: i32) -> bool {
        self.tile(x, y).stealth_visible
    }

    /// Border owner as of the human's last look at this tile.
    #[inline]
    pub(in crate::sim) fn human_last_seen_owner_at(&self, x: i32, y: i32) -> Option<usize> {
        self.tile(x, y).last_seen_owner
    }

    /// Drop all current human sight before a visibility refresh.
    pub(in crate::sim) fn clear_human_sight(&mut self) {
        for tile in &mut self.tiles {
            tile.visible = false;
            tile.stealth_visible = false;
        }
    }

    /// Grant current human sight of a tile; `stealth` adds stealth detection
    /// (it never removes it). Sight also marks the tile as seen.
    #[inline]
    pub(in crate::sim) fn grant_human_sight(&mut self, index: usize, stealth: bool) {
        let tile = &mut self.tiles[index];
        tile.visible = true;
        tile.stealth_visible |= stealth;
        tile.seen = true;
    }

    /// `player` now knows this tile. The single writer that keeps the human's
    /// `seen` copy in step with `known_by[HUMAN]`.
    #[inline]
    pub(in crate::sim) fn mark_known(&mut self, index: usize, player: usize) {
        let tile = &mut self.tiles[index];
        tile.known_by.set(player, true);
        if player == HUMAN {
            tile.seen = true;
        }
    }

    /// Record the live border owner as the one the human last saw here.
    #[inline]
    pub(in crate::sim) fn remember_human_owner(&mut self, index: usize) {
        let tile = &mut self.tiles[index];
        tile.last_seen_owner = tile.owner;
    }

    /// Record a border owner the human learned from another player's memory.
    #[inline]
    pub(in crate::sim) fn set_human_last_seen_owner(&mut self, index: usize, owner: Option<usize>) {
        self.tiles[index].last_seen_owner = owner;
    }
}
