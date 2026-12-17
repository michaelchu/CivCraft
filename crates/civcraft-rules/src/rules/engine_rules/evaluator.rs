//! Shared requirement evaluation.
use super::{Requirement, RequirementKind, RequirementRange, RequirementValue};

/// The one shared logical evaluator for Freeciv requirement conjunctions.
/// Implementations resolve a universal and its range against simulation state;
/// `present=false` negation is applied here for every subsystem.
pub trait RequirementContext {
    /// Resolve `kind` and `name` using Freeciv's case-insensitive rule-name
    /// lookup, the requested range, and the `survives` flag. Return an error
    /// when CivCraft has no resolver for this valid Freeciv requirement yet;
    /// unsupported must never collapse into false.
    fn is_present(&self, requirement: &Requirement) -> Result<bool, RequirementEvaluationError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequirementEvaluationError {
    Unsupported {
        kind: String,
        name: RequirementValue,
    },
}

/// Evaluation cost tier used to pre-sort requirement conjunctions at load time:
/// 0 = local/government checks (cheapest), 1 = standard checks, 2 = continent,
/// player and world building scans (most expensive).
pub(super) fn requirement_cost_tier(requirement: &Requirement) -> u8 {
    match (requirement.kind, requirement.range) {
        (RequirementKind::Gov, _) | (_, RequirementRange::Local) => 0,
        (
            RequirementKind::Building,
            RequirementRange::Continent | RequirementRange::Player | RequirementRange::World,
        ) => 2,
        _ => 1,
    }
}

pub fn requirements_met(
    requirements: &[Requirement],
    context: &impl RequirementContext,
) -> Result<bool, RequirementEvaluationError> {
    for requirement in requirements {
        if context.is_present(requirement)? != requirement.present {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A simulation action could not resolve a required terrain condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionEvaluationError {
    Requirement(RequirementEvaluationError),
}

impl From<RequirementEvaluationError> for ActionEvaluationError {
    fn from(error: RequirementEvaluationError) -> Self {
        Self::Requirement(error)
    }
}
