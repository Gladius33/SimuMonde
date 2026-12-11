//! Technical boundary rehearsal. The adapter does not generate any physiology.
pub mod airway_transition;
pub mod ambient_course;
pub mod asthma_grid;
pub mod cardio_renal_pulmonary;
#[allow(dead_code)]
mod case_parallel_data;
pub mod cellml_feedforward;
pub mod cellml_feedforward_audit;
pub mod cellml_passive;
pub mod cellml_reviewed_series;
pub mod comparison;
pub mod conditions;
pub mod control_audit;
pub mod copd_course;
pub mod copd_panel;
pub mod copd_support;
pub mod copd_timing;
pub mod copd_timing_panel;
pub mod cross_inert_reference;
pub mod cross_provider_volume;
pub mod cross_provider_volume_audit;
pub mod exercise_course;
pub mod exercise_panel;
pub mod experiment;
pub mod fibrosis_exercise;
pub mod fibrosis_support;
pub mod fibrosis_workload_support;
pub mod fictional_factorial;
pub mod fictional_timeline;
pub mod fluid_course;
pub mod gim_factorial_window;
pub mod inhaled_exposure;
pub mod intake_course;
pub mod local_study_router;
pub mod osp_adult_profile;
pub mod osp_gim_author_paired;
pub mod osp_gim_profile_events;
pub mod osp_paired_reference;
pub mod osp_pkml_reference;
pub mod osp_profile_projection;
pub mod osp_reference;
pub mod osp_transport_reference;
pub mod pbpk_reference;
pub mod phases;
pub mod physipkpd_handoff;
pub mod program;
pub mod provider_resolution;
pub mod quiet_respiratory_grid;
pub mod reconstruction;
pub mod request;
pub mod respiratory_comparison;
pub mod respiratory_condition;
pub mod respiratory_controls;
pub mod rhythm_transition;
pub mod sbml_reference;
pub mod scenario;
pub mod series;
pub mod shunt_course;
pub mod signals;
pub mod study_catalog;
pub mod tissue_assay;
pub mod topp_checkpoint;
pub mod topp_contrast;
pub mod topp_numerics;
pub mod topp_reference;
pub mod unitless_field_ledger;
pub mod warm;
pub mod warm_owner;
pub mod warm_session;
pub mod windkessel_reference;
pub mod witness;
pub mod witness_request;

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SexModel {
    Male,
    Female,
}

#[derive(Debug, Clone, Copy)]
pub struct SyntheticProfile {
    pub sex_model: SexModel,
    pub age_years: f64,
    pub height_m: f64,
    pub weight_kg: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Action<'a> {
    pub id: &'a str,
    pub normalized_level: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct SimulationRequest<'a> {
    pub profile: SyntheticProfile,
    pub action: Action<'a>,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Observation {
    pub simulation_seconds: f64,
    pub heart_rate_per_min: f64,
    pub breaths_per_min: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trace {
    pub before: Observation,
    pub after: Observation,
    pub restart_check: Option<RestartCheck>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestartCheck {
    pub within_probe_tolerance: bool,
    pub absolute_clock_delta_seconds: f64,
    pub absolute_heart_rate_delta_per_min: f64,
    pub absolute_breath_rate_delta_per_min: f64,
}

#[derive(Debug)]
pub enum SimulationError {
    BadProfile,
    UnsupportedAction,
    BadActionLevel,
    BadDuration,
    ProviderUnavailable,
    Timeout,
    UnexpectedProvider,
    InvalidProviderOutput,
    InvalidComparison,
    IncompatibleBaseline,
    InvalidProviderCatalog,
    DuplicateProvider,
    InvalidSeries(series::SeriesError),
    UnsupportedSeries,
    InvalidProgram(program::ProgramError),
    UnsupportedProgram,
    UnsupportedNativeInspection,
    InvalidSignalSelection,
    UnsupportedSignal,
    UnsupportedInitialCondition,
    UnsupportedConditionedProgram,
    UnsupportedControlAudit,
    UnsupportedPhaseProbe,
    UnsupportedWarmPlan,
    InvalidWarmPlan,
    BadConditionParameter,
}

#[derive(Debug, Clone, Copy)]
pub struct Alternative<'a> {
    pub action: Action<'a>,
    pub trace: Trace,
}

/// Compare distinct caller-supplied alternatives. All requests are checked
/// before the first simulation. Report no results if any run is refused or
/// its initial observations do not match the other fresh initializations.
/// Agreement of these observations does not prove a clinical baseline.
pub fn compare<'a>(
    provider: &(impl SimulationProvider + ?Sized),
    profile: SyntheticProfile,
    alternatives: &[Action<'a>],
    duration_ms: u32,
) -> Result<Vec<Alternative<'a>>, SimulationError> {
    if !(2..=8).contains(&alternatives.len()) {
        return Err(SimulationError::InvalidComparison);
    }
    for (index, &action) in alternatives.iter().enumerate() {
        if alternatives[..index]
            .iter()
            .any(|other| other.id == action.id && other.normalized_level == action.normalized_level)
        {
            return Err(SimulationError::InvalidComparison);
        }
        validate(
            SimulationRequest {
                profile,
                action,
                duration_ms,
            },
            provider.capabilities(),
        )?;
    }

    let mut before: Option<Observation> = None;
    let mut results = Vec::with_capacity(alternatives.len());
    for &action in alternatives {
        let trace = provider.simulate(SimulationRequest {
            profile,
            action,
            duration_ms,
        })?;
        let initial = trace.before;
        if let Some(first) = before {
            let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
            if !(close(initial.simulation_seconds, first.simulation_seconds)
                && close(initial.heart_rate_per_min, first.heart_rate_per_min)
                && close(initial.breaths_per_min, first.breaths_per_min))
            {
                return Err(SimulationError::IncompatibleBaseline);
            }
        } else {
            before = Some(initial);
        }
        results.push(Alternative { action, trace });
    }
    Ok(results)
}

/// Range of synthetic inputs accepted by a provider adapter, not eligibility
/// criteria or a claim that the engine models everyone in this range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileBounds {
    pub age_years: [f64; 2],
    pub height_m: [f64; 2],
    pub weight_kg: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionCapability {
    pub id: &'static str,
    pub normalized_level: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProviderCapabilities {
    pub provider: &'static str,
    pub profile: ProfileBounds,
    pub duration_ms: [u32; 2],
    pub actions: &'static [ActionCapability],
    pub exact_clock_series: bool,
    pub scheduled_channels: &'static [&'static str],
    pub selectable_signals: &'static [signals::Signal],
    pub initial_conditions: &'static [conditions::ConditionCapability],
    pub conditioned_program: bool,
    pub conditioned_control_audit: bool,
    pub warm_plan: bool,
    pub conditioned_warm_session: bool,
    pub respiratory_baseline: bool,
    pub airway_transition: bool,
}

/// A local report from the configured native adapter. This is not a
/// cryptographic attestation, a datum hash check, or a clinical license.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeProbeInfo {
    pub provider: &'static str,
    pub version: &'static str,
    pub revision: String,
    pub operations: &'static [&'static str],
    pub checked_local_layout: &'static str,
}

#[derive(Clone, Copy)]
enum NativeAdapter {
    Pulse,
    BioGears,
}

impl NativeAdapter {
    fn identity(
        self,
    ) -> (
        &'static str,
        &'static str,
        &'static [&'static str],
        &'static str,
    ) {
        match self {
            Self::Pulse => (
                "pulse-4.4.0",
                "4.4.0",
                &[
                    "run",
                    "series",
                    "program",
                    "observe",
                    "condition-baseline",
                    "condition-program",
                ],
                "data-layout-checked",
            ),
            Self::BioGears => (
                "biogears-8.2.0",
                "8.2.0+1",
                &["run", "observe", "condition-baseline"],
                "work-root-checked",
            ),
        }
    }

    fn accepts_revision(self, revision: &str) -> bool {
        match self {
            Self::Pulse => {
                let full = "5e29e5b13710a08cec90874be7d36ecb192ebcda";
                (7..=full.len()).contains(&revision.len()) && full.starts_with(revision)
            }
            Self::BioGears => revision == "4195c28b",
        }
    }
}

fn decode_native_info(
    payload: &[u8],
    expected: NativeAdapter,
) -> Result<NativeProbeInfo, SimulationError> {
    use SimulationError::{InvalidProviderOutput, UnexpectedProvider};
    let raw = std::str::from_utf8(payload).map_err(|_| InvalidProviderOutput)?;
    let line = raw
        .strip_suffix("\r\n")
        .or_else(|| raw.strip_suffix('\n'))
        .ok_or(InvalidProviderOutput)?;
    let field: Vec<_> = line.split('\t').collect();
    if field.len() != 5 {
        return Err(InvalidProviderOutput);
    }
    let (provider, version, operations, checked_local_layout) = expected.identity();
    if field[0] != "simumonde-native-probe-v1"
        || field[1] != provider
        || field[2] != version
        || !expected.accepts_revision(field[3])
        || !field[4].split(',').eq(operations.iter().copied())
    {
        return Err(UnexpectedProvider);
    }
    Ok(NativeProbeInfo {
        provider,
        version,
        revision: field[3].into(),
        operations,
        checked_local_layout,
    })
}

fn inspect_local_adapter(
    executable: &Path,
    work: &Path,
    expected: NativeAdapter,
) -> Result<NativeProbeInfo, SimulationError> {
    let mut command = Command::new(executable);
    command
        .current_dir(work)
        .arg("--probe-info")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .env("LC_ALL", "C");
    let payload = run_bounded_with_cap(command, Duration::from_secs(5), 256)?;
    decode_native_info(&payload, expected)
}

pub trait SimulationProvider {
    fn capabilities(&self) -> &'static ProviderCapabilities;
    /// Start a fresh subject for each request and report computed values only.
    fn simulate(&self, request: SimulationRequest<'_>) -> Result<Trace, SimulationError>;
    /// One fresh native instance must produce every sample in the run.
    fn sample(
        &self,
        _: SimulationRequest<'_>,
        _: series::SampleGrid<'_>,
    ) -> Result<Vec<Observation>, SimulationError> {
        Err(SimulationError::UnsupportedSeries)
    }
    /// No default emulation through repeated patient creation.
    fn sample_program(
        &self,
        _: program::ControlProgram<'_>,
    ) -> Result<Vec<Observation>, SimulationError> {
        Err(SimulationError::UnsupportedProgram)
    }
    /// Confirm only the local adapter's linked identity and wire operations.
    fn inspect_native(&self) -> Result<NativeProbeInfo, SimulationError> {
        Err(SimulationError::UnsupportedNativeInspection)
    }
    fn observe_selected(
        &self,
        _: SimulationRequest<'_>,
        _: signals::SignalSelection<'_>,
    ) -> Result<signals::SignalTrace, SimulationError> {
        Err(SimulationError::UnsupportedSignal)
    }
    /// Request a baseline for a fictional starting condition. No treatment or
    /// inference follows from this interface.
    fn condition_baseline(
        &self,
        _: conditions::BaselineRequest,
    ) -> Result<conditions::BaselineTrace, SimulationError> {
        Err(SimulationError::UnsupportedInitialCondition)
    }
    fn sample_conditioned_program(
        &self,
        _: conditions::ConditionedProgram<'_>,
    ) -> Result<Vec<Observation>, SimulationError> {
        Err(SimulationError::UnsupportedConditionedProgram)
    }
    fn audit_conditioned_program(
        &self,
        _: conditions::ConditionedProgram<'_>,
    ) -> Result<control_audit::ConditionedControlAudit, SimulationError> {
        Err(SimulationError::UnsupportedControlAudit)
    }
    fn profile_native_phases(
        &self,
        _: SimulationRequest<'_>,
    ) -> Result<phases::NativePhaseTrace, SimulationError> {
        Err(SimulationError::UnsupportedPhaseProbe)
    }
    fn execute_warm_plan(&self, _: &warm::WarmPlan) -> Result<warm::WarmTrace, SimulationError> {
        Err(SimulationError::UnsupportedWarmPlan)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndependentRun {
    /// This trace belongs to this provider and to no other engine.
    pub provider: &'static str,
    pub trace: Trace,
}

/// A deliberately explicit list of independently configured engines.
/// This does not blend their states or substitute one for an unavailable one.
pub struct ProviderCatalog<'a> {
    providers: &'a [&'a dyn SimulationProvider],
}

impl<'a> ProviderCatalog<'a> {
    pub fn new(providers: &'a [&'a dyn SimulationProvider]) -> Result<Self, SimulationError> {
        if !(1..=16).contains(&providers.len()) {
            return Err(SimulationError::InvalidProviderCatalog);
        }
        for (i, provider) in providers.iter().enumerate() {
            let name = provider.capabilities().provider;
            if name.is_empty()
                || name.len() > 64
                || !name.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.')
                })
            {
                return Err(SimulationError::InvalidProviderCatalog);
            }
            if providers[..i]
                .iter()
                .any(|existing| existing.capabilities().provider == name)
            {
                return Err(SimulationError::DuplicateProvider);
            }
        }
        Ok(Self { providers })
    }

    pub fn select(&self, id: &str) -> Result<&'a dyn SimulationProvider, SimulationError> {
        self.providers
            .iter()
            .copied()
            .find(|provider| provider.capabilities().provider == id)
            .ok_or(SimulationError::ProviderUnavailable)
    }

    pub fn compare<'input>(
        &self,
        id: &str,
        profile: SyntheticProfile,
        alternatives: &[Action<'input>],
        duration_ms: u32,
    ) -> Result<Vec<Alternative<'input>>, SimulationError> {
        compare(self.select(id)?, profile, alternatives, duration_ms)
    }
    /// Submit the same declared inputs to separate engines. This does not imply
    /// that the inputs are physiologically equivalent across implementations.
    /// No state, averages, or recommendations are combined.
    pub fn run_independently(
        &self,
        ids: &[&str],
        request: SimulationRequest<'_>,
    ) -> Result<Vec<IndependentRun>, SimulationError> {
        if !(2..=8).contains(&ids.len()) {
            return Err(SimulationError::InvalidComparison);
        }
        let mut selected = Vec::with_capacity(ids.len());
        for (i, id) in ids.iter().enumerate() {
            if ids[..i].contains(id) {
                return Err(SimulationError::DuplicateProvider);
            }
            let provider = self.select(id)?;
            validate(request, provider.capabilities())?;
            selected.push(provider);
        }
        let elapsed = f64::from(request.duration_ms) / 1000.0;
        let mut rows = Vec::with_capacity(selected.len());
        for provider in selected {
            let trace = provider.simulate(request)?;
            let valid = |x: Observation| {
                x.simulation_seconds.is_finite()
                    && x.simulation_seconds >= 0.0
                    && x.heart_rate_per_min.is_finite()
                    && x.heart_rate_per_min > 0.0
                    && x.breaths_per_min.is_finite()
                    && x.breaths_per_min > 0.0
            };
            let span = trace.after.simulation_seconds - trace.before.simulation_seconds;
            if !valid(trace.before)
                || !valid(trace.after)
                || span <= 0.0
                || (span - elapsed).abs() > 1e-8
            {
                return Err(SimulationError::InvalidProviderOutput);
            }
            rows.push(IndependentRun {
                provider: provider.capabilities().provider,
                trace,
            });
        }
        Ok(rows)
    }
}

static PULSE_CAPABILITIES: ProviderCapabilities = ProviderCapabilities {
    provider: "pulse-4.4.0",
    profile: ProfileBounds {
        age_years: [18.0, 65.0],
        height_m: [1.0, 2.5],
        weight_kg: [30.0, 200.0],
    },
    duration_ms: [100, 10_000],
    actions: &[
        ActionCapability {
            id: "none",
            normalized_level: [0.0, 0.0],
        },
        ActionCapability {
            id: "exercise",
            normalized_level: [0.0, 0.3],
        },
        ActionCapability {
            id: "acute-stress",
            normalized_level: [0.0, 0.3],
        },
    ],
    exact_clock_series: true,
    scheduled_channels: &["exercise"],
    selectable_signals: signals::SHARED_SIGNALS,
    initial_conditions: &[conditions::ConditionCapability {
        kind: conditions::ConditionKind::ChronicAnemia,
        minimum: 0.01,
        maximum: 0.2,
    }],
    conditioned_program: true,
    conditioned_control_audit: true,
    warm_plan: true,
    conditioned_warm_session: true,
    respiratory_baseline: true,
    airway_transition: true,
};
const RUN_TIMEOUT: Duration = Duration::from_secs(120);
const OUTPUT_CAP: u64 = 512;

#[derive(Debug)]
pub struct Pulse440 {
    executable: PathBuf,
    data_root: PathBuf,
}

impl Pulse440 {
    /// Describe the adapter contract without loading a model or checking its installation.
    pub fn declared_capabilities() -> &'static ProviderCapabilities {
        &PULSE_CAPABILITIES
    }

    pub fn from_local_install(
        executable: &Path,
        data_root: &Path,
    ) -> Result<Self, SimulationError> {
        let missing = |_| SimulationError::ProviderUnavailable;
        let executable = executable.canonicalize().map_err(missing)?;
        let data_root = data_root.canonicalize().map_err(missing)?;
        if !executable.is_file() {
            return Err(SimulationError::ProviderUnavailable);
        }
        for item in [
            "technical-data-manifest.json",
            "patients/StandardMale.json",
            "patients/StandardFemale.json",
            "environments/Standard.json",
            "substances/Oxygen.json",
            "substances/CarbonDioxide.json",
            "substances/Nitrogen.json",
        ] {
            let metadata = data_root.join(item).symlink_metadata().map_err(missing)?;
            if !metadata.file_type().is_file() || metadata.len() < 3 {
                return Err(SimulationError::ProviderUnavailable);
            }
        }
        Ok(Self {
            executable,
            data_root,
        })
    }
    fn conditioned_wire(
        &self,
        request: conditions::ConditionedProgram<'_>,
        mode: &str,
    ) -> Result<Vec<u8>, SimulationError> {
        let program = request.program;
        let p = program.profile();
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let condition = request.initial_condition;
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg(mode)
            .arg(condition.kind.id())
            .arg(condition.model_parameter.to_string())
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(program.channel())
            .arg("0")
            .arg("program")
            .args(
                program
                    .changes()
                    .iter()
                    .map(|x| format!("{}:{}", x.offset_ms, x.normalized_level)),
            )
            .arg("--")
            .args(program.samples().offsets_ms().iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        run_bounded_with_cap(command, RUN_TIMEOUT, 8192)
    }
    pub fn open_warm_session(
        &self,
        profile: SyntheticProfile,
    ) -> Result<warm_session::WarmSession, SimulationError> {
        self.open_warm_with(profile, None)
    }

    pub fn open_conditioned_warm_session(
        &self,
        profile: SyntheticProfile,
        condition: conditions::InitialCondition,
    ) -> Result<warm_session::WarmSession, SimulationError> {
        self.open_warm_with(profile, Some(condition))
    }

    fn open_warm_with(
        &self,
        profile: SyntheticProfile,
        condition: Option<conditions::InitialCondition>,
    ) -> Result<warm_session::WarmSession, SimulationError> {
        validate(
            SimulationRequest {
                profile,
                action: Action {
                    id: "none",
                    normalized_level: 0.0,
                },
                duration_ms: 100,
            },
            self.capabilities(),
        )?;
        if let Some(condition) = condition {
            if !self.capabilities().conditioned_warm_session {
                return Err(SimulationError::UnsupportedWarmPlan);
            }
            conditions::BaselineRequest {
                profile,
                condition: Some(condition),
                duration_ms: 100,
            }
            .validate(self.capabilities())?;
        }
        let info = self.inspect_native()?;
        let sex = match profile.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command.current_dir(&self.data_root);
        if let Some(condition) = condition {
            command
                .arg("--warm-conditioned-session")
                .arg(condition.kind.id())
                .arg(condition.model_parameter.to_string());
        } else {
            command.arg("--warm-session");
        }
        command
            .arg(&self.data_root)
            .arg(sex)
            .arg(profile.age_years.to_string())
            .arg(profile.height_m.to_string())
            .arg(profile.weight_kg.to_string())
            .args(["none", "0", "0.1"])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        warm_session::WarmSession::open(&mut command, &info, condition, RUN_TIMEOUT)
    }

    pub fn run_warm(&self, plan: &warm::WarmPlan) -> Result<warm::WarmTrace, SimulationError> {
        plan.validate(self.capabilities())?;
        let p = plan.profile();
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--warm-session")
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .args(["none", "0", "0.1"])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        let bytes =
            run_bounded_with_optional_input(command, RUN_TIMEOUT, 8192, Some(plan.encode()))?;
        warm::decode(&bytes, plan)
    }
}

impl SimulationProvider for Pulse440 {
    fn capabilities(&self) -> &'static ProviderCapabilities {
        Self::declared_capabilities()
    }

    fn simulate(&self, request: SimulationRequest<'_>) -> Result<Trace, SimulationError> {
        validate(request, self.capabilities())?;
        let p = request.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(request.action.id)
            .arg(request.action.normalized_level.to_string())
            .arg((f64::from(request.duration_ms) / 1000.0).to_string())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        let raw = run_bounded(command, RUN_TIMEOUT)?;
        decode(&raw)
    }
    fn sample(
        &self,
        request: SimulationRequest<'_>,
        grid: series::SampleGrid<'_>,
    ) -> Result<Vec<Observation>, SimulationError> {
        grid.validate_request(request, self.capabilities())?;
        let p = request.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(request.action.id)
            .arg(request.action.normalized_level.to_string())
            .arg("series")
            .args(grid.offsets_ms().iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 8192)?;
        decode_pulse_series(&raw, grid)
    }
    fn sample_program(
        &self,
        program: program::ControlProgram<'_>,
    ) -> Result<Vec<Observation>, SimulationError> {
        program.validate(self.capabilities())?;
        let p = program.profile();
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(program.channel())
            .arg("0")
            .arg("program")
            .args(
                program
                    .changes()
                    .iter()
                    .map(|x| format!("{}:{}", x.offset_ms, x.normalized_level)),
            )
            .arg("--")
            .args(program.samples().offsets_ms().iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 8192)?;
        decode_pulse_trajectory(&raw, program.samples(), "pulse-program-v1")
    }
    fn inspect_native(&self) -> Result<NativeProbeInfo, SimulationError> {
        inspect_local_adapter(&self.executable, &self.data_root, NativeAdapter::Pulse)
    }
    fn observe_selected(
        &self,
        request: SimulationRequest<'_>,
        selection: signals::SignalSelection<'_>,
    ) -> Result<signals::SignalTrace, SimulationError> {
        selection.validate(request, self.capabilities())?;
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--observe")
            .arg(&self.data_root);
        observe_native(command, request, selection, NativeAdapter::Pulse)
    }
    fn condition_baseline(
        &self,
        request: conditions::BaselineRequest,
    ) -> Result<conditions::BaselineTrace, SimulationError> {
        request.validate(self.capabilities())?;
        let p = request.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let (kind, level) = request
            .condition
            .map_or(("none", 0.0), |c| (c.kind.id(), c.model_parameter));
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--condition-baseline")
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg("none")
            .arg("0")
            .arg((f64::from(request.duration_ms) / 1000.0).to_string())
            .arg(kind)
            .arg(level.to_string())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 1024)?;
        decode_condition_baseline(&raw, request, NativeAdapter::Pulse)
    }
    fn sample_conditioned_program(
        &self,
        request: conditions::ConditionedProgram<'_>,
    ) -> Result<Vec<Observation>, SimulationError> {
        request.validate(self.capabilities())?;
        let raw = self.conditioned_wire(request, "--condition-program")?;
        decode_pulse_trajectory_with_condition(
            &raw,
            request.program.samples(),
            "pulse-conditioned-program-v1",
            Some(request.initial_condition),
        )
    }

    fn audit_conditioned_program(
        &self,
        request: conditions::ConditionedProgram<'_>,
    ) -> Result<control_audit::ConditionedControlAudit, SimulationError> {
        control_audit::validate(request, self.capabilities())?;
        let raw = self.conditioned_wire(request, "--audit-condition-program")?;
        control_audit::decode(&raw, request)
    }
    fn profile_native_phases(
        &self,
        request: SimulationRequest<'_>,
    ) -> Result<phases::NativePhaseTrace, SimulationError> {
        validate(request, self.capabilities())?;
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--phase-timing")
            .arg(&self.data_root);
        profile_phases(command, request, NativeAdapter::Pulse)
    }
    fn execute_warm_plan(&self, plan: &warm::WarmPlan) -> Result<warm::WarmTrace, SimulationError> {
        self.run_warm(plan)
    }
}

static BIOGEARS_CAPABILITIES: ProviderCapabilities = ProviderCapabilities {
    provider: "biogears-8.2.0",
    profile: PULSE_CAPABILITIES.profile,
    duration_ms: [100, 10_000],
    actions: &[
        ActionCapability {
            id: "none",
            normalized_level: [0.0, 0.0],
        },
        ActionCapability {
            id: "exercise",
            normalized_level: [0.0, 0.3],
        },
    ],
    exact_clock_series: false,
    scheduled_channels: &[],
    selectable_signals: signals::SHARED_SIGNALS,
    initial_conditions: PULSE_CAPABILITIES.initial_conditions,
    conditioned_program: false,
    conditioned_control_audit: false,
    warm_plan: false,
    conditioned_warm_session: false,
    respiratory_baseline: false,
    airway_transition: false,
};

pub struct BioGears820 {
    executable: PathBuf,
    work_root: PathBuf,
}

impl BioGears820 {
    pub fn declared_capabilities() -> &'static ProviderCapabilities {
        &BIOGEARS_CAPABILITIES
    }

    /// The caller sets both operator-owned paths; neither is patient input.
    pub fn from_local_install(
        executable: &Path,
        work_root: &Path,
    ) -> Result<Self, SimulationError> {
        let missing = |_| SimulationError::ProviderUnavailable;
        let executable = executable.canonicalize().map_err(missing)?;
        let work_root = work_root.canonicalize().map_err(missing)?;
        if !executable.is_file() || !work_root.is_dir() {
            return Err(SimulationError::ProviderUnavailable);
        }
        Ok(Self {
            executable,
            work_root,
        })
    }
}

struct ProbeWorkDir(PathBuf);

impl ProbeWorkDir {
    fn new(root: &Path) -> Result<Self, SimulationError> {
        Self::with_prefix(root, "simu-biogears")
    }

    fn with_prefix(root: &Path, prefix: &'static str) -> Result<Self, SimulationError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let path = root.join(format!(
                "{prefix}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            #[cfg(unix)]
            let builder = {
                use std::os::unix::fs::DirBuilderExt;
                let mut builder = std::fs::DirBuilder::new();
                builder.mode(0o700);
                builder
            };
            #[cfg(not(unix))]
            let builder = std::fs::DirBuilder::new();
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(SimulationError::ProviderUnavailable),
            }
        }
        Err(SimulationError::ProviderUnavailable)
    }
}

impl Drop for ProbeWorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl SimulationProvider for BioGears820 {
    fn capabilities(&self) -> &'static ProviderCapabilities {
        Self::declared_capabilities()
    }

    fn simulate(&self, request: SimulationRequest<'_>) -> Result<Trace, SimulationError> {
        validate(request, self.capabilities())?;
        let work = ProbeWorkDir::new(&self.work_root)?;
        let p = request.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&work.0)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(request.action.id)
            .arg(request.action.normalized_level.to_string())
            .arg((f64::from(request.duration_ms) / 1000.0).to_string())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        let raw = run_bounded(command, RUN_TIMEOUT)?;
        decode_biogears(&raw)
    }
    fn inspect_native(&self) -> Result<NativeProbeInfo, SimulationError> {
        inspect_local_adapter(&self.executable, &self.work_root, NativeAdapter::BioGears)
    }
    fn observe_selected(
        &self,
        request: SimulationRequest<'_>,
        selection: signals::SignalSelection<'_>,
    ) -> Result<signals::SignalTrace, SimulationError> {
        selection.validate(request, self.capabilities())?;
        let work = ProbeWorkDir::new(&self.work_root)?;
        let mut command = Command::new(&self.executable);
        command.current_dir(&work.0).arg("--observe");
        observe_native(command, request, selection, NativeAdapter::BioGears)
    }
    fn condition_baseline(
        &self,
        request: conditions::BaselineRequest,
    ) -> Result<conditions::BaselineTrace, SimulationError> {
        request.validate(self.capabilities())?;
        let work = ProbeWorkDir::new(&self.work_root)?;
        let p = request.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let (kind, level) = request
            .condition
            .map_or(("none", 0.0), |c| (c.kind.id(), c.model_parameter));
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&work.0)
            .arg("--condition-baseline")
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg("none")
            .arg("0")
            .arg((f64::from(request.duration_ms) / 1000.0).to_string())
            .arg(kind)
            .arg(level.to_string())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 1024)?;
        decode_condition_baseline(&raw, request, NativeAdapter::BioGears)
    }
    fn profile_native_phases(
        &self,
        request: SimulationRequest<'_>,
    ) -> Result<phases::NativePhaseTrace, SimulationError> {
        validate(request, self.capabilities())?;
        let work = ProbeWorkDir::new(&self.work_root)?;
        let mut command = Command::new(&self.executable);
        command.current_dir(&work.0).arg("--phase-timing");
        profile_phases(command, request, NativeAdapter::BioGears)
    }
}

fn decode_biogears(bytes: &[u8]) -> Result<Trace, SimulationError> {
    use SimulationError::{InvalidProviderOutput, UnexpectedProvider};
    let text = std::str::from_utf8(bytes).map_err(|_| InvalidProviderOutput)?;
    let fields = text
        .strip_suffix('\n')
        .ok_or(InvalidProviderOutput)?
        .split('\t')
        .collect::<Vec<_>>();
    if fields.len() != 9 {
        return Err(InvalidProviderOutput);
    }
    if fields[..3] != ["biogears-candidate-v1", "8.2.0+1", "4195c28b"] {
        return Err(UnexpectedProvider);
    }
    let [before, after] = decode_observations(&fields[3..])?;
    Ok(Trace {
        before,
        after,
        restart_check: None,
    })
}

fn decode_pulse_series(
    bytes: &[u8],
    grid: series::SampleGrid<'_>,
) -> Result<Vec<Observation>, SimulationError> {
    decode_pulse_trajectory(bytes, grid, "pulse-series-v1")
}

fn decode_pulse_trajectory(
    bytes: &[u8],
    grid: series::SampleGrid<'_>,
    protocol: &str,
) -> Result<Vec<Observation>, SimulationError> {
    decode_pulse_trajectory_with_condition(bytes, grid, protocol, None)
}

fn decode_pulse_trajectory_with_condition(
    bytes: &[u8],
    grid: series::SampleGrid<'_>,
    protocol: &str,
    condition: Option<conditions::InitialCondition>,
) -> Result<Vec<Observation>, SimulationError> {
    use SimulationError::{InvalidProviderOutput, UnexpectedProvider};
    let text = std::str::from_utf8(bytes).map_err(|_| InvalidProviderOutput)?;
    let mut lines = text
        .strip_suffix('\n')
        .ok_or(InvalidProviderOutput)?
        .split('\n');
    let header = lines
        .next()
        .ok_or(InvalidProviderOutput)?
        .split('\t')
        .collect::<Vec<_>>();
    if header.len() != if condition.is_some() { 6 } else { 4 } {
        return Err(InvalidProviderOutput);
    }
    const PIN: &str = "5e29e5b13710a08cec90874be7d36ecb192ebcda";
    if header[..2] != [protocol, "4.4.0"]
        || !(7..=PIN.len()).contains(&header[2].len())
        || !PIN.starts_with(header[2])
    {
        return Err(UnexpectedProvider);
    }
    if let Some(expected) = condition
        && (header[4] != expected.kind.id()
            || header[5].parse::<f64>() != Ok(expected.model_parameter))
    {
        return Err(InvalidProviderOutput);
    }
    let count = grid.offsets_ms().len() + 1;
    if header[3].parse::<usize>() != Ok(count) {
        return Err(InvalidProviderOutput);
    }
    let mut actual = Vec::with_capacity(count);
    for expected in [0].iter().chain(grid.offsets_ms()) {
        let line = lines
            .next()
            .ok_or(InvalidProviderOutput)?
            .split('\t')
            .collect::<Vec<_>>();
        if line.len() != 4 || line[0].parse::<u32>() != Ok(*expected) {
            return Err(InvalidProviderOutput);
        }
        let parse = |i: usize| line[i].parse::<f64>().map_err(|_| InvalidProviderOutput);
        actual.push(Observation {
            simulation_seconds: parse(1)?,
            heart_rate_per_min: parse(2)?,
            breaths_per_min: parse(3)?,
        });
    }
    if lines.next().is_some() {
        return Err(InvalidProviderOutput);
    }
    grid.check_observations(&actual)
        .map_err(SimulationError::InvalidSeries)?;
    Ok(actual)
}

fn profile_phases(
    mut command: Command,
    request: SimulationRequest<'_>,
    adapter: NativeAdapter,
) -> Result<phases::NativePhaseTrace, SimulationError> {
    if !matches!(request.action.id, "exercise" | "none") {
        return Err(SimulationError::UnsupportedAction);
    }
    let p = request.profile;
    let sex = match p.sex_model {
        SexModel::Male => "male",
        SexModel::Female => "female",
    };
    command
        .arg(sex)
        .arg(p.age_years.to_string())
        .arg(p.height_m.to_string())
        .arg(p.weight_kg.to_string())
        .arg(request.action.id)
        .arg(request.action.normalized_level.to_string())
        .arg((f64::from(request.duration_ms) / 1000.0).to_string())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .env("LC_ALL", "C");
    let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 1024)?;
    phases::decode(&raw, request.duration_ms, adapter)
}

fn observe_native(
    mut command: Command,
    request: SimulationRequest<'_>,
    selection: signals::SignalSelection<'_>,
    adapter: NativeAdapter,
) -> Result<signals::SignalTrace, SimulationError> {
    let p = request.profile;
    let sex = match p.sex_model {
        SexModel::Male => "male",
        SexModel::Female => "female",
    };
    command
        .arg(sex)
        .arg(p.age_years.to_string())
        .arg(p.height_m.to_string())
        .arg(p.weight_kg.to_string())
        .arg(request.action.id)
        .arg(request.action.normalized_level.to_string())
        .arg((f64::from(request.duration_ms) / 1000.0).to_string())
        .args(selection.selected().iter().map(|signal| signal.id()))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .env("LC_ALL", "C");
    let payload = run_bounded_with_cap(command, RUN_TIMEOUT, 2048)?;
    decode_selected(&payload, adapter, request.duration_ms, selection)
}

fn decode_selected(
    payload: &[u8],
    adapter: NativeAdapter,
    duration_ms: u32,
    selection: signals::SignalSelection<'_>,
) -> Result<signals::SignalTrace, SimulationError> {
    use SimulationError::{InvalidProviderOutput, UnexpectedProvider};
    let text = std::str::from_utf8(payload).map_err(|_| InvalidProviderOutput)?;
    if !text.ends_with('\n') {
        return Err(InvalidProviderOutput);
    }
    let mut lines = text.lines();
    let header = lines
        .next()
        .ok_or(InvalidProviderOutput)?
        .split('\t')
        .collect::<Vec<_>>();
    let [
        "simumonde-native-observations-v1",
        id,
        version,
        revision,
        before,
        after,
        count,
    ] = header.as_slice()
    else {
        return Err(InvalidProviderOutput);
    };
    let (expected, engine_version, _, _) = adapter.identity();
    if *id != expected || *version != engine_version || !adapter.accepts_revision(revision) {
        return Err(UnexpectedProvider);
    }
    if count.parse::<usize>() != Ok(selection.selected().len()) {
        return Err(InvalidProviderOutput);
    }
    let number = |value: &str| {
        let v = value.parse::<f64>().map_err(|_| InvalidProviderOutput)?;
        if v.is_finite() {
            Ok(v)
        } else {
            Err(InvalidProviderOutput)
        }
    };
    let (before_seconds, after_seconds) = (number(before)?, number(after)?);
    let elapsed = after_seconds - before_seconds;
    if before_seconds < 0.0
        || elapsed <= 0.0
        || (elapsed - f64::from(duration_ms) / 1000.0).abs() > 1e-8
    {
        return Err(InvalidProviderOutput);
    }
    let mut values = Vec::with_capacity(selection.selected().len());
    for &signal in selection.selected() {
        let raw = lines
            .next()
            .ok_or(InvalidProviderOutput)?
            .split('\t')
            .collect::<Vec<_>>();
        let [id, units, first, last] = raw.as_slice() else {
            return Err(InvalidProviderOutput);
        };
        if *id != signal.id() || *units != signal.unit() {
            return Err(InvalidProviderOutput);
        }
        let (before, after) = (number(first)?, number(last)?);
        if before <= 0.0 || after <= 0.0 {
            return Err(InvalidProviderOutput);
        }
        values.push(signals::SignalValue {
            signal,
            before,
            after,
        });
    }
    if lines.next().is_some() {
        return Err(InvalidProviderOutput);
    }
    Ok(signals::SignalTrace {
        before_seconds,
        after_seconds,
        values,
    })
}

fn decode_condition_baseline(
    raw: &[u8],
    request: conditions::BaselineRequest,
    adapter: NativeAdapter,
) -> Result<conditions::BaselineTrace, SimulationError> {
    use SimulationError::{InvalidProviderOutput, UnexpectedProvider};
    let text = std::str::from_utf8(raw).map_err(|_| InvalidProviderOutput)?;
    let line = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .ok_or(InvalidProviderOutput)?;
    let parts = line.split('\t').collect::<Vec<_>>();
    let [
        "simumonde-native-condition-baseline-v1",
        id,
        version,
        revision,
        condition,
        parameter,
        t0,
        g0,
        f0,
        t1,
        g1,
        f1,
    ] = parts.as_slice()
    else {
        return Err(InvalidProviderOutput);
    };
    let (expected, engine_version, _, _) = adapter.identity();
    if *id != expected || *version != engine_version || !adapter.accepts_revision(revision) {
        return Err(UnexpectedProvider);
    }
    let num = |raw: &str| {
        let v = raw.parse::<f64>().map_err(|_| InvalidProviderOutput)?;
        if v.is_finite() {
            Ok(v)
        } else {
            Err(InvalidProviderOutput)
        }
    };
    let (kind, level) = request
        .condition
        .map_or(("none", 0.0), |c| (c.kind.id(), c.model_parameter));
    if *condition != kind || num(parameter)? != level {
        return Err(InvalidProviderOutput);
    }
    let row = |t, g, f| {
        let entry = conditions::ConditionObservation {
            seconds: num(t)?,
            modeled_hemoglobin_mass_g: num(g)?,
            hematocrit_fraction: num(f)?,
        };
        if entry.seconds < 0.0
            || entry.modeled_hemoglobin_mass_g <= 0.0
            || !(0.0..=1.0).contains(&entry.hematocrit_fraction)
            || entry.hematocrit_fraction == 0.0
        {
            return Err(InvalidProviderOutput);
        }
        Ok(entry)
    };
    let before = row(t0, g0, f0)?;
    let after = row(t1, g1, f1)?;
    let delta = after.seconds - before.seconds;
    if delta <= 0.0 || (delta - f64::from(request.duration_ms) / 1000.0).abs() > 1e-8 {
        return Err(InvalidProviderOutput);
    }
    Ok(conditions::BaselineTrace { before, after })
}

fn run_bounded(command: Command, limit: Duration) -> Result<Vec<u8>, SimulationError> {
    run_bounded_with_cap(command, limit, OUTPUT_CAP)
}

fn run_bounded_with_cap(
    command: Command,
    limit: Duration,
    cap: u64,
) -> Result<Vec<u8>, SimulationError> {
    run_bounded_with_optional_input(command, limit, cap, None)
}

fn run_bounded_with_optional_input(
    mut command: Command,
    limit: Duration,
    cap: u64,
    input: Option<Vec<u8>>,
) -> Result<Vec<u8>, SimulationError> {
    let mut child = command
        .spawn()
        .map_err(|_| SimulationError::ProviderUnavailable)?;
    let writer = if let Some(input) = input {
        use std::io::Write;
        let Some(mut stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SimulationError::ProviderUnavailable);
        };
        let (sent, received) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let _ = sent.send(stdin.write_all(&input));
        });
        Some(received)
    } else {
        None
    };
    let stdout = child
        .stdout
        .take()
        .ok_or(SimulationError::ProviderUnavailable)?;
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let r = stdout.take(cap + 1).read_to_end(&mut bytes).map(|_| bytes);
        let _ = tx.send(r);
    });
    let started = Instant::now();
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|_| SimulationError::ProviderUnavailable)?
        {
            if !status.success() {
                return Err(SimulationError::ProviderUnavailable);
            }
            if let Some(writer) = writer {
                writer
                    .recv_timeout(limit.saturating_sub(started.elapsed()))
                    .map_err(|_| SimulationError::Timeout)?
                    .map_err(|_| SimulationError::ProviderUnavailable)?;
            }
            let bytes = rx
                .recv_timeout(limit.saturating_sub(started.elapsed()))
                .map_err(|_| SimulationError::Timeout)?
                .map_err(|_| SimulationError::InvalidProviderOutput)?;
            if bytes.len() as u64 > cap {
                return Err(SimulationError::InvalidProviderOutput);
            }
            return Ok(bytes);
        }
        if started.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SimulationError::Timeout);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn validate(
    request: SimulationRequest<'_>,
    capabilities: &ProviderCapabilities,
) -> Result<(), SimulationError> {
    let p = request.profile;
    let within = |x: f64, [min, max]: [f64; 2]| {
        x.is_finite() && min.is_finite() && max.is_finite() && (min..=max).contains(&x)
    };
    if !within(p.age_years, capabilities.profile.age_years)
        || !within(p.height_m, capabilities.profile.height_m)
        || !within(p.weight_kg, capabilities.profile.weight_kg)
    {
        return Err(SimulationError::BadProfile);
    }
    let id = request.action.id;
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(SimulationError::UnsupportedAction);
    }
    let action = capabilities
        .actions
        .iter()
        .find(|action| action.id == id)
        .ok_or(SimulationError::UnsupportedAction)?;
    if !within(request.action.normalized_level, action.normalized_level) {
        return Err(SimulationError::BadActionLevel);
    }
    let [min, max] = capabilities.duration_ms;
    if min == 0 || !(min..=max).contains(&request.duration_ms) {
        return Err(SimulationError::BadDuration);
    }
    Ok(())
}

fn decode(bytes: &[u8]) -> Result<Trace, SimulationError> {
    use SimulationError::{InvalidProviderOutput, UnexpectedProvider};
    let text = std::str::from_utf8(bytes).map_err(|_| InvalidProviderOutput)?;
    let line = text.strip_suffix('\n').ok_or(InvalidProviderOutput)?;
    let fields = line.split('\t').collect::<Vec<_>>();
    if fields.len() != 13 {
        return Err(InvalidProviderOutput);
    }
    const PIN: &str = "5e29e5b13710a08cec90874be7d36ecb192ebcda";
    if fields[0] != "pulse-candidate-v1"
        || fields[1] != "4.4.0"
        || !(7..=PIN.len()).contains(&fields[2].len())
        || !PIN.starts_with(fields[2])
    {
        return Err(UnexpectedProvider);
    }
    let within = match fields[9] {
        "replay-within-probe-tolerance" => true,
        "replay-drift-observed" => false,
        _ => return Err(InvalidProviderOutput),
    };
    let [before, after] = decode_observations(&fields[3..9])?;
    let delta = fields[10..13]
        .iter()
        .map(|value| {
            let v = value.parse::<f64>().map_err(|_| InvalidProviderOutput)?;
            if !v.is_finite() || v < 0.0 {
                return Err(InvalidProviderOutput);
            }
            Ok(v)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let declared = delta
        .iter()
        .zip([
            after.simulation_seconds,
            after.heart_rate_per_min,
            after.breaths_per_min,
        ])
        .all(|(d, final_value)| *d <= 1e-9 * final_value.abs().max(1.0));
    if delta[0] > 1e-8 || within != declared {
        return Err(InvalidProviderOutput);
    }
    Ok(Trace {
        before,
        after,
        restart_check: Some(RestartCheck {
            within_probe_tolerance: within,
            absolute_clock_delta_seconds: delta[0],
            absolute_heart_rate_delta_per_min: delta[1],
            absolute_breath_rate_delta_per_min: delta[2],
        }),
    })
}

fn decode_observations(fields: &[&str]) -> Result<[Observation; 2], SimulationError> {
    use SimulationError::InvalidProviderOutput;
    if fields.len() != 6 {
        return Err(InvalidProviderOutput);
    }
    let floats = fields
        .iter()
        .map(|x| {
            let v = x.parse::<f64>().map_err(|_| InvalidProviderOutput)?;
            if !v.is_finite() {
                return Err(InvalidProviderOutput);
            }
            Ok(v)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if floats[0] < 0.0
        || floats[3] <= floats[0]
        || floats[1] <= 0.0
        || floats[2] <= 0.0
        || floats[4] <= 0.0
        || floats[5] <= 0.0
    {
        return Err(InvalidProviderOutput);
    }
    let observation = |i| Observation {
        simulation_seconds: floats[i],
        heart_rate_per_min: floats[i + 1],
        breaths_per_min: floats[i + 2],
    };
    Ok([observation(0), observation(3)])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alternate_provider_owns_its_ranges_and_action_catalog() {
        let other = ProviderCapabilities {
            provider: "synthetic-test-provider",
            profile: ProfileBounds {
                age_years: [70.0, 100.0],
                height_m: [1.0, 3.0],
                weight_kg: [40.0, 110.0],
            },
            duration_ms: [20_000, 30_000],
            actions: &[ActionCapability {
                id: "fixture-input",
                normalized_level: [0.5, 0.8],
            }],
            exact_clock_series: false,
            scheduled_channels: &[],
            selectable_signals: signals::SHARED_SIGNALS,
            initial_conditions: &[],
            conditioned_program: false,
            conditioned_control_audit: false,
            warm_plan: false,
            conditioned_warm_session: false,
            respiratory_baseline: false,
            airway_transition: false,
        };
        let request = SimulationRequest {
            profile: SyntheticProfile {
                sex_model: SexModel::Female,
                age_years: 75.0,
                height_m: 1.7,
                weight_kg: 70.0,
            },
            action: Action {
                id: "fixture-input",
                normalized_level: 0.6,
            },
            duration_ms: 20_000,
        };
        assert!(validate(request, &other).is_ok());
        assert!(matches!(
            validate(request, &PULSE_CAPABILITIES),
            Err(SimulationError::BadProfile)
        ));
        for level in [f64::NAN, f64::INFINITY, 0.49, 0.81] {
            let changed = SimulationRequest {
                action: Action {
                    normalized_level: level,
                    ..request.action
                },
                ..request
            };
            assert!(matches!(
                validate(changed, &other),
                Err(SimulationError::BadActionLevel)
            ));
        }
        let changed = SimulationRequest {
            action: Action {
                id: "exercise",
                ..request.action
            },
            ..request
        };
        assert!(matches!(
            validate(changed, &other),
            Err(SimulationError::UnsupportedAction)
        ));
        assert!(matches!(
            validate(
                SimulationRequest {
                    duration_ms: 19_999,
                    ..request
                },
                &other
            ),
            Err(SimulationError::BadDuration)
        ));
    }

    #[test]
    fn exact_provider_selection_never_falls_back_or_blends() {
        use std::cell::Cell;
        static FIXTURE_CAPABILITIES: ProviderCapabilities = ProviderCapabilities {
            provider: "unrelated-fixture-v1",
            ..PULSE_CAPABILITIES
        };
        struct Stub {
            capabilities: &'static ProviderCapabilities,
            calls: Cell<u32>,
            refuse: bool,
        }
        impl SimulationProvider for Stub {
            fn capabilities(&self) -> &'static ProviderCapabilities {
                self.capabilities
            }
            fn simulate(&self, request: SimulationRequest<'_>) -> Result<Trace, SimulationError> {
                self.calls.set(self.calls.get() + 1);
                if self.refuse {
                    return Err(SimulationError::ProviderUnavailable);
                }
                let base = Observation {
                    simulation_seconds: 0.0,
                    heart_rate_per_min: 60.0,
                    breaths_per_min: 14.0,
                };
                Ok(Trace {
                    before: base,
                    after: Observation {
                        simulation_seconds: f64::from(request.duration_ms) / 1000.0,
                        ..base
                    },
                    restart_check: Some(RestartCheck {
                        within_probe_tolerance: true,
                        absolute_clock_delta_seconds: 0.0,
                        absolute_heart_rate_delta_per_min: 0.0,
                        absolute_breath_rate_delta_per_min: 0.0,
                    }),
                })
            }
        }
        let a = Stub {
            capabilities: &PULSE_CAPABILITIES,
            calls: Cell::new(0),
            refuse: true,
        };
        let b = Stub {
            capabilities: &FIXTURE_CAPABILITIES,
            calls: Cell::new(0),
            refuse: false,
        };
        let providers: [&dyn SimulationProvider; 2] = [&a, &b];
        let catalog = ProviderCatalog::new(&providers).unwrap();
        let profile = SyntheticProfile {
            sex_model: SexModel::Female,
            age_years: 30.0,
            height_m: 1.65,
            weight_kg: 62.0,
        };
        let actions = [
            Action {
                id: "none",
                normalized_level: 0.0,
            },
            Action {
                id: "exercise",
                normalized_level: 0.1,
            },
        ];
        assert!(matches!(
            catalog.compare("missing", profile, &actions, 1000),
            Err(SimulationError::ProviderUnavailable)
        ));
        assert_eq!((a.calls.get(), b.calls.get()), (0, 0));
        assert!(matches!(
            catalog.compare("pulse-4.4.0", profile, &actions, 1000),
            Err(SimulationError::ProviderUnavailable)
        ));
        assert_eq!((a.calls.get(), b.calls.get()), (1, 0));
        assert_eq!(
            catalog
                .compare("unrelated-fixture-v1", profile, &actions, 1000)
                .unwrap()
                .len(),
            2
        );
        assert_eq!((a.calls.get(), b.calls.get()), (1, 2));
        assert!(matches!(
            ProviderCatalog::new(&[&a, &a]),
            Err(SimulationError::DuplicateProvider)
        ));
    }

    #[test]
    fn biogears_never_fabricates_restart_or_accepts_a_wrong_protocol() {
        let raw = b"biogears-candidate-v1\t8.2.0+1\t4195c28b\t0\t67\t14\t1\t68\t15\n";
        let result = decode_biogears(raw).unwrap();
        assert_eq!(result.after.breaths_per_min, 15.0);
        assert!(result.restart_check.is_none());
        assert!(matches!(
            decode_biogears(b"biogears-candidate-v1\t8.2.1\t4195c28b\t0\t67\t14\t1\t68\t15\n"),
            Err(SimulationError::UnexpectedProvider)
        ));
        assert!(
            decode_biogears(b"biogears-candidate-v1\t8.2.0+1\t4195c28b\t0\t67\t14\t1\tNaN\t15\n")
                .is_err()
        );
        assert!(decode(raw).is_err());
        assert_eq!(BIOGEARS_CAPABILITIES.actions.len(), 2);
    }

    #[test]
    fn series_decoder_checks_engine_identity_grid_and_complete_trace() {
        let grid = series::SampleGrid::new(&[100, 400]).unwrap();
        let data = "pulse-series-v1\t4.4.0\t5e29e5b\t3\n0\t4\t70\t14\n100\t4.1\t71\t14\n400\t4.4\t72\t15\n";
        assert_eq!(decode_pulse_series(data.as_bytes(), grid).unwrap().len(), 3);
        assert!(decode_pulse_series(data.replace("4.1", "4.12").as_bytes(), grid).is_err());
        assert!(decode_pulse_series(data.replace("400", "420").as_bytes(), grid).is_err());
        assert!(decode_pulse_series(data.replace("5e29e5b", "5e29e5c").as_bytes(), grid).is_err());
        assert!(decode_pulse_series(&data.as_bytes()[..data.len() - 1], grid).is_err());
        assert!(decode_pulse_series(format!("{data}0\t4\t70\t14\n").as_bytes(), grid).is_err());
    }

    #[test]
    fn program_decoder_cannot_substitute_a_constant_series() {
        let grid = series::SampleGrid::new(&[100]).unwrap();
        let series = "pulse-series-v1\t4.4.0\t5e29e5b\t2\n0\t0\t70\t14\n100\t0.1\t71\t14\n";
        assert!(matches!(
            decode_pulse_trajectory(series.as_bytes(), grid, "pulse-program-v1"),
            Err(SimulationError::UnexpectedProvider)
        ));
        let program = series.replace("pulse-series-v1", "pulse-program-v1");
        assert!(decode_pulse_trajectory(program.as_bytes(), grid, "pulse-program-v1").is_ok());
        assert!(decode_pulse_series(program.as_bytes(), grid).is_err());
    }

    #[test]
    fn native_probe_inspection_demands_the_selected_identity_and_wire_operations() {
        let pulse = "simumonde-native-probe-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\trun,series,program,observe,condition-baseline,condition-program\n";
        let bio = "simumonde-native-probe-v1\tbiogears-8.2.0\t8.2.0+1\t4195c28b\trun,observe,condition-baseline\r\n";
        let p = decode_native_info(pulse.as_bytes(), NativeAdapter::Pulse).unwrap();
        assert_eq!(
            p.operations,
            &[
                "run",
                "series",
                "program",
                "observe",
                "condition-baseline",
                "condition-program"
            ]
        );
        let b = decode_native_info(bio.as_bytes(), NativeAdapter::BioGears).unwrap();
        assert_eq!(b.checked_local_layout, "work-root-checked");
        assert!(matches!(
            decode_native_info(pulse.as_bytes(), NativeAdapter::BioGears),
            Err(SimulationError::UnexpectedProvider)
        ));
        assert!(
            decode_native_info(
                pulse.replace("series,program", "program,series").as_bytes(),
                NativeAdapter::Pulse
            )
            .is_err()
        );
        assert!(
            decode_native_info(
                pulse.replace("5e29e5b", "5e29e5c").as_bytes(),
                NativeAdapter::Pulse
            )
            .is_err()
        );
        assert!(
            decode_native_info(format!("{pulse}{pulse}").as_bytes(), NativeAdapter::Pulse).is_err()
        );
    }

    #[test]
    fn independent_providers_keep_their_own_states_and_validate_all_before_work() {
        use std::cell::Cell;
        struct Stub {
            caps: &'static ProviderCapabilities,
            count: Cell<u16>,
            value: f64,
            returned_span: f64,
        }
        impl SimulationProvider for Stub {
            fn capabilities(&self) -> &'static ProviderCapabilities {
                self.caps
            }
            fn simulate(&self, _: SimulationRequest<'_>) -> Result<Trace, SimulationError> {
                self.count.set(self.count.get() + 1);
                let before = Observation {
                    simulation_seconds: 4.0,
                    heart_rate_per_min: self.value,
                    breaths_per_min: 12.0,
                };
                Ok(Trace {
                    before,
                    after: Observation {
                        simulation_seconds: 4.0 + self.returned_span,
                        ..before
                    },
                    restart_check: None,
                })
            }
        }
        let a = Stub {
            caps: &PULSE_CAPABILITIES,
            count: Cell::new(0),
            value: 41.0,
            returned_span: 1.0,
        };
        let b = Stub {
            caps: &BIOGEARS_CAPABILITIES,
            count: Cell::new(0),
            value: 42.0,
            returned_span: 1.0,
        };
        let both: [&dyn SimulationProvider; 2] = [&a, &b];
        let catalog = ProviderCatalog::new(&both).unwrap();
        let ids = ["biogears-8.2.0", "pulse-4.4.0"];
        let profile = SyntheticProfile {
            sex_model: SexModel::Female,
            age_years: 31.0,
            height_m: 1.65,
            weight_kg: 61.0,
        };
        let request = SimulationRequest {
            profile,
            action: Action {
                id: "none",
                normalized_level: 0.0,
            },
            duration_ms: 1000,
        };
        let unsupported = SimulationRequest {
            action: Action {
                id: "acute-stress",
                normalized_level: 0.1,
            },
            ..request
        };
        assert!(matches!(
            catalog.run_independently(&["pulse-4.4.0", "biogears-8.2.0"], unsupported),
            Err(SimulationError::UnsupportedAction)
        ));
        assert!(matches!(
            catalog.run_independently(&["pulse-4.4.0", "pulse-4.4.0"], request),
            Err(SimulationError::DuplicateProvider)
        ));
        assert_eq!((a.count.get(), b.count.get()), (0, 0));
        let answer = catalog.run_independently(&ids, request).unwrap();
        assert_eq!(answer[0].provider, ids[0]);
        assert_eq!(answer[1].provider, ids[1]);
        assert_eq!(answer[0].trace.after.heart_rate_per_min, 42.0);
        assert_eq!(answer[1].trace.after.heart_rate_per_min, 41.0);
        let invalid = Stub {
            returned_span: 0.99,
            ..b
        };
        let wrong: [&dyn SimulationProvider; 2] = [&a, &invalid];
        assert!(matches!(
            ProviderCatalog::new(&wrong)
                .unwrap()
                .run_independently(&ids, request),
            Err(SimulationError::InvalidProviderOutput)
        ));
    }

    #[test]
    fn selected_signal_trace_rejects_wrong_units_order_and_clock() {
        use signals::{Signal, SignalSelection};
        let wanted = [Signal::TidalVolume, Signal::MeanArterialPressure];
        let request = SignalSelection::new(&wanted).unwrap();
        let data = "simumonde-native-observations-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t0\t1\t2\ntidal-volume\tmL\t400\t402\nmean-arterial-pressure\tmmHg\t70\t77\n";
        let info = decode_selected(data.as_bytes(), NativeAdapter::Pulse, 1000, request).unwrap();
        assert_eq!(info.values[1].signal, Signal::MeanArterialPressure);
        assert!(
            decode_selected(
                data.replace("mL", "L").as_bytes(),
                NativeAdapter::Pulse,
                1000,
                request
            )
            .is_err()
        );
        assert!(
            decode_selected(
                data.replace("402", "NaN").as_bytes(),
                NativeAdapter::Pulse,
                1000,
                request
            )
            .is_err()
        );
        assert!(decode_selected(data.as_bytes(), NativeAdapter::Pulse, 999, request).is_err());
        assert!(decode_selected(data.as_bytes(), NativeAdapter::BioGears, 1000, request).is_err());
    }

    #[test]
    fn native_condition_reply_preserves_identity_parameter_and_measurement_units() {
        let p = SyntheticProfile {
            sex_model: SexModel::Female,
            age_years: 53.0,
            height_m: 1.70,
            weight_kg: 66.0,
        };
        let r = conditions::BaselineRequest {
            profile: p,
            duration_ms: 1000,
            condition: Some(conditions::InitialCondition {
                kind: conditions::ConditionKind::ChronicAnemia,
                model_parameter: 0.15,
            }),
        };
        let raw = "simumonde-native-condition-baseline-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tchronic-anemia\t0.15\t0\t510\t0.42\t1\t509\t0.41\n";
        assert_eq!(
            decode_condition_baseline(raw.as_bytes(), r, NativeAdapter::Pulse)
                .unwrap()
                .after
                .modeled_hemoglobin_mass_g,
            509.0
        );
        assert!(
            decode_condition_baseline(
                raw.replace("0.15", "0.16").as_bytes(),
                r,
                NativeAdapter::Pulse
            )
            .is_err()
        );
        assert!(
            decode_condition_baseline(
                raw.replace("0.41", "4.1").as_bytes(),
                r,
                NativeAdapter::Pulse
            )
            .is_err()
        );
        assert!(
            decode_condition_baseline(
                raw.replace("5e29e5b", "bad-hash").as_bytes(),
                r,
                NativeAdapter::Pulse
            )
            .is_err()
        );
    }

    #[test]
    fn conditioned_trace_cannot_replace_the_requested_initial_condition() {
        let grid = series::SampleGrid::new(&[100]).unwrap();
        let condition = conditions::InitialCondition {
            kind: conditions::ConditionKind::ChronicAnemia,
            model_parameter: 0.15,
        };
        let raw = "pulse-conditioned-program-v1\t4.4.0\t5e29e5b\t2\tchronic-anemia\t0.15\n0\t0\t70\t14\n100\t0.1\t71\t14\n";
        assert!(
            decode_pulse_trajectory_with_condition(
                raw.as_bytes(),
                grid,
                "pulse-conditioned-program-v1",
                Some(condition)
            )
            .is_ok()
        );
        assert!(
            decode_pulse_trajectory_with_condition(
                raw.replace("0.15", "0.2").as_bytes(),
                grid,
                "pulse-conditioned-program-v1",
                Some(condition)
            )
            .is_err()
        );
        assert!(decode_pulse_series(raw.as_bytes(), grid).is_err());
    }

    #[test]
    fn comparison_validates_all_inputs_before_starting_any_engine() {
        struct NoStart;
        impl SimulationProvider for NoStart {
            fn capabilities(&self) -> &'static ProviderCapabilities {
                &PULSE_CAPABILITIES
            }
            fn simulate(&self, _: SimulationRequest<'_>) -> Result<Trace, SimulationError> {
                panic!("an invalid plan started an engine")
            }
        }
        let profile = SyntheticProfile {
            sex_model: SexModel::Female,
            age_years: 30.0,
            height_m: 1.65,
            weight_kg: 62.0,
        };
        let observed = Action {
            id: "none",
            normalized_level: 0.0,
        };
        assert!(matches!(
            compare(&NoStart, profile, &[observed, observed], 1000),
            Err(SimulationError::InvalidComparison)
        ));
        assert!(matches!(
            compare(
                &NoStart,
                profile,
                &[
                    observed,
                    Action {
                        id: "unsupported",
                        normalized_level: 0.0
                    }
                ],
                1000
            ),
            Err(SimulationError::UnsupportedAction)
        ));
    }

    #[test]
    fn rejects_wrong_caller_or_wrong_provider_without_fallback() {
        let x = SimulationRequest {
            profile: SyntheticProfile {
                sex_model: SexModel::Female,
                age_years: 30.0,
                height_m: 1.65,
                weight_kg: 62.0,
            },
            action: Action {
                id: "unavailable-model",
                normalized_level: 0.0,
            },
            duration_ms: 1000,
        };
        assert!(matches!(
            validate(x, &PULSE_CAPABILITIES),
            Err(SimulationError::UnsupportedAction)
        ));
        assert!(matches!(decode(b"pulse-candidate-v1\t4.4.1\t6c0843d\t0\t67\t14\t1\t68\t14\treplay-within-probe-tolerance\t0\t0\t0\n"),
            Err(SimulationError::UnexpectedProvider)));
    }

    #[test]
    fn accepts_only_one_finite_progressing_provider_record() {
        let raw = b"pulse-candidate-v1\t4.4.0\t5e29e5b\t0\t67\t14\t1\t68\t14\treplay-within-probe-tolerance\t0\t0\t0\n";
        assert_eq!(decode(raw).unwrap().after.simulation_seconds, 1.0);
        let drift=b"pulse-candidate-v1\t4.4.0\t5e29e5b\t0\t67\t14\t1\t68\t14\treplay-drift-observed\t0\t0.000004\t0\n";
        let probe = decode(drift).unwrap().restart_check.unwrap();
        assert!(!probe.within_probe_tolerance);
        assert_eq!(probe.absolute_heart_rate_delta_per_min, 0.000004);

        let mut twice = raw.to_vec();
        twice.extend_from_slice(raw);
        assert!(decode(&twice).is_err());
        assert!(decode(&raw[..raw.len() - 1]).is_err());
    }
}
