//! Shared constructors for the remaining terrain conditions.
use super::{
    Requirement, RequirementKind, RequirementRange, RequirementValue, ResolvedRequirementValue,
    RuleSourceLocation,
};

/// A requirement as written in the table.
#[derive(Clone, Copy)]
pub(super) struct Req {
    pub(super) kind: RequirementKind,
    pub(super) name: &'static str,
    pub(super) range: RequirementRange,
    pub(super) present: bool,
    /// The requirement is omitted from help text.
    pub(super) quiet: bool,
}

/// The requirement holds.
pub(super) const fn is(kind: RequirementKind, name: &'static str, range: RequirementRange) -> Req {
    Req {
        kind,
        name,
        range,
        present: true,
        quiet: false,
    }
}

/// The requirement must not hold.
pub(super) const fn not(kind: RequirementKind, name: &'static str, range: RequirementRange) -> Req {
    Req {
        kind,
        name,
        range,
        present: false,
        quiet: false,
    }
}

impl Req {
    pub(super) const fn quietly(mut self) -> Self {
        self.quiet = true;
        self
    }
}

pub(super) fn requirements(file: &str, label: &str, key: &str, reqs: &[Req]) -> Vec<Requirement> {
    let mut built: Vec<Requirement> = reqs
        .iter()
        .map(|req| Requirement {
            kind: req.kind,
            name: RequirementValue::String(req.name.to_owned()),
            resolved: None::<ResolvedRequirementValue>,
            range: req.range,
            present: req.present,
            survives: false,
            quiet: req.quiet,
            source: RuleSourceLocation {
                file: file.into(),
                section: label.to_owned(),
                key: key.to_owned(),
                line: 0,
            },
        })
        .collect();
    // Pre-sort conjunctions by evaluation cost tier so hot `requirements_met`
    // calls evaluate cheapest checks first in a single straight pass.
    built.sort_by_key(super::evaluator::requirement_cost_tier);
    built
}
