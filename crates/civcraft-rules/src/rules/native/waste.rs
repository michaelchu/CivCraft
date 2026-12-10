//! Conquests corruption (trade) and waste (shield) parameters.
//!
//! The corruption class itself is definite (`conquests.biq` GOVT
//! `corruption`, carried by [`super::NativeGovernment::corruption`]), as are
//! the WSIZ optimal city counts and the DIFF optimal-city percentage the
//! simulation combines with these numbers. **Every number in this file is
//! provisional**: the formula comes from community research, and neither the
//! BIQ, the Civilopedia nor the manual gives it. See AGENTS.md, "Recorded
//! exceptions: Conquests mechanics without a definite number (2026-12-10)",
//! Corruption and waste. Do not tune these without asking the owner.

use super::CorruptionClass;

/// The provisional waste terms that depend on a government's corruption
/// class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CorruptionClassWaste {
    /// Provisional: every non-food output is lost (Catastrophic, Anarchy),
    /// and waste may take a city's last point of an output.
    pub wastes_everything: bool,
    /// Provisional: scales the distance-to-capital term. Classes, not
    /// governments, choose it, so Monarchy and Feudalism (both Problematic)
    /// share it. `0.0` turns the distance term off (Communal).
    pub distance_factor: f64,
    /// Provisional: multiplies the optimal city number (Communal doubles it).
    pub optimal_cities_multiplier: f64,
    /// Provisional: the rank term is the city count over twice the optimal
    /// number, the same in every city (Communal), instead of the city's rank
    /// by distance from the capital.
    pub rank_by_city_count: bool,
    /// Provisional: a Secret Police HQ raises the optimal city number like a
    /// Forbidden Palace (Communal).
    pub secret_police_hq_counts: bool,
}

/// The provisional waste terms shared by every corruption class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConquestsWaste {
    /// Provisional: fraction of the base optimal city number a Forbidden
    /// Palace adds.
    pub forbidden_palace_optimal_bonus: f64,
    /// Provisional: fraction of the base optimal city number a Secret Police
    /// HQ adds, where the class counts it.
    pub secret_police_hq_optimal_bonus: f64,
    /// Provisional: the optimal city number never drops below this.
    pub minimum_optimal_cities: f64,
    /// Provisional: the map's reference distance is (width + height) divided
    /// by this, and at least 1.
    pub reference_distance_divisor: f64,
    /// Provisional: distance term (before the class factor) for a city with
    /// no reachable government center.
    pub unconnected_distance_term: f64,
    /// Provisional: a Courthouse multiplies the distance term by this.
    pub courthouse_distance_multiplier: f64,
    /// Provisional: a Police Station multiplies the distance term by this.
    pub police_distance_multiplier: f64,
    /// Provisional: a Courthouse multiplies the rank term by this.
    pub courthouse_rank_multiplier: f64,
    /// Provisional: a Police Station multiplies the rank term by this.
    pub police_rank_multiplier: f64,
    /// Provisional: a celebrating (We Love the King Day) city multiplies its
    /// shield waste rank term by this.
    pub celebration_shield_rank_multiplier: f64,
    /// Provisional: the most of an output that can be lost.
    pub cap: f64,
    /// Provisional: each Courthouse or Police Station lowers the cap by this.
    pub cap_reduction_per_building: f64,
}

/// The campaign's shared provisional waste terms.
pub const CONQUESTS_WASTE: ConquestsWaste = ConquestsWaste {
    forbidden_palace_optimal_bonus: 0.375,
    secret_police_hq_optimal_bonus: 0.375,
    minimum_optimal_cities: 1.0,
    reference_distance_divisor: 4.0,
    unconnected_distance_term: 0.5,
    courthouse_distance_multiplier: 0.5,
    police_distance_multiplier: 0.5,
    courthouse_rank_multiplier: 0.75,
    police_rank_multiplier: 0.75,
    celebration_shield_rank_multiplier: 0.75,
    cap: 0.90,
    cap_reduction_per_building: 0.10,
};

const fn class_waste(distance_factor: f64) -> CorruptionClassWaste {
    CorruptionClassWaste {
        wastes_everything: false,
        distance_factor,
        optimal_cities_multiplier: 1.0,
        rank_by_city_count: false,
        secret_police_hq_counts: false,
    }
}

impl CorruptionClass {
    /// The provisional waste terms for this class (see the module notes).
    pub const fn waste(self) -> CorruptionClassWaste {
        match self {
            // Democracy.
            Self::Minimal => class_waste(0.5),
            // Republic, Fascism.
            Self::Nuisance => class_waste(1.0),
            // Monarchy, Feudalism.
            Self::Problematic => class_waste(1.0),
            // Despotism.
            Self::Rampant => class_waste(1.5),
            // Communism: no distance term, a flat rank term, twice the
            // optimal cities, and the Secret Police HQ counts.
            Self::Communal => CorruptionClassWaste {
                wastes_everything: false,
                distance_factor: 0.0,
                optimal_cities_multiplier: 2.0,
                rank_by_city_count: true,
                secret_police_hq_counts: true,
            },
            // Anarchy.
            Self::Catastrophic => CorruptionClassWaste {
                wastes_everything: true,
                ..class_waste(1.0)
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::governments;
    use super::*;

    /// Only Anarchy (Catastrophic) wastes everything; only Communism
    /// (Communal) has the flat rank term; governments sharing a GOVT class
    /// share its terms.
    #[test]
    fn waste_terms_follow_the_biq_corruption_class() {
        let by_name = |name: &str| governments().get(name).unwrap().corruption.waste();
        assert!(by_name("Anarchy").wastes_everything);
        assert_eq!(by_name("Feudalism"), by_name("Monarchy"));
        assert_eq!(by_name("Fascism"), by_name("Republic"));
        for government in &governments().governments {
            let waste = government.corruption.waste();
            assert_eq!(
                waste.wastes_everything,
                government.corruption == CorruptionClass::Catastrophic,
                "{}",
                government.name
            );
            assert_eq!(
                waste.rank_by_city_count,
                government.corruption == CorruptionClass::Communal,
                "{}",
                government.name
            );
        }
    }
}
