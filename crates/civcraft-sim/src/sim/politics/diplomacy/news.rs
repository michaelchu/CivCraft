//! What the viewer hears of other nations' wars, peace and pacts, in Civ
//! III's words: wars and peace between rivals (`SUMMARY_DECLARE_WAR`,
//! `MAKEPEACE`), the pacts and embargoes they sign (`MUTUALPROTECTIONPACT`,
//! `MILITARYALLIANCE`, `MILITARYALLIANCEAGAINSTUS`, `TRADEEMBARGO`,
//! `TRADEEMBARGOENDS`). Only nations the viewer has met are heard of.

use super::deals::Deal;
use crate::sim::Simulation;

impl Simulation {
    /// Whether the viewer has met `civ`, and so hears of its dealings.
    pub(in crate::sim) fn viewer_knows(&self, civ: usize) -> bool {
        let viewer = self.viewer();
        civ == viewer || self.has_contact(viewer, civ)
    }

    /// Two rivals, neither the viewer, whom the viewer has both met.
    fn rivals_known(&self, a: usize, b: usize) -> bool {
        !self.is_viewer(a) && !self.is_viewer(b) && self.viewer_knows(a) && self.viewer_knows(b)
    }

    /// Words the event just added: `aggressor` has gone to war on `victim`.
    pub(in crate::sim) fn report_declared_war(&mut self, aggressor: usize, victim: usize) {
        if self.rivals_known(aggressor, victim) {
            self.in_script_words(
                "SUMMARY_DECLARE_WAR",
                &[
                    ("$CIVNAME0", self.civilization_name(aggressor)),
                    ("$CIVNOUN1", self.civilization_noun(victim)),
                ],
            );
        }
    }

    /// Two rivals at war have made peace.
    pub(in crate::sim) fn report_rival_peace(&mut self, a: usize, b: usize) {
        if !self.rivals_known(a, b) {
            return;
        }
        let (a, b) = (self.civilization_name(a), self.civilization_name(b));
        self.add_event(format!("{a} and {b} have signed a peace treaty."));
        self.in_script_words("MAKEPEACE", &[("$CIVNAME0", a), ("$CIVNAME1", b)]);
    }

    /// The pacts and embargoes in a deal two rivals have just signed.
    pub(in crate::sim) fn report_deal_signed(&mut self, deal: &Deal) {
        let (a, b) = deal.parties;
        if !self.rivals_known(a, b) {
            return;
        }
        let viewer = self.viewer();
        let names = [("$CIVNAME0", a), ("$CIVNAME1", b)]
            .map(|(name, civ)| (name, self.civilization_name(civ)));
        let (first, second) = (names[0].1.clone(), names[1].1.clone());
        if deal.embargo.iter().any(|targets| targets.contains(&viewer)) {
            self.add_event(format!(
                "{first} and {second} have signed a trade embargo against us."
            ));
            self.in_script_words("TRADEEMBARGO", &names);
        }
        for &target in &deal.alliance {
            if target == viewer {
                self.add_event(format!(
                    "{first} and {second} have signed a military alliance against us."
                ));
                self.in_script_words("MILITARYALLIANCEAGAINSTUS", &names);
            } else if self.viewer_knows(target) {
                let against = self.civilization_name(target);
                self.add_event(format!(
                    "{first} and {second} have signed a military alliance against {against}."
                ));
                let mut values = names.to_vec();
                values.push(("$CIVNAME2", against));
                self.in_script_words("MILITARYALLIANCE", &values);
            }
        }
        if deal.protection {
            self.add_event(format!(
                "{first} and {second} have signed a mutual protection pact."
            ));
            self.in_script_words("MUTUALPROTECTIONPACT", &names);
        }
    }

    /// A deal between two rivals has ended; if it held an embargo against
    /// the viewer, that is news.
    pub(in crate::sim) fn report_deal_ended(&mut self, deal: &Deal) {
        let (a, b) = deal.parties;
        let viewer = self.viewer();
        if !self.rivals_known(a, b) || !deal.embargo.iter().any(|targets| targets.contains(&viewer))
        {
            return;
        }
        let (first, second) = (self.civilization_name(a), self.civilization_name(b));
        self.add_event(format!(
            "The trade embargo against us between {first} and {second} has ended."
        ));
        self.in_script_words(
            "TRADEEMBARGOENDS",
            &[("$CIVNAME0", first), ("$CIVNAME1", second)],
        );
    }
}

#[cfg(test)]
mod tests;
