//! A small fixed opponent for tests and comparisons. It is predictable, not
//! good, and draws no random numbers.
//!
//! - Cities build a Spearman or Warrior if unguarded, then a Settler while
//!   under the city target, then a second guard, a Temple,
//!   a Granary, a Library and Coinage.
//! - It researches the cheapest advance and takes the first government of
//!   [`GOVERNMENTS`] it may, never again one its people overthrew.
//! - The first Settler prefers nearby food over a barren start. Other
//!   Settlers found at the nearest legal site, or walk to the edge of the
//!   known land to find one. Once a game, for its second city, it instead
//!   plays its two nearest sites forward in an imagined game and heads for the
//!   one that comes out ahead; when it cannot imagine it keeps the usual rule.
//!   Soldiers fortify in the nearest of its cities.
//!   Workers take the job on their tile with the most food, shields, commerce,
//!   and with none walk to the nearest tile in the borders without a road.
//! - It declines every deal, proposes none, keeps captured cities and
//!   abstains.
//!
//! Its saved memory is the city target, what became of that comparison, the
//! government it last asked for, those that collapsed on it and sites refused
//! despite looking legal on the known map.

use civcraft_sim::agent_api::{
    AgentMemory, Assumptions, Building, CaptureResponse, CityId, Command, Government, ImaginedGame,
    OwnCity, OwnUnit, Pending, Production, Prompt, SeatAgent, SeatTurn, SeatView, Tech, UnitId,
    UnitKind, WorkKind, WorkOption,
};

/// The layout of the saved memory: this byte, the city target, a tag for
/// [`SecondSite`], the chosen column and row, little-endian, then the
/// government last asked for (its place in [`GOVERNMENTS`] plus one, or 0)
/// and a bit for each that collapsed. Old saves stop here. Refused sites
/// follow as zero or more little-endian column/row pairs.
const MEMORY_VERSION: u8 = 3;
const HEADER_LEN: usize = 13;
const REFUSED_SITES: usize = 16;
const CITY_TARGET: u8 = 4;

/// Turns each of the two compared sites is played forward. Both together are
/// the imagined turns a seat has in one turn.
const IMAGINED_SITE_TURNS: u32 = 5;

/// Governments by preference.
const GOVERNMENTS: [Government; 3] = [
    Government::MONARCHY,
    Government::REPUBLIC,
    Government::DESPOTISM,
];

/// How many steps out a settler looks for a site.
const SEARCH_RADIUS: i32 = 12;
/// How many places with no route a settler tries before it waits a turn: each
/// costs a path search.
const UNREACHABLE_LIMIT: usize = 12;
/// How many reachable destinations a settler has to choose from.
const DESTINATIONS: usize = 8;

pub(crate) struct Scripted;

impl SeatAgent for Scripted {
    fn take_turn(&self, turn: &mut SeatTurn<'_>) {
        let mut notes = Notes::read(turn.memory());
        let target = usize::from(notes.target);
        if turn.view().cities().len() >= 2 {
            notes.second_site = SecondSite::Closed;
        }
        settle_pending(turn);
        choose_government(turn, &mut notes);
        choose_research(turn);
        for city in turn.view().cities() {
            // Read again: an earlier city's choice may change this one's.
            let view = turn.view();
            let production = production_for(&view, &city, target);
            if production != city.production {
                turn.apply(Command::Produce(city.id, production));
            }
        }
        let units: Vec<UnitId> = turn.view().units().iter().map(|unit| unit.id).collect();
        for id in units {
            let Some(unit) = own_unit(&turn.view(), id) else {
                continue;
            };
            if unit.kind.stats().can_found {
                order_settler(turn, &unit, &mut notes);
            } else if unit.kind.stats().can_work {
                order_worker(turn, &unit);
            } else if unit.kind.is_military() {
                order_soldier(turn, &unit);
            }
        }
        settle_pending(turn);
        *turn.memory() = notes.write();
    }

    fn answer(&self, view: &SeatView<'_>, memory: &mut AgentMemory, prompt: &Prompt) -> Command {
        let target = usize::from(Notes::read(memory).target);
        match prompt {
            Prompt::ChooseProduction { city } => {
                Command::Produce(*city, production_of(view, *city, target))
            }
            Prompt::ChooseResearch => Command::Research(
                cheapest(view, view.research_choices()).unwrap_or_else(|| view.researching()),
            ),
            // The game asks only after an overthrow: a revolution the seat
            // starts itself names its successor.
            Prompt::ChooseGovernment => {
                let mut notes = Notes::read(memory);
                notes.collapsed();
                let choice = notes.government(view.government(), &view.available_governments());
                if let Some(government) = choice {
                    notes.asked(government);
                }
                *memory = notes.write();
                Command::Government(choice.unwrap_or_else(|| view.government()))
            }
            Prompt::DealOffered { from, .. } => Command::DeclineOffer(*from),
            Prompt::CaptureCity { .. } => Command::answer_capture(CaptureResponse::Keep),
            Prompt::FreeAdvance => {
                Command::ChooseFreeAdvance(free_advance(view).unwrap_or_else(|| view.researching()))
            }
            Prompt::HoldElection => Command::HoldElection(false),
            // A vote for nobody; also the answer to a prompt added later,
            // which takes its default when this is the wrong kind.
            _ => Command::Vote(None),
        }
    }
}

/// What has become of the one comparison of sites for the second city.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SecondSite {
    /// Not compared yet.
    Open,
    /// Nothing more is compared or followed: the comparison gave no choice,
    /// the choice could not be founded, or the seat has had a second city.
    Closed,
    /// Compared: the settler heads for this column and row.
    Chosen(i32, i32),
}

/// What the agent saves between turns.
struct Notes {
    target: u8,
    second_site: SecondSite,
    /// The place in [`GOVERNMENTS`] plus one of the government last asked
    /// for, or 0.
    asked: u8,
    /// A bit for each of [`GOVERNMENTS`] that was overthrown.
    overthrown: u8,
    refused: Vec<(i32, i32)>,
}

impl Notes {
    /// The saved notes, writing fresh ones first when the memory is empty or
    /// in another layout.
    fn read(memory: &mut AgentMemory) -> Self {
        if !(HEADER_LEN..=HEADER_LEN + REFUSED_SITES * 8).contains(&memory.len())
            || !(memory.len() - HEADER_LEN).is_multiple_of(8)
            || memory[0] != MEMORY_VERSION
        {
            *memory = Self {
                target: CITY_TARGET,
                second_site: SecondSite::Open,
                asked: 0,
                overthrown: 0,
                refused: Vec::new(),
            }
            .write();
        }
        let number = |at: usize| i32::from_le_bytes(std::array::from_fn(|byte| memory[at + byte]));
        Self {
            target: memory[1],
            second_site: match memory[2] {
                1 => SecondSite::Chosen(number(3), number(7)),
                2 => SecondSite::Closed,
                _ => SecondSite::Open,
            },
            asked: memory[11],
            overthrown: memory[12],
            refused: (HEADER_LEN..memory.len())
                .step_by(8)
                .map(|i| (number(i), number(i + 4)))
                .collect(),
        }
    }

    /// The first of [`GOVERNMENTS`] the seat has or may take, leaving out
    /// those overthrown. Despotism is never left out.
    fn government(&self, current: Government, available: &[Government]) -> Option<Government> {
        GOVERNMENTS
            .into_iter()
            .enumerate()
            .find(|&(place, government)| {
                (government == Government::DESPOTISM || self.overthrown & (1 << place) == 0)
                    && (government == current || available.contains(&government))
            })
            .map(|(_, government)| government)
    }

    fn asked(&mut self, government: Government) {
        if let Some(place) = GOVERNMENTS.iter().position(|&own| own == government) {
            self.asked = place as u8 + 1;
        }
    }

    /// The government last asked for was overthrown.
    fn collapsed(&mut self) {
        if self.asked > 0 {
            self.overthrown |= 1 << (self.asked - 1);
        }
    }

    fn write(self) -> AgentMemory {
        let (tag, x, y) = match self.second_site {
            SecondSite::Open => (0, 0, 0),
            SecondSite::Chosen(x, y) => (1, x, y),
            SecondSite::Closed => (2, 0, 0),
        };
        let mut memory = vec![MEMORY_VERSION, self.target, tag];
        memory.extend(i32::to_le_bytes(x));
        memory.extend(i32::to_le_bytes(y));
        memory.extend([self.asked, self.overthrown]);
        for (x, y) in self.refused {
            memory.extend(x.to_le_bytes());
            memory.extend(y.to_le_bytes());
        }
        memory
    }
}

/// Keeps captured cities and takes a waiting free advance.
fn settle_pending(turn: &mut SeatTurn<'_>) {
    for pending in turn.view().pending() {
        match pending {
            Pending::Capture(_) => turn.apply(Command::answer_capture(CaptureResponse::Keep)),
            Pending::FreeAdvance(choices) => {
                let choice = cheapest(&turn.view(), choices);
                choice.is_some_and(|tech| turn.apply(Command::ChooseFreeAdvance(tech)))
            }
        };
    }
}

/// Changes government when a better one is open; anarchy is left to end.
fn choose_government(turn: &mut SeatTurn<'_>, notes: &mut Notes) {
    let view = turn.view();
    let current = view.government();
    if current == Government::ANARCHY {
        return;
    }
    if let Some(government) = notes.government(current, &view.available_governments())
        && government != current
        && turn.apply(Command::Government(government))
    {
        notes.asked(government);
    }
}

fn cheapest(view: &SeatView<'_>, choices: Vec<Tech>) -> Option<Tech> {
    choices
        .into_iter()
        .min_by_key(|&tech| (view.tech_cost(tech), tech.0))
}

fn free_advance(view: &SeatView<'_>) -> Option<Tech> {
    view.pending()
        .into_iter()
        .find_map(|pending| match pending {
            Pending::FreeAdvance(choices) => cheapest(view, choices),
            Pending::Capture(_) => None,
        })
}

/// Picks the cheapest advance once the current one is done; switching sooner
/// would waste research.
fn choose_research(turn: &mut SeatTurn<'_>) {
    let view = turn.view();
    let choices = view.research_choices();
    if choices.contains(&view.researching()) {
        return;
    }
    if let Some(tech) = cheapest(&view, choices) {
        turn.apply(Command::Research(tech));
    }
}

/// Soldiers of the seat standing on (x, y).
fn guards(units: &[OwnUnit], x: i32, y: i32) -> usize {
    units
        .iter()
        .filter(|unit| (unit.x, unit.y) == (x, y) && unit.kind.is_military())
        .count()
}

fn production_of(view: &SeatView<'_>, city: CityId, target: usize) -> Production {
    view.cities()
        .iter()
        .find(|own| own.id == city)
        .map_or(Production::Building(Building::COINAGE), |own| {
            production_for(view, own, target)
        })
}

fn production_for(view: &SeatView<'_>, city: &OwnCity, target: usize) -> Production {
    let guards = guards(&view.units(), city.x, city.y);
    let soldiers = [UnitKind::Spearman, UnitKind::Warrior].map(Production::Unit);
    let settler = (view.cities().len() < target).then_some(Production::Unit(UnitKind::Settler));
    // An undefended town can lose population before it can pay for a Settler.
    let first_guard = (guards == 0).then_some(soldiers);
    let second_guard = (guards < 2).then_some(soldiers);
    first_guard
        .into_iter()
        .flatten()
        .chain(settler)
        .chain(second_guard.into_iter().flatten())
        .chain([Building::TEMPLE, Building::GRANARY, Building::LIBRARY].map(Production::Building))
        .find(|choice| city.build_choices.contains(choice))
        .unwrap_or(Production::Building(Building::COINAGE))
}

fn own_unit(view: &SeatView<'_>, id: UnitId) -> Option<OwnUnit> {
    view.units().into_iter().find(|unit| unit.id == id)
}

/// The position `dx` and `dy` steps along the map's two diagonals from (x, y).
/// Rows are staggered, so a column depends on the row's parity. The column
/// may lie past the seam and the row off the map: the view takes both.
fn offset((x, y): (i32, i32), dx: i32, dy: i32) -> (i32, i32) {
    let row = y + dx + dy;
    let doubled = 2 * x + y.rem_euclid(2) + dx - dy;
    ((doubled - row.rem_euclid(2)).div_euclid(2), row)
}

/// The positions exactly `radius` steps from `centre`, in a fixed order.
fn ring(centre: (i32, i32), radius: i32) -> impl Iterator<Item = (i32, i32)> {
    (-radius..=radius).flat_map(move |dy| {
        (-radius..=radius)
            .filter(move |dx| dx.abs().max(dy.abs()) == radius)
            .map(move |dx| offset(centre, dx, dy))
    })
}

/// Whether the known tile at `position` borders land the seat knows nothing
/// of, so that walking there may show a site.
fn borders_the_unknown(view: &SeatView<'_>, position: (i32, i32)) -> bool {
    ring(position, 1).any(|(x, y)| y >= 0 && view.tile(x, y).is_none())
}

/// The nearest positions other than the unit's own that pass `wanted` and
/// that the unit has a route to, nearest first.
///
/// Normalize columns before checking sites or issuing orders. A view
/// accepts wrapped coordinates, but GoTo needs an in-bounds destination.
fn nearest_reachable(
    view: &SeatView<'_>,
    unit: &OwnUnit,
    wanted: impl Fn((i32, i32)) -> bool,
) -> Vec<(i32, i32)> {
    let mut found = Vec::new();
    let mut unreachable = 0;
    let map = view.map_size();
    let candidates = (1..=SEARCH_RADIUS)
        .flat_map(|radius| ring((unit.x, unit.y), radius))
        .map(|(x, y)| {
            (
                if map.wraps_horizontally {
                    x.rem_euclid(map.width)
                } else {
                    x
                },
                y,
            )
        })
        .filter(|&(x, y)| {
            (0..map.width).contains(&x) && (0..map.height).contains(&y) && wanted((x, y))
        });
    for (x, y) in candidates {
        if view.move_path(unit.id, x, y).is_some() {
            found.push((x, y));
        } else {
            unreachable += 1;
        }
        if found.len() == DESTINATIONS || unreachable == UNREACHABLE_LIMIT {
            break;
        }
    }
    found
}

/// Sends the unit to the first of `destinations` the game accepts.
fn go_to_first(
    turn: &mut SeatTurn<'_>,
    unit: &OwnUnit,
    destinations: Vec<(i32, i32)>,
) -> Option<(i32, i32)> {
    destinations
        .into_iter()
        .find(|&(x, y)| turn.apply(Command::GoTo(unit.id, x, y)))
}

/// Founds a city where the settler stands, if it may.
fn found_here(turn: &mut SeatTurn<'_>, unit: &OwnUnit, notes: &mut Notes) -> bool {
    let site = (unit.x, unit.y);
    if unit.moves_left <= 0
        || notes.refused.contains(&site)
        || !turn.view().can_found_at(unit.x, unit.y)
    {
        return false;
    }
    if turn.apply(Command::FoundCity(unit.id)) {
        return true;
    }
    // An unseen city can make a seemingly legal position too close.
    // Share the refusal so the next Settler avoids the same dead end.
    if notes.refused.len() == REFUSED_SITES {
        notes.refused.remove(0);
    }
    notes.refused.push(site);
    false
}

/// Founds at once if a walk to `destination` ended with movement to spare.
fn found_on_arrival(
    turn: &mut SeatTurn<'_>,
    unit: UnitId,
    destination: (i32, i32),
    notes: &mut Notes,
) {
    if let Some(arrived) = own_unit(&turn.view(), unit)
        && destination == (arrived.x, arrived.y)
    {
        found_here(turn, &arrived, notes);
    }
}

/// How a site looked when its imagined turns ran out. A later field counts
/// only between sites equal in the earlier ones.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SiteScore {
    founded: bool,
    size: i32,
    units: usize,
    treasury: i32,
    turns_held: u32,
}

/// Walks the settler of an imagined game to `site`, founds there, has the new
/// city build a Warrior, and scores what the seat then holds. `None` when the
/// game cannot be played the whole way.
fn play_site(mut game: ImaginedGame, settler: UnitId, site: (i32, i32)) -> Option<SiteScore> {
    let city_there = |game: &ImaginedGame| {
        game.view()
            .cities()
            .into_iter()
            .find(|city| (city.x, city.y) == site)
    };
    let mut turns_held = 0;
    for turn in 0..=IMAGINED_SITE_TURNS {
        if turn > 0 && !game.advance_turn() {
            return None;
        }
        if let Some(unit) = own_unit(&game.view(), settler) {
            if (unit.x, unit.y) != site {
                game.apply(Command::GoTo(settler, site.0, site.1));
            }
            let arrived =
                own_unit(&game.view(), settler).is_some_and(|unit| (unit.x, unit.y) == site);
            if arrived
                && game.apply(Command::FoundCity(settler))
                && let Some(city) = city_there(&game)
            {
                game.apply(Command::Produce(
                    city.id,
                    Production::Unit(UnitKind::Warrior),
                ));
            }
        }
        turns_held += u32::from(city_there(&game).is_some());
    }
    let city = city_there(&game);
    let view = game.view();
    Some(SiteScore {
        founded: city.is_some(),
        size: city.map_or(0, |city| city.size),
        units: view.units().len(),
        treasury: view.treasury(),
        turns_held,
    })
}

/// Compares the first two sites the settler can head for, each played in an
/// imagined copy of the game. [`SecondSite::Open`] while there are not two or
/// the seat cannot imagine; once it has built a game, the comparison is made
/// whether or not it gives a choice.
fn compare_sites(view: &SeatView<'_>, unit: &OwnUnit) -> SecondSite {
    let here = view
        .can_found_at(unit.x, unit.y)
        .then_some((unit.x, unit.y));
    let sites: Vec<(i32, i32)> = here
        .into_iter()
        .chain(nearest_reachable(view, unit, |(x, y)| {
            view.can_found_at(x, y)
        }))
        .collect();
    if sites.len() < 2 {
        return SecondSite::Open;
    }
    let Some(start) = view.imagine(&Assumptions::default()) else {
        return SecondSite::Open;
    };
    better_site(&start, unit, sites).map_or(SecondSite::Closed, |(x, y)| SecondSite::Chosen(x, y))
}

/// The better of the first two of `sites` the settler can head for in copies
/// of `start`; a tie keeps the first, the usual choice.
fn better_site(start: &ImaginedGame, unit: &OwnUnit, sites: Vec<(i32, i32)>) -> Option<(i32, i32)> {
    let mut scored = Vec::with_capacity(2);
    for site in sites {
        let mut game = start.copy()?;
        if site != (unit.x, unit.y) && !game.apply(Command::GoTo(unit.id, site.0, site.1)) {
            continue;
        }
        scored.push((play_site(game, unit.id, site)?, site));
        if let [(first, usual), (second, other)] = scored[..] {
            return Some(if second > first { other } else { usual });
        }
    }
    None
}

/// Takes the settler of the second city to the chosen site, comparing sites
/// first if that is still open. False, leaving the settler to the usual rule,
/// when there is no choice or it cannot be followed now.
fn head_for_chosen_site(turn: &mut SeatTurn<'_>, unit: &OwnUnit, notes: &mut Notes) -> bool {
    if notes.second_site == SecondSite::Open {
        notes.second_site = compare_sites(&turn.view(), unit);
    }
    let SecondSite::Chosen(x, y) = notes.second_site else {
        return false;
    };
    turn.trace("scripted.second_site", &format!("{x},{y}"));
    if (unit.x, unit.y) == (x, y) {
        let founded = found_here(turn, unit, notes);
        if !founded {
            notes.second_site = SecondSite::Closed;
        }
        return founded;
    }
    if !turn.view().can_found_at(x, y) || !turn.apply(Command::GoTo(unit.id, x, y)) {
        return false;
    }
    // Arrived with movement to spare: found at once, or give the site up.
    if let Some(arrived) = own_unit(&turn.view(), unit.id)
        && (arrived.x, arrived.y) == (x, y)
        && arrived.moves_left > 0
        && !found_here(turn, &arrived, notes)
    {
        notes.second_site = SecondSite::Closed;
    }
    true
}

/// Founds here if it can; otherwise walks to the nearest legal site, or, when
/// it knows of none, to the edge of the known land. The second city's site is
/// compared and chosen first (see [`head_for_chosen_site`]).
fn order_settler(turn: &mut SeatTurn<'_>, unit: &OwnUnit, notes: &mut Notes) {
    if unit.moves_left <= 0 {
        return;
    }
    let view = turn.view();
    if view.cities().is_empty()
        && view
            .tile_yield(unit.x, unit.y)
            .is_some_and(|y| y.now.0 == 0)
    {
        // Bound the detour to nearby known land. Fall back to founding
        // here when there is no short route to a better site.
        let sites = nearest_reachable(&view, unit, |(x, y)| {
            !notes.refused.contains(&(x, y))
                && view.can_found_at(x, y)
                && view.tile_yield(x, y).is_some_and(|t| t.now.0 > 0)
                && view
                    .travel_turns(unit.id, x, y)
                    .is_some_and(|turns| turns <= 2)
        });
        if let Some(site) = go_to_first(turn, unit, sites) {
            found_on_arrival(turn, unit.id, site, notes);
            return;
        }
    }
    if turn.view().cities().len() == 1 && head_for_chosen_site(turn, unit, notes) {
        return;
    }
    if found_here(turn, unit, notes) {
        return;
    }
    let view = turn.view();
    let mut destinations = nearest_reachable(&view, unit, |(x, y)| {
        !notes.refused.contains(&(x, y)) && view.can_found_at(x, y)
    });
    if destinations.is_empty() {
        destinations = nearest_reachable(&view, unit, |(x, y)| {
            view.tile(x, y).is_some() && borders_the_unknown(&view, (x, y))
        });
    }
    if let Some(destination) = go_to_first(turn, unit, destinations) {
        found_on_arrival(turn, unit.id, destination, notes);
    }
}

/// Fortifies in a city, or walks to the nearest one.
fn order_soldier(turn: &mut SeatTurn<'_>, unit: &OwnUnit) {
    let view = turn.view();
    let cities = view.cities();
    if cities
        .iter()
        .any(|city| (city.x, city.y) == (unit.x, unit.y))
    {
        // Refused once it is fortified.
        turn.apply(Command::Fortify(unit.id));
        return;
    }
    let nearest = cities
        .iter()
        .filter_map(|city| {
            let steps = view.move_path(unit.id, city.x, city.y)?.len();
            Some((steps, city.id, city.x, city.y))
        })
        .min();
    if let Some((_, _, x, y)) = nearest {
        turn.apply(Command::GoTo(unit.id, x, y));
    }
}

/// Whether the job is worth a turn: it can raise the tile's yield without
/// undoing other work, so a worker does not swap improvements for ever.
/// A colony would consume the worker.
fn improves(view: &SeatView<'_>, unit: &OwnUnit, job: &WorkOption) -> bool {
    let Some(tile) = view.tile(unit.x, unit.y) else {
        return false;
    };
    match job.kind {
        // The worker preview omits the city center food adjustment.
        // A mine can cost the town its only food surplus.
        WorkKind::Mine => {
            !tile.irrigation && !view.cities().iter().any(|c| (c.x, c.y) == (unit.x, unit.y))
        }
        WorkKind::Irrigation => !tile.mine,
        WorkKind::Colony | WorkKind::Plant | WorkKind::BuildBase(_) => false,
        _ => true,
    }
}

fn order_worker(turn: &mut SeatTurn<'_>, unit: &OwnUnit) {
    if unit.busy || unit.moves_left <= 0 {
        return;
    }
    let view = turn.view();
    // `min_by_key` of the reverse keeps the first job in menu order on a tie.
    let job = view
        .worker_jobs(unit.id)
        .into_iter()
        .filter(|job| improves(&view, unit, job))
        .min_by_key(|job| std::cmp::Reverse(job.yields));
    if let Some(job) = job {
        turn.apply(Command::Work(unit.id, job.kind));
        return;
    }
    let cities = view.cities();
    let destinations = nearest_reachable(&view, unit, |(x, y)| {
        !cities.iter().any(|city| (city.x, city.y) == (x, y))
            && view.tile(x, y).is_some_and(|tile| {
                tile.owner == Some(view.seat()) && !tile.road && !tile.terrain.is_water()
            })
    });
    go_to_first(turn, unit, destinations);
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: [Government; 2] = [Government::DESPOTISM, Government::REPUBLIC];

    #[test]
    fn old_notes_and_refused_sites_preserve_the_chosen_destination() {
        let mut notes = Notes::read(&mut AgentMemory::default());
        notes.second_site = SecondSite::Chosen(12, 17);
        let mut old = notes.write();
        assert_eq!(old.len(), 13);
        let mut notes = Notes::read(&mut old);
        assert!(notes.refused.is_empty());
        notes.refused.extend([(19, 34), (20, 34)]);
        let restored = Notes::read(&mut notes.write());
        assert_eq!(restored.second_site, SecondSite::Chosen(12, 17));
        assert_eq!(restored.refused, [(19, 34), (20, 34)]);
    }

    #[test]
    fn a_collapsed_government_is_not_taken_again() {
        let mut memory = AgentMemory::default();
        let mut notes = Notes::read(&mut memory);
        assert_eq!(
            notes.government(Government::DESPOTISM, &OPEN),
            Some(Government::REPUBLIC)
        );
        notes.asked(Government::REPUBLIC);
        // Saved and read again between the choice and the collapse.
        let mut memory = notes.write();
        let mut notes = Notes::read(&mut memory);
        notes.collapsed();
        assert_eq!(
            notes.government(Government::ANARCHY, &OPEN),
            Some(Government::DESPOTISM)
        );
        notes.asked(Government::DESPOTISM);
        assert_eq!(
            notes.government(Government::DESPOTISM, &OPEN),
            Some(Government::DESPOTISM)
        );
    }

    #[test]
    fn despotism_is_always_left_to_fall_back_on() {
        let mut notes = Notes::read(&mut AgentMemory::default());
        notes.asked(Government::DESPOTISM);
        notes.collapsed();
        assert_eq!(
            notes.government(Government::ANARCHY, &OPEN[..1]),
            Some(Government::DESPOTISM)
        );
    }
}
