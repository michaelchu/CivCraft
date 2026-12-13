//! The strategy layer: posture (E8), research direction (E16) and
//! government (E10), decided at a review every `REVIEW_TURNS` or early on a
//! trigger.
//!
//! What the skeleton can detect with today's view: a city lost (our city
//! count fell), a new government available, and a campaign ended. A war
//! declared on us or by us is not visible yet (no diplomacy query), so the
//! War posture is never chosen; the posture rules are written so that it
//! drops in once the view says who we are at war with.

use super::Actor;
use super::constants::{
    ANARCHY_TURNS_GUESS, GOV_COMMIT_TURNS, GOVERNMENT_VALUES, HORIZON, REVIEW_TURNS,
    SITE_MIN_SCORE, SWITCH_MARGIN,
};
use super::memory::{Dropped, Memory, Posture};
use super::sites::good_site_remains;
use civcraft_sim::agent_api::{Command, Government, Pending, SeatView, Tech};
use std::collections::BTreeSet;

/// How far from our cities E8 looks for a site good enough to keep
/// expanding.
const EXPAND_RADIUS: i32 = 7;

/// Runs a review if one is due, after noting this turn's triggers.
pub(crate) fn review(actor: &mut Actor<'_, '_>, memory: &mut Memory, dropped: Dropped) {
    let view = actor.view();
    let turn = view.turn();
    let cities = u16::try_from(view.cities().len()).unwrap_or(u16::MAX);
    let available = government_mask(&view.available_governments());
    if cities < memory.city_count {
        memory.city_lost = true;
        memory.review_due = true;
    }
    if available & !memory.governments_seen != 0 {
        memory.review_due = true;
    }
    if dropped.campaigns > 0 {
        memory.review_due = true;
    }
    memory.city_count = cities;
    memory.governments_seen = available;
    if turn < memory.next_review && !memory.review_due {
        return;
    }
    let posture = decide_posture(&view, memory);
    if posture != memory.posture {
        memory.posture = posture;
        memory.posture_since = turn;
    }
    memory.next_review = turn + REVIEW_TURNS;
    memory.review_due = false;
    memory.city_lost = false;
    memory.research_goal = research_goal(&view, posture);
    let switch = government_switch(&view, memory);
    if let Some(government) = switch
        && actor.apply(Command::Government(government))
    {
        memory.asked_government = Some(government);
        memory.government_since = turn;
    }
}

/// E8, with the conditions today's view can test.
fn decide_posture(view: &SeatView<'_>, memory: &Memory) -> Posture {
    if view.treasury() < 0 || memory.city_lost {
        Posture::Recover
    } else if view.cities().is_empty() || good_site_remains(view, EXPAND_RADIUS, SITE_MIN_SCORE) {
        Posture::Expand
    } else {
        Posture::Build
    }
}

fn government_mask(governments: &[Government]) -> u16 {
    governments
        .iter()
        .filter(|government| government.index() < 16)
        .fold(0, |mask, government| mask | 1 << government.index())
}

fn overthrown(memory: &Memory, government: Government) -> bool {
    government.index() < 16 && memory.overthrown & (1 << government.index()) != 0
}

/// E10's `V` for a government under the posture: the skeleton's stand-in
/// table until the view's government estimates exist.
fn government_value(government: Government, posture: Posture) -> Option<f64> {
    GOVERNMENT_VALUES
        .iter()
        .find(|(own, ..)| *own == government)
        .map(|&(_, peace, war)| if posture == Posture::War { war } else { peace })
}

/// E10: the government to switch to at this review, if one repays its
/// anarchy. None during anarchy or within `GOV_COMMIT_TURNS` of the last
/// switch; never one that was overthrown.
fn government_switch(view: &SeatView<'_>, memory: &Memory) -> Option<Government> {
    let current = view.government();
    if current == Government::ANARCHY
        || (memory.asked_government.is_some()
            && view.turn() < memory.government_since + GOV_COMMIT_TURNS)
    {
        return None;
    }
    let now = government_value(current, memory.posture).unwrap_or(100.0);
    let (value, best) = view
        .available_governments()
        .into_iter()
        .filter(|&government| government != current && !overthrown(memory, government))
        .filter_map(|government| Some((government_value(government, memory.posture)?, government)))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.index().cmp(&a.1.index())))?;
    ((value - now) * HORIZON > ANARCHY_TURNS_GUESS * now * (1.0 + SWITCH_MARGIN)).then_some(best)
}

/// The government after an overthrow: the government last asked for is
/// marked as overthrown, then the best of the rest is taken.
pub(crate) fn after_overthrow(view: &SeatView<'_>, memory: &mut Memory) -> Government {
    if let Some(asked) = memory.asked_government
        && asked.index() < 16
        && asked != Government::DESPOTISM
    {
        memory.overthrown |= 1 << asked.index();
    }
    let choice = view
        .available_governments()
        .into_iter()
        .filter(|&government| !overthrown(memory, government))
        .filter_map(|government| Some((government_value(government, memory.posture)?, government)))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.index().cmp(&a.1.index())))
        .map(|(_, government)| government)
        .or_else(|| view.available_governments().first().copied())
        .unwrap_or_else(|| view.government());
    memory.asked_government = Some(choice);
    memory.government_since = view.turn();
    choice
}

/// Advances worth aiming for, in order, by posture. The skeleton's stand-in
/// for E16's valuation by what each advance unlocks.
fn ladder(posture: Posture) -> Vec<Tech> {
    let named = |name: &str| Tech::from_name(name);
    let general = [
        Some(Tech::BRONZE_WORKING),
        Some(Tech::ALPHABET),
        Some(Tech::CEREMONIAL_BURIAL),
        named("Code of Laws"),
        Some(Tech::MONARCHY),
        Some(Tech::WRITING),
        named("Currency"),
        named("Philosophy"),
        Some(Tech::LITERATURE),
        Some(Tech::THE_REPUBLIC),
        Some(Tech::MATHEMATICS),
        Some(Tech::ASTRONOMY),
        Some(Tech::CONSTRUCTION),
        named("Banking"),
        Some(Tech::MONOTHEISM),
        Some(Tech::EDUCATION),
        Some(Tech::INVENTION),
        Some(Tech::SANITATION),
    ];
    let first: Vec<Option<Tech>> = match posture {
        Posture::War => vec![
            Some(Tech::BRONZE_WORKING),
            Some(Tech::WARRIOR_CODE),
            Some(Tech::IRON_WORKING),
            Some(Tech::HORSEBACK_RIDING),
            Some(Tech::MATHEMATICS),
            Some(Tech::FEUDALISM),
        ],
        Posture::Recover => vec![
            Some(Tech::CEREMONIAL_BURIAL),
            named("Currency"),
            Some(Tech::MONARCHY),
        ],
        Posture::Expand | Posture::Build => Vec::new(),
    };
    first.into_iter().chain(general).flatten().collect()
}

/// What the seat knows, worked out from what it may research: the view has
/// no list of known advances. An advance is taken as known when it is not
/// open to research, is not being researched, and all its prerequisites are
/// known. Era gates can make this wrong in rare cases; the result is only a
/// research preference.
struct Knowledge {
    choices: BTreeSet<usize>,
    researching: Tech,
    known: Vec<Option<bool>>,
}

impl Knowledge {
    fn new(view: &SeatView<'_>) -> Self {
        Self {
            choices: view.research_choices().iter().map(|tech| tech.0).collect(),
            researching: view.researching(),
            known: vec![None; Tech::storage_len()],
        }
    }

    fn knows(&mut self, tech: Tech) -> bool {
        if let Some(Some(known)) = self.known.get(tech.0) {
            return *known;
        }
        let known = !self.choices.contains(&tech.0)
            && tech != self.researching
            && tech.is_researchable_advance()
            && tech
                .prerequisites()
                .iter()
                .all(|&prerequisite| self.knows(prerequisite));
        if let Some(slot) = self.known.get_mut(tech.0) {
            *slot = Some(known);
        }
        known
    }

    /// The unknown advances on the way to `goal`, the goal included.
    fn missing(&mut self, goal: Tech, found: &mut BTreeSet<usize>) {
        if self.knows(goal) || !found.insert(goal.0) {
            return;
        }
        for &prerequisite in goal.prerequisites() {
            self.missing(prerequisite, found);
        }
    }
}

/// The first advance of the posture's ladder the seat does not know.
fn research_goal(view: &SeatView<'_>, posture: Posture) -> Option<Tech> {
    let mut knowledge = Knowledge::new(view);
    ladder(posture)
        .into_iter()
        .find(|&tech| tech.is_researchable_advance() && !knowledge.knows(tech))
}

fn cheapest(view: &SeatView<'_>, choices: impl IntoIterator<Item = Tech>) -> Option<Tech> {
    choices
        .into_iter()
        .min_by_key(|&tech| (view.tech_cost(tech), tech.0))
}

/// The advance to research next: the cheapest open step towards the goal,
/// else the cheapest open advance.
pub(crate) fn research_pick(view: &SeatView<'_>, memory: &Memory) -> Option<Tech> {
    let choices = view.research_choices();
    let mut knowledge = Knowledge::new(view);
    let mut path = BTreeSet::new();
    if let Some(goal) = memory.research_goal {
        knowledge.missing(goal, &mut path);
    }
    cheapest(
        view,
        choices
            .iter()
            .copied()
            .filter(|tech| path.contains(&tech.0)),
    )
    .or_else(|| cheapest(view, choices))
}

/// Picks research once the current advance is done; switching sooner would
/// waste research.
pub(crate) fn choose_research(actor: &mut Actor<'_, '_>, memory: &Memory) {
    let view = actor.view();
    if view.research_choices().contains(&view.researching()) {
        return;
    }
    if let Some(tech) = research_pick(&view, memory) {
        actor.apply(Command::Research(tech));
    }
}

/// A free advance among `choices`: a step towards the goal, else the one
/// that would cost most to research.
pub(crate) fn free_advance(view: &SeatView<'_>, memory: &Memory, choices: &[Tech]) -> Option<Tech> {
    let mut knowledge = Knowledge::new(view);
    let mut path = BTreeSet::new();
    if let Some(goal) = memory.research_goal {
        knowledge.missing(goal, &mut path);
    }
    let dearest = |techs: &mut dyn Iterator<Item = Tech>| {
        techs.max_by_key(|&tech| (view.tech_cost(tech), std::cmp::Reverse(tech.0)))
    };
    dearest(
        &mut choices
            .iter()
            .copied()
            .filter(|tech| path.contains(&tech.0)),
    )
    .or_else(|| dearest(&mut choices.iter().copied()))
}

/// The free advance waiting in the view, if any.
pub(crate) fn pending_free_advance(view: &SeatView<'_>, memory: &Memory) -> Option<Tech> {
    view.pending()
        .into_iter()
        .find_map(|pending| match pending {
            Pending::FreeAdvance(choices) => free_advance(view, memory, &choices),
            Pending::Capture(_) => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ladder_names_real_advances() {
        for posture in [
            Posture::Expand,
            Posture::Build,
            Posture::War,
            Posture::Recover,
        ] {
            let ladder = ladder(posture);
            assert!(ladder.len() >= 15, "{posture:?}");
            assert!(ladder.iter().all(|tech| tech.is_researchable_advance()));
        }
    }

    #[test]
    fn a_switch_must_repay_its_anarchy() {
        let value = |g| government_value(g, Posture::Build).unwrap();
        let repays = |from, to| {
            let (now, then) = (value(from), value(to));
            (then - now) * HORIZON > ANARCHY_TURNS_GUESS * now * (1.0 + SWITCH_MARGIN)
        };
        assert!(repays(Government::DESPOTISM, Government::MONARCHY));
        assert!(repays(Government::MONARCHY, Government::REPUBLIC));
        assert!(!repays(Government::REPUBLIC, Government::DEMOCRACY));
        // At war a Republic does not repay a move back to Monarchy either,
        // so a war does not flip the government.
        let war = |g| government_value(g, Posture::War).unwrap();
        let (now, then) = (war(Government::REPUBLIC), war(Government::MONARCHY));
        assert!((then - now) * HORIZON <= ANARCHY_TURNS_GUESS * now * (1.0 + SWITCH_MARGIN));
    }
}
