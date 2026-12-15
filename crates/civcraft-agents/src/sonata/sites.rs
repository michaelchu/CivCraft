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

use super::constants::{
    FRONT_SITE_RADIUS, HOSTILE_SITE_RADIUS, P_MENACE_SITE, P_TRAVEL, PATH_TRIES, SEARCH_RADIUS,
    SITE_IMAGINE_MIN_TURNS, SITE_IMAGINE_TURNS, SITE_TIE_BREAK, SITE_TIE_MIN_APART,
    SITE_TIE_PERCENT, WEIGHTS_ANCIENT, WEIGHTS_LATER,
};
use super::defense;
use super::economy::capital;
use super::geometry::{Grid, fat_cross};
use super::memory::Memory;
use civcraft_sim::agent_api::{
    Assumptions, Command, IMAGINED_GAMES_PER_TURN, IMAGINED_TURNS_PER_TURN, ImaginedGame, OwnUnit,
    Pact, SeatView, SeenTile, Tech, Terrain, UnitId, WorkKind,
};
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
    policy: super::profile::Expansion,
    corruption_weight: f64,
    grid: Grid,
    weights: (f64, f64, f64),
    /// Every city the seat knows (its own and others').
    cities: Vec<(i32, i32)>,
    /// Tiles in one of our cities' crosses.
    claimed: BTreeSet<(i32, i32)>,
    capital: Option<(i32, i32)>,
    seat: usize,
    /// Wave 6B: cities of rivals menacing us, with the menace (E7).
    menacing: Vec<((i32, i32), u8)>,
    /// Wave 6B: seen land attackers of nations at war with us.
    hostile: Vec<(i32, i32)>,
    /// Tiles read so far, with their E3 tile score.
    tiles: BTreeMap<(i32, i32), Option<(SeenTile, TileScore)>>,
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
            policy: memory.profile.expansion,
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
        let mut resources = 0;
        let mut overlap = 0;
        for &position in &cross[1..] {
            let Some(position) = grid.normalize(position) else {
                continue;
            };
            overlap += usize::from(self.claimed.contains(&position));
            if let Some((tile, score)) = self.tile(view, position) {
                scores.push(score);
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
        if centre.river || neighbours.contains(&Terrain::Lake) {
            total += self.policy.fresh_water_bonus;
        }
        if neighbours
            .iter()
            .any(|terrain| matches!(terrain, Terrain::Coast | Terrain::Sea | Terrain::Ocean))
        {
            total += self.policy.coast_bonus;
        }
        total += self.policy.resource_bonus * resources as f64;
        total -= self.policy.overlap_penalty * overlap as f64;
        total -= P_MENACE_SITE * menaced as f64;
        if let Some(capital) = self.capital {
            total -= self.policy.distance_penalty * f64::from(grid.distance(capital, site));
        }
        Some(total)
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
/// for, legal by the view and reachable. When the runner-up is a near-tie
/// (wave 9, [`tie_break`]) imagined games may choose between them. Returns
/// the site and its travel turns.
pub(crate) fn choose_site(
    view: &SeatView<'_>,
    memory: &mut Memory,
    settler: &OwnUnit,
    taken: &[(i32, i32)],
) -> Option<((i32, i32), u32)> {
    let mut context = SiteContext::new(view, memory);
    let grid = context.grid();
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
            land.contains(&site)
                && taken.iter().all(|&other| {
                    grid.distance(other, site) >= memory.profile.expansion.min_city_spacing
                })
        })
        .filter_map(|site| {
            let score = context.score(view, site)?;
            // A first guess at the travel; the best are planned exactly.
            let travel = f64::from(grid.distance(here, site)) / f64::from(moves);
            Some((score - P_TRAVEL * travel, site))
        })
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    // E3's choice, as before wave 9: the best exact score, the first found
    // among equals, stopping at the first guess below it.
    let mut best: Option<(f64, (i32, i32), u32)> = None;
    let mut others: Vec<(f64, (i32, i32), u32)> = Vec::new();
    let mut tries = 0;
    let mut next = 0;
    while next < candidates.len() {
        let (guess, site) = candidates[next];
        // The exact travel usually only adds to the guess's lower bound of
        // one step per move, so a guess below the best found rarely wins.
        if best.is_some_and(|(score, ..)| guess < score) || tries >= PATH_TRIES {
            break;
        }
        next += 1;
        if let Some(found) = exact(view, &mut context, settler, site, &mut tries) {
            match best {
                Some(least) if found.0 <= least.0 => others.push(found),
                Some(least) => {
                    others.push(least);
                    best = Some(found);
                }
                None => best = Some(found),
            }
        }
    }
    let (best_score, best, best_turns) = best?;
    // Wave 9: the sites whose guess still ties with the best are scored
    // too, within the same `PATH_TRIES`, for the tie-break only.
    for &(guess, site) in &candidates[next..] {
        if guess < best_score - tie_margin(best_score) || tries >= PATH_TRIES {
            break;
        }
        others.extend(exact(view, &mut context, settler, site, &mut tries));
    }
    let runner_up = others
        .into_iter()
        .filter(|&(score, site, _)| {
            (best_score - score).abs() <= tie_margin(best_score)
                && grid.distance(site, best) >= SITE_TIE_MIN_APART
        })
        // The highest; the first found among equals.
        .reduce(|kept, other| if other.0 > kept.0 { other } else { kept });
    if let Some((score, site, turns)) = runner_up
        && let Some(chosen) = tie_break(
            view,
            memory,
            settler,
            [(best, best_turns, best_score), (site, turns, score)],
        )
    {
        return Some(chosen);
    }
    Some((best, best_turns))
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

/// Wave 9 (E3): how far from the best score a site still ties with it.
fn tie_margin(best: f64) -> f64 {
    SITE_TIE_PERCENT * best.abs()
}

/// Wave 9 (E3): the imagined turns each site of a tie-break may be played
/// this turn: what the budget has left once the sieges' share is kept
/// (sieges go first), split between the two sites, at most
/// `SITE_IMAGINE_TURNS`; `None` below `SITE_IMAGINE_MIN_TURNS` or without
/// two games to build.
fn site_turns_left(memory: &Memory) -> Option<u32> {
    let ledger = &memory.imagining;
    let turns = IMAGINED_TURNS_PER_TURN
        .saturating_sub(ledger.siege_turns)
        .saturating_sub(ledger.site_turns);
    let games = IMAGINED_GAMES_PER_TURN
        .saturating_sub(ledger.siege_games)
        .saturating_sub(ledger.site_games);
    let each = (turns / 2).min(SITE_IMAGINE_TURNS);
    (each >= SITE_IMAGINE_MIN_TURNS && games >= 2).then_some(each)
}

/// Wave 9 (E3): settles a near-tie between two sites (the better by E3
/// first) by playing each forward in an imagined game: the settler walks
/// there and founds, and the site whose new city makes more food and
/// shields a turn (its surplus, averaged over the turns it stood) is kept.
/// Switched off in wave 9 (`SITE_TIE_BREAK`): it did not earn its cost.
/// Runs only when the budget has the turns after the sieges' share, and
/// both sites can be founded with a turn to spare; otherwise, or when the
/// seat cannot imagine, `None` (E3's choice stands). An equal result keeps
/// E3's choice.
fn tie_break(
    view: &SeatView<'_>,
    memory: &mut Memory,
    settler: &OwnUnit,
    sites: [((i32, i32), u32, f64); 2],
) -> Option<((i32, i32), u32)> {
    if !SITE_TIE_BREAK {
        return None;
    }
    let turns = site_turns_left(memory)?;
    if sites.iter().any(|&(_, travel, _)| travel >= turns) {
        return None;
    }
    memory.imagining.site_turns += 2 * turns;
    memory.imagining.site_games += 2;
    let seed = u64::from(view.turn()) << 16 ^ u64::from(settler.id.get());
    let mut outputs = [0.0; 2];
    for (output, &(site, ..)) in outputs.iter_mut().zip(&sites) {
        *output = play_site(view, settler.id, site, turns, seed)?;
    }
    let pick = usize::from(outputs[1] > outputs[0]);
    let [(first, _, first_score), (second, _, second_score)] = sites;
    memory.imagining.site_traces.push(format!(
        "settler {} sites {first:?} e3 {first_score:.1} output {:.2} and {second:?} e3 \
         {second_score:.1} output {:.2} over {turns} turns, chose {:?}",
        settler.id.get(),
        outputs[0],
        outputs[1],
        sites[pick].0,
    ));
    Some((sites[pick].0, sites[pick].1))
}

/// Plays one site of a tie-break: the settler walks to `site` in an
/// imagined game and founds there, and the new city's food and shield
/// surplus is averaged over the imagined turns it stands. `None` when the
/// game cannot be played the whole way or no city was founded.
fn play_site(
    view: &SeatView<'_>,
    settler: UnitId,
    site: (i32, i32),
    turns: u32,
    seed: u64,
) -> Option<f64> {
    let mut game = view.imagine(&Assumptions {
        seed,
        ..Assumptions::default()
    })?;
    let city_at = |game: &ImaginedGame| {
        game.view()
            .cities()
            .into_iter()
            .find(|city| (city.x, city.y) == site)
            .map(|city| city.id)
    };
    let (mut total, mut held) = (0.0, 0u32);
    for turn in 0..turns {
        if turn > 0 && !game.advance_turn() {
            return None;
        }
        if let Some(city) = city_at(&game) {
            let details = game.view().city_details(city)?;
            total += f64::from(details.food_surplus + details.shield_surplus);
            held += 1;
            continue;
        }
        let unit = game
            .view()
            .units()
            .into_iter()
            .find(|unit| unit.id == settler)?;
        if (unit.x, unit.y) != site {
            game.apply(Command::GoTo(settler, site.0, site.1));
        }
        game.apply(Command::FoundCity(settler));
    }
    // The last turn's output: the city as the window leaves it.
    if game.advance_turn()
        && let Some(city) = city_at(&game)
    {
        let details = game.view().city_details(city)?;
        total += f64::from(details.food_surplus + details.shield_surplus);
        held += 1;
    }
    (held > 0).then(|| total / f64::from(held))
}

/// The known land joined to `starts` by known land: where a settler can
/// walk. Sites elsewhere need a ship, which Sonata does not plan yet.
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
        for r in memory.profile.expansion.min_city_spacing..=radius {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sonata::memory::ImagineLedger;

    fn with(ledger: ImagineLedger) -> Memory {
        Memory {
            imagining: ledger,
            ..Memory::default()
        }
    }

    #[test]
    fn a_tie_break_gets_what_the_sieges_leave() {
        // No siege in reach: the spec's five turns a site.
        assert_eq!(
            site_turns_left(&Memory::default()),
            Some(SITE_IMAGINE_TURNS)
        );
        // One siege (3 turns, 6 games): 7 turns left, 3 a site.
        let one = with(ImagineLedger {
            siege_turns: 3,
            siege_games: 6,
            ..ImagineLedger::default()
        });
        assert_eq!(site_turns_left(&one), Some(3));
        // Two sieges: 4 left, 2 a site.
        let two = with(ImagineLedger {
            siege_turns: 6,
            siege_games: 12,
            ..ImagineLedger::default()
        });
        assert_eq!(site_turns_left(&two), Some(2));
        // A tie-break already made this turn took the rest.
        let spent = with(ImagineLedger {
            site_turns: 10,
            site_games: 2,
            ..ImagineLedger::default()
        });
        assert_eq!(site_turns_left(&spent), None);
    }

    #[test]
    fn the_tie_margin_is_a_share_of_the_best_score() {
        assert!((tie_margin(60.0) - 6.0).abs() < 1e-9);
        assert!((tie_margin(-20.0) - 2.0).abs() < 1e-9);
    }
}
