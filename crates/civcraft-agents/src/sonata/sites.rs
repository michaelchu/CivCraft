//! City sites: a first cut of the design's E3 score from what the view gives
//! today (terrain, river and visible resources of known tiles).
//!
//! Tile yields come from the terrain's own table, with the Despotism penalty
//! applied by hand; step 3 replaces them with the view's tile-yield query,
//! which also counts the seat's real government effects. Unknown tiles score
//! nothing.

use super::constants::{
    B_COAST, B_FRESH_WATER, B_RESOURCE, MIN_CITY_SPACING, P_DISTANCE, P_OVERLAP, P_TRAVEL,
    PATH_TRIES, SEARCH_RADIUS, WEIGHTS_ANCIENT, WEIGHTS_LATER,
};
use super::geometry::{distance, fat_cross, ring};
use civcraft_sim::agent_api::{Government, OwnUnit, SeatView, SeenTile, Tech, Terrain};
use std::collections::{BTreeMap, BTreeSet};

/// Tiles a city works besides its centre in the score (the size limit
/// without an Aqueduct).
const SIZE_GOAL: usize = 6;

/// What scoring a site needs to know once per search.
pub(crate) struct SiteContext {
    weights: (f64, f64, f64),
    despotism: bool,
    /// Every city the seat knows (its own and others').
    cities: Vec<(i32, i32)>,
    /// Tiles in one of our cities' crosses.
    claimed: BTreeSet<(i32, i32)>,
    capital: Option<(i32, i32)>,
    seat: usize,
    /// Tiles read so far.
    tiles: BTreeMap<(i32, i32), Option<SeenTile>>,
}

impl SiteContext {
    pub(crate) fn new(view: &SeatView<'_>) -> Self {
        let own = view.cities();
        let ancient = view.researching().era() == Tech::BRONZE_WORKING.era();
        Self {
            weights: if ancient {
                WEIGHTS_ANCIENT
            } else {
                WEIGHTS_LATER
            },
            despotism: view.government() == Government::DESPOTISM,
            cities: view
                .known_cities()
                .iter()
                .map(|city| (city.x, city.y))
                .collect(),
            claimed: own
                .iter()
                .flat_map(|city| fat_cross((city.x, city.y)))
                .collect(),
            capital: own.first().map(|city| (city.x, city.y)),
            seat: view.seat(),
            tiles: BTreeMap::new(),
        }
    }

    fn tile(&mut self, view: &SeatView<'_>, position: (i32, i32)) -> Option<SeenTile> {
        self.tiles
            .entry(position)
            .or_insert_with(|| view.tile(position.0, position.1))
            .clone()
    }

    /// E3's tile score: the best of the tile as it is, irrigated or mined.
    fn tile_score(&self, tile: &SeenTile) -> f64 {
        let (food, shields, trade) = tile.terrain.yields_with_resource(tile.resource, tile.river);
        let despot = |amount: i32| {
            if self.despotism && amount > 2 {
                amount - 1
            } else {
                amount
            }
        };
        let (wf, ws, wt) = self.weights;
        let score = |(f, s, t): (i32, i32, i32)| {
            wf * f64::from(despot(f)) + ws * f64::from(despot(s)) + wt * f64::from(despot(t))
        };
        let irrigation = tile.terrain.irrigation_bonus();
        let mine = tile.terrain.mine_bonus();
        [
            (food, shields, trade),
            (food + irrigation, shields, trade),
            (food, shields + mine, trade),
        ]
        .into_iter()
        .map(score)
        .fold(0.0, f64::max)
    }

    /// The site's E3 score before travel, or `None` where the seat may not
    /// settle as far as this cheap check knows (unknown or water tile,
    /// another nation's border, too near a known city).
    pub(crate) fn score(&mut self, view: &SeatView<'_>, site: (i32, i32)) -> Option<f64> {
        let centre = self.tile(view, site)?;
        if centre.terrain.is_water()
            || !centre.terrain.allows_city()
            || centre.owner.is_some_and(|owner| owner != self.seat)
            || self
                .cities
                .iter()
                .any(|&city| distance(city, site) < MIN_CITY_SPACING)
        {
            return None;
        }
        let cross = fat_cross(site);
        let mut scores = Vec::with_capacity(cross.len());
        let mut resources = 0;
        let mut overlap = 0;
        for &position in &cross[1..] {
            overlap += usize::from(self.claimed.contains(&position));
            if let Some(tile) = self.tile(view, position) {
                scores.push(self.tile_score(&tile));
                resources += usize::from(
                    tile.resource
                        .is_some_and(|resource| resource.is_luxury() || resource.is_strategic()),
                );
            }
        }
        scores.sort_by(|a, b| b.total_cmp(a));
        let mut total = self.tile_score(&centre) + scores.iter().take(SIZE_GOAL).sum::<f64>();
        let neighbours: Vec<Terrain> = ring(site, 1)
            .filter_map(|position| self.tile(view, position))
            .map(|tile| tile.terrain)
            .collect();
        if centre.river || neighbours.contains(&Terrain::Lake) {
            total += B_FRESH_WATER;
        }
        if neighbours
            .iter()
            .any(|terrain| matches!(terrain, Terrain::Coast | Terrain::Sea | Terrain::Ocean))
        {
            total += B_COAST;
        }
        total += B_RESOURCE * resources as f64;
        total -= P_OVERLAP * overlap as f64;
        if let Some(capital) = self.capital {
            total -= P_DISTANCE * f64::from(distance(capital, site));
        }
        Some(total)
    }
}

/// The site a settler should head for: the best E3 score less its travel,
/// at least `MIN_CITY_SPACING` from the sites other settlers are heading
/// for, legal by the view and reachable. Returns the site and its path
/// length.
pub(crate) fn choose_site(
    view: &SeatView<'_>,
    settler: &OwnUnit,
    taken: &[(i32, i32)],
) -> Option<((i32, i32), usize)> {
    let mut context = SiteContext::new(view);
    let moves = settler.kind.stats().moves.max(1);
    let here = (settler.x, settler.y);
    let mut candidates: Vec<(f64, (i32, i32))> = (0..=SEARCH_RADIUS)
        .flat_map(|radius| {
            let positions: Vec<(i32, i32)> = if radius == 0 {
                vec![here]
            } else {
                ring(here, radius).collect()
            };
            positions
        })
        .filter(|&(x, y)| x >= 0 && y >= 0)
        .filter(|&site| {
            taken
                .iter()
                .all(|&other| distance(other, site) >= MIN_CITY_SPACING)
        })
        .filter_map(|site| {
            let score = context.score(view, site)?;
            let travel = f64::from(distance(here, site)) / f64::from(moves);
            Some((score - P_TRAVEL * travel, site))
        })
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut tries = 0;
    for (_, site) in candidates {
        if !view.can_found_at(site.0, site.1) {
            continue;
        }
        if site == here {
            return Some((site, 0));
        }
        tries += 1;
        if let Some(path) = view.move_path(settler.id, site.0, site.1) {
            return Some((site, path.len()));
        }
        if tries >= PATH_TRIES {
            break;
        }
    }
    None
}

/// Whether a site scoring at least `minimum` (before travel) lies within
/// `radius` of one of our cities (E8's Expand test).
pub(crate) fn good_site_remains(view: &SeatView<'_>, radius: i32, minimum: f64) -> bool {
    let mut context = SiteContext::new(view);
    let cities = view.cities();
    let mut checked = 0;
    for city in &cities {
        for r in MIN_CITY_SPACING..=radius {
            for site in ring((city.x, city.y), r) {
                if context
                    .score(view, site)
                    .is_some_and(|score| score >= minimum)
                {
                    if view.can_found_at(site.0, site.1) {
                        return true;
                    }
                    checked += 1;
                    if checked >= 4 * PATH_TRIES {
                        return false;
                    }
                }
            }
        }
    }
    false
}
