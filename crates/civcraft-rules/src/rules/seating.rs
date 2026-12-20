//! Which nation plays each seat, and which of the starting places it gets.

use super::civilizations::{Civilization, all, by_id};
use crate::random::Civ3Rng;

/// The civilizations a player asked for; `None` leaves a seat to chance.
#[derive(Clone, Debug)]
pub struct RosterChoice {
    pub human: Option<&'static str>,
    /// Rival seats in turn order.
    pub rivals: Vec<Option<&'static str>>,
}

impl Default for RosterChoice {
    fn default() -> Self {
        Self {
            human: Some("rome"),
            rivals: Vec::new(),
        }
    }
}

/// A place where a nation starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartPlace {
    pub at: (i32, i32),
    pub landmass: usize,
    /// Beside a body of water too large for a lake.
    pub by_sea: bool,
}

type Seats = Vec<Option<&'static Civilization>>;

fn is_seafaring(civilization: &Civilization) -> bool {
    civilization.traits.contains(&"Seafaring")
}

/// The first nation from `from` on that nobody has and that `fits`.
fn first_free(
    seats: &Seats,
    from: usize,
    fits: impl Fn(&Civilization) -> bool,
) -> Option<&'static Civilization> {
    (0..all().len())
        .map(|step| &all()[(from + step) % all().len()])
        .find(|&nation| fits(nation) && !seats.iter().flatten().any(|taken| taken.id == nation.id))
}

/// The nations known before the map is made (`0x5593fa`): the chosen ones, and
/// the person's, drawn if it was left to chance. Civ III draws here and in
/// [`seat_nations`] with C's `rand`; we use its map generator's draws from the
/// map seed, so a seed always gives the same nations.
fn known_nations(map_seed: u32, seat_count: usize, choice: &RosterChoice) -> (Seats, Civ3Rng) {
    let mut rng = Civ3Rng::new(map_seed);
    let mut seats: Seats = vec![None; seat_count];
    let wanted = std::iter::once(choice.human).chain(choice.rivals.iter().copied());
    for (seat, id) in wanted.enumerate().take(seat_count) {
        let nation = id.map(|id| by_id(id).expect("chosen civilization is in the catalog"));
        // A civilization asked for twice keeps only its first seat.
        seats[seat] =
            nation.filter(|nation| !seats.iter().flatten().any(|taken| taken.id == nation.id));
    }
    if seats[0].is_none() {
        seats[0] = first_free(&seats, rng.draw() as usize, |_| true);
    }
    (seats, rng)
}

/// How many starting places must lie by the sea: one for each nation already
/// known to be Seafaring (`0x559680`).
pub fn sea_quota(map_seed: u32, seat_count: usize, choice: &RosterChoice) -> usize {
    let (seats, _) = known_nations(map_seed, seat_count, choice);
    seats
        .iter()
        .flatten()
        .filter(|nation| is_seafaring(nation))
        .count()
}

/// Fills the seats left to chance, then gives Seafaring nations a coast.
/// `places` holds the start of each seat in the game, the person's first.
/// Seats beyond them are not in the game, but still get a nation.
pub fn seat_nations(
    map_seed: u32,
    seat_count: usize,
    choice: &RosterChoice,
    places: &mut [StartPlace],
) -> Vec<&'static Civilization> {
    let (mut seats, mut rng) = known_nations(map_seed, seat_count, choice);
    // Civ III's rule for linked starting places (`0x5ae8bc`, Civilopedia
    // 1185-1186): a nation of the culture group of one on the same landmass,
    // else any.
    for seat in 0..seat_count {
        if seats[seat].is_some() {
            continue;
        }
        let groups: Vec<_> = seats
            .iter()
            .zip(places.iter())
            .filter(|(_, place)| {
                places
                    .get(seat)
                    .is_some_and(|own| own.landmass == place.landmass)
            })
            .filter_map(|(nation, _)| nation.map(|nation| nation.culture_group_index))
            .collect();
        let linked = first_free(&seats, rng.draw() as usize + 1, |nation| {
            groups.contains(&nation.culture_group_index)
        });
        seats[seat] = linked.or_else(|| first_free(&seats, rng.draw() as usize + 1, |_| true));
    }
    let nations: Vec<_> = seats.into_iter().flatten().collect();
    assert_eq!(nations.len(), seat_count, "more seats than civilizations");
    give_coasts(&nations, places);
    nations
}

/// Each Seafaring nation without a coast changes places with the first seat
/// whose coast no Seafaring nation has taken (`0x5aeb9c`).
fn give_coasts(nations: &[&Civilization], places: &mut [StartPlace]) {
    let mut free: Vec<_> = places.iter().map(|place| place.by_sea).collect();
    for seat in 0..places.len() {
        if !is_seafaring(nations[seat]) {
            continue;
        }
        if free[seat] {
            free[seat] = false;
        } else if let Some(other) = free.iter().position(|&free| free) {
            places.swap(seat, other);
            free[other] = false;
        }
    }
}

#[cfg(test)]
mod tests;
