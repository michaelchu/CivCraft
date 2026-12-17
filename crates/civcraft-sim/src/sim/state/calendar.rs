//! Campaign dates and Conquests' year schedule. A turn is an absolute
//! counter. A calendar year can be negative and is never a turn number.

use crate::rules::engine_rules::CalendarSettings;
use crate::sim::Simulation;

/// Absolute campaign date. Adding a duration produces another date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Turn(u32);

impl Turn {
    /// Saves require positive counters. The seat API historically reports
    /// zero for negative counters and the schedule uses its first interval.
    pub(in crate::sim) fn from_counter(counter: i32) -> Self {
        Self::new(u32::try_from(counter).unwrap_or(0))
    }

    pub(in crate::sim) fn years(self) -> i32 {
        match self.get() {
            ..=25 => 50,
            26..=50 => 40,
            51..=90 => 25,
            91..=140 => 20,
            141..=240 => 10,
            241..=340 => 5,
            341..=440 => 2,
            _ => 1,
        }
    }

    pub const fn new(number: u32) -> Self {
        Self(number)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
    pub fn saturating_add(self, duration: TurnDuration) -> Self {
        Self(self.0.saturating_add(duration.get()))
    }
}

/// An elapsed number of turns, distinct from the campaign turn number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TurnDuration(u32);

impl TurnDuration {
    pub const fn new(turns: u32) -> Self {
        Self(turns)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Formats an in-game year using the selected ruleset's calendar labels.
pub fn year_label(year: i32) -> String {
    let calendar = CalendarSettings::campaign();
    if year < 0 {
        format!("{} {}", -year, calendar.negative_label)
    } else {
        format!("{} {}", year, calendar.positive_label)
    }
}

impl Simulation {
    pub(in crate::sim) fn years_this_turn(&self) -> i32 {
        Turn::from_counter(self.turn).years()
    }

    /// Advance using the interval of the turn just played. Diplomacy and
    /// reconnaissance stay in the turn orchestrator on either side of this.
    pub(in crate::sim) fn advance_calendar(&mut self) {
        let settings = CalendarSettings::campaign();
        assert_eq!(
            settings.fragments_per_year, 0,
            "calendar fragments need persistent fragment-count state"
        );
        let base = if self.year_0_hack { 0 } else { self.year };
        let next = base + self.years_this_turn();
        self.year_0_hack = next == 0 && settings.skip_year_0;
        self.year = if self.year_0_hack { 1 } else { next };
        self.turn += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{Turn, year_label};
    use crate::sim::{Simulation, io::save::tests::temporary_save};

    /// Verifies Conquests' fixed 540-turn year schedule from 4000 BCE to 2050 CE.
    #[test]
    fn calendar_follows_conquests_540_turn_schedule() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        assert_eq!((game.turn, game.year), (1, -4000));
        for turn in 1..=540 {
            game.advance_calendar();
            assert_eq!(game.turn, turn + 1);
            let year = game.year;
            match turn {
                25 => assert_eq!(year, -2750),
                50 => assert_eq!(year, -1750),
                90 => assert_eq!(year, -750),
                140 => assert_eq!(year, 250),
                240 => assert_eq!(year, 1250),
                340 => assert_eq!(year, 1750),
                440 => assert_eq!(year, 1950),
                540 => assert_eq!(year, 2050),
                _ => {}
            }
        }
        assert_eq!(Turn::new(1).years(), 50);
        assert_eq!(Turn::new(25).years(), 50);
        assert_eq!(Turn::new(26).years(), 40);
        assert_eq!(Turn::new(51).years(), 25);
        assert_eq!(Turn::new(91).years(), 20);
        assert_eq!(Turn::new(141).years(), 10);
        assert_eq!(Turn::new(241).years(), 5);
        assert_eq!(Turn::new(341).years(), 2);
        assert_eq!(Turn::new(441).years(), 1);
        assert_eq!(Turn::new(540).years(), 1);
        assert_eq!(year_label(-4000), "4000 BCE");
        assert_eq!(year_label(2050), "2050 CE");
    }

    /// Mirrors skip-year-zero behavior if a transition lands exactly on 0.
    #[test]
    fn calendar_skip_year_zero_carries_reference_hack_state() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        // Skip zero at a schedule boundary. The next turn advances by
        // forty years from zero, not from the displayed year one.
        game.turn = 25;
        game.year = -50;
        game.advance_calendar();
        assert_eq!((game.turn, game.year, game.year_0_hack), (26, 1, true));

        let path = temporary_save("year-zero");
        game.save_campaign(&path).unwrap();
        let mut loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(
            (loaded.turn, loaded.year, loaded.year_0_hack),
            (26, 1, true)
        );
        for campaign in [&mut game, &mut loaded] {
            campaign.advance_calendar();
            assert_eq!(
                (campaign.turn, campaign.year, campaign.year_0_hack),
                (27, 40, false)
            );
        }
    }
}
