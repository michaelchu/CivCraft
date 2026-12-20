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
        format!("{} {}", year.max(1), calendar.positive_label)
    }
}

impl Simulation {
    pub(in crate::sim) fn years_this_turn(&self) -> i32 {
        Turn::from_counter(self.turn).years()
    }

    // Steam 0x4c9c70 normalizes only the current date before subtraction.
    pub(in crate::sim) fn building_age(&self, built: i32) -> i32 {
        let current = if self.year == 0 { 1 } else { self.year };
        current.saturating_sub(built)
    }

    /// Calendar year for an earlier campaign turn `turn`.
    pub(in crate::sim) fn year_at_turn(&self, turn: i32) -> i32 {
        if turn <= self.turn {
            let elapsed: i32 = (turn..self.turn)
                .map(|t| Turn::from_counter(t).years())
                .sum();
            self.year - elapsed
        } else {
            let ahead: i32 = (self.turn..turn)
                .map(|t| Turn::from_counter(t).years())
                .sum();
            self.year + ahead
        }
    }

    /// Advance using the interval of the turn just played. Diplomacy and
    /// reconnaissance stay in the turn orchestrator on either side of this.
    pub(in crate::sim) fn advance_calendar(&mut self) {
        self.year += self.years_this_turn();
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

    #[test]
    fn exact_zero_survives_reload_at_an_interval_change() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        game.turn = 25;
        game.year = -50;
        game.advance_calendar();
        assert_eq!((game.turn, game.year), (26, 0));
        assert_eq!(year_label(game.year), "1 CE");
        assert_eq!(game.building_age(-999), 1000);
        let path = temporary_save("year-zero");
        game.save_campaign(&path).unwrap();
        let mut loaded = Simulation::load_campaign(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        for campaign in [&mut game, &mut loaded] {
            assert_eq!((campaign.turn, campaign.year), (26, 0));
            campaign.advance_calendar();
            assert_eq!((campaign.turn, campaign.year), (27, 40));
            assert_eq!(campaign.building_age(0), 40);
        }
    }

    #[test]
    fn crossing_zero_and_starting_at_one_preserve_the_date_offset() {
        let mut game = Simulation::new(crate::test_support::seeded_map());
        for (start, end) in [(-30, 20), (1, 51), (-51, -1)] {
            game.year = start;
            game.advance_calendar();
            assert_eq!(game.year, end);
        }
    }
}
