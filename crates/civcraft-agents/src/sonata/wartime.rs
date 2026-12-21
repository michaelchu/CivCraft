//! A bounded record of observed capability. Net losses include upgrades
//! between roles and disbandment. This is demand, never a funding exemption.
use super::{Actor, Memory, Survey, campaigns, defense, economy, strategy};
use civcraft_sim::agent_api::SeatView;

const WINDOW: usize = 12;

#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Assessment {
    pub(super) history: [[u16; 3]; WINDOW],
    pub(super) critical: bool,
    pub(super) recovering: bool,
    pub(super) replacements: usize,
    pub(super) siege: usize,
}

impl Assessment {
    pub(super) fn demand(&mut self) {
        let deficit = |slot: usize| {
            let peak = self
                .history
                .iter()
                .map(|s| s[slot])
                .max()
                .unwrap_or_default();
            usize::from(peak - self.history[0][slot])
        };
        // Limit simultaneous replacement requests, including queued units.
        self.replacements = deficit(0).min(4);
        self.siege = deficit(1).min(2);
    }

    fn update(&mut self, counts: [u16; 3], war: bool) {
        if !war {
            // Keep the opening strength for an attack between turns.
            *self = Self::default();
        }
        self.history.rotate_right(1);
        self.history[0] = counts;
        self.demand();
        self.recovering = war
            && (self.replacements >= 2
                || self.siege >= 2
                || self.history.iter().any(|s| s[2] > counts[2]));
    }
}

pub(super) fn observe(view: &SeatView<'_>, memory: &mut Memory) {
    let units = view.units();
    let clamp = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let counts = [
        clamp(
            units
                .iter()
                .filter(|u| campaigns::can_assault(u.kind, memory.director.enabled))
                .count(),
        ),
        clamp(units.iter().filter(|u| campaigns::is_siege(u.kind)).count()),
        clamp(view.cities().len()),
    ];
    memory.wartime.update(counts, strategy::at_war(view));
}

pub(super) fn assess(actor: &mut Actor<'_, '_>, memory: &mut Memory, survey: &Survey) {
    let view = actor.view();
    if !strategy::at_war(&view) {
        memory.wartime.critical = false;
        return;
    }
    let capital = economy::capital(&view);
    let mut short = 0;
    let mut core = false;
    for threat in survey.threats.iter().filter(|t| t.war_arrival == Some(1)) {
        let Some(city) = survey.cities.iter().find(|c| c.id == threat.city) else {
            continue;
        };
        let ready = defense::ready_garrison(&view, memory, &survey.units, city, 1);
        if ready < threat.need {
            short += 1;
            core |= capital == Some((city.x, city.y));
        }
    }
    let state = &mut memory.wartime;
    state.critical = core || short >= 2;
    actor.turn.trace(
        "wartime",
        &format!(
            "strike={} siege={} recovering={} critical={} short={short}",
            state.replacements, state.siege, state.recovering, state.critical
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn demand_is_bounded_rebuilt_and_forgotten() {
        let mut a = Assessment::default();
        a.update([12, 6, 10], false);
        a.update([2, 2, 9], true);
        assert_eq!((a.replacements, a.siege), (4, 2));
        assert!(a.recovering);
        a.update([11, 6, 9], true);
        assert_eq!((a.replacements, a.siege), (1, 0));
        for _ in 0..WINDOW {
            a.update([11, 6, 9], true);
        }
        assert!(!a.recovering);
        assert_eq!(a.replacements, 0);
        a.update([1, 0, 8], false);
        assert_eq!((a.replacements, a.siege), (0, 0));
    }

    #[test]
    fn wartime_save_preserves_recovery_and_rejects_truncation() {
        let mut m = Memory::default();
        m.profile.planning.timely_relief = true;
        m.profile.planning.wartime = true;
        m.wartime.update([8, 2, 6], false);
        m.wartime.update([4, 1, 5], true);
        m.wartime.critical = true;
        let bytes = m.encode();
        assert_eq!(Memory::decode(&bytes), Some(m));
        assert!(Memory::decode(&bytes[..bytes.len() - 1]).is_none());
    }
}
