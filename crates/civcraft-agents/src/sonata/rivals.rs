//! What Sonata knows and feels about each rival: its strength (E8), the
//! attitude toward it (E12) and what it is expected to do (E14).
//!
//! Everything here comes from the seat's view: the diplomatic news the seat
//! was told, units and cities in sight, and the borders it knows. Nothing
//! hidden enters.
//!
//! - [`observe`] runs every turn: it remembers each rival's strength when
//!   seen and applies the turn's E12 events to the attitude, after
//!   `ATT_DECAY`.
//! - [`learn`] runs at each strategy review: E14's
//!   `expectation ← (1 − LEARN) · expectation + LEARN · observed`.
//! - [`ratio`] is E8's `M_r = our_strength / strength_r`, with the floor
//!   `STRENGTH_PER_CITY · max(cities_known_r, 1)`.

use super::constants::{
    AGGRESSION_EXPANSIONIST, AGGRESSION_MILITARISTIC, AGGRESSION_RELIGIOUS, ATT_BORDER_MAX,
    ATT_BORDER_TILE, ATT_CITY_TAKEN, ATT_COMMON_WAR, ATT_COMMON_WAR_MAX, ATT_DEAL_MADE, ATT_DECAY,
    ATT_GIFT, ATT_PACT_BROKEN, ATT_PEACE_TURN, ATT_REFUSED, ATT_TRESPASS_MAX,
    ATT_TRESPASS_PER_UNIT, ATT_WAR_DECLARED, EXPANSION_AGRICULTURAL, EXPANSION_EXPANSIONIST,
    EXPANSION_INDUSTRIOUS, EXPANSION_NORM, EXPANSION_SEAFARING, FORCED_WAR_SHARE, LEARN,
    MAX_BORDER_BYTES, MAX_OWN_CITIES, PRESSURE_CAP, PRESSURE_RADIUS, PRIOR_BASE, REVIEW_TURNS,
    SEA_NORM, SEA_SEAFARING, STRENGTH_DECAY, TRADE_COMMERCIAL, TRADE_SCIENTIFIC,
};
use super::geometry::Grid;
use super::memory::{Memory, RivalBook, RivalNote};
use civcraft_sim::agent_api::{CivTrait, DealEndReason, DiplomaticNews, Pact, SeatView, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

/// E14's four expectations, in their order in [`RivalNote::expectations`].
pub(crate) const AGGRESSION: usize = 0;
pub(crate) const EXPANSION: usize = 1;
pub(crate) const TRADE: usize = 2;
pub(crate) const SEA: usize = 3;

/// Personal experience, scoped to this game. The ordinary attitude also
/// moves with gifts and common wars. A recent breach still matters for
/// promises, military access and arms sales even after relations recover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Foreign {
    pub(super) victory: super::victory::Plan,
    pub(super) trend: super::victory::Trend,
    breaches: [u8; super::constants::MAX_RIVALS],
}

impl Foreign {
    pub(super) fn plan(&self) -> super::victory::Plan {
        self.victory
    }

    fn advance(&mut self) {
        for wait in &mut self.breaches {
            *wait = wait.saturating_sub(1);
        }
    }

    fn breach(&mut self, who: usize) {
        if let Some(wait) = self.breaches.get_mut(who) {
            // One incident costs three reviews. Repeated ones extend the
            // restriction, capped at ten reviews after the last breach.
            *wait = wait
                .saturating_add(3 * REVIEW_TURNS as u8)
                .min(10 * REVIEW_TURNS as u8);
        }
    }

    pub(super) fn unreliable(&self, who: usize) -> bool {
        self.breaches.get(who).is_some_and(|&wait| wait > 0)
    }
}

/// What this turn's observation found, for the strategy layer and traces.
#[derive(Debug, Default)]
pub(crate) struct Observed {
    /// Rivals that declared war on us since our last turn, and whether the
    /// declaration was forced on them.
    pub(crate) war_on_us: Vec<(usize, bool)>,
    /// Rivals we made peace with since our last turn.
    pub(crate) peace_with: Vec<usize>,
}

/// E14's prior for a civilization's verified traits: aggression, expansion,
/// trade and sea power, each `PRIOR_BASE + Σ trait changes` in 0..=1.
pub(crate) fn prior(traits: &[CivTrait]) -> [f64; 4] {
    let mut expectation = [PRIOR_BASE; 4];
    for civ_trait in traits {
        let (aggression, expansion, trade, sea) = match civ_trait {
            CivTrait::Militaristic => (AGGRESSION_MILITARISTIC, 0.0, 0.0, 0.0),
            CivTrait::Expansionist => (AGGRESSION_EXPANSIONIST, EXPANSION_EXPANSIONIST, 0.0, 0.0),
            CivTrait::Commercial => (0.0, 0.0, TRADE_COMMERCIAL, 0.0),
            CivTrait::Scientific => (0.0, 0.0, TRADE_SCIENTIFIC, 0.0),
            CivTrait::Seafaring => (0.0, EXPANSION_SEAFARING, 0.0, SEA_SEAFARING),
            CivTrait::Religious => (AGGRESSION_RELIGIOUS, 0.0, 0.0, 0.0),
            CivTrait::Agricultural => (0.0, EXPANSION_AGRICULTURAL, 0.0, 0.0),
            CivTrait::Industrious => (0.0, EXPANSION_INDUSTRIOUS, 0.0, 0.0),
        };
        expectation[AGGRESSION] += aggression;
        expectation[EXPANSION] += expansion;
        expectation[TRADE] += trade;
        expectation[SEA] += sea;
    }
    expectation.map(|value| value.clamp(0.0, 1.0))
}

fn to_byte(value: f64) -> u8 {
    // At least 1, so a stored expectation is never mistaken for "none yet".
    (value.clamp(0.0, 1.0) * 255.0).round().clamp(1.0, 255.0) as u8
}

pub(crate) fn expectation(note: &RivalNote, which: usize) -> f64 {
    f64::from(note.expectations[which]) / 255.0
}

/// The attitude toward `rival`, -100..=100 (0 for a rival never noted).
pub(crate) fn attitude(memory: &Memory, rival: usize) -> f64 {
    memory
        .rival(rival)
        .map_or(0.0, |note| f64::from(note.attitude) / 100.0)
}

/// E14's expectation of `rival`, or its prior when it has no note yet.
pub(crate) fn expected(view: &SeatView<'_>, memory: &Memory, rival: usize, which: usize) -> f64 {
    match memory.rival(rival) {
        Some(note) if note.expectations != [0; 4] => expectation(note, which),
        _ => view
            .civilization(rival)
            .map_or(PRIOR_BASE, |civ| prior(&civ.traits)[which]),
    }
}

/// E12's update: `att ← clamp(att · ATT_DECAY + events, −100, 100)`.
pub(crate) fn updated_attitude(attitude: f64, events: f64) -> f64 {
    (attitude * ATT_DECAY + events).clamp(-100.0, 100.0)
}

fn unit_strength(kind: UnitKind, hp: i32) -> f64 {
    let stats = kind.stats();
    let max = stats.hp.max(hp).max(1);
    f64::from(stats.attack.max(0)) * f64::from(hp.max(0)) / f64::from(max)
}

/// Wave 8A, E13's pressure: how far `rival`'s soldiers in sight within
/// `PRESSURE_RADIUS` of our cities outweigh our soldiers there, attack
/// against defence (each × hp / max hp): `max(0, theirs / ours − 1)`,
/// at most `PRESSURE_CAP`. E8's strength ratio counts whole armies, and
/// seed 17 read Sonata twice as strong as Rome while Rome's stacks took
/// its cities one by one.
pub(crate) fn pressure(view: &SeatView<'_>, rival: usize) -> f64 {
    let grid = Grid::new(view);
    let cities: Vec<(i32, i32)> = view.cities().iter().map(|city| (city.x, city.y)).collect();
    let near = |x: i32, y: i32| {
        cities
            .iter()
            .any(|&city| grid.distance(city, (x, y)) <= PRESSURE_RADIUS)
    };
    let theirs: f64 = view
        .seen_units()
        .iter()
        .filter(|unit| unit.owner == rival && unit.kind.is_military() && !unit.kind.is_naval())
        .filter(|unit| near(unit.x, unit.y))
        .map(|unit| unit_strength(unit.kind, unit.hp))
        .sum();
    if theirs <= 0.0 {
        return 0.0;
    }
    let ours: f64 = view
        .units()
        .iter()
        .filter(|unit| unit.kind.is_military() && !unit.kind.is_naval())
        .filter(|unit| near(unit.x, unit.y))
        .map(|unit| {
            let stats = unit.kind.stats();
            let max = stats.hp.max(unit.hp).max(1);
            f64::from(stats.defense.max(0)) * f64::from(unit.hp.max(0)) / f64::from(max)
        })
        .sum();
    (theirs / ours.max(1.0) - 1.0).clamp(0.0, PRESSURE_CAP)
}

/// E6's strength of our military: Σ attack × hp / max hp.
pub(crate) fn our_strength(view: &SeatView<'_>) -> f64 {
    view.units()
        .iter()
        .filter(|unit| unit.kind.is_military())
        .map(|unit| unit_strength(unit.kind, unit.hp))
        .sum()
}

/// The strength of `rival`'s military units in sight now.
fn seen_strength(view: &SeatView<'_>, rival: usize) -> f64 {
    view.seen_units()
        .iter()
        .filter(|unit| unit.owner == rival && unit.kind.is_military())
        .map(|unit| unit_strength(unit.kind, unit.hp))
        .sum()
}

/// `STRENGTH_PER_CITY`: the attack of one defender of the rival's era, the
/// best defender we have seen it field, else our own best defender as a
/// guess at its era; at least 1.
fn strength_per_city(view: &SeatView<'_>, rival: usize) -> f64 {
    let best = |kinds: &mut dyn Iterator<Item = UnitKind>| {
        kinds
            .filter(|kind| kind.is_military() && !kind.is_naval())
            .max_by_key(|kind| (kind.stats().defense, kind.stats().attack))
    };
    let theirs = best(
        &mut view
            .seen_units()
            .into_iter()
            .filter(|unit| unit.owner == rival)
            .map(|unit| unit.kind),
    );
    let kind = theirs.or_else(|| best(&mut view.units().into_iter().map(|unit| unit.kind)));
    kind.map_or(1.0, |kind| f64::from(kind.stats().attack.max(1)))
}

/// E8's `strength_r = max(seen_now_r, remembered_r · STRENGTH_DECAY^(turns
/// since seen), STRENGTH_PER_CITY · max(cities_known_r, 1))`.
pub(crate) fn strength(view: &SeatView<'_>, memory: &Memory, rival: usize) -> f64 {
    let seen = seen_strength(view, rival);
    let remembered = memory.rival(rival).map_or(0.0, |note| {
        let turns = view.turn().saturating_sub(note.seen_turn);
        f64::from(note.strength) / 100.0 * STRENGTH_DECAY.powi(turns.min(1000) as i32)
    });
    let cities = view
        .known_cities()
        .iter()
        .filter(|city| city.owner == rival)
        .count()
        .max(1);
    let floor = strength_per_city(view, rival) * cities as f64;
    seen.max(remembered).max(floor)
}

/// E8's `M_r`: our strength over the rival's.
pub(crate) fn ratio(view: &SeatView<'_>, memory: &Memory, rival: usize) -> f64 {
    our_strength(view) / strength(view, memory, rival).max(1e-6)
}

/// Bit index of a tile in the border set, `None` off the map.
fn border_bit(size: (u16, u16), (x, y): (i32, i32)) -> Option<usize> {
    let (width, height) = (i32::from(size.0), i32::from(size.1));
    if width <= 0 || y < 0 || y >= height {
        return None;
    }
    let bit = (y * width + x.rem_euclid(width)) as usize;
    (bit < MAX_BORDER_BYTES * 8).then_some(bit)
}

fn has_bit(bits: &[u8], bit: usize) -> bool {
    bits.get(bit / 8)
        .is_some_and(|byte| byte & (1 << (bit % 8)) != 0)
}

/// Every turn: notes for rivals newly met, strengths seen, and E12's events.
pub(crate) fn observe(view: &SeatView<'_>, memory: &mut Memory) -> Observed {
    let seat = view.seat();
    let turn = view.turn();
    let relations = view.relations();
    let known_cities = view.known_cities();
    let seen_units = view.seen_units();
    let mut observed = Observed::default();
    // Notes for every rival met.
    for relation in &relations {
        let rival = relation.rival;
        let Ok(code) = u8::try_from(rival) else {
            continue;
        };
        if memory.rival(rival).is_none() && memory.rivals.len() < super::constants::MAX_RIVALS {
            let traits = view
                .civilization(rival)
                .map(|civ| civ.traits)
                .unwrap_or_default();
            memory.rivals.push(RivalNote {
                seat: code,
                expectations: prior(&traits).map(to_byte),
                ..RivalNote::default()
            });
        }
        if memory.diplomacy.book(rival).is_none() {
            let cities = known_cities
                .iter()
                .filter(|city| city.owner == rival)
                .count();
            if let Some(book) = memory.diplomacy.book_mut(rival) {
                book.cities_known = u16::try_from(cities).unwrap_or(u16::MAX);
            }
        }
    }
    // E8: remember the strongest sight of each rival, against what fades.
    for relation in &relations {
        let rival = relation.rival;
        let seen = seen_strength(view, rival);
        if let Some(note) = memory.rival_mut(rival) {
            let turns = turn.saturating_sub(note.seen_turn);
            let remembered =
                f64::from(note.strength) / 100.0 * STRENGTH_DECAY.powi(turns.min(1000) as i32);
            if seen > 0.0 && seen >= remembered {
                note.strength = (seen * 100.0).round().min(f64::from(u32::MAX)) as u32;
                note.seen_turn = turn;
            }
        }
        let ships = seen_units
            .iter()
            .filter(|unit| unit.owner == rival && unit.kind.is_naval() && unit.kind.is_military())
            .count();
        if let Some(book) = memory.diplomacy.book_mut(rival) {
            book.ships_seen = book.ships_seen.max(u8::try_from(ships).unwrap_or(u8::MAX));
        }
    }
    let mut events: BTreeMap<usize, f64> = BTreeMap::new();
    let mut add = |rival: usize, change: f64| *events.entry(rival).or_default() += change;
    // The news the seat was told.
    let mut breached: BTreeSet<usize> = BTreeSet::new();
    for news in view.diplomatic_news() {
        match *news {
            DiplomaticNews::WarDeclared { by, on, forced } if on == seat && by != seat => {
                let share = if forced { FORCED_WAR_SHARE } else { 1.0 };
                add(by, ATT_WAR_DECLARED * share);
                observed.war_on_us.push((by, forced));
                if !forced && let Some(book) = memory.diplomacy.book_mut(by) {
                    book.flags |= RivalBook::DECLARED;
                }
            }
            DiplomaticNews::PactBroken { by } if by != seat => {
                breached.insert(by);
            }
            DiplomaticNews::DealEnded {
                with,
                reason,
                broken_by: Some(by),
                ..
            } if by == with && by != seat && reason != DealEndReason::War => {
                breached.insert(by);
            }
            DiplomaticNews::DealMade { with } => add(with, ATT_DEAL_MADE),
            DiplomaticNews::GiftReceived { from } => add(from, ATT_GIFT),
            DiplomaticNews::ProposalRefused { by } => add(by, ATT_REFUSED),
            // A warning, not a deed: E12 waits for the declaration; E11
            // stops offering it deals and E13 holds no fresh peace for it.
            DiplomaticNews::WarPrepared { by } => {
                if let Some(clock) = memory.clock_mut(by) {
                    clock.warned_turn = turn.max(1);
                }
            }
            _ => {}
        }
    }
    // A pact or deal broken: once a turn, however many items it ended.
    if memory.director.enabled {
        memory.director.foreign.advance();
    }
    for rival in breached {
        if memory.director.enabled {
            memory.director.foreign.breach(rival);
            memory.review_due = true;
        }
        add(rival, ATT_PACT_BROKEN);
    }
    // Cities of ours a rival now holds.
    let own: BTreeSet<_> = view.cities().iter().map(|city| city.id).collect();
    let lost: Vec<_> = memory
        .diplomacy
        .own_cities
        .iter()
        .filter(|id| !own.contains(id))
        .copied()
        .collect();
    // Losing a city while settling a replacement is invisible to a net
    // count. Trigger relief on the loss itself, regardless of attribution.
    if memory.director.enabled && !lost.is_empty() && relations.iter().any(|r| r.pact == Pact::War)
    {
        memory.city_lost = true;
        memory.review_due = true;
    }
    // Wave 8A: a city razed on capture (size 1) is gone from the map, and
    // one taken out of our sight still shows us as its owner in the fog;
    // neither named its taker, so seed 17 lost five cities to Rome and
    // counted none. A person in the seat is told who took each city; while
    // at war, the taker is read as the rival at war we last saw strongest.
    let war_taker = relations
        .iter()
        .filter(|relation| relation.pact == Pact::War)
        .map(|relation| (seen_strength(view, relation.rival), relation.rival))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, rival)| rival);
    let mut takers = Vec::new();
    for lost in &lost {
        let taker = known_cities
            .iter()
            .find(|city| city.id == *lost)
            .map(|city| city.owner)
            .filter(|&owner| owner != seat)
            .or(war_taker);
        if let Some(taker) = taker {
            add(taker, ATT_CITY_TAKEN);
            takers.push(taker);
        }
    }
    let pacts: Vec<(usize, Pact)> = relations
        .iter()
        .map(|relation| (relation.rival, relation.pact))
        .collect();
    observed.peace_with = record_wars(memory, &pacts, &takers, turn);
    memory.diplomacy.own_cities = own.into_iter().take(MAX_OWN_CITIES).collect();
    // Soldiers inside our borders without Right of Passage. Passage is a
    // peace-time agreement, so a nation at war with us is not counted: its
    // army in our land is the war itself, which the declaration (and any
    // city taken) already counts.
    let passage: BTreeSet<usize> = view
        .deals()
        .iter()
        .filter(|deal| deal.passage.0)
        .map(|deal| deal.with)
        .chain(
            relations
                .iter()
                .filter(|relation| relation.pact == Pact::War)
                .map(|relation| relation.rival),
        )
        .collect();
    let mut trespass: BTreeMap<usize, f64> = BTreeMap::new();
    for unit in &seen_units {
        if unit.owner == seat
            || passage.contains(&unit.owner)
            || !unit.kind.is_military()
            || unit.kind.stats().attack <= 0
        {
            continue;
        }
        if view.tile(unit.x, unit.y).and_then(|tile| tile.owner) == Some(seat) {
            *trespass.entry(unit.owner).or_default() += ATT_TRESPASS_PER_UNIT;
        }
    }
    for (rival, change) in trespass {
        add(rival, change.max(ATT_TRESPASS_MAX));
    }
    // Border tiles a rival took from ours.
    let size = view.map_size();
    let size = (
        u16::try_from(size.width.max(0)).unwrap_or(0),
        u16::try_from(size.height.max(0)).unwrap_or(0),
    );
    let same_map = memory.diplomacy.border_size == size;
    let mut border = vec![
        0u8;
        (usize::from(size.0) * usize::from(size.1))
            .div_ceil(8)
            .min(MAX_BORDER_BYTES)
    ];
    let mut taken: BTreeMap<usize, f64> = BTreeMap::new();
    for (x, y, tile) in view.known_tiles() {
        let Some(bit) = border_bit(size, (x, y)) else {
            continue;
        };
        match tile.owner {
            Some(owner) if owner == seat => {
                if let Some(byte) = border.get_mut(bit / 8) {
                    *byte |= 1 << (bit % 8);
                }
            }
            Some(owner) if same_map && has_bit(&memory.diplomacy.border, bit) => {
                *taken.entry(owner).or_default() += ATT_BORDER_TILE;
            }
            _ => {}
        }
    }
    for (rival, change) in taken {
        add(rival, change.max(ATT_BORDER_MAX));
    }
    memory.diplomacy.border_size = size;
    memory.diplomacy.border = border;
    // Common wars, peace and the clock of each war.
    let enemies: Vec<usize> = relations
        .iter()
        .filter(|relation| relation.pact == Pact::War)
        .map(|relation| relation.rival)
        .collect();
    for relation in &relations {
        let rival = relation.rival;
        let common = enemies
            .iter()
            .filter(|&&enemy| enemy != rival && view.pact_between(rival, enemy) == Some(Pact::War))
            .count();
        let Some(book) = memory.diplomacy.book_mut(rival) else {
            continue;
        };
        if common == 0 {
            book.war_credit = 0;
        } else if f64::from(book.war_credit) < ATT_COMMON_WAR_MAX * common as f64 {
            book.war_credit = book.war_credit.saturating_add(ATT_COMMON_WAR as u8);
            add(rival, ATT_COMMON_WAR);
        }
        if relation.pact == Pact::Peace {
            add(rival, ATT_PEACE_TURN);
        }
    }
    // E12: decay, then the events.
    for relation in &relations {
        let change = events.get(&relation.rival).copied().unwrap_or(0.0);
        if let Some(note) = memory.rival_mut(relation.rival) {
            let attitude = updated_attitude(f64::from(note.attitude) / 100.0, change);
            note.attitude = (attitude * 100.0).round() as i16;
        }
    }
    observed
}

/// The clock of each war: a war newly seen starts it and clears the cities
/// lost in the last one; a peace newly seen stops it. Returns the rivals we
/// made peace with since our last turn.
fn war_clocks(memory: &mut Memory, pacts: &[(usize, Pact)], turn: u32) -> Vec<usize> {
    let mut peace_with = Vec::new();
    for &(rival, pact) in pacts {
        let Some(book) = memory.diplomacy.book_mut(rival) else {
            continue;
        };
        match pact {
            Pact::War => {
                if book.war_since == 0 {
                    book.war_since = turn.max(1);
                    book.lost_in_war = 0;
                }
            }
            Pact::Peace => {
                if book.war_since != 0 {
                    book.war_since = 0;
                    book.flags |= RivalBook::MADE_PEACE;
                    peace_with.push(rival);
                }
            }
        }
    }
    for &rival in &peace_with {
        if let Some(clock) = memory.clock_mut(rival) {
            clock.peace_turn = turn.max(1);
        }
    }
    peace_with
}

/// Wave 12 (review finding 1): each war's clock (`war_clocks`), then each
/// city of ours a rival took since our last turn (`takers`, one entry a
/// city): E12's grudge flag and E13's count of cities lost in the war. The
/// clock comes first, so a war declared and a city taken between two of our
/// turns keep that loss. Returns the rivals we made peace with.
fn record_wars(
    memory: &mut Memory,
    pacts: &[(usize, Pact)],
    takers: &[usize],
    turn: u32,
) -> Vec<usize> {
    let peace_with = war_clocks(memory, pacts, turn);
    for &taker in takers {
        if let Some(book) = memory.diplomacy.book_mut(taker) {
            book.flags |= RivalBook::TOOK_CITY;
            book.lost_in_war = book.lost_in_war.saturating_add(1);
        }
    }
    peace_with
}

/// At a review: E14's learning step for each rival met, then the counters
/// since the last review start again.
pub(crate) fn learn(view: &SeatView<'_>, memory: &mut Memory) {
    let seat = view.seat();
    let met = view.rivals_met();
    let known_cities = view.known_cities();
    for &rival in &met {
        let Some(book) = memory.diplomacy.book(rival).copied() else {
            continue;
        };
        let cities = known_cities
            .iter()
            .filter(|city| city.owner == rival)
            .count();
        let at_peace_with_all = view.pact_between(seat, rival) == Some(Pact::Peace)
            && met
                .iter()
                .filter(|&&other| other != rival)
                .all(|&other| view.pact_between(rival, other) != Some(Pact::War));
        let aggression = if book.flags & (RivalBook::DECLARED | RivalBook::TOOK_CITY) != 0 {
            Some(1.0)
        } else if book.flags & RivalBook::MADE_PEACE != 0 || at_peace_with_all {
            Some(0.0)
        } else {
            None
        };
        let new_cities = cities.saturating_sub(usize::from(book.cities_known)) as f64;
        let expansion = Some((new_cities / EXPANSION_NORM).min(1.0));
        let trade =
            (book.proposals > 0).then(|| f64::from(book.accepted) / f64::from(book.proposals));
        let sea = Some((f64::from(book.ships_seen) / SEA_NORM).min(1.0));
        if let Some(note) = memory.rival_mut(rival) {
            for (which, observed) in [
                (AGGRESSION, aggression),
                (EXPANSION, expansion),
                (TRADE, trade),
                (SEA, sea),
            ] {
                if let Some(observed) = observed {
                    let old = expectation(note, which);
                    note.expectations[which] = to_byte((1.0 - LEARN) * old + LEARN * observed);
                }
            }
        }
        // Wave 8A: not at the review the peace was made in, so a war's
        // losses keep E8's war footing for a review or more after it.
        let peace_turn = memory.clock(rival).map_or(0, |clock| clock.peace_turn);
        let at_peace = view.pact_between(seat, rival) == Some(Pact::Peace)
            && view.turn() >= peace_turn + REVIEW_TURNS;
        if let Some(book) = memory.diplomacy.book_mut(rival) {
            // The memory of a lost war fades by half a review in peace.
            if at_peace {
                book.lost_in_war /= 2;
            }
            book.flags = 0;
            book.proposals = 0;
            book.accepted = 0;
            book.ships_seen = 0;
            book.cities_known = u16::try_from(cities).unwrap_or(u16::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_promises_fade_more_slowly_when_repeated_and_stay_local() {
        let mut foreign = Foreign::default();
        foreign.breach(1);
        assert!(foreign.unreliable(1));
        assert!(!foreign.unreliable(0) && !foreign.unreliable(usize::MAX));
        for _ in 0..REVIEW_TURNS {
            foreign.advance();
        }
        let mut once = foreign;
        foreign.breach(1);
        for _ in 0..2 * REVIEW_TURNS {
            once.advance();
            foreign.advance();
        }
        assert!(!once.unreliable(1));
        assert!(foreign.unreliable(1));
        for _ in 0..10 * REVIEW_TURNS {
            foreign.advance();
        }
        assert!(!foreign.unreliable(1));
    }

    #[test]
    fn priors_follow_the_verified_traits() {
        let none = prior(&[]);
        assert!(none.iter().all(|&value| (value - 0.3).abs() < 1e-12));
        let rome = prior(&[CivTrait::Commercial, CivTrait::Militaristic]);
        assert!((rome[AGGRESSION] - 0.55).abs() < 1e-12);
        assert!((rome[TRADE] - 0.6).abs() < 1e-12);
        let sea = prior(&[CivTrait::Seafaring, CivTrait::Expansionist]);
        assert!((sea[SEA] - 0.65).abs() < 1e-12);
        assert!((sea[EXPANSION] - 0.7).abs() < 1e-12);
        assert!((sea[AGGRESSION] - 0.35).abs() < 1e-12);
        // The aggression prior agrees with the defence step's.
        for traits in [
            vec![CivTrait::Religious, CivTrait::Industrious],
            vec![CivTrait::Militaristic, CivTrait::Expansionist],
        ] {
            assert!(
                (prior(&traits)[AGGRESSION] - super::super::defense::aggression_prior(&traits))
                    .abs()
                    < 1e-12
            );
        }
    }

    #[test]
    fn attitude_decays_toward_zero_and_is_clamped() {
        let mut attitude = ATT_WAR_DECLARED;
        for _ in 0..34 {
            attitude = updated_attitude(attitude, 0.0);
        }
        // About half after 34 turns.
        assert!((attitude + 20.0).abs() < 1.0, "{attitude}");
        assert_eq!(updated_attitude(-90.0, -40.0), -100.0);
        assert_eq!(updated_attitude(95.0, 20.0), 100.0);
    }

    fn lost(memory: &Memory, rival: usize) -> u8 {
        memory
            .diplomacy
            .book(rival)
            .map_or(0, |book| book.lost_in_war)
    }

    #[test]
    fn a_city_lost_with_the_declaration_stays_counted() {
        // Review finding 1: seat 2 declares war and takes a city between two
        // of our turns. Before, the new war's clock cleared the loss just
        // counted.
        const RIVAL: usize = 2;
        let mut memory = Memory::default();
        assert!(record_wars(&mut memory, &[(RIVAL, Pact::Peace)], &[], 10).is_empty());
        record_wars(&mut memory, &[(RIVAL, Pact::War)], &[RIVAL], 11);
        assert_eq!(lost(&memory, RIVAL), 1);
        assert_eq!(memory.diplomacy.book(RIVAL).unwrap().war_since, 11);
        // A quiet turn of the same war keeps it.
        record_wars(&mut memory, &[(RIVAL, Pact::War)], &[], 12);
        assert_eq!(lost(&memory, RIVAL), 1);
        // Another city in the same war adds to it.
        record_wars(&mut memory, &[(RIVAL, Pact::War)], &[RIVAL], 13);
        assert_eq!(lost(&memory, RIVAL), 2);
        // Peace keeps the count for E13's war footing (`learn` fades it).
        let peace = record_wars(&mut memory, &[(RIVAL, Pact::Peace)], &[], 14);
        assert_eq!(peace, vec![RIVAL]);
        assert_eq!(lost(&memory, RIVAL), 2);
        assert_eq!(memory.clock(RIVAL).unwrap().peace_turn, 14);
        // A second war clears the old losses once, at its start, and counts
        // a city taken with its declaration.
        record_wars(&mut memory, &[(RIVAL, Pact::War)], &[RIVAL], 20);
        assert_eq!(lost(&memory, RIVAL), 1);
        record_wars(&mut memory, &[(RIVAL, Pact::War)], &[], 21);
        assert_eq!(lost(&memory, RIVAL), 1);
        // A second war with no city taken starts from nothing.
        record_wars(&mut memory, &[(RIVAL, Pact::Peace)], &[], 22);
        record_wars(&mut memory, &[(RIVAL, Pact::War)], &[], 30);
        assert_eq!(lost(&memory, RIVAL), 0);
    }

    #[test]
    fn stored_expectations_are_never_empty() {
        assert_eq!(to_byte(0.0), 1);
        assert_eq!(to_byte(1.0), 255);
        assert_eq!(to_byte(2.0), 255);
    }

    #[test]
    fn border_bits_wrap_and_stay_on_the_map() {
        assert_eq!(border_bit((10, 4), (3, 1)), Some(13));
        assert_eq!(border_bit((10, 4), (-1, 0)), Some(9));
        assert_eq!(border_bit((10, 4), (0, 4)), None);
        assert_eq!(border_bit((0, 4), (0, 0)), None);
    }
}
