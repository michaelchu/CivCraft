//! Transient refresh scheduling, separate from durable player observations.

#[derive(Clone, Default)]
pub(in crate::sim) struct VisibilityRefresh {
    deferred: bool,
    pending: bool,
    render_tiles: Vec<bool>,
    render_scope: Option<Vec<usize>>,
    /// Sight that depends only on terrain and borders, kept between
    /// refreshes. Not saved.
    pub(super) kept: KeptSight,
}

/// The tiles one lookout sees.
type SightTiles = std::sync::Arc<[u32]>;

/// What a refresh works out the same way every time until the land or the
/// borders change. Each part is made again when what it was made from
/// differs, so nothing has to tell it of a change.
#[derive(Clone, Default)]
pub(in crate::sim) struct KeptSight {
    /// The tiles' stamp when the terrain and borders below were last
    /// compared (see `Watched`); while it stands neither can have changed.
    pub(super) tiles_stamp: u64,
    /// The terrain the unit sight was read from.
    pub(super) terrain: Vec<crate::sim::Terrain>,
    /// What a lookout sees, as tile numbers: four slots a tile, see `KeptSight::slot`. Unit sight depends on the terrain alone.
    pub(super) unit_sight: Vec<Option<SightTiles>>,
    /// The border owners and cities the territory sight was made from.
    pub(super) owners: Vec<Option<usize>>,
    pub(super) cities: Vec<(usize, usize)>,
    /// Each owner with a tile its cities and territory see, once.
    pub(super) territory: Vec<(usize, usize)>,
    /// The last refresh's list, kept for its room.
    pub(super) lit: Vec<(usize, usize, bool)>,
}

impl KeptSight {
    /// Where the sight of a lookout on tile `index` is kept.
    pub(super) fn slot(index: usize, radar: bool, resting_ship: bool) -> usize {
        index * 4 + usize::from(radar) * 2 + usize::from(resting_ship)
    }
}

/// Restore the caller's deferral state, including an enclosing AI path batch.
#[must_use = "restore the previous visibility batch with end_batch"]
#[derive(Clone, Copy)]
pub(in crate::sim) struct VisibilityBatch {
    previously_deferred: bool,
}

impl VisibilityRefresh {
    pub(in crate::sim) fn deferred(&self) -> bool {
        self.deferred
    }

    pub(in crate::sim) fn begin_batch(&mut self, defer: bool) -> VisibilityBatch {
        let batch = VisibilityBatch {
            previously_deferred: self.deferred,
        };
        self.deferred |= defer;
        batch
    }

    /// Only the outermost restored batch may request a flush from its caller.
    pub(in crate::sim) fn end_batch(&mut self, batch: VisibilityBatch) -> bool {
        self.deferred = batch.previously_deferred;
        self.ready_to_flush()
    }

    pub(in crate::sim) fn request_refresh(&mut self) {
        self.pending = true;
    }

    fn ready_to_flush(&self) -> bool {
        !self.deferred && self.pending
    }

    pub(super) fn prepare_render_tiles(&mut self, tile_count: usize) {
        if self.render_tiles.len() != tile_count {
            self.render_tiles = vec![false; tile_count];
        }
    }

    pub(super) fn mark_render_tile(&mut self, index: usize) {
        self.render_tiles[index] = true;
    }

    pub(super) fn start_flush(&mut self) -> bool {
        if !self.ready_to_flush() {
            return false;
        }
        self.pending = false;
        self.render_scope = Some(
            self.render_tiles
                .iter_mut()
                .enumerate()
                .filter_map(|(index, dirty)| {
                    if *dirty {
                        *dirty = false;
                        Some(index)
                    } else {
                        None
                    }
                })
                .collect(),
        );
        true
    }

    pub(super) fn take_render_scope(&mut self) -> Option<Vec<usize>> {
        self.render_scope.take()
    }

    pub(super) fn finish_flush(&mut self) {
        self.render_scope = None;
    }
}

#[cfg(test)]
mod tests;
