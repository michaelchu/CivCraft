//! City sites: the design's E3 score.
//!
//! Each tile of a candidate's fat cross scores its best worked yield (as it
//! is, or with one improvement a worker could add) under the seat's current
//! government, from the view's tile-yield query, so the Despotism penalty is
//! counted. The weights follow the era (`WEIGHTS_ANCIENT`, then
//! `WEIGHTS_LATER`). Positions wrap at the map's seam ([`Grid`]); unknown
//! tiles score nothing. Travel is the settler's planned turns
//! ([`SeatView::travel_turns`]).
//!
//! Wave 6B: no site within `FRONT_SITE_RADIUS` of a city of a rival at war
//! with us or warned to prepare war (E7's menace 2), nor within
//! `HOSTILE_SITE_RADIUS` of a seen attacker of a nation at war with us; a
//! site that near a rival menacing at level 1 loses `P_MENACE_SITE`. A new
//! city starts at size 1 with no defender, and every one founded on such a
//! front fell.

use super::civilization::Strategy;
use super::constants::{
    FRONT_SITE_RADIUS, HOSTILE_SITE_RADIUS, P_MENACE_SITE, P_TRAVEL, PATH_TRIES, SEARCH_RADIUS,
    WEIGHTS_ANCIENT, WEIGHTS_LATER,
};
use super::defense;
use super::economy::capital;
use super::geometry::{Grid, fat_cross};
use super::memory::Memory;
use civcraft_sim::agent_api::{OwnUnit, Pact, SeatView, SeenTile, Tech, Terrain, WorkKind};
use std::collections::{BTreeMap, BTreeSet};

/// Tiles a city works besides its centre in the score (the size limit
/// without an Aqueduct).
const SIZE_GOAL: usize = 6;

/// E3's tile weights (food, shields, trade) for the seat's era: the era of
/// the advance it is researching.
pub(crate) fn tile_weights(view: &SeatView<'_>) -> (f64, f64, f64) {
    if view.researching().era() == Tech::BRONZE_WORKING.era() {
        WEIGHTS_ANCIENT
    } else {
        WEIGHTS_LATER
    }
}

/// Improvements a worker could add that change yields; those that need a
/// later advance count only when the view says the seat may build them.
fn counts(kind: WorkKind, allowed: Option<bool>) -> bool {
    match allowed {
        Some(allowed) => allowed,
        None => matches!(kind, WorkKind::Road | WorkKind::Irrigation | WorkKind::Mine),
    }
}

/// Preserve the shields and trade of the chosen improvement. Corruption
/// and waste round once on the whole city, never on individual tiles.
#[derive(Clone, Copy)]
struct TileScore {
    value: f64,
    shields: i32,
    trade: i32,
}

/// What scoring a site needs to know once per search.
pub(crate) struct SiteContext {
    missing: Vec<civcraft_sim::agent_api::Resource>,
    policy: super::profile::Expansion,
    strategy: Strategy,
    site_advantage: (i32, i32),
    corruption_weight: f64,
    grid: Grid,
    weights: (f64, f64, f64),
    /// Every city the seat knows (its own and others').
    cities: Vec<(i32, i32)>,
    /// Tiles in one of our cities' crosses.
    claimed: BTreeSet<(i32, i32)>,
    capital: Option<(i32, i32)>,
    /// Tiles where a city we cannot see is suspected (`suspect_cities`).
    refused: Vec<(i32, i32)>,
    seat: usize,
    /// Wave 6B: cities of rivals menacing us, with the menace (E7).
    menacing: Vec<((i32, i32), u8)>,
    /// Wave 6B: seen land attackers of nations at war with us.
    hostile: Vec<(i32, i32)>,
    /// Tiles read so far, with their E3 tile score.
    tiles: BTreeMap<(i32, i32), Option<(SeenTile, TileScore)>>,
}

fn effective_spacing(requested: i32, rules_minimum: i32) -> i32 {
    requested.max(rules_minimum)
}

fn expansion_rings(spacing: i32, radius: i32) -> std::ops::RangeInclusive<i32> {
    spacing..=radius.max(spacing)
}

/// Add only the geography-dependent part of the centre bonus. The
/// surrounding worked tiles already include improvements and trait yields.
/// Give early scouts' discoveries a small premium only where an unclaimed
/// strategic input is actually missing, never per resource in the cross.
fn site_premium(
    strategy: &Strategy,
    advantage: (i32, i32),
    weights: (f64, f64, f64),
    fresh: bool,
    coastal: bool,
    missing_input: bool,
) -> f64 {
    let mut extra = 0.;
    if strategy.agricultural && fresh {
        extra += weights.0 * f64::from(advantage.0);
    }
    if strategy.seafaring && coastal {
        extra += weights.2 * f64::from(advantage.1);
    }
    if strategy.expansionist && missing_input {
        extra += weights.1;
    }
    extra
}

impl SiteContext {
    pub(crate) fn new(view: &SeatView<'_>, memory: &Memory) -> Self {
        let grid = Grid::new(view);
        let seat = view.seat();
        let relations = view.relations();
        let at_war = |owner: usize| {
            owner != seat
                && relations
                    .iter()
                    .find(|rel| rel.rival == owner)
                    .is_none_or(|rel| rel.pact == Pact::War)
        };
        // Wave 8C: a rival at war with us counts as menace 2 here even when
        // E7 lets our border off the front because we outmatch it: a new
        // city starts at size 1, and the outmatched rival still walks in.
        let mut menace_of: BTreeMap<usize, u8> = BTreeMap::new();
        let menacing = view
            .known_cities()
            .into_iter()
            .filter(|city| city.owner != seat)
            .filter_map(|city| {
                let level = *menace_of.entry(city.owner).or_insert_with(|| {
                    if at_war(city.owner) {
                        2
                    } else {
                        defense::menace(view, memory, &relations, city.owner)
                    }
                });
                (level > 0).then_some(((city.x, city.y), level))
            })
            .collect();
        let hostile = view
            .seen_units()
            .into_iter()
            .filter(|unit| {
                at_war(unit.owner)
                    && unit.kind.is_military()
                    && !unit.kind.is_naval()
                    && unit.kind.stats().attack > 0
            })
            .map(|unit| (unit.x, unit.y))
            .collect();
        Self {
            grid,
            missing: super::resources::missing_for(view, memory),
            strategy: Strategy::read(view),
            site_advantage: view.site_trait_opportunity(),
            policy: super::profile::Expansion {
                min_city_spacing: effective_spacing(
                    memory.profile.expansion.min_city_spacing,
                    view.minimum_city_distance(),
                ),
                ..site_policy(memory)
            },
            corruption_weight: memory.profile.planning.corruption_weight,
            weights: tile_weights(view),
            cities: view
                .known_cities()
                .iter()
                .map(|city| (city.x, city.y))
                .collect(),
            claimed: view
                .cities()
                .iter()
                .flat_map(|city| fat_cross((city.x, city.y)))
                .filter_map(|position| grid.normalize(position))
                .collect(),
            capital: capital(view),
            refused: memory.refused_sites.clone(),
            seat,
            menacing,
            hostile,
            tiles: BTreeMap::new(),
        }
    }

    pub(crate) fn grid(&self) -> Grid {
        self.grid
    }

    /// The tile and its E3 score: the best of the tile as it is and with
    /// each improvement it could take.
    fn tile(&mut self, view: &SeatView<'_>, position: (i32, i32)) -> Option<(SeenTile, TileScore)> {
        let position = self.grid.normalize(position)?;
        let (wf, ws, wt) = self.weights;
        self.tiles
            .entry(position)
            .or_insert_with(|| {
                let tile = view.tile(position.0, position.1)?;
                let yields = view.tile_yield(position.0, position.1)?;
                let score = |(food, shields, trade): (i32, i32, i32)| TileScore {
                    value: wf * f64::from(food) + ws * f64::from(shields) + wt * f64::from(trade),
                    shields,
                    trade,
                };
                let best = yields
                    .improvements
                    .iter()
                    .filter(|improvement| counts(improvement.kind, improvement.allowed))
                    .map(|improvement| score(improvement.yields))
                    .fold(score(yields.now), |best, next| {
                        if next.value > best.value { next } else { best }
                    });
                Some((tile, best))
            })
            .clone()
    }

    /// The site's E3 score before travel, or `None` where the seat may not
    /// settle as far as this cheap check knows (unknown or water tile,
    /// another nation's border, too near a known city).
    pub(crate) fn score(&mut self, view: &SeatView<'_>, site: (i32, i32)) -> Option<f64> {
        let site = self.grid.normalize(site)?;
        let (centre, centre_score) = self.tile(view, site)?;
        let grid = self.grid;
        if centre.terrain.is_water()
            || !centre.terrain.allows_city()
            || centre.owner.is_some_and(|owner| owner != self.seat)
            || self
                .cities
                .iter()
                .any(|&city| grid.distance(city, site) < self.policy.min_city_spacing)
            // Where a city we cannot see is suspected (`suspect_cities`):
            // the spacing rule bars the tiles around it.
            || self
                .refused
                .iter()
                .any(|&tile| grid.distance(tile, site) < self.policy.min_city_spacing)
            || self
                .menacing
                .iter()
                .any(|&(city, level)| level >= 2 && grid.distance(city, site) <= FRONT_SITE_RADIUS)
            || self
                .hostile
                .iter()
                .any(|&unit| grid.distance(unit, site) <= HOSTILE_SITE_RADIUS)
        {
            return None;
        }
        let menaced = self
            .menacing
            .iter()
            .filter(|&&(city, _)| grid.distance(city, site) <= FRONT_SITE_RADIUS)
            .count();
        let cross = fat_cross(site);
        let mut scores = Vec::with_capacity(cross.len());
        // One extra bonus per missing input, only for unclaimed sources.
        let mut inputs = Vec::new();
        if centre.owner.is_none()
            && let Some(r) = centre.resource.filter(|r| self.missing.contains(r))
        {
            inputs.push(r);
        }
        let mut resources = 0;
        let mut overlap = 0;
        for &position in &cross[1..] {
            let Some(position) = grid.normalize(position) else {
                continue;
            };
            overlap += usize::from(self.claimed.contains(&position));
            if let Some((tile, score)) = self.tile(view, position) {
                scores.push(score);
                if tile.owner.is_none()
                    && let Some(r) = tile
                        .resource
                        .filter(|r| self.missing.contains(r) && !inputs.contains(r))
                {
                    inputs.push(r);
                }
                resources += usize::from(
                    tile.resource
                        .is_some_and(|resource| resource.is_luxury() || resource.is_strategic()),
                );
            }
        }
        scores.sort_by(|a, b| b.value.total_cmp(&a.value));
        let worked = &scores[..scores.len().min(SIZE_GOAL)];
        let mut total = centre_score.value + worked.iter().map(|tile| tile.value).sum::<f64>();
        if self.corruption_weight > 0.0 && self.capital.is_some() {
            let shields =
                centre_score.shields + worked.iter().map(|tile| tile.shields).sum::<i32>();
            let trade = centre_score.trade + worked.iter().map(|tile| tile.trade).sum::<i32>();
            if let Some((kept_shields, kept_trade)) =
                view.site_output(site.0, site.1, SIZE_GOAL as i32, shields, trade)
            {
                let (_, ws, wt) = self.weights;
                total -= self.corruption_weight
                    * (ws * f64::from(shields - kept_shields) + wt * f64::from(trade - kept_trade));
            }
        }
        let neighbours: Vec<Terrain> = grid
            .ring(site, 1)
            .into_iter()
            .filter_map(|position| self.tile(view, position))
            .map(|(tile, _)| tile.terrain)
            .collect();
        let fresh = view.has_fresh_water(site.0, site.1);
        if fresh {
            total += self.policy.fresh_water_bonus;
        }
        let coastal = neighbours
            .iter()
            .any(|terrain| matches!(terrain, Terrain::Coast | Terrain::Sea | Terrain::Ocean));
        total += site_premium(
            &self.strategy,
            self.site_advantage,
            self.weights,
            fresh,
            coastal,
            !inputs.is_empty(),
        );
        if coastal {
            total += self.policy.coast_bonus;
        }
        total += self.policy.resource_bonus * (resources + inputs.len()) as f64;
        total -= self.policy.overlap_penalty * overlap as f64;
        total -= P_MENACE_SITE * menaced as f64;
        if let Some(capital) = self.capital {
            total -= self.policy.distance_penalty * f64::from(grid.distance(capital, site));
        }
        Some(total)
    }
}

/// Prefer durable growth and shipping where the strategy can use them.
/// Expansion remains subject to real site yields, spacing and visible danger.
fn site_policy(memory: &Memory) -> super::profile::Expansion {
    let mut plan = memory.profile.expansion;
    let d = &memory.director;
    if d.enabled {
        let p = d.priorities;
        plan.coast_bonus *= 1.0 + f64::from(p.maritime.saturating_sub(45)) / 55.0;
        plan.fresh_water_bonus *= 1.0 + f64::from(p.expansion.saturating_sub(60)) / 100.0;
        if d.crisis || d.recovering {
            plan.distance_penalty *= 1.5;
        }
    }
    plan
}

/// Where a city we cannot see may stand, after the game refused a founding
/// at `site` that our own check allowed. The site is nobody's land, so the
/// city is two tiles off, on a tile we do not know or know as another
/// nation's, and the tiles between it and the site that we know are all
/// that nation's land. With no such tile (a border we have not seen), the
/// site itself stands in for the city.
pub(crate) fn suspect_cities(view: &SeatView<'_>, site: (i32, i32)) -> Vec<(i32, i32)> {
    let grid = Grid::new(view);
    let seat = view.seat();
    let foreign = |tile: (i32, i32)| {
        view.tile(tile.0, tile.1)
            .map(|seen| seen.owner.filter(|&owner| owner != seat))
    };
    let suspects: Vec<(i32, i32)> = grid
        .ring(site, 2)
        .into_iter()
        .filter(|&tile| {
            // Unknown, or known as foreign land.
            let owner = match foreign(tile) {
                None => None,
                Some(Some(owner)) => Some(owner),
                Some(None) => return false,
            };
            let between: Vec<Option<Option<usize>>> = grid
                .ring(tile, 1)
                .into_iter()
                .filter(|&near| grid.distance(near, site) == 1)
                .map(foreign)
                .collect();
            let known: Vec<usize> = between.iter().filter_map(|seen| seen.flatten()).collect();
            // Every tile between that we know is foreign, one at least is,
            // and all belong to the one nation.
            !known.is_empty()
                && between.iter().all(|seen| !matches!(seen, Some(None)))
                && known.iter().all(|&near| near == owner.unwrap_or(known[0]))
        })
        .collect();
    if suspects.is_empty() {
        vec![site]
    } else {
        suspects
    }
}

/// Wave 8C: whether a settler's site still passes E3's checks, the front
/// and the seen enemies among them. A site chosen in peace was kept when a
/// war began: in the wave-8 games eight cities founded on such sites during
/// a war were lost at size 1, most within 15 turns.
pub(crate) fn site_still_good(view: &SeatView<'_>, memory: &Memory, site: (i32, i32)) -> bool {
    SiteContext::new(view, memory).score(view, site).is_some()
}

/// The site a settler should head for: the best E3 score less its travel,
/// at least `MIN_CITY_SPACING` from the sites other settlers are heading
/// for, legal by the view and reachable. Returns the site and its travel
/// turns.
pub(crate) fn choose_site(
    view: &SeatView<'_>,
    memory: &Memory,
    settler: &OwnUnit,
    taken: &[(i32, i32)],
    refused: Option<((i32, i32), u8)>,
) -> Option<((i32, i32), u32)> {
    let mut context = SiteContext::new(view, memory);
    let grid = context.grid();
    let spacing = context.policy.min_city_spacing;
    let moves = settler.kind.stats().moves.max(1);
    let here = grid.normalize((settler.x, settler.y))?;
    let land = land_from(view, grid, &[here]);
    let mut candidates: Vec<(f64, (i32, i32))> = (0..=SEARCH_RADIUS)
        .flat_map(|radius| {
            if radius == 0 {
                vec![here]
            } else {
                grid.ring(here, radius)
            }
        })
        .filter(|&site| {
            refused.is_none_or(|(last, failures)| {
                grid.distance(last, site) >= i32::from(failures).min(spacing)
            }) && land.contains(&site)
                && taken
                    .iter()
                    .all(|&other| grid.distance(other, site) >= spacing)
        })
        .filter_map(|site| {
            let score = context.score(view, site)?;
            // A first guess at the travel; the best are planned exactly.
            let travel = f64::from(grid.distance(here, site)) / f64::from(moves);
            Some((score - P_TRAVEL * travel, site))
        })
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    // E3's choice: the best exact score, the first found among equals,
    // stopping at the first guess below it.
    let mut best: Option<(f64, (i32, i32), u32)> = None;
    let mut tries = 0;
    for &(guess, site) in &candidates {
        // The exact travel usually only adds to the guess's lower bound of
        // one step per move, so a guess below the best found rarely wins.
        if best.is_some_and(|(score, ..)| guess < score) || tries >= PATH_TRIES {
            break;
        }
        if let Some(found) = exact(view, &mut context, settler, site, &mut tries)
            && best.is_none_or(|least| found.0 > least.0)
        {
            best = Some(found);
        }
    }
    best.map(|(_, site, turns)| (site, turns))
}
/// A candidate's exact E3 score less its planned travel, with the travel;
/// `None` where the seat may not found or cannot reach. Each planned
/// route counts against `tries`.
fn exact(
    view: &SeatView<'_>,
    context: &mut SiteContext,
    settler: &OwnUnit,
    site: (i32, i32),
    tries: &mut usize,
) -> Option<(f64, (i32, i32), u32)> {
    if !view.can_found_at(site.0, site.1) {
        return None;
    }
    *tries += 1;
    let turns = view.travel_turns(settler.id, site.0, site.1)?;
    let turns = u32::try_from(turns).unwrap_or(0);
    let score = context.score(view, site)?;
    Some((score - P_TRAVEL * f64::from(turns), site, turns))
}

/// The known land joined to `starts` by known land: where a settler can
/// walk. The Director considers unconnected shores in its naval review.
fn land_from(view: &SeatView<'_>, grid: Grid, starts: &[(i32, i32)]) -> BTreeSet<(i32, i32)> {
    let mut land: BTreeSet<(i32, i32)> = starts.iter().copied().collect();
    let mut frontier: Vec<(i32, i32)> = starts.to_vec();
    while let Some(tile) = frontier.pop() {
        for next in grid.ring(tile, 1) {
            if !land.contains(&next)
                && view
                    .tile(next.0, next.1)
                    .is_some_and(|seen| !seen.terrain.is_water())
            {
                land.insert(next);
                frontier.push(next);
            }
        }
    }
    land
}

/// Whether a site scoring at least `minimum` (before travel) lies within
/// `radius` of one of our cities on land they can walk to (E8's Expand
/// test).
pub(crate) fn good_site_remains(
    view: &SeatView<'_>,
    memory: &Memory,
    radius: i32,
    minimum: f64,
) -> bool {
    let mut context = SiteContext::new(view, memory);
    let grid = context.grid();
    let cities = view.cities();
    let centres: Vec<(i32, i32)> = cities.iter().map(|city| (city.x, city.y)).collect();
    let land = land_from(view, grid, &centres);
    let mut checked = 0;
    for city in &cities {
        for r in expansion_rings(context.policy.min_city_spacing, radius) {
            for site in grid.ring((city.x, city.y), r) {
                if !land.contains(&site) {
                    continue;
                }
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

#[test]
fn reservation_spacing_and_expansion_rings_respect_campaign_limits() {
    for (requested, first, last) in [(2, 3, 7), (3, 3, 7), (7, 7, 7), (8, 8, 8)] {
        let spacing = effective_spacing(requested, 3);
        assert_eq!(spacing, first);
        assert_eq!(expansion_rings(spacing, 7), first..=last);
        assert!(!expansion_rings(spacing, 7).is_empty());
    }
}

#[test]
fn settlement_preferences_depend_on_visible_opportunities() {
    let delta = |strategy: &Strategy, advantage, fresh, coastal, missing| {
        site_premium(
            strategy,
            advantage,
            WEIGHTS_ANCIENT,
            fresh,
            coastal,
            missing,
        )
    };
    let farming = Strategy {
        agricultural: true,
        ..Strategy::default()
    };
    // Fresh water reverses a slight deficit during Despotism. Without
    // the tile penalty, the centre bonus also applies at the dry site.
    assert!(98. + delta(&farming, (1, 0), true, false, false) > 100.);
    assert_eq!(delta(&farming, (1, 0), false, false, false), 0.);
    assert_eq!(delta(&farming, (0, 0), true, false, false), 0.);
    let portugal = Strategy {
        expansionist: true,
        seafaring: true,
        ..Strategy::default()
    };
    assert_eq!(delta(&portugal, (0, 1), true, false, false), 0.);
    assert_eq!(delta(&portugal, (0, 1), false, true, false), 1.);
    assert_eq!(delta(&portugal, (0, 1), false, true, true), 3.);
}
