//! Per-seat view of the live map: what a seat has seen, what it sees now,
//! where it detects stealth units, and the border owner it last saw.
//!
//! Live sight is kept for the viewer seat ([`Simulation::viewer`]) and for
//! every agent seat ([`ControlMode::Agent`](crate::sim::ControlMode::Agent)), which must see what a person in
//! its place would ([`Simulation::holds_live_sight`]). The visibility refresh
//! grants it to those seats alone, and changing the viewer drops every seat's
//! current sight before refreshing. Classic and human seats off screen hold
//! none. Remembered border owners are kept per seat, so a seat that stops
//! being the viewer keeps its memory for when it is presented again
//! (hotseat). None of this is a fact about the world, so it is kept here in
//! [`SeatViews`], keyed by seat and tile index, rather than on the shared
//! [`Tile`](super::Tile) (AD-8).
//!
//! "Seen" is not stored: it is `known_by[seat]`. [`Simulation::mark_known`]
//! is the knowledge writer, and [`Simulation::grant_seat_sight`] goes through
//! it, because current sight implies the tile is known.
use super::Simulation;
use std::collections::BTreeMap;

/// One seat's view of one tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct SeatTileView {
    /// The seat, or a player sharing vision with it, sees the tile now.
    visible: bool,
    /// Current sight also detects units on a stealth vision layer.
    stealth_visible: bool,
    /// Border owner as of the seat's last look.
    last_seen_owner: Option<usize>,
}

/// One seat's current sight and remembered border owners, by tile index.
///
/// The vector grows to the map's tile count on the first write. A missing
/// entry reads as the default (not in sight, no remembered owner), so a fresh
/// campaign and a fixture that never touches the view need no setup.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct SeatVisibility {
    tiles: Vec<SeatTileView>,
}

impl SeatVisibility {
    #[inline]
    fn get(&self, index: usize) -> SeatTileView {
        self.tiles.get(index).copied().unwrap_or_default()
    }

    #[inline]
    fn get_mut(&mut self, index: usize, tile_count: usize) -> &mut SeatTileView {
        if index >= self.tiles.len() {
            self.tiles
                .resize(tile_count.max(index + 1), SeatTileView::default());
        }
        &mut self.tiles[index]
    }

    fn is_valid(&self, tile_count: usize, players: usize) -> bool {
        self.tiles.len() <= tile_count
            && self.tiles.iter().all(|tile| {
                tile.last_seen_owner.is_none_or(|owner| owner < players)
                    && (!tile.stealth_visible || tile.visible)
            })
    }
}

/// The view each seat holds, keyed by seat. Only seats that have held live
/// sight (or that a fixture wrote) have an entry.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::sim) struct SeatViews {
    seats: BTreeMap<usize, SeatVisibility>,
}

impl SeatViews {
    #[inline]
    fn get(&self, seat: usize, index: usize) -> SeatTileView {
        self.seats
            .get(&seat)
            .map_or_else(SeatTileView::default, |view| view.get(index))
    }

    #[inline]
    fn get_mut(&mut self, seat: usize, index: usize, tile_count: usize) -> &mut SeatTileView {
        self.seats
            .entry(seat)
            .or_default()
            .get_mut(index, tile_count)
    }

    /// A loaded view fits the map, belongs to real seats and names only real
    /// players.
    pub(in crate::sim) fn is_valid(&self, tile_count: usize, players: usize) -> bool {
        self.seats
            .iter()
            .all(|(&seat, view)| seat < players && view.is_valid(tile_count, players))
    }

    /// Whether this seat holds any view yet.
    pub(in crate::sim) fn has_seat(&self, seat: usize) -> bool {
        self.seats.contains_key(&seat)
    }
}

impl Simulation {
    /// `seat` has seen this tile at some point (`known_by[seat]`).
    #[inline]
    pub(in crate::sim) fn seat_has_seen(&self, seat: usize, index: usize) -> bool {
        self.tiles[index].known_by[seat]
    }

    /// `seat` (or a player sharing vision with it) sees this tile now. Only
    /// seats that [hold live sight](Self::holds_live_sight) ever do.
    #[inline]
    pub(in crate::sim) fn seat_sees(&self, seat: usize, index: usize) -> bool {
        self.seat_views.get(seat, index).visible
    }

    #[inline]
    pub(in crate::sim) fn seat_sees_at(&self, seat: usize, x: i32, y: i32) -> bool {
        self.seat_sees(seat, self.map_wrap.index(x, y))
    }

    /// The seat's current sight also detects units on a stealth vision layer.
    #[inline]
    pub(in crate::sim) fn seat_detects_stealth_at(&self, seat: usize, x: i32, y: i32) -> bool {
        self.seat_views
            .get(seat, self.map_wrap.index(x, y))
            .stealth_visible
    }

    /// Border owner as of the seat's last look at this tile.
    #[inline]
    pub(in crate::sim) fn seat_last_seen_owner_at(
        &self,
        seat: usize,
        x: i32,
        y: i32,
    ) -> Option<usize> {
        self.seat_views
            .get(seat, self.map_wrap.index(x, y))
            .last_seen_owner
    }

    /// The viewer has seen this tile at some point (`known_by[viewer]`).
    #[inline]
    pub(in crate::sim) fn viewer_has_seen(&self, index: usize) -> bool {
        self.seat_has_seen(self.viewer(), index)
    }

    #[inline]
    pub(in crate::sim) fn viewer_has_seen_at(&self, x: i32, y: i32) -> bool {
        self.viewer_has_seen(self.map_wrap.index(x, y))
    }

    #[inline]
    pub(in crate::sim) fn viewer_sees_at(&self, x: i32, y: i32) -> bool {
        self.seat_sees_at(self.viewer(), x, y)
    }

    /// Whether `seat` keeps live sight: the viewer, and every agent seat.
    pub(in crate::sim) fn holds_live_sight(&self, seat: usize) -> bool {
        self.is_viewer(seat) || self.is_agent(seat)
    }

    /// The seats that keep live sight, viewer first. Only the viewer in a
    /// game without agent seats.
    pub(in crate::sim) fn live_sight_seats(&self) -> Vec<usize> {
        let viewer = self.viewer();
        std::iter::once(viewer)
            .chain((0..self.players.len()).filter(|&seat| seat != viewer && self.is_agent(seat)))
            .collect()
    }

    /// Drop every seat's current sight before a visibility refresh.
    pub(in crate::sim) fn clear_live_sight(&mut self) {
        for view in self.seat_views.seats.values_mut() {
            for tile in &mut view.tiles {
                tile.visible = false;
                tile.stealth_visible = false;
            }
        }
    }

    /// Grant `seat` current sight of a tile; `stealth` adds stealth detection
    /// (it never removes it). Sight means the seat knows the tile, so this
    /// goes through [`Simulation::mark_known`].
    #[inline]
    pub(in crate::sim) fn grant_seat_sight(&mut self, seat: usize, index: usize, stealth: bool) {
        self.mark_known(index, seat);
        let tile_count = self.tiles.len();
        let view = self.seat_views.get_mut(seat, index, tile_count);
        view.visible = true;
        view.stealth_visible |= stealth;
    }

    /// `player` now knows this tile.
    #[inline]
    pub(in crate::sim) fn mark_known(&mut self, index: usize, player: usize) {
        // Most marks are of tiles long known. Writing only news leaves the
        // tiles' stamp alone, and with it everything kept by that stamp.
        if !self.tiles[index].known_by[player] {
            self.tiles[index].known_by.set(player, true);
        }
    }

    /// Record the live border owner as the one `seat` last saw here.
    #[inline]
    pub(in crate::sim) fn remember_seat_owner(&mut self, seat: usize, index: usize) {
        let owner = self.tiles[index].owner;
        self.set_seat_last_seen_owner(seat, index, owner);
    }

    /// Record a border owner `seat` learned from another player's memory.
    #[inline]
    pub(in crate::sim) fn set_seat_last_seen_owner(
        &mut self,
        seat: usize,
        index: usize,
        owner: Option<usize>,
    ) {
        let tile_count = self.tiles.len();
        self.seat_views
            .get_mut(seat, index, tile_count)
            .last_seen_owner = owner;
    }

    /// Give a seat that has never held a view the border owners its nation
    /// remembers from its observed-map snapshots, so a newly presented seat
    /// shows its remembered borders before it next looks at them.
    pub(in crate::sim) fn seed_seat_view(&mut self, seat: usize) {
        if self.seat_views.has_seat(seat) {
            return;
        }
        let remembered: Vec<_> = self
            .observed_map
            .tiles
            .iter_player(seat)
            .map(|(index, (_, tile))| (index, tile.owner))
            .collect();
        let tile_count = self.tiles.len();
        self.seat_views.seats.entry(seat).or_default();
        for (index, owner) in remembered {
            self.seat_views
                .get_mut(seat, index, tile_count)
                .last_seen_owner = owner;
        }
    }
}

/// Fixture setters for tests and UI-review scenes. They write one view fact
/// of the viewer seat at a time, so a fixture can build states the live
/// refresh never produces.
#[cfg(any(test, feature = "desktop"))]
impl Simulation {
    /// The viewer (or a player sharing vision with it) sees this tile now.
    #[cfg(test)]
    pub(in crate::sim) fn viewer_sees(&self, index: usize) -> bool {
        self.seat_sees(self.viewer(), index)
    }

    /// Border owner as of the viewer's last look at this tile.
    #[cfg(test)]
    pub(in crate::sim) fn viewer_last_seen_owner_at(&self, x: i32, y: i32) -> Option<usize> {
        self.seat_last_seen_owner_at(self.viewer(), x, y)
    }

    /// The viewer's current sight of this tile also detects stealth units.
    #[cfg(test)]
    pub(in crate::sim) fn viewer_detects_stealth(&self, index: usize) -> bool {
        self.seat_views.get(self.viewer(), index).stealth_visible
    }

    /// Set whether the viewer has seen this tile (`known_by[viewer]`).
    pub(in crate::sim) fn set_viewer_seen(&mut self, index: usize, seen: bool) {
        let viewer = self.viewer();
        self.tiles[index].known_by.set(viewer, seen);
    }

    /// Set the viewer's current sight of this tile, without touching `seen`.
    pub(in crate::sim) fn set_viewer_visible(&mut self, index: usize, visible: bool) {
        let (viewer, tile_count) = (self.viewer(), self.tiles.len());
        self.seat_views.get_mut(viewer, index, tile_count).visible = visible;
    }

    /// Set the viewer's current stealth detection on this tile.
    #[cfg(test)]
    pub(in crate::sim) fn set_viewer_stealth_visible(&mut self, index: usize, stealth: bool) {
        let (viewer, tile_count) = (self.viewer(), self.tiles.len());
        self.seat_views
            .get_mut(viewer, index, tile_count)
            .stealth_visible = stealth;
    }

    #[cfg(test)]
    pub(in crate::sim) fn set_viewer_seen_at(&mut self, x: i32, y: i32, seen: bool) {
        let index = self.map_wrap.index(x, y);
        self.set_viewer_seen(index, seen);
    }

    pub(in crate::sim) fn set_viewer_visible_at(&mut self, x: i32, y: i32, visible: bool) {
        let index = self.map_wrap.index(x, y);
        self.set_viewer_visible(index, visible);
    }

    /// Set both `seen` and current sight of one tile.
    pub(in crate::sim) fn set_viewer_view_at(&mut self, x: i32, y: i32, seen: bool, visible: bool) {
        let index = self.map_wrap.index(x, y);
        self.set_viewer_seen(index, seen);
        self.set_viewer_visible(index, visible);
    }

    pub(in crate::sim) fn set_viewer_last_seen_owner_at(
        &mut self,
        x: i32,
        y: i32,
        owner: Option<usize>,
    ) {
        let index = self.map_wrap.index(x, y);
        self.set_seat_last_seen_owner(self.viewer(), index, owner);
    }

    /// Set `seen` and current sight on every tile. Stealth detection and
    /// last-seen owners are left alone.
    pub(in crate::sim) fn set_viewer_view_everywhere(&mut self, seen: bool, visible: bool) {
        for index in 0..self.tiles.len() {
            self.set_viewer_seen(index, seen);
            self.set_viewer_visible(index, visible);
        }
    }

    /// Forget every border owner the viewer remembers.
    pub(in crate::sim) fn clear_viewer_last_seen_owners(&mut self) {
        if let Some(view) = self.seat_views.seats.get_mut(&self.viewer) {
            for tile in &mut view.tiles {
                tile.last_seen_owner = None;
            }
        }
    }

    /// Forget everything the viewer's view holds: nothing seen, nothing in
    /// sight, no stealth detection and no remembered border owners.
    pub(in crate::sim) fn clear_viewer_view(&mut self) {
        let viewer = self.viewer();
        for tile in &mut self.tiles {
            tile.known_by.set(viewer, false);
        }
        self.seat_views.seats.remove(&viewer);
    }
}
