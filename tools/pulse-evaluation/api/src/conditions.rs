//! Optional native starting conditions for strictly fictional profiles.
//! Parameters are dimensionless model inputs, never clinical severities or advice.

use crate::{
    Action, ProviderCapabilities, SimulationError, SimulationRequest, SyntheticProfile, validate,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConditionKind {
    ChronicAnemia,
}

impl ConditionKind {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "chronic-anemia" => Some(Self::ChronicAnemia),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::ChronicAnemia => "chronic-anemia",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InitialCondition {
    pub kind: ConditionKind,
    pub model_parameter: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct BaselineRequest {
    pub profile: SyntheticProfile,
    pub condition: Option<InitialCondition>,
    pub duration_ms: u32,
}

impl BaselineRequest {
    pub fn validate(self, caps: &ProviderCapabilities) -> Result<(), SimulationError> {
        if caps.initial_conditions.is_empty() {
            return Err(SimulationError::UnsupportedInitialCondition);
        }
        validate(
            SimulationRequest {
                profile: self.profile,
                action: Action {
                    id: "none",
                    normalized_level: 0.0,
                },
                duration_ms: self.duration_ms,
            },
            caps,
        )?;
        if let Some(condition) = self.condition {
            let rule = caps
                .initial_conditions
                .iter()
                .find(|rule| rule.kind == condition.kind)
                .ok_or(SimulationError::UnsupportedInitialCondition)?;
            if !(rule.minimum..=rule.maximum).contains(&condition.model_parameter) {
                return Err(SimulationError::BadConditionParameter);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConditionCapability {
    pub kind: ConditionKind,
    /// Experiment limits for this adapter's dimensionless input. They do
    /// not describe people, disease severity, or a therapeutic threshold.
    pub minimum: f64,
    pub maximum: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConditionObservation {
    pub seconds: f64,
    pub modeled_hemoglobin_mass_g: f64,
    pub hematocrit_fraction: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BaselineTrace {
    pub before: ConditionObservation,
    pub after: ConditionObservation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BaselinePair {
    pub reference: BaselineTrace,
    pub configured: BaselineTrace,
}

/// Both arms are independent fictional runs from the same declared profile.
/// This helper provides neither an interpretation nor any treatment comparison.
pub fn compare_starting_condition(
    provider: &(impl crate::SimulationProvider + ?Sized),
    request: BaselineRequest,
) -> Result<BaselinePair, SimulationError> {
    if request.condition.is_none() {
        return Err(SimulationError::InvalidComparison);
    }
    let reference = BaselineRequest {
        condition: None,
        ..request
    };
    reference.validate(provider.capabilities())?;
    request.validate(provider.capabilities())?;
    let reference = provider.condition_baseline(reference)?;
    let configured = provider.condition_baseline(request)?;
    Ok(BaselinePair {
        reference,
        configured,
    })
}

/// Evaluate the same fictional input in two independently configured engines.
/// The adapter never maps the model parameter to a clinical severity or combines
/// outputs into a synthetic state.
pub fn run_condition_independently(
    first: &dyn crate::SimulationProvider,
    second: &dyn crate::SimulationProvider,
    request: BaselineRequest,
) -> Result<[BaselineTrace; 2], SimulationError> {
    if first.capabilities().provider == second.capabilities().provider {
        return Err(SimulationError::DuplicateProvider);
    }
    request.validate(first.capabilities())?;
    request.validate(second.capabilities())?;
    let a = first.condition_baseline(request)?;
    let b = second.condition_baseline(request)?;
    Ok([a, b])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BioGears820, Pulse440, SexModel};

    #[test]
    fn native_condition_catalog_refuses_unknowns_and_non_experimental_parameters() {
        let p = SyntheticProfile {
            sex_model: SexModel::Female,
            age_years: 53.0,
            height_m: 1.70,
            weight_kg: 66.0,
        };
        let common = BaselineRequest {
            profile: p,
            condition: None,
            duration_ms: 1000,
        };
        let pulse = Pulse440::declared_capabilities();
        assert!(common.validate(pulse).is_ok());
        assert!(
            common
                .validate(BioGears820::declared_capabilities())
                .is_ok()
        );
        let absent = ProviderCapabilities {
            initial_conditions: &[],
            ..*pulse
        };
        assert!(matches!(
            common.validate(&absent),
            Err(SimulationError::UnsupportedInitialCondition)
        ));

        assert_eq!(ConditionKind::from_id("unavailable-condition"), None);
        let c = InitialCondition {
            kind: ConditionKind::ChronicAnemia,
            model_parameter: 0.15,
        };
        assert!(
            BaselineRequest {
                condition: Some(c),
                ..common
            }
            .validate(pulse)
            .is_ok()
        );
        for v in [0.0, -0.01, 0.21, f64::INFINITY, f64::NAN] {
            assert!(matches!(
                BaselineRequest {
                    condition: Some(InitialCondition {
                        model_parameter: v,
                        ..c
                    }),
                    ..common
                }
                .validate(pulse),
                Err(SimulationError::BadConditionParameter)
            ));
        }
    }
}
