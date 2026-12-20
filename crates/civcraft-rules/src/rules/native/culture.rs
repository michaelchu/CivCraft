//! What one nation's culture does to another's citizens: resistance,
//! assimilation and propaganda (docs/civ3-rules-audit/culture.md).
//!
//! The numbers are `conquests.biq`'s CULT and GOVT records. Governments are
//! indexed in GOVT order, which is also the catalog's: Anarchy, Despotism,
//! Monarchy, Communism, Republic, Democracy, Fascism, Feudalism.

/// One CULT record: how the citizens of one nation see another's culture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CultureOpinion {
    /// The lowest ratio of the two national cultures, in percent.
    ratio: i64,
    /// `chanceOfSuccessfulPropaganda`.
    pub propaganda: i32,
    /// Chance that a citizen resists when the city falls (`initialResistance`).
    pub resists: i32,
    /// Chance that a resister holds out against one unit (`continuedResistance`).
    pub keeps_resisting: i32,
}

const fn opinion(ratio: i64, propaganda: i32, resists: i32, keeps: i32) -> CultureOpinion {
    CultureOpinion {
        ratio,
        propaganda,
        resists,
        keeps_resisting: keeps,
    }
}

const OPINIONS: [CultureOpinion; 6] = [
    opinion(300, 30, 40, 30),
    opinion(200, 25, 50, 40),
    opinion(100, 20, 60, 50),
    opinion(75, 10, 70, 60),
    opinion(50, 5, 80, 70),
    opinion(33, 3, 90, 80),
];

impl CultureOpinion {
    /// How the citizens of a nation with `theirs` culture see one with `ours`
    /// (`0x5023c0`): the highest record whose ratio is reached, or the last.
    ///
    /// The program divides by zero when a nation has no culture and then seems
    /// to give the highest resistance. That was never observed, and the
    /// Civilopedia (`GCON_Resistance`) has strong cultures resist weak ones, so
    /// no culture counts as 1 here.
    pub fn of(ours: i64, theirs: i64) -> Self {
        let (ours, theirs) = (i128::from(ours.max(1)), i128::from(theirs.max(1)));
        // Rounded to the nearest percent.
        let ratio = (200 * ours + theirs) / (2 * theirs);
        OPINIONS
            .into_iter()
            .find(|opinion| ratio >= i128::from(opinion.ratio))
            .unwrap_or(OPINIONS[OPINIONS.len() - 1])
    }
}

/// GOVT `resistanceModifier` of the captor's government (row) against that of
/// the citizens' nation (column).
const RESISTANCE: [[i32; 8]; 8] = [
    [0, 5, 5, 5, 5, 5, 0, 0],
    [-5, 0, 5, 5, 5, 5, 0, 0],
    [-5, -5, 0, 5, 5, 5, 0, 0],
    [-5, -5, -5, 0, -5, 5, 0, 0],
    [-5, -5, 5, 5, 0, 5, 0, 0],
    [-5, -5, -5, 5, -5, 0, 0, 0],
    [-5, -5, 0, -10, -5, -5, 0, 0],
    [-5, -5, 5, 5, 0, 0, 5, 0],
];

/// GOVT `briberyModifier` of the spy's government (row) against the target's
/// (column).
const PROPAGANDA: [[i32; 8]; 8] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [15, 0, -10, -15, -20, -30, 0, 0],
    [20, 15, 0, -5, -10, -25, 0, 0],
    [25, 20, 5, 0, -10, -20, 0, 0],
    [30, 25, 10, 8, 0, -5, 0, 0],
    [35, 30, 20, 10, 5, 0, 0, 0],
    [0, 0, -5, -20, -10, -10, 0, 0],
    [20, 15, 0, -10, -10, -20, -25, 0],
];

/// GOVT `assimilationChance`: percent per citizen and turn.
const ASSIMILATION: [i32; 8] = [1, 1, 2, 4, 2, 4, 2, 3];

pub fn resistance_modifier(captor: usize, nation: usize) -> i32 {
    RESISTANCE[captor][nation]
}

pub fn propaganda_modifier(spy: usize, target: usize) -> i32 {
    PROPAGANDA[spy][target]
}

pub fn assimilation_chance(government: usize) -> i32 {
    ASSIMILATION[government]
}

/// GOVT `xenophobic` and `forceResettlement`: Fascism alone has both.
pub const XENOPHOBIC_GOVERNMENT: usize = 6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opinions_follow_the_rounded_ratio() {
        let row = |ours, theirs| {
            let opinion = CultureOpinion::of(ours, theirs);
            (opinion.resists, opinion.keeps_resisting, opinion.propaganda)
        };
        assert_eq!(row(300, 100), (40, 30, 30));
        assert_eq!(row(299, 100), (50, 40, 25));
        assert_eq!(row(2, 1), (50, 40, 25));
        assert_eq!(row(100, 100), (60, 50, 20));
        assert_eq!(row(995, 1_000), (60, 50, 20), "99.5 rounds up to 100");
        assert_eq!(row(994, 1_000), (70, 60, 10));
        assert_eq!(row(5_000, 10_000), (80, 70, 5));
        assert_eq!(row(494, 1_000), (90, 80, 3));
        assert_eq!(row(1, 1_000), (90, 80, 3));
        // No culture counts as 1.
        assert_eq!(row(500, 0), (40, 30, 30));
        assert_eq!(row(0, 0), (60, 50, 20));
    }

    /// The scalar GOVT fields, against the records extracted from conquests.biq.
    #[test]
    fn governments_follow_the_biq_records() {
        let records: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/civ3_government_records.json"
        ))
        .unwrap();
        let catalog = &crate::rules::native::governments().governments;
        assert_eq!(catalog.len(), ASSIMILATION.len());
        for (index, government) in catalog.iter().enumerate() {
            let record = records
                .iter()
                .find(|record| record["name"] == government.name.as_str())
                .unwrap();
            assert_eq!(
                record["assimilation_chance"], ASSIMILATION[index],
                "{}",
                government.name
            );
            let fascism = index == XENOPHOBIC_GOVERNMENT;
            assert_eq!(record["xenophobic"], fascism, "{}", government.name);
            assert_eq!(record["force_resettlement"], fascism, "{}", government.name);
        }
    }
}
