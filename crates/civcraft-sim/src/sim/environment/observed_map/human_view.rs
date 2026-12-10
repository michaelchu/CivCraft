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
//! both together, and [`Simulation::grant_human_sight`] goes through it,
//! because current sight implies the tile is known.
//!
//! The raw fields are touched directly only by state/model/terrain.rs (the
//! struct and its memory-snapshot helpers), this file and io/save.rs (the
//! serialization owner). Tests and sim/ui_review* fixtures use the fixture
//! setters below; `raw_human_view_fields_stay_behind_the_seam` enforces the
//! list for production code.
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
    /// (it never removes it). Sight means the human knows the tile, so this
    /// goes through [`Simulation::mark_known`].
    #[inline]
    pub(in crate::sim) fn grant_human_sight(&mut self, index: usize, stealth: bool) {
        self.mark_known(index, HUMAN);
        let tile = &mut self.tiles[index];
        tile.visible = true;
        tile.stealth_visible |= stealth;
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

/// Fixture setters for tests and UI-review scenes. They write one view fact
/// at a time, so a fixture can build states the live refresh never produces.
#[cfg(any(test, feature = "desktop"))]
#[cfg_attr(not(test), allow(dead_code))]
impl Simulation {
    /// Current sight of this tile also detects stealth units.
    pub(in crate::sim) fn human_detects_stealth(&self, index: usize) -> bool {
        self.tiles[index].stealth_visible
    }

    /// Set whether the human has seen this tile.
    pub(in crate::sim) fn set_human_seen(&mut self, index: usize, seen: bool) {
        self.tiles[index].seen = seen;
    }

    /// Set current human sight of this tile, without touching `seen`.
    pub(in crate::sim) fn set_human_visible(&mut self, index: usize, visible: bool) {
        self.tiles[index].visible = visible;
    }

    /// Set current human stealth detection on this tile.
    pub(in crate::sim) fn set_human_stealth_visible(&mut self, index: usize, stealth: bool) {
        self.tiles[index].stealth_visible = stealth;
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
        for index in 0..self.tiles.len() {
            self.set_human_last_seen_owner(index, None);
        }
    }

    /// Forget everything the human view holds: nothing seen, nothing in
    /// sight, no stealth detection and no remembered border owners.
    pub(in crate::sim) fn clear_human_view(&mut self) {
        for index in 0..self.tiles.len() {
            self.set_human_seen(index, false);
            self.set_human_visible(index, false);
            self.set_human_stealth_visible(index, false);
            self.set_human_last_seen_owner(index, None);
        }
    }
}

#[cfg(test)]
mod tests {
    /// Files whose production code may still touch the raw view fields.
    const RAW_FIELD_OWNERS: [&str; 3] = [
        "sim/state/model/terrain.rs",
        "sim/environment/observed_map/human_view.rs",
        "sim/io/save.rs",
    ];

    /// Guard rail: outside test code, ui_review fixtures and the files above,
    /// sim code reads and writes human view state through this module.
    #[test]
    fn raw_human_view_fields_stay_behind_the_seam() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![root.join("sim.rs")];
        let mut dirs = vec![root.join("sim")];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                if path.is_dir() {
                    if !matches!(name.as_str(), "tests" | "fixtures" | "ui_review") {
                        dirs.push(path);
                    }
                } else if name.ends_with(".rs")
                    && name != "tests.rs"
                    && !name.ends_with("_tests.rs")
                    && name != "ui_review.rs"
                {
                    files.push(path);
                }
            }
        }
        let fields = [".seen", ".visible", ".stealth_visible", ".last_seen_owner"];
        let mut found = Vec::new();
        for path in files {
            let relative = path.strip_prefix(&root).unwrap().to_str().unwrap();
            if RAW_FIELD_OWNERS.contains(&relative) {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<_> = text.lines().collect();
            for (index, line) in lines.iter().enumerate() {
                let trimmed = line.trim();
                // Stop at a trailing inline test module.
                if trimmed == "#[cfg(test)]"
                    && lines.get(index + 1).is_some_and(|next| {
                        let next = next.trim();
                        (next.starts_with("mod ") || next.starts_with("pub(crate) mod "))
                            && next.ends_with('{')
                    })
                {
                    break;
                }
                if trimmed.starts_with("//") {
                    continue;
                }
                let hit = fields.iter().any(|field| {
                    trimmed.match_indices(field).any(|(at, m)| {
                        !trimmed[at + m.len()..]
                            .starts_with(|c: char| c.is_alphanumeric() || c == '_')
                    })
                });
                if hit {
                    found.push(format!("{relative}:{}: {trimmed}", index + 1));
                }
            }
        }
        assert!(
            found.is_empty(),
            "use the HumanView methods in environment/observed_map/human_view.rs:\n{}",
            found.join("\n")
        );
    }
}
