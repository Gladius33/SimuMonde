//! Input-only byte boundary for locally configured synthetic simulations.
use std::{borrow::Cow, io::Read};

use crate::{
    ProviderCapabilities, SimulationError,
    airway_transition::{AirwayPlan, AirwaySupportComparison, AirwaySupportSet},
    ambient_course::{Plan as AmbientCourse, SCHEMA as AMBIENT_SCHEMA},
    asthma_grid::{Plan as AsthmaGrid, SCHEMA as ASTHMA_GRID_SCHEMA},
    cardio_renal_pulmonary::{
        PRESET_SCHEMA as CARDIO_PRESET_SCHEMA, Plan as CardioRenal, SCHEMA as CARDIO_RENAL_SCHEMA,
    },
    comparison::{ComparisonError, ConditionedComparison},
    copd_course::{
        Course as CopdCourse, PHASED_SCHEMA as COPD_PHASED_SCHEMA,
        ROUNDTRIP_SCHEMA as COPD_ROUNDTRIP_SCHEMA, SCHEMA as COPD_SCHEMA,
        VERTICAL_SCHEMA as COPD_VERTICAL_SCHEMA,
    },
    copd_support::{
        Plan as CopdSupport, SCHEMA as COPD_SUPPORT_SCHEMA, WINDOW_SCHEMA as COPD_WINDOW_SCHEMA,
    },
    exercise_course::{
        Course as ExerciseCourse, MODEL_SCHEMA as EXERCISE_MODEL_SCHEMA, SCHEMA as EXERCISE_SCHEMA,
    },
    fibrosis_exercise::{
        Plan as FibrosisExercise, SCHEMA as FIBROSIS_SCHEMA,
        WORKLOAD_SCHEMA as WORKLOAD_FIBROSIS_SCHEMA,
    },
    fibrosis_support::{
        PROCESS_SCHEMA as FIBROSIS_PROCESS_SCHEMA, Plan as FibrosisSupport,
        RESTORE_SCHEMA as FIBROSIS_RESTORE_SCHEMA, RestorePlan as FibrosisSupportRestore,
        SCHEMA as FIBROSIS_SUPPORT_SCHEMA,
    },
    fibrosis_workload_support::{
        DRIVER as WORKLOAD_SUPPORT_DRIVER, Plan as WorkloadSupport,
        SCHEMA as WORKLOAD_SUPPORT_SCHEMA,
    },
    fictional_factorial::{
        Plan as FactorialPlan, SCHEMA as FACTORIAL_SCHEMA, SHUNT_SCHEMA as FACTORIAL_SHUNT_SCHEMA,
    },
    fictional_timeline::{
        DRIVER as FICTIONAL_TIMELINE_DRIVER, Plan as TimelinePlan,
        SCHEMA as FICTIONAL_TIMELINE_SCHEMA,
    },
    fluid_course::{Course, RENAL_SCHEMA, SCHEMA as FLUID_SCHEMA, STENOSIS_SCHEMA},
    inhaled_exposure::{Plan as InhaledExposure, SCHEMA as EXPOSURE_SCHEMA},
    intake_course::{
        CARBOHYDRATE_SCHEMA, Intake, IntakeSet, SCHEMA as INTAKE_SCHEMA,
        SET_SCHEMA as INTAKE_SET_SCHEMA,
    },
    quiet_respiratory_grid::{QUIET_GRID_SCHEMA, QuietInputError, QuietRequest},
    respiratory_comparison::{RespiratoryComparison, parse_respiratory_comparison},
    respiratory_condition::{
        RespiratoryBaselineRequest, RespiratoryDocumentError, parse_respiratory_document,
    },
    respiratory_controls::{RespiratoryControlPlan, parse_respiratory_controls},
    rhythm_transition::{DRIVER as RHYTHM_DRIVER, Plan as RhythmPlan, SCHEMA as RHYTHM_SCHEMA},
    scenario::{
        ComparisonScenario, ConditionScenario, ConditionedScenario, MAX_SCENARIO_BYTES,
        ObservationScenario, Scenario, ScenarioError, WarmScenario,
    },
    shunt_course::{Plan as ShuntCourse, SCHEMA as SHUNT_SCHEMA},
    validate,
    witness_request::{WitnessRequest, WitnessRequestError},
};

pub enum ScenarioDocument<'a> {
    Basic(Scenario<'a>),
    Observations(ObservationScenario<'a>),
    AirwayTransition(AirwayPlan),
    AsthmaGrid(AsthmaGrid),
    CardioRenal(CardioRenal),
    ShuntCourse(ShuntCourse),
    RhythmTransition(RhythmPlan),
    FibrosisExercise(FibrosisExercise),
    WorkloadSupport(WorkloadSupport),
    FictionalTimeline(TimelinePlan),
    FictionalFactorial(FactorialPlan),
    FibrosisSupport(FibrosisSupport),
    FibrosisSupportRestore(FibrosisSupportRestore),
    InhaledExposure(InhaledExposure),
    AmbientCourse(AmbientCourse),
    FluidCourse(Course),
    CopdCourse(CopdCourse),
    CopdSupport(CopdSupport),
    ExerciseCourse(ExerciseCourse),
    ExerciseModelCourse(ExerciseCourse),
    DigestiveIntake(Intake),
    DigestiveIntakeSet(IntakeSet),
    AirwaySupportComparison(AirwaySupportComparison),
    AirwaySupportSet(AirwaySupportSet),
    StartingCondition(ConditionScenario),
    QuietRespiratoryGrid(QuietRequest),
    RespiratoryBaseline(RespiratoryBaselineRequest),
    RespiratoryControls(RespiratoryControlPlan),
    RespiratoryComparison(RespiratoryComparison),
    ConditionedProgram(ConditionedScenario<'a>),
    ControlAudit(ConditionedScenario<'a>),
    Comparison(ComparisonScenario<'a>),
    Witness(WitnessRequest<'a>),
    Warm(WarmScenario),
}

#[derive(Debug)]
pub enum RequestError {
    Read,
    UnsupportedModel,
    ExplicitProviderRequired,
    Format(ScenarioError),
    Unsupported(SimulationError),
    Comparison(ComparisonError),
    Witness(crate::witness::WitnessError),
}

/// Accept legacy documents as-is and translate a known neutral experiment
/// into its original model-specific document before capability checks.
pub fn lower_experiment(bytes: &[u8]) -> Result<Cow<'_, [u8]>, RequestError> {
    use crate::experiment::{Experiment, ModelError, SCHEMA};
    let header = bytes.split(|&byte| byte == b'\n').next().unwrap_or(&[]);
    if header.strip_suffix(b"\r").unwrap_or(header) != SCHEMA.as_bytes() {
        return Ok(Cow::Borrowed(bytes));
    }
    let experiment = Experiment::parse(bytes).map_err(RequestError::Format)?;
    let document = experiment.lower().map_err(|error| match error {
        ModelError::UnsupportedModel => RequestError::UnsupportedModel,
        ModelError::Invalid(error) => RequestError::Format(error),
    })?;
    Ok(Cow::Owned(document.into_bytes()))
}

/// Read exactly one bounded document. The caller must close the stream before
/// the request can be accepted; even trailing bytes are part of validation.
pub fn read_request(input: impl Read) -> Result<Vec<u8>, RequestError> {
    let mut bytes = Vec::new();
    input
        .take(MAX_SCENARIO_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| RequestError::Read)?;
    if bytes.len() > MAX_SCENARIO_BYTES {
        return Err(RequestError::Format(ScenarioError::TooLarge));
    }
    Ok(bytes)
}

impl<'a> ScenarioDocument<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge);
        }
        let header = bytes.split(|&byte| byte == b'\n').next().unwrap_or(&[]);
        match header.strip_suffix(b"\r").unwrap_or(header) {
            h if h == AMBIENT_SCHEMA.as_bytes() => {
                AmbientCourse::parse(bytes).map(Self::AmbientCourse)
            }
            h if h == EXPOSURE_SCHEMA.as_bytes() => {
                InhaledExposure::parse(bytes).map(Self::InhaledExposure)
            }
            h if h == FIBROSIS_RESTORE_SCHEMA.as_bytes()
                || h == FIBROSIS_PROCESS_SCHEMA.as_bytes() =>
            {
                FibrosisSupportRestore::parse(bytes).map(Self::FibrosisSupportRestore)
            }
            h if h == FIBROSIS_SUPPORT_SCHEMA.as_bytes() => {
                FibrosisSupport::parse(bytes).map(Self::FibrosisSupport)
            }
            h if h == FACTORIAL_SCHEMA.as_bytes() || h == FACTORIAL_SHUNT_SCHEMA.as_bytes() => {
                FactorialPlan::parse(bytes).map(Self::FictionalFactorial)
            }
            h if h == FICTIONAL_TIMELINE_SCHEMA.as_bytes() => {
                TimelinePlan::parse(bytes).map(Self::FictionalTimeline)
            }
            h if h == WORKLOAD_SUPPORT_SCHEMA.as_bytes() => {
                WorkloadSupport::parse(bytes).map(Self::WorkloadSupport)
            }
            h if h == FIBROSIS_SCHEMA.as_bytes() || h == WORKLOAD_FIBROSIS_SCHEMA.as_bytes() => {
                FibrosisExercise::parse(bytes).map(Self::FibrosisExercise)
            }
            h if h == RHYTHM_SCHEMA.as_bytes() => {
                RhythmPlan::parse(bytes).map(Self::RhythmTransition)
            }
            h if h == SHUNT_SCHEMA.as_bytes() => ShuntCourse::parse(bytes).map(Self::ShuntCourse),
            h if h == CARDIO_RENAL_SCHEMA.as_bytes() || h == CARDIO_PRESET_SCHEMA.as_bytes() => {
                CardioRenal::parse(bytes).map(Self::CardioRenal)
            }
            h if h == ASTHMA_GRID_SCHEMA.as_bytes() => {
                AsthmaGrid::parse(bytes).map(Self::AsthmaGrid)
            }
            h if h == COPD_SUPPORT_SCHEMA.as_bytes() || h == COPD_WINDOW_SCHEMA.as_bytes() => {
                CopdSupport::parse(bytes).map(Self::CopdSupport)
            }
            h if h == COPD_SCHEMA.as_bytes()
                || h == COPD_ROUNDTRIP_SCHEMA.as_bytes()
                || h == COPD_VERTICAL_SCHEMA.as_bytes()
                || h == COPD_PHASED_SCHEMA.as_bytes() =>
            {
                CopdCourse::parse(bytes).map(Self::CopdCourse)
            }
            h if h == EXERCISE_MODEL_SCHEMA.as_bytes() => {
                ExerciseCourse::parse(bytes).map(Self::ExerciseModelCourse)
            }
            h if h == EXERCISE_SCHEMA.as_bytes() => {
                ExerciseCourse::parse(bytes).map(Self::ExerciseCourse)
            }
            h if h == INTAKE_SET_SCHEMA.as_bytes() => {
                IntakeSet::parse(bytes).map(Self::DigestiveIntakeSet)
            }
            h if h == INTAKE_SCHEMA.as_bytes() || h == CARBOHYDRATE_SCHEMA.as_bytes() => {
                Intake::parse(bytes).map(Self::DigestiveIntake)
            }
            h if h == FLUID_SCHEMA.as_bytes()
                || h == RENAL_SCHEMA.as_bytes()
                || h == STENOSIS_SCHEMA.as_bytes() =>
            {
                Course::parse(bytes).map(Self::FluidCourse)
            }
            b"simumonde-synthetic-scenario-v1" => Scenario::parse(bytes).map(Self::Basic),
            b"simumonde-synthetic-airway-support-set-v1" => {
                AirwaySupportSet::parse(bytes).map(Self::AirwaySupportSet)
            }
            b"simumonde-synthetic-airway-support-comparison-v1" => {
                AirwaySupportComparison::parse(bytes).map(Self::AirwaySupportComparison)
            }
            b"simumonde-synthetic-airway-transition-v1" => {
                AirwayPlan::parse(bytes).map(Self::AirwayTransition)
            }
            b"simumonde-synthetic-observations-v1" => {
                ObservationScenario::parse(bytes).map(Self::Observations)
            }
            b"simumonde-synthetic-condition-scenario-v1" => {
                ConditionScenario::parse(bytes).map(Self::StartingCondition)
            }
            h if h == QUIET_GRID_SCHEMA.as_bytes() => QuietRequest::parse(bytes)
                .map(Self::QuietRespiratoryGrid)
                .map_err(|error| match error {
                    QuietInputError::UnsupportedPosture => ScenarioError::UnsupportedPosture,
                    QuietInputError::Document => ScenarioError::BadSchema,
                    QuietInputError::Profile | QuietInputError::Grid => ScenarioError::BadValue,
                }),
            b"simumonde-synthetic-respiratory-baseline-v1" => parse_respiratory_document(bytes)
                .map(Self::RespiratoryBaseline)
                .map_err(|error| match error {
                    RespiratoryDocumentError::InvalidDocument => ScenarioError::BadSchema,
                    RespiratoryDocumentError::UndeclaredModel
                    | RespiratoryDocumentError::InvalidParameter
                    | RespiratoryDocumentError::Request(_) => ScenarioError::BadValue,
                }),
            b"simumonde-synthetic-respiratory-comparison-v1" => {
                parse_respiratory_comparison(bytes).map(Self::RespiratoryComparison)
            }
            b"simumonde-synthetic-respiratory-controls-v1" => {
                parse_respiratory_controls(bytes).map(Self::RespiratoryControls)
            }
            b"simumonde-synthetic-conditioned-program-v1" => {
                ConditionedScenario::parse(bytes).map(Self::ConditionedProgram)
            }
            b"simumonde-synthetic-conditioned-audit-v1" => {
                ConditionedScenario::parse_audit(bytes).map(Self::ControlAudit)
            }
            b"simumonde-synthetic-conditioned-comparison-v1" => {
                ComparisonScenario::parse(bytes).map(Self::Comparison)
            }
            b"simumonde-synthetic-conditioned-witness-request-v1" => {
                WitnessRequest::parse(bytes).map(Self::Witness)
            }
            b"simumonde-synthetic-warm-plan-v1" => WarmScenario::parse(bytes).map(Self::Warm),
            _ => Err(ScenarioError::BadSchema),
        }
    }

    /// Check only a declared contract. This never opens an executable or data root.
    pub fn preflight(&self, caps: &ProviderCapabilities) -> Result<&'static str, RequestError> {
        let kind = match self {
            Self::Basic(s) => {
                validate(s.request(), caps).map_err(RequestError::Unsupported)?;
                "basic"
            }
            Self::Observations(s) => {
                s.selection()
                    .validate(s.request(), caps)
                    .map_err(RequestError::Unsupported)?;
                "observations"
            }
            Self::AirwayTransition(_) | Self::AirwaySupportComparison(_) => {
                if caps.provider != "pulse-4.4.0" || !caps.airway_transition {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                if matches!(self, Self::AirwaySupportComparison(_)) {
                    "airway-support-comparison"
                } else {
                    "airway-transition"
                }
            }
            Self::AirwaySupportSet(_) => {
                if caps.provider != "pulse-4.4.0" || !caps.airway_transition {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                "airway-support-set"
            }
            Self::DigestiveIntake(plan) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedInitialCondition,
                    ));
                }
                if plan.is_carbohydrate() {
                    "carbohydrate-course"
                } else {
                    "digestive-intake-pair"
                }
            }
            Self::DigestiveIntakeSet(_) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedInitialCondition,
                    ));
                }
                "digestive-intake-set"
            }
            Self::AmbientCourse(_) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                "ambient-course"
            }
            Self::InhaledExposure(_) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                "inhaled-exposure"
            }
            Self::FibrosisSupportRestore(plan) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                plan.driver()
            }
            Self::FibrosisSupport(_) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                "fibrosis-support"
            }
            Self::FictionalFactorial(plan) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                plan.factor().kind()
            }
            Self::FictionalTimeline(_) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                FICTIONAL_TIMELINE_DRIVER
            }
            Self::WorkloadSupport(_) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                WORKLOAD_SUPPORT_DRIVER
            }
            Self::FibrosisExercise(plan) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                plan.driver()
            }
            Self::RhythmTransition(_) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                RHYTHM_DRIVER
            }
            Self::ShuntCourse(_) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                "shunt-course"
            }
            Self::CardioRenal(plan) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                if plan.preset_at().is_some() {
                    "cardio-renal-preset"
                } else {
                    "cardio-renal-pulmonary"
                }
            }
            Self::AsthmaGrid(_) => {
                if !matches!(caps.provider, "pulse-4.4.0" | "biogears-8.2.0") {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                "asthma-grid"
            }
            Self::ExerciseModelCourse(_) => {
                if !matches!(caps.provider, "pulse-4.4.0" | "biogears-8.2.0") {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedInitialCondition,
                    ));
                }
                "exercise-model-course"
            }
            Self::ExerciseCourse(_) => {
                if caps.provider != "biogears-8.2.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedInitialCondition,
                    ));
                }
                "exercise-course"
            }
            Self::CopdSupport(plan) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                if plan.withdrawal_ms().is_some() {
                    "copd-support-window"
                } else {
                    "copd-support-comparison"
                }
            }
            Self::CopdCourse(plan) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedInitialCondition,
                    ));
                }
                if plan.checkpoint_phase().is_some() {
                    "copd-phased-vertical-proof"
                } else if plan.is_vertical() {
                    "copd-vertical-proof"
                } else if plan.checkpoint_ms().is_some() {
                    "copd-roundtrip"
                } else {
                    "copd-course"
                }
            }
            Self::FluidCourse(course) => {
                if caps.provider != "pulse-4.4.0" {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedInitialCondition,
                    ));
                }
                if course.stenosis_parameters().is_some() {
                    "renal-stenosis"
                } else if course.includes_renal_rates() {
                    "renal-course"
                } else {
                    "fluid-course"
                }
            }
            Self::StartingCondition(s) => {
                s.request()
                    .validate(caps)
                    .map_err(RequestError::Unsupported)?;
                "starting-condition"
            }
            Self::QuietRespiratoryGrid(_) => {
                if !matches!(caps.provider, "pulse-4.4.0" | "biogears-8.2.0") {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedAction,
                    ));
                }
                "quiet-respiratory-grid"
            }
            Self::RespiratoryBaseline(s) => {
                if caps.provider != "pulse-4.4.0" || !caps.respiratory_baseline {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedInitialCondition,
                    ));
                }
                s.validate().map_err(RequestError::Unsupported)?;
                "respiratory-baseline"
            }
            Self::RespiratoryControls(_) | Self::RespiratoryComparison(_) => {
                if caps.provider != "pulse-4.4.0"
                    || !caps.respiratory_baseline
                    || !caps.scheduled_channels.contains(&"exercise")
                {
                    return Err(RequestError::Unsupported(
                        SimulationError::UnsupportedInitialCondition,
                    ));
                }
                if matches!(self, Self::RespiratoryComparison(_)) {
                    "respiratory-comparison"
                } else {
                    "respiratory-controls"
                }
            }
            Self::ConditionedProgram(s) => {
                s.request()
                    .map_err(RequestError::Format)?
                    .validate(caps)
                    .map_err(RequestError::Unsupported)?;
                "conditioned-program"
            }
            Self::ControlAudit(s) => {
                let request = s.request().map_err(RequestError::Format)?;
                crate::control_audit::validate(request, caps).map_err(RequestError::Unsupported)?;
                "conditioned-control-audit"
            }
            Self::Comparison(s) => {
                let [r, a] = s.requests().map_err(RequestError::Format)?;
                ConditionedComparison::new(r, a, caps).map_err(RequestError::Comparison)?;
                "conditioned-comparison"
            }
            Self::Witness(w) => w.preflight(caps).map_err(|error| match error {
                WitnessRequestError::Source(e) => RequestError::Format(e),
                WitnessRequestError::Native(e) => RequestError::Unsupported(e),
                WitnessRequestError::Witness(e) => RequestError::Witness(e),
            })?,
            Self::Warm(p) => {
                p.plan().validate(caps).map_err(RequestError::Unsupported)?;
                "warm-plan"
            }
        };
        Ok(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BioGears820, Pulse440};

    const BASIC: &[u8] =
        b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\nrequest\texercise\t0\t2000\n";
    const PULSE_ONLY: &[u8] = b"simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.2\ncontrol\texercise\nevent\t0\t0.2\nsample\t2000\n";

    #[test]
    fn respiratory_baseline_preflight_is_explicitly_provider_scoped() {
        let bytes=b"simumonde-synthetic-respiratory-baseline-v1\nprofile\tfemale\t42\t1.67\t68\nduration-ms\t2000\n";
        let document = ScenarioDocument::parse(bytes).unwrap();
        assert_eq!(
            document
                .preflight(Pulse440::declared_capabilities())
                .unwrap(),
            "respiratory-baseline"
        );
        assert!(matches!(
            document.preflight(BioGears820::declared_capabilities()),
            Err(RequestError::Unsupported(_))
        ));
        let undeclared = [bytes.as_slice(), b"condition\tunmodeled-condition\n"].concat();
        assert!(matches!(
            ScenarioDocument::parse(&undeclared),
            Err(ScenarioError::BadValue)
        ));
    }

    #[test]
    fn bounded_streams_detect_excess_and_trailing_documents() {
        let mut long = std::io::repeat(b'x');
        assert!(matches!(
            read_request(&mut long),
            Err(RequestError::Format(ScenarioError::TooLarge))
        ));
        let twice = [BASIC, BASIC].concat();
        assert!(matches!(
            ScenarioDocument::parse(&twice),
            Err(ScenarioError::BadSchema)
        ));
        assert_eq!(read_request(BASIC).unwrap(), BASIC);
        assert!(matches!(
            ScenarioDocument::parse(&BASIC[..BASIC.len() - 1]),
            Err(ScenarioError::BadSchema)
        ));
    }

    #[test]
    fn preflight_uses_chosen_provider_and_never_promises_execution() {
        let basic = ScenarioDocument::parse(BASIC).unwrap();
        assert_eq!(
            basic.preflight(Pulse440::declared_capabilities()).unwrap(),
            "basic"
        );
        assert_eq!(
            basic
                .preflight(BioGears820::declared_capabilities())
                .unwrap(),
            "basic"
        );
        let p = ScenarioDocument::parse(PULSE_ONLY).unwrap();
        assert_eq!(
            p.preflight(Pulse440::declared_capabilities()).unwrap(),
            "conditioned-program"
        );
        assert!(matches!(
            p.preflight(BioGears820::declared_capabilities()),
            Err(RequestError::Unsupported(_))
        ));
    }
}
