//! Territory ownership and border interaction rules.

use crate::sim::CityId;
use crate::sim::action_rules::SimulationRequirementContext;
use crate::sim::culture::city_culture_border_radius;
use crate::sim::{City, EffectKind, MapWrap, Simulation, Terrain};
use crate::world::topology::{BORDER_REACH, border_band};

#[cfg(test)]
mod tests;

/// The widest distance band in which a city claims Ocean: the 21-tile shape.
const OCEAN_BAND: i32 = 2;
const CITY_MAP_MIN_RADIUS_SQ: i64 = 5;
const CITY_MAP_MAX_RADIUS_SQ: i64 = 26;

/// Borders and land claims follow the Civ III culture model; the ruleset has no
/// border settings. Only the city work radius is read from it here.
#[derive(Clone, Copy, Debug)]
struct BorderRules {
    initial_city_radius_sq: i64,
}

impl BorderRules {
    fn selected() -> Self {
        static RULES: std::sync::OnceLock<BorderRules> = std::sync::OnceLock::new();
        *RULES.get_or_init(|| Self {
            initial_city_radius_sq: crate::rules::engine_rules::INITIAL_CITY_RADIUS_SQ,
        })
    }

    fn city_work_radius_sq(self, simulation: &Simulation, city: &City) -> i64 {
        let context =
            SimulationRequirementContext::for_city_at(simulation, city, Some((city.x, city.y)));
        let bonus = context.effect(EffectKind::CityRadiusSq);
        (self.initial_city_radius_sq + bonus).clamp(CITY_MAP_MIN_RADIUS_SQ, CITY_MAP_MAX_RADIUS_SQ)
    }
}

#[derive(Clone, Debug)]
struct BorderSource {
    city_id: CityId,
    owner: usize,
    tile_index: usize,
    x: i32,
    y: i32,
    /// Culture border level: 1 is the 3×3 square, 6 the largest.
    radius: i32,
    /// Local culture score; breaks ties between cities in one distance band.
    culture: i64,
    founded_turn: i32,
}

impl BorderSource {
    /// Visit every tile inside this city's Civ III culture border shape with
    /// its distance band. Matches [`MapWrap::border_shape_contains`] exactly
    /// while visiting only the rows the shape reaches.
    fn for_each_tile(&self, wrap: MapWrap, mut visit: impl FnMut(usize, i32)) {
        let width = wrap.width();
        let Some(&reach) = usize::try_from(self.radius)
            .ok()
            .and_then(|level| BORDER_REACH.get(level))
        else {
            return;
        };
        let source_x = 2 * self.x + self.y.rem_euclid(2);
        let max_dy = reach.isqrt();
        for ty in (self.y - max_dy).max(0)..=(self.y + max_dy).min(wrap.height() - 1) {
            let dy = ty - self.y;
            let mut max_dx = (reach - dy * dy).isqrt();
            // The doubled grid holds only tiles whose offsets are both even or
            // both odd.
            if (max_dx + dy).rem_euclid(2) != 0 {
                max_dx -= 1;
            }
            for dx in (-max_dx..=max_dx).step_by(2) {
                let tx = (source_x + dx).div_euclid(2).rem_euclid(width);
                let band = border_band(dx, dy).expect("the shape is within its reach");
                visit(wrap.index(tx, ty), band);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct BorderClaim {
    city_id: CityId,
    owner: usize,
    /// Contest key; the smallest wins (`0x5e2bf0`): distance band, higher city
    /// culture, older city, higher national culture, lower nation number. The
    /// id only settles which city of one nation holds the tile.
    key: (i32, i64, i32, i64, usize, CityId),
}

impl Simulation {
    pub(in crate::sim) fn city_work_radius_sq(&self, city: &City) -> i64 {
        BorderRules::selected().city_work_radius_sq(self, city)
    }

    /// Culture border radius and the number of tiles the city currently holds.
    pub fn city_border_extent(&self, city_id: CityId) -> Option<(i32, usize)> {
        let city = self.city_by_id(city_id)?;
        let radius = city_culture_border_radius(self.city_culture_score(city));
        let tiles = self
            .tiles
            .iter()
            .filter(|tile| tile.border_city == Some(city_id))
            .count();
        Some((radius, tiles))
    }

    #[cfg(test)]
    pub(crate) fn displayed_tile_owner(&self, x: i32, y: i32) -> Option<usize> {
        self.displayed_tile_owner_for(self.viewer(), x, y)
    }

    /// The border owner `seat` is shown here: live under its current sight,
    /// else the owner it last saw, and none for a tile it never saw.
    pub(in crate::sim) fn displayed_tile_owner_for(
        &self,
        seat: usize,
        x: i32,
        y: i32,
    ) -> Option<usize> {
        if self.seat_sees_at(seat, x, y) {
            self.tile(x, y).owner
        } else if self.seat_has_seen(seat, self.map_wrap.index(x, y)) {
            self.seat_last_seen_owner_at(seat, x, y)
        } else {
            None
        }
    }

    /// Record the live border owner as last seen on every tile a seat with
    /// live sight (the viewer and agent seats) sees now.
    pub(in crate::sim) fn remember_visible_borders(&mut self) {
        for seat in self.live_sight_seats() {
            for index in 0..self.tiles.len() {
                if self.seat_sees(seat, index) {
                    self.remember_seat_owner(seat, index);
                }
            }
        }
    }

    pub(in crate::sim) fn rebuild_city_ownership(&mut self) {
        self.rebuild_city_ownership_inner(None);
    }

    pub(in crate::sim) fn rebuild_city_ownership_for_city_event(&mut self, city_id: CityId) {
        self.rebuild_city_ownership_inner(Some(city_id));
    }

    /// An unclaimed tile between two tiles of one nation on opposite edges joins
    /// that nation, unless it is Ocean (`0x5e36f0`). New claims count at once and
    /// the pass repeats until nothing changes. When both pairs of edges qualify,
    /// the nation with more culture takes it, then the north-west pair's.
    fn fill_border_gaps(&self, claims: &mut [Option<BorderClaim>], national: &[i64]) {
        const NE: usize = 1;
        const SE: usize = 3;
        const SW: usize = 5;
        const NW: usize = 7;
        let wrap = self.map_wrap;
        let mut open: Vec<usize> = (0..claims.len())
            .filter(|&index| claims[index].is_none() && self.tiles[index].terrain != Terrain::Ocean)
            .collect();
        loop {
            let before = open.len();
            open.retain(|&index| {
                let (x, y) = wrap.position(index);
                let claim_at = |direction| {
                    let (x, y) = wrap.eight_way_neighbor(x, y, direction)?;
                    claims[wrap.index(x, y)]
                };
                let between = |first, second| {
                    let claim = claim_at(first)?;
                    (claim_at(second)?.owner == claim.owner).then_some(claim)
                };
                let filled = match (between(NW, SE), between(NE, SW)) {
                    (Some(a), Some(b)) if national[b.owner] > national[a.owner] => Some(b),
                    (Some(a), _) => Some(a),
                    (None, b) => b,
                };
                claims[index] = filled;
                filled.is_none()
            });
            if open.len() == before {
                return;
            }
        }
    }

    fn rebuild_city_ownership_inner(&mut self, city_event: Option<CityId>) {
        self.refresh_ai_ferries();
        self.refresh_ai_guards();
        // City governors are kept for the viewer's cities whoever controls
        // the seat: they only act for the interactive viewer, and dropping
        // them when the seat turns AI would lose the person's settings.
        let governed: Vec<CityId> = self
            .cities
            .iter()
            .filter(|city| self.is_viewer(city.owner))
            .map(|city| city.id)
            .collect();
        self.governors.cities.retain(|id, _| governed.contains(id));
        self.governors
            .production
            .retain(|id, _| governed.contains(id));
        let cities = &self.cities;
        self.city_records
            .retain_rapture(|id| cities.iter().any(|city| city.id == id));
        // Religion state is keyed by city ID too; drop entries for cities that
        // no longer exist so they are never saved (AD-7).
        self.religion
            .cities
            .retain(|id, _| cities.iter().any(|city| city.id == *id));
        self.ai.memory.settlement_targets.retain(|id, reservation| {
            self.units
                .iter()
                .any(|unit| unit.id == *id && unit.owner == reservation.owner)
        });
        self.ai
            .memory
            .ground_targets
            .retain(|_, id| self.cities.iter().any(|city| city.id == *id));

        let sources: Vec<_> = self
            .cities
            .iter()
            .map(|city| {
                let culture = self.city_culture_score(city);
                BorderSource {
                    city_id: city.id,
                    owner: city.owner,
                    tile_index: self.map_wrap.index(city.x, city.y),
                    x: city.x,
                    y: city.y,
                    radius: city_culture_border_radius(culture),
                    culture,
                    founded_turn: city.founded_turn,
                }
            })
            .collect();
        let mut city_center_by_tile = vec![None; self.tiles.len()];
        for source in &sources {
            city_center_by_tile[source.tile_index] = Some(source.city_id);
        }
        let mut claims: Vec<Option<BorderClaim>> = vec![None; self.tiles.len()];

        // Civ III land claim: a city's border covers every tile in its culture
        // shape, seen or not, but Ocean only within the 21-tile shape
        // (`0x5e3cfd`). Nothing depends on earlier ownership or scan order.
        let mut national: Vec<i64> = (0..self.players.len())
            .map(|owner| self.culture_outside_cities(owner))
            .collect();
        for source in &sources {
            national[source.owner] = national[source.owner].saturating_add(source.culture);
        }
        let wrap = self.map_wrap;
        for source in &sources {
            source.for_each_tile(wrap, |tile_index, band| {
                if city_center_by_tile[tile_index].is_some_and(|city_id| city_id != source.city_id)
                    || (band > OCEAN_BAND && self.tiles[tile_index].terrain == Terrain::Ocean)
                {
                    return;
                }
                let key = (
                    band,
                    -source.culture,
                    source.founded_turn,
                    -national[source.owner],
                    source.owner,
                    source.city_id,
                );
                let claim_slot = &mut claims[tile_index];
                if claim_slot.is_none_or(|claim| key < claim.key) {
                    *claim_slot = Some(BorderClaim {
                        city_id: source.city_id,
                        owner: source.owner,
                        key,
                    });
                }
            });
        }
        self.fill_border_gaps(&mut claims, &national);

        let recipients: Vec<_> = (0..self.players.len())
            .map(|owner| self.diplomacy.vision_recipients(owner))
            .collect();
        let presented = self.viewer();
        let mut discovered: Option<Vec<Vec<bool>>> = None;
        let player_count = self.players.len();
        let tile_count = self.tiles.len();
        debug_assert_eq!(claims.len(), tile_count, "one border claim per tile");
        let mut taken = Vec::new();
        for (tile_index, claim) in claims.into_iter().enumerate() {
            let tile = &mut self.tiles[tile_index];
            if let Some(claim) = claim
                && tile.owner != Some(claim.owner)
                && tile.base.is_some_and(crate::sim::Base::is_owned_structure)
            {
                taken.push((tile_index, claim.owner));
            }
            tile.border_city = claim.map(|claim| claim.city_id);
            tile.owner = claim.map(|claim| claim.owner);
            if let Some(claim) = claim {
                // A claim reveals its terrain to the owner and allies.
                for &recipient in &recipients[claim.owner] {
                    if !self.tiles[tile_index].known_by[recipient] {
                        let grid = discovered
                            .get_or_insert_with(|| vec![vec![false; tile_count]; player_count]);
                        grid[recipient][tile_index] = true;
                    }
                    self.mark_known(tile_index, recipient);
                    if recipient == presented {
                        self.remember_seat_owner(recipient, tile_index);
                    }
                }
            }
        }
        for (tile_index, owner) in taken {
            let (x, y) = self.map_wrap.position(tile_index);
            self.border_took_structure(owner, x, y);
        }
        self.resolve_structures();
        // Claims discover terrain without granting sight of units.
        if let Some(discovered) = discovered {
            self.remember_render_map(&discovered);
        }
        self.remember_visible_borders();
        if let Some(city_id) = city_event {
            self.arrange_city_event_workers(city_id);
        } else {
            self.reconcile_city_workers();
        }
    }
}
