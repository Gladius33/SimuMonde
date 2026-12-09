mod cardio_renal_local;
mod cellml_feedforward_local;
mod cellml_passive_local;
mod cellml_reviewed_local;
mod cross_inert_local;
mod cross_provider_volume_local;
mod factorial_local;
mod local_http;
mod local_study_route;
mod osp_adult_profile_local;
mod osp_gim_author_paired_local;
mod osp_gim_profile_events_local;
mod osp_local;
mod osp_paired_reference_local;
mod osp_pkml_local;
mod osp_profile_projection_local;
mod osp_transport_local;
mod pbpk_reference_local;
mod physipkpd_handoff_local;
mod sbml_local;
mod tissue_assay_local;
mod topp_local;
mod unitless_field_local;
mod windkessel_local;

use simumonde_pulse_api_probe::quiet_respiratory_grid::QuietRequest;
use simumonde_pulse_api_probe::{
    Action, BioGears820, ProviderCapabilities, ProviderCatalog, Pulse440, SexModel,
    SimulationProvider, SimulationRequest, SyntheticProfile, Trace,
    airway_transition::{AirwayObservation, AirwayPlan, AirwaySupportComparison, AirwaySupportSet},
    comparison::ConditionedComparison,
    conditions::{
        BaselineRequest, BaselineTrace, ConditionKind, ConditionedProgram, InitialCondition,
        compare_starting_condition, run_condition_independently,
    },
    program::{ControlChange, ControlProgram},
    provider_resolution::{DeclaredProvider, ProviderResolution, ResolutionError, ResolutionKind},
    request::{RequestError, ScenarioDocument, lower_experiment, read_request},
    respiratory_comparison::RespiratoryComparison,
    respiratory_condition::{
        MODEL_PARAMETER_LIMITS, RESPIRATORY_MODEL, RESPIRATORY_OUTPUTS, RESPIRATORY_PARAMETERS,
        RespiratoryBaselineRequest, parse_respiratory_document,
    },
    respiratory_controls::RespiratoryControlPlan,
    scenario::{
        ConditionScenario, ConditionedScenario, MAX_SCENARIO_BYTES, Scenario, ScenarioError,
    },
    series::SampleGrid,
    signals::{Signal, SignalSelection},
    witness::{ConditionedWitness, MAX_WITNESS_BYTES, ProgramWitness},
    witness_request::{WitnessOperation, WitnessRequestError, capture_prefix, recompute_suffix},
};
use std::{fmt::Write as _, fs, io::Read, path::Path};

/// Experimental separate stdio entry point, so the existing 10 s
/// respiratory-baseline and common provider routes do not change.
fn quiet_grid_stdio(args: &[std::ffi::OsString]) -> Result<String, &'static str> {
    use simumonde_pulse_api_probe::quiet_respiratory_grid::{
        MAX_DOCUMENT, QuietInputError, QuietRequest,
    };
    let launch = match args {
        [mode] if mode == "check" => None,
        [mode, provider, probe, data] if mode == "run" && provider == "pulse-4.4.0" => {
            Some((probe, data))
        }
        _ => return Err("unsupported-provider-or-invocation"),
    };
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take((MAX_DOCUMENT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "bad-request")?;
    let request = QuietRequest::parse(&bytes).map_err(|reason| match reason {
        QuietInputError::UnsupportedPosture => "unsupported-posture",
        _ => "invalid-quiet-grid",
    })?;
    let Some((probe, data)) = launch else {
        return Ok(format!(
            "simumonde-quiet-respiratory-preflight-v1\tpulse-4.4.0\tposture-unspecified\tnative-derived-ventilation\t{}\tno-model-executed\n",
            request.sample_offsets().len()
        ));
    };
    quiet_grid_body(false, Path::new(probe), Path::new(data), &request)
}

fn quiet_grid_body(
    biogears: bool,
    probe: &Path,
    data: &Path,
    request: &QuietRequest,
) -> Result<String, &'static str> {
    let (provider, observed) = if biogears {
        let worker =
            BioGears820::from_local_install(probe, data).map_err(|_| "native-unavailable")?;
        ("biogears-8.2.0", worker.run_quiet_respiratory_grid(request))
    } else {
        let worker = Pulse440::from_local_install(probe, data).map_err(|_| "native-unavailable")?;
        ("pulse-4.4.0", worker.run_quiet_respiratory_grid(request))
    };
    let observed = observed.map_err(|_| "native-grid-failed")?;
    let mut report = format!(
        "simumonde-api-quiet-respiratory-grid-v1\t{provider}\t{}\tposture-unspecified\tinstantaneous-modeled-values\tclinical-use-unsupported\n",
        observed.native_revision
    );
    report.push_str(
        "sample_ms\tnative_s\trate_per_min\ttidal_ml\tnative_derived_ventilation_l_per_min\n",
    );
    for (&at, row) in request.sample_offsets().iter().zip(observed.samples) {
        let [time, rate, volume, ventilation] = row;
        writeln!(report, "{at}\t{time}\t{rate}\t{volume}\t{ventilation}").unwrap();
    }
    writeln!(
        report,
        "complete\t{}",
        request.sample_offsets().last().unwrap()
    )
    .unwrap();
    Ok(report)
}

fn value(raw: &str) -> Result<f64, String> {
    raw.parse().map_err(|_| "invalid numeric input".into())
}

fn row(provider: &str, actual: Trace) -> String {
    let p = actual.before;
    let q = actual.after;
    let restart = actual.restart_check.map_or_else(
        || "replay-not-tested\t-\t-\t-".to_string(),
        |r| {
            let verdict = if r.within_probe_tolerance {
                "replay-within-probe-tolerance"
            } else {
                "replay-drift-observed"
            };
            format!(
                "{verdict}\t{:.17e}\t{:.17e}\t{:.17e}",
                r.absolute_clock_delta_seconds,
                r.absolute_heart_rate_delta_per_min,
                r.absolute_breath_rate_delta_per_min
            )
        },
    );
    format!(
        "{provider}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{restart}",
        p.simulation_seconds,
        p.heart_rate_per_min,
        p.breaths_per_min,
        q.simulation_seconds,
        q.heart_rate_per_min,
        q.breaths_per_min,
    )
}

fn profile(sex: &str, age: &str, height: &str, weight: &str) -> Result<SyntheticProfile, String> {
    let sex_model = match sex {
        "male" => SexModel::Male,
        "female" => SexModel::Female,
        _ => return Err("sex model unsupported by this candidate".into()),
    };
    Ok(SyntheticProfile {
        sex_model,
        age_years: value(age)?,
        height_m: value(height)?,
        weight_kg: value(weight)?,
    })
}

fn describe(contract: &ProviderCapabilities) -> String {
    let mut body = String::new();
    let mut line = |args: std::fmt::Arguments<'_>| {
        body.write_fmt(args)
            .expect("writing to String is infallible");
        body.push('\n');
    };
    line(format_args!(
        "simumonde-provider-capabilities-v1\t{}\tsynthetic-technical-only\tinstallation-unchecked",
        contract.provider
    ));
    for (id, unit, [min, max]) in [
        ("age", "year", contract.profile.age_years),
        ("height", "m", contract.profile.height_m),
        ("weight", "kg", contract.profile.weight_kg),
    ] {
        line(format_args!("input\t{id}\t{unit}\t{min}\t{max}"));
    }
    let [min, max] = contract.duration_ms;
    line(format_args!("input\tduration\tms\t{min}\t{max}"));
    for action in contract.actions {
        let [min, max] = action.normalized_level;
        line(format_args!(
            "action\t{}\tnormalized\t{min}\t{max}",
            action.id
        ));
    }
    for (id, unit) in [
        ("time", "s"),
        ("heart-rate", "1/min"),
        ("respiration-rate", "1/min"),
    ] {
        line(format_args!("observation\t{id}\t{unit}"));
    }
    for signal in contract.selectable_signals {
        line(format_args!(
            "selectable-observation\t{}\t{}",
            signal.id(),
            signal.unit()
        ));
    }
    for rule in contract.initial_conditions {
        line(format_args!(
            "synthetic-initial-condition\t{}\tnative-model-parameter\t{}\t{}",
            rule.kind.id(),
            rule.minimum,
            rule.maximum
        ));
    }
    if contract.exact_clock_series {
        line(format_args!("capability\texact-clock-series"));
    } else {
        line(format_args!("unsupported\texact-clock-series"));
    }
    if contract.conditioned_program {
        line(format_args!("capability\tconditioned-program"));
    } else {
        line(format_args!("unsupported\tconditioned-program"));
    }
    if contract.conditioned_control_audit {
        line(format_args!("capability\tconditioned-control-audit"));
    } else {
        line(format_args!("unsupported\tconditioned-control-audit"));
    }
    if contract.warm_plan {
        line(format_args!("capability\twarm-plan"));
    } else {
        line(format_args!("unsupported\twarm-plan"));
    }
    if contract.conditioned_warm_session {
        line(format_args!("capability\tconditioned-warm-session"));
    } else {
        line(format_args!("unsupported\tconditioned-warm-session"));
    }
    for channel in contract.scheduled_channels {
        line(format_args!("scheduled-channel\t{channel}"));
    }
    for id in [
        "disease",
        "treatment",
        "clinical-validation",
        "exact-restart",
    ] {
        line(format_args!("unsupported\t{id}"));
    }
    body
}

fn configure(
    biogears: bool,
    binary: &str,
    root: &str,
) -> Result<Box<dyn SimulationProvider>, String> {
    let binary = Path::new(binary);
    let root = Path::new(root);
    if biogears {
        BioGears820::from_local_install(binary, root)
            .map(|provider| Box::new(provider) as Box<dyn SimulationProvider>)
            .map_err(|e| format!("{e:?}"))
    } else {
        Pulse440::from_local_install(binary, root)
            .map(|provider| Box::new(provider) as Box<dyn SimulationProvider>)
            .map_err(|e| format!("{e:?}"))
    }
}

fn compare_providers(args: &[String]) -> Result<(), String> {
    let [
        pulse_binary,
        pulse_data,
        bg_binary,
        bg_work,
        sex,
        age,
        height,
        weight,
        event,
        level,
        duration,
    ] = args
    else {
        return Err("expected PULSE_BIN PULSE_DATA BG_BIN BG_WORK SEX AGE HEIGHT_M WEIGHT_KG ACTION LEVEL DURATION_MS".into());
    };
    let request = SimulationRequest {
        profile: profile(sex, age, height, weight)?,
        action: Action {
            id: event,
            normalized_level: value(level)?,
        },
        duration_ms: duration.parse().map_err(|_| "invalid duration")?,
    };
    run_pair(pulse_binary, pulse_data, bg_binary, bg_work, request)
}

fn run_pair(
    pulse_binary: &str,
    pulse_data: &str,
    bg_binary: &str,
    bg_work: &str,
    request: SimulationRequest<'_>,
) -> Result<(), String> {
    let p = Pulse440::from_local_install(Path::new(pulse_binary), Path::new(pulse_data))
        .map_err(|e| format!("{e:?}"))?;
    let b = BioGears820::from_local_install(Path::new(bg_binary), Path::new(bg_work))
        .map_err(|e| format!("{e:?}"))?;
    let providers: [&dyn SimulationProvider; 2] = [&p, &b];
    let ids = [p.capabilities().provider, b.capabilities().provider];
    for provider in providers {
        simumonde_pulse_api_probe::validate(request, provider.capabilities())
            .map_err(|e| format!("{e:?}"))?;
    }
    let identities = providers
        .iter()
        .map(|provider| provider.inspect_native().map_err(|e| format!("{e:?}")))
        .collect::<Result<Vec<_>, _>>()?;
    let catalog = ProviderCatalog::new(&providers).map_err(|e| format!("{e:?}"))?;
    let results = catalog
        .run_independently(&ids, request)
        .map_err(|e| format!("{e:?}"))?;
    let mut report = Vec::with_capacity(results.len());
    for (run, info) in results.into_iter().zip(identities) {
        if run.provider != info.provider {
            return Err("result no longer matches inspected provider".into());
        }
        report.push(format!(
            "simumonde-independent-provider-run-v1\t{}\t{}\t{}\t{}\t{}\t{}",
            info.version,
            info.revision,
            request.action.id,
            request.action.normalized_level,
            request.duration_ms,
            row(run.provider, run.trace)
        ));
    }
    for line in report {
        println!("{line}");
    }
    Ok(())
}

fn read_small_regular(path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let path = Path::new(path);
    let absent = |_| "input file unavailable".to_string();
    let metadata = fs::symlink_metadata(path).map_err(absent)?;
    if !metadata.file_type().is_file() {
        return Err("input must be a regular file".into());
    }
    let mut file = fs::File::open(path)
        .map_err(absent)?
        .take(max_bytes as u64 + 1);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(absent)?;
    Ok(bytes)
}

fn read_scenario(path: &str) -> Result<Vec<u8>, String> {
    read_small_regular(path, MAX_SCENARIO_BYTES)
}

fn program_fields(tail: &[String]) -> Result<(Vec<ControlChange>, Vec<u32>), String> {
    let split = tail
        .iter()
        .position(|x| x == "--")
        .ok_or("missing program sample separator")?;
    let changes = tail[..split]
        .iter()
        .map(|x| {
            let (time, level) = x.split_once(':').ok_or("expected OFFSET_MS:LEVEL")?;
            Ok(ControlChange {
                offset_ms: time.parse().map_err(|_| "invalid control offset")?,
                normalized_level: value(level)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let offsets = tail[split + 1..]
        .iter()
        .map(|x| x.parse::<u32>().map_err(|_| "invalid sample offset"))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((changes, offsets))
}

fn program_witness(args: &[String], mode: &str) -> Result<(), String> {
    let [
        binary,
        root,
        sex,
        age,
        height,
        weight,
        channel,
        extra,
        tail @ ..,
    ] = args
    else {
        return Err("expected BINARY ROOT SEX AGE HEIGHT WEIGHT CHANNEL COUNT_OR_WITNESS CHANGE... -- OFFSET...".into());
    };
    let (changes, offsets) = program_fields(tail)?;
    let grid = SampleGrid::new(&offsets).map_err(|e| format!("{e:?}"))?;
    let p = profile(sex, age, height, weight)?;
    let program = ControlProgram::new(p, channel, &changes, grid).map_err(|e| format!("{e:?}"))?;
    let provider = configure(false, binary, root)?;
    program
        .validate(provider.capabilities())
        .map_err(|e| format!("{e:?}"))?;
    let info = provider.inspect_native().map_err(|e| format!("{e:?}"))?;
    if mode == "program-witness" {
        let count = extra.parse::<usize>().map_err(|_| "invalid prefix count")?;
        if !(2..=offsets.len()).contains(&count) {
            return Err("BadCount".into());
        }
        let prefix_grid = SampleGrid::new(&offsets[..count - 1]).map_err(|e| format!("{e:?}"))?;
        let limit = changes.partition_point(|change| change.offset_ms < prefix_grid.horizon_ms());
        let prefix = ControlProgram::new(p, channel, &changes[..limit], prefix_grid)
            .map_err(|e| format!("{e:?}"))?;
        let observations = provider
            .sample_program(prefix)
            .map_err(|e| format!("{e:?}"))?;
        let document = ProgramWitness::from_prefix(&info, program, &observations)
            .and_then(|w| w.encode())
            .map_err(|e| format!("{e:?}"))?;
        print!("{document}");
    } else {
        let raw = read_small_regular(extra, MAX_WITNESS_BYTES)?;
        let witness = ProgramWitness::decode(&raw).map_err(|e| format!("{e:?}"))?;
        witness
            .check_identity(&info, program)
            .map_err(|e| format!("{e:?}"))?;
        let all = provider
            .sample_program(program)
            .map_err(|e| format!("{e:?}"))?;
        let suffix = witness
            .suffix_after_checked_prefix(&info, program, &all)
            .map_err(|e| format!("{e:?}"))?;
        for (t, s) in offsets[witness.count() - 1..].iter().zip(suffix) {
            println!(
                "simumonde-program-suffix-v1\t{}\t{t}\t{:.9}\t{:.9}\t{:.9}",
                info.provider, s.simulation_seconds, s.heart_rate_per_min, s.breaths_per_min
            );
        }
    }
    Ok(())
}

fn validate_scenario(args: &[String]) -> Result<(), String> {
    let [path, ids @ ..] = args else {
        return Err("expected FILE PROVIDER [PROVIDER]".into());
    };
    if ids.is_empty() || ids.len() > 2 {
        return Err("expected one or two declared providers".into());
    }
    let bytes = read_scenario(path)?;
    let document = Scenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
    let request = document.request();
    let mut verified = Vec::with_capacity(ids.len());
    for name in ids {
        let caps = match name.as_str() {
            "pulse-4.4.0" => Pulse440::declared_capabilities(),
            "biogears-8.2.0" => BioGears820::declared_capabilities(),
            _ => return Err("unavailable provider capability contract".into()),
        };
        if verified.contains(&caps.provider) {
            return Err("duplicate declared provider".into());
        }
        simumonde_pulse_api_probe::validate(request, caps).map_err(|e| format!("{e:?}"))?;
        verified.push(caps.provider);
    }
    for id in verified {
        println!(
            "simumonde-scenario-check-v1\t{id}\tcontract-only\tnative-installation-unchecked\tnot-executed"
        );
    }
    Ok(())
}

fn observations_body(
    biogears: bool,
    binary: &str,
    root: &str,
    request: SimulationRequest<'_>,
    selection: SignalSelection<'_>,
) -> Result<String, String> {
    let provider = configure(biogears, binary, root)?;
    selection
        .validate(request, provider.capabilities())
        .map_err(|e| format!("{e:?}"))?;
    let identity = provider.inspect_native().map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .observe_selected(request, selection)
        .map_err(|e| format!("{e:?}"))?;
    let mut body = String::new();
    for observed in trace.values {
        writeln!(
            body,
            "simumonde-selected-observation-v1\t{}\t{}\t{}\t{}\t{}\t{:.9}\t{:.9}\t{:.9}\t{:.9}",
            identity.provider,
            identity.version,
            identity.revision,
            observed.signal.id(),
            observed.signal.unit(),
            trace.before_seconds,
            trace.after_seconds,
            observed.before,
            observed.after
        )
        .expect("writing to String is infallible");
    }
    Ok(body)
}

fn native_info_body(info: &simumonde_pulse_api_probe::NativeProbeInfo) -> String {
    format!(
        "simumonde-local-provider-v1\t{}\t{}\t{}\t{}\t{}\tsynthetic-technical-only\n",
        info.provider,
        info.version,
        info.revision,
        info.operations.join(","),
        info.checked_local_layout
    )
}

fn condition_record(
    info: &simumonde_pulse_api_probe::NativeProbeInfo,
    request: BaselineRequest,
    trace: BaselineTrace,
) -> String {
    let (id, model_parameter) = request
        .condition
        .map_or(("none", 0.0), |c| (c.kind.id(), c.model_parameter));
    format!(
        "simumonde-synthetic-condition-baseline-v1\t{}\t{}\t{}\t{id}\t{model_parameter}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}",
        info.provider,
        info.version,
        info.revision,
        trace.before.seconds,
        trace.before.modeled_hemoglobin_mass_g,
        trace.before.hematocrit_fraction,
        trace.after.seconds,
        trace.after.modeled_hemoglobin_mass_g,
        trace.after.hematocrit_fraction
    )
}

fn condition_baseline_body(
    biogears: bool,
    binary: &str,
    root: &str,
    request: BaselineRequest,
) -> Result<String, String> {
    let provider = configure(biogears, binary, root)?;
    request
        .validate(provider.capabilities())
        .map_err(|e| format!("{e:?}"))?;
    let info = provider.inspect_native().map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .condition_baseline(request)
        .map_err(|e| format!("{e:?}"))?;
    Ok(format!("{}\n", condition_record(&info, request, trace)))
}

fn run_condition_baseline(
    biogears: bool,
    binary: &str,
    root: &str,
    request: BaselineRequest,
) -> Result<(), String> {
    print!(
        "{}",
        condition_baseline_body(biogears, binary, root, request)?
    );
    Ok(())
}

fn conditioned_body(
    biogears: bool,
    binary: &str,
    root: &str,
    request: ConditionedProgram<'_>,
) -> Result<String, String> {
    let provider = configure(biogears, binary, root)?;
    request
        .validate(provider.capabilities())
        .map_err(|e| format!("{e:?}"))?;
    let info = provider.inspect_native().map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .sample_conditioned_program(request)
        .map_err(|e| format!("{e:?}"))?;
    let clock = request.program.samples();
    let mut body = String::new();
    for (elapsed, observation) in [0].iter().chain(clock.offsets_ms()).zip(trace) {
        writeln!(
            body,
            "simumonde-conditioned-program-v1\t{}\t{}\t{}\t{}\t{}\t{elapsed}\t{:.9}\t{:.9}\t{:.9}",
            info.provider,
            info.version,
            info.revision,
            request.initial_condition.kind.id(),
            request.initial_condition.model_parameter,
            observation.simulation_seconds,
            observation.heart_rate_per_min,
            observation.breaths_per_min
        )
        .expect("writing to String is infallible");
    }
    Ok(body)
}

fn run_conditioned(
    biogears: bool,
    binary: &str,
    root: &str,
    request: ConditionedProgram<'_>,
) -> Result<(), String> {
    print!("{}", conditioned_body(biogears, binary, root, request)?);
    Ok(())
}

fn conditioned_witness(
    biogears: bool,
    binary: &str,
    root: &str,
    scenario: &str,
    count_or_witness: &str,
    capture: bool,
) -> Result<(), String> {
    let source = read_scenario(scenario)?;
    let document = ConditionedScenario::parse(&source).map_err(|e| format!("{e:?}"))?;
    let request = document.request().map_err(|e| format!("{e:?}"))?;
    let provider = configure(biogears, binary, root)?;
    request
        .validate(provider.capabilities())
        .map_err(|e| format!("{e:?}"))?;
    let identity = provider.inspect_native().map_err(|e| format!("{e:?}"))?;
    let program = request.program;
    let grid = program.samples();
    if capture {
        let count = count_or_witness
            .parse::<usize>()
            .map_err(|_| "invalid prefix count")?;
        if !(2..=grid.offsets_ms().len()).contains(&count) {
            return Err("BadCount".into());
        }
        let prefix_grid =
            SampleGrid::new(&grid.offsets_ms()[..count - 1]).map_err(|e| format!("{e:?}"))?;
        let limit = program
            .changes()
            .partition_point(|c| c.offset_ms < prefix_grid.horizon_ms());
        let prefix = ControlProgram::new(
            program.profile(),
            program.channel(),
            &program.changes()[..limit],
            prefix_grid,
        )
        .map_err(|e| format!("{e:?}"))?;
        let trace = provider
            .sample_conditioned_program(ConditionedProgram {
                program: prefix,
                ..request
            })
            .map_err(|e| format!("{e:?}"))?;
        let witness = ConditionedWitness::from_prefix(&identity, request, &trace)
            .and_then(|w| w.encode())
            .map_err(|e| format!("{e:?}"))?;
        print!("{witness}");
    } else {
        let raw = read_small_regular(count_or_witness, MAX_WITNESS_BYTES)?;
        let witness = ConditionedWitness::decode(&raw).map_err(|e| format!("{e:?}"))?;
        witness
            .check_identity(&identity, request)
            .map_err(|e| format!("{e:?}"))?;
        let full = provider
            .sample_conditioned_program(request)
            .map_err(|e| format!("{e:?}"))?;
        let suffix = witness
            .suffix_after_checked_prefix(&identity, request, &full)
            .map_err(|e| format!("{e:?}"))?;
        for (elapsed, observation) in grid.offsets_ms()[witness.count() - 1..].iter().zip(suffix) {
            println!(
                "simumonde-conditioned-program-suffix-v1\t{}\t{}\t{elapsed}\t{:.9}\t{:.9}\t{:.9}",
                identity.provider,
                request.initial_condition.kind.id(),
                observation.simulation_seconds,
                observation.heart_rate_per_min,
                observation.breaths_per_min
            );
        }
    }
    Ok(())
}

fn stream_error(error: RequestError) -> &'static str {
    match error {
        RequestError::Read => "input-read",
        RequestError::UnsupportedModel => "unsupported-model",
        RequestError::ExplicitProviderRequired => "explicit-provider-required",
        RequestError::Format(ScenarioError::UnsupportedPosture) => "unsupported-posture",
        RequestError::Format(ScenarioError::TooLarge) => "input-too-large",
        RequestError::Format(_) => "invalid-document",
        RequestError::Witness(_) => "witness-conflict",
        RequestError::Unsupported(_) | RequestError::Comparison(_) => "unsupported-request",
    }
}

fn resolve_declarations(
    catalog: &[DeclaredProvider],
    bytes: &[u8],
) -> Result<ProviderResolution, &'static str> {
    ProviderResolution::using_catalog(catalog, bytes).map_err(|error| match error {
        ResolutionError::Request(request) => stream_error(request),
        _ => "invalid-catalog",
    })
}

fn resolution_receipt(resolution: &ProviderResolution) -> String {
    let kind = match resolution.kind() {
        ResolutionKind::NoMatch => "no-match",
        ResolutionKind::Unique(_) => "unique",
        ResolutionKind::Ambiguous => "ambiguous",
    };
    let mut body = format!(
        "simumonde-provider-resolution-v1\t{kind}\t{}\tdeclared-only\tnot-executed\n",
        resolution.compatible().len(),
    );
    for row in resolution.compatible() {
        writeln!(body, "candidate\t{}\t{}", row.provider.id(), row.operation)
            .expect("writing to String is infallible");
    }
    body
}

pub(crate) fn pulse_study_catalog(native: Option<(&str, &str)>) -> Result<String, &'static str> {
    let Some((binary, root)) = native else {
        return Ok(simumonde_pulse_api_probe::study_catalog::study_catalog());
    };
    Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|provider| provider.configured_study_catalog())
        .map_err(|_| "native-failure")
}

fn stdio_experiment_contract(args: &[String]) -> Result<(), &'static str> {
    use simumonde_pulse_api_probe::experiment::{neutral_contract, neutral_model_contract};
    use std::io::Write as _;
    let body = match args {
        [] => neutral_contract(),
        [name] => neutral_model_contract(name).ok_or("unsupported-model")?,
        _ => return Err("bad-invocation"),
    };
    std::io::stdout()
        .write_all(body.as_bytes())
        .map_err(|_| "write-failed")
}

fn stdio_study_catalog(args: &[String]) -> Result<(), &'static str> {
    use std::io::Write as _;
    let native = match args {
        [op] if op == "declared" => None,
        [op, binary, root] if op == "configured" => Some((binary.as_str(), root.as_str())),
        _ => return Err("bad-invocation"),
    };
    let body = pulse_study_catalog(native)?;
    std::io::stdout()
        .write_all(body.as_bytes())
        .map_err(|_| "write-failed")
}

fn stdio_resolve(args: &[String]) -> Result<(), &'static str> {
    if !args.is_empty() {
        return Err("bad-invocation");
    }
    let bytes = read_request(std::io::stdin().lock()).map_err(stream_error)?;
    let resolution = resolve_declarations(&DeclaredProvider::KNOWN, &bytes)?;
    print!("{}", resolution_receipt(&resolution));
    Ok(())
}

fn stdio_resolve_configured(args: &[String]) -> Result<(), &'static str> {
    if !(1..=DeclaredProvider::KNOWN.len()).contains(&args.len()) {
        return Err("bad-invocation");
    }
    let catalog = args
        .iter()
        .map(|id| DeclaredProvider::from_id(id).ok_or("unsupported-provider"))
        .collect::<Result<Vec<_>, _>>()?;
    let bytes = read_request(std::io::stdin().lock()).map_err(stream_error)?;
    let resolution = resolve_declarations(&catalog, &bytes)?;
    print!("{}", resolution_receipt(&resolution));
    Ok(())
}

struct Configured<'a> {
    plan: RequestPlan,
    native: Option<(&'a str, &'a str)>,
}

fn configured_catalog(providers: &[Configured<'_>]) -> Result<Vec<DeclaredProvider>, &'static str> {
    providers
        .iter()
        .map(|config| DeclaredProvider::from_id(config.plan.caps.provider))
        .collect::<Option<Vec<_>>>()
        .ok_or("invalid-catalog")
}

fn resolved_run(
    providers: &[Configured<'_>],
    resolution: &ProviderResolution,
    bytes: &[u8],
) -> Result<String, &'static str> {
    let candidate = match resolution.kind() {
        ResolutionKind::Unique(candidate) => candidate,
        ResolutionKind::NoMatch => return Err("no-provider-match"),
        ResolutionKind::Ambiguous => return Err("ambiguous-provider"),
    };
    let chosen = providers
        .iter()
        .find(|config| config.plan.caps.provider == candidate.provider.id())
        .ok_or("invalid-catalog")?;
    let native = chosen.native.ok_or("native-disabled")?;
    let result = chosen.plan.respond(Some(native), bytes)?;
    Ok(format!(
        "simumonde-provider-resolution-run-v1\t{}\t{}\t{}\tunique-declared-match\n{result}",
        candidate.provider.id(),
        candidate.operation,
        result.len(),
    ))
}

fn stdio_resolve_run(args: &[String]) -> Result<(), &'static str> {
    if !matches!(args.len(), 3 | 6) {
        return Err("bad-invocation");
    }
    let providers = args
        .as_chunks::<3>()
        .0
        .iter()
        .map(|[id, binary, root]| {
            Ok(Configured {
                plan: RequestPlan::new(id)?,
                native: Some((binary.as_str(), root.as_str())),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let bytes = read_request(std::io::stdin().lock()).map_err(stream_error)?;
    let resolution = resolve_declarations(&configured_catalog(&providers)?, &bytes)?;
    print!("{}", resolved_run(&providers, &resolution, &bytes)?);
    Ok(())
}

fn stdio_study_check(args: &[String]) -> Result<(), &'static str> {
    let (id, native) = match args {
        [id] => (id, None),
        [id, binary, root] => (id, Some((binary.as_str(), root.as_str()))),
        _ => return Err("bad-invocation"),
    };
    let plan = RequestPlan::new(id)?;
    let bytes = read_request(std::io::stdin().lock()).map_err(stream_error)?;
    print!("{}", plan.study_check(native, &bytes)?);
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StudyStatus {
    Disabled,
    Unavailable,
    MissingDriver,
    MissingShowcase,
    Verified,
}

impl StudyStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Disabled => "native-disabled",
            Self::Unavailable => "native-unavailable",
            Self::MissingDriver => "native-driver-unavailable",
            Self::MissingShowcase => "native-showcase-unavailable",
            Self::Verified => "native-contract-verified",
        }
    }
}

fn study_need(document: &ScenarioDocument<'_>, kind: &'static str) -> Option<(&'static str, bool)> {
    match document {
        ScenarioDocument::ExerciseModelCourse(_) | ScenarioDocument::ExerciseCourse(_) => {
            Some(("exercise-course", false))
        }
        ScenarioDocument::FictionalFactorial(_) => {
            Some((simumonde_pulse_api_probe::fictional_timeline::DRIVER, false))
        }
        ScenarioDocument::AsthmaGrid(_)
        | ScenarioDocument::RhythmTransition(_)
        | ScenarioDocument::ShuntCourse(_)
        | ScenarioDocument::FibrosisExercise(_)
        | ScenarioDocument::WorkloadSupport(_)
        | ScenarioDocument::FictionalTimeline(_)
        | ScenarioDocument::FibrosisSupportRestore(_)
        | ScenarioDocument::AmbientCourse(_)
        | ScenarioDocument::CopdCourse(_)
        | ScenarioDocument::FluidCourse(_)
        | ScenarioDocument::DigestiveIntake(_) => Some((kind, false)),
        ScenarioDocument::CopdSupport(plan) => Some((kind, plan.withdrawal_ms().is_none())),
        ScenarioDocument::InhaledExposure(_) | ScenarioDocument::FibrosisSupport(_) => {
            Some((kind, true))
        }
        ScenarioDocument::AirwaySupportComparison(plan) => {
            Some((kind, plan.requires_upstream_showcase()))
        }
        ScenarioDocument::AirwaySupportSet(plan) => Some((kind, plan.requires_upstream_showcase())),
        ScenarioDocument::DigestiveIntakeSet(_) => Some(("digestive-intake-pair", false)),
        _ => None,
    }
}

fn stdio_request(args: &[String]) -> Result<(), &'static str> {
    let (provider_id, native) = match args {
        [operation, provider] if operation == "check" => (provider, None),
        [operation, provider, binary, root] if operation == "run" => {
            (provider, Some((binary, root)))
        }
        _ => return Err("bad-invocation"),
    };
    let plan = RequestPlan::new(provider_id)?;
    let bytes = read_request(std::io::stdin().lock()).map_err(stream_error)?;
    print!(
        "{}",
        plan.respond(native.map(|(b, r)| (b.as_str(), r.as_str())), &bytes)?
    );
    Ok(())
}

#[derive(Clone, Copy)]
struct RequestPlan {
    biogears: bool,
    caps: &'static ProviderCapabilities,
}

impl RequestPlan {
    fn new(provider_id: &str) -> Result<Self, &'static str> {
        let (biogears, caps) = match provider_id {
            "pulse-4.4.0" => (false, Pulse440::declared_capabilities()),
            "biogears-8.2.0" => (true, BioGears820::declared_capabilities()),
            _ => return Err("unsupported-provider"),
        };
        Ok(Self { biogears, caps })
    }

    pub(crate) fn declared_respiratory(&self) -> Result<String, &'static str> {
        if self.biogears || !self.caps.respiratory_baseline {
            return Err("unsupported-request");
        }
        let mut body = String::from(
            "simumonde-api-respiratory-capability-v1\tpulse-4.4.0\tdeclared-only\tnot-executed\n",
        );
        append_respiratory_contract(&mut body, RESPIRATORY_MODEL, true);
        Ok(body)
    }

    fn inspect(
        &self,
        native: (&str, &str),
    ) -> Result<simumonde_pulse_api_probe::NativeProbeInfo, &'static str> {
        configure(self.biogears, native.0, native.1)
            .map_err(|_| "native-failure")?
            .inspect_native()
            .map_err(|_| "native-failure")
    }

    fn installed_study_status(
        &self,
        native: Option<(&str, &str)>,
        driver: &str,
        showcase: bool,
    ) -> StudyStatus {
        let Some((binary, root)) = native else {
            return StudyStatus::Disabled;
        };
        let check = || -> Result<StudyStatus, simumonde_pulse_api_probe::SimulationError> {
            if self.biogears {
                let info = BioGears820::from_local_install(Path::new(binary), Path::new(root))?
                    .inspect_study_drivers()?;
                if !info.advertises(driver) {
                    return Ok(StudyStatus::MissingDriver);
                }
                if showcase {
                    return Ok(StudyStatus::MissingShowcase);
                }
            } else {
                let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))?;
                let info = provider.inspect_study_drivers()?;
                if !info.advertises(driver) {
                    return Ok(StudyStatus::MissingDriver);
                }
                if showcase && provider.verify_study_showcase(&info).is_err() {
                    return Ok(StudyStatus::MissingShowcase);
                }
            }
            Ok(StudyStatus::Verified)
        };
        check().unwrap_or(StudyStatus::Unavailable)
    }

    fn quiet_study_status(&self, native: Option<(&str, &str)>) -> StudyStatus {
        match native {
            None => StudyStatus::Disabled,
            Some((binary, root)) => {
                let binary = Path::new(binary);
                let root = Path::new(root);
                let inspected = if self.biogears {
                    BioGears820::from_local_install(binary, root)
                        .map(|w| w.inspect_quiet_respiratory_grid())
                } else {
                    Pulse440::from_local_install(binary, root)
                        .map(|w| w.inspect_quiet_respiratory_grid())
                };
                match inspected {
                    Ok(Ok(_)) => StudyStatus::Verified,
                    Ok(Err(_)) => StudyStatus::MissingDriver,
                    Err(_) => StudyStatus::Unavailable,
                }
            }
        }
    }

    fn study_check(
        &self,
        native: Option<(&str, &str)>,
        bytes: &[u8],
    ) -> Result<String, &'static str> {
        let data = lower_experiment(bytes).map_err(stream_error)?;
        let document =
            ScenarioDocument::parse(&data).map_err(|e| stream_error(RequestError::Format(e)))?;
        let kind = document.preflight(self.caps).map_err(stream_error)?;
        if matches!(document, ScenarioDocument::QuietRespiratoryGrid(_)) {
            let state = self.quiet_study_status(native);
            return Ok(format!(
                "simumonde-native-study-readiness-v1\t{}\t{kind}\t{kind}\t{}\tno-model-executed\n",
                self.caps.provider,
                state.label(),
            ));
        }
        if let ScenarioDocument::CardioRenal(plan) = &document {
            let state = match native {
                None => StudyStatus::Disabled,
                Some((binary, root)) => {
                    match Pulse440::from_local_install(Path::new(binary), Path::new(root)).and_then(
                        |provider| {
                            provider
                                .inspect_matched_cardio_renal_contract(plan.preset_at().is_some())
                        },
                    ) {
                        Ok(_) => StudyStatus::Verified,
                        Err(simumonde_pulse_api_probe::SimulationError::UnsupportedAction) => {
                            StudyStatus::MissingDriver
                        }
                        Err(_) => StudyStatus::Unavailable,
                    }
                }
            };
            return Ok(format!(
                "simumonde-native-study-readiness-v1\t{}\t{kind}\t{kind}\t{}\tno-model-executed\n",
                self.caps.provider,
                state.label(),
            ));
        }
        if let ScenarioDocument::CopdCourse(plan) = &document
            && plan.is_vertical()
        {
            use simumonde_pulse_api_probe::copd_course::PHASED_DRIVER;
            let (driver, required) = if plan.checkpoint_phase().is_some() {
                ("copd-course+copd-phased-roundtrip", PHASED_DRIVER)
            } else {
                ("copd-course+copd-roundtrip", "copd-roundtrip")
            };
            let state = match native {
                None => StudyStatus::Disabled,
                Some((binary, root)) => {
                    match Pulse440::from_local_install(Path::new(binary), Path::new(root))
                        .and_then(|provider| provider.inspect_study_drivers())
                    {
                        Ok(info) if info.advertises("copd-course") && info.advertises(required) => {
                            StudyStatus::Verified
                        }
                        Ok(_) => StudyStatus::MissingDriver,
                        Err(_) => StudyStatus::Unavailable,
                    }
                }
            };
            return Ok(format!(
                "simumonde-native-study-readiness-v1\t{}\t{kind}\t{driver}\t{}\tno-model-executed\n",
                self.caps.provider,
                state.label()
            ));
        }
        let (driver, showcase) = study_need(&document, kind).ok_or("unsupported-request")?;
        let state = self
            .installed_study_status(native, driver, showcase)
            .label();
        Ok(format!(
            "simumonde-native-study-readiness-v1\t{}\t{kind}\t{driver}\t{state}\tno-model-executed\n",
            self.caps.provider
        ))
    }

    // A native binary can have the correct engine revision but lack a
    // requested shared driver. Verify both binaries before either runs.
    fn require_shared_study_driver(
        &self,
        native: (&str, &str),
        bytes: &[u8],
    ) -> Result<(), &'static str> {
        let data = lower_experiment(bytes).map_err(stream_error)?;
        let document =
            ScenarioDocument::parse(&data).map_err(|e| stream_error(RequestError::Format(e)))?;
        let driver = match document {
            ScenarioDocument::QuietRespiratoryGrid(_) => {
                return match self.quiet_study_status(Some(native)) {
                    StudyStatus::Verified => Ok(()),
                    StudyStatus::MissingDriver => Err("native-driver-unavailable"),
                    _ => Err("native-failure"),
                };
            }
            ScenarioDocument::AsthmaGrid(_) => "asthma-grid",
            ScenarioDocument::ExerciseModelCourse(_) => "exercise-course",
            _ => return Ok(()),
        };
        self.require_installed_shared_driver(native, driver)
    }

    fn require_installed_shared_driver(
        &self,
        native: (&str, &str),
        driver: &str,
    ) -> Result<(), &'static str> {
        match self.installed_study_status(Some(native), driver, false) {
            StudyStatus::Verified => Ok(()),
            StudyStatus::MissingDriver => Err("native-driver-unavailable"),
            _ => Err("native-failure"),
        }
    }

    fn require_asthma_driver(
        &self,
        native: (&str, &str),
        document: &ScenarioDocument<'_>,
    ) -> Result<(), &'static str> {
        if matches!(document, ScenarioDocument::AsthmaGrid(_)) {
            return self.require_installed_shared_driver(native, "asthma-grid");
        }
        Ok(())
    }

    fn respond(&self, native: Option<(&str, &str)>, bytes: &[u8]) -> Result<String, &'static str> {
        let Self { biogears, caps } = *self;
        let provider_id = caps.provider;
        let input = lower_experiment(bytes).map_err(stream_error)?;
        let document =
            ScenarioDocument::parse(&input).map_err(|e| stream_error(RequestError::Format(e)))?;
        let kind = document.preflight(caps).map_err(stream_error)?;
        let Some((binary, root)) = native else {
            let mut receipt = format!(
                "simumonde-request-check-v1\t{provider_id}\t{kind}\tcontract-only\tnot-executed\n"
            );
            if let ScenarioDocument::AirwaySupportSet(plan) = &document {
                writeln!(
                    receipt,
                    "shared-reference\t{}\t{}\tno-care-settings\tboundary-observed-before-event",
                    plan.onset_ms(),
                    plan.support_ms()
                )
                .expect("writing to String is infallible");
                for id in plan.preset_ids() {
                    writeln!(receipt, "support-model\t{id}")
                        .expect("writing to String is infallible");
                }
                if plan.requires_upstream_showcase() {
                    receipt.push_str(
                        "requires\tmatching-native-build-with-pinned-upstream-showcase\n",
                    );
                }
                receipt.push_str("selected\tmodeled-blood-oxygen-saturation\tfraction\nselected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\ttidal-volume\tmL\n");
            }
            if let ScenarioDocument::AirwaySupportComparison(plan) = &document {
                writeln!(
                    receipt,
                    "support-model\t{}\t{}\t{}\tno-care-settings\tboundary-observed-before-event",
                    plan.preset_id(),
                    plan.onset_ms(),
                    plan.support_ms()
                )
                .expect("writing to String is infallible");
                if plan.requires_upstream_showcase() {
                    receipt.push_str(
                        "requires\tmatching-native-build-with-pinned-upstream-showcase\n",
                    );
                }
                receipt.push_str("selected\tmodeled-blood-oxygen-saturation\tfraction\nselected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\ttidal-volume\tmL\n");
            }
            if let ScenarioDocument::AirwayTransition(plan) = &document {
                writeln!(
                    receipt,
                    "event-model\t{}\t{}\tmodel-normalized\tboundary-observed-before-event",
                    plan.event().id(),
                    plan.onset_ms()
                )
                .expect("writing to String is infallible");
                receipt.push_str("selected\tmodeled-blood-oxygen-saturation\tfraction\nselected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\ttidal-volume\tmL\n");
            }
            if let ScenarioDocument::DigestiveIntakeSet(plan) = &document {
                receipt.push_str(
                    "required-native-driver\tdigestive-intake-pair\nreference\tno-input\n",
                );
                for (id, boundary, amount) in plan.declarations() {
                    writeln!(
                        receipt,
                        "intake-arm\t{id}\t{boundary}\t{amount}\tmL\tboundary-observed-before-input"
                    )
                    .unwrap();
                }
            }
            if let ScenarioDocument::DigestiveIntake(plan) = &document {
                let (model, time, amount) = plan.plan();
                let (field, unit, columns) = if plan.is_carbohydrate() {
                    (
                        "carbohydrate-plan",
                        "g",
                        "selected\tgastric-carbohydrate\tg\nselected\tblood-glucose\tmg/dL\n",
                    )
                } else {
                    ("intake-plan", "mL", "selected\tstomach-water\tmL\n")
                };
                writeln!(
                    receipt,
                    "{field}\t{model}\t{time}\t{amount}\t{unit}\tboundary-observed-before-input"
                )
                .unwrap();
                receipt.push_str("selected\tcore-temperature\tdegC\nselected\ttotal-fluid\tL\nselected\theart-rate\tper-min\nselected\tglomerular-filtration\tmL/min\nselected\turine-production\tmL/min\n");
                receipt.push_str(columns);
            }
            if let ScenarioDocument::ExerciseCourse(plan)
            | ScenarioDocument::ExerciseModelCourse(plan) = &document
            {
                let (start, stop, level) = plan.command();
                writeln!(receipt, "exercise-window\t{start}\t{stop}\t{level}\tmodel-normalized\tboundary-observed-before-control").unwrap();
                receipt.push_str("selected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\tmean-arterial-pressure\tmmHg\n");
            }
            if let ScenarioDocument::AmbientCourse(plan) = &document {
                let (onset, return_at, delta) = plan.window();
                writeln!(receipt,"ambient-window\t{onset}\t{return_at}\t{delta}\tdegC\tsample-before-ambient-change").unwrap();
                receipt.push_str("required-native-driver\tambient-course\nreference\tindependent-native-ambient-unchanged\nselected\tambient-temperature\tdegC\nselected\tcore-temperature\tdegC\nselected\tskin-temperature\tdegC\nselected\tconvective-heat-loss\tW\n");
            }
            if let ScenarioDocument::InhaledExposure(plan) = &document {
                writeln!(
                    receipt,
                    "fixture-boundary\t{}\tsample-before-fixture",
                    plan.onset_ms()
                )
                .unwrap();
                receipt.push_str("required-native-driver\tinhaled-exposure\nrequires\tmatching-native-build-with-pinned-upstream-showcase\nselected\tplasma-concentration\tug/L\nselected\tmass-in-blood\tug\nselected\tmass-in-tissue\tug\nunavailable\tnot-zero\n");
            }
            if let ScenarioDocument::FibrosisSupportRestore(plan) = &document {
                let (coefficient, onset, cut) = plan.parameters();
                writeln!(
                    receipt,
                    "initial-fibrosis\t{coefficient}\tmodel-coefficient-not-clinical-stage"
                )
                .unwrap();
                let scope = if plan.separate_processes() {
                    "private-native-process-pipe"
                } else {
                    "native-memory-only"
                };
                writeln!(
                    receipt,
                    "checkpoint-audit\t{onset}\t{cut}\t{scope}\tno-state-export"
                )
                .unwrap();
                writeln!(receipt, "required-native-driver\t{}", plan.driver()).unwrap();
                receipt.push_str(
                    "comparison\tcontinuous-versus-restored\tno-tolerance-or-equivalence-assumed\n",
                );
            }
            if let ScenarioDocument::FibrosisSupport(plan) = &document {
                use simumonde_pulse_api_probe::fibrosis_support::{BOUNDARY, PRESETS, SIGNALS};
                let (coefficient, onset) = plan.parameters();
                writeln!(
                    receipt,
                    "initial-fibrosis\t{coefficient}\tmodel-coefficient-not-clinical-stage"
                )
                .unwrap();
                writeln!(receipt, "support-boundary\t{onset}\t{BOUNDARY}").unwrap();
                receipt.push_str("required-native-driver\tfibrosis-support\nrequires\tmatching-native-build-with-pinned-upstream-showcase\n");
                for arm in PRESETS {
                    writeln!(receipt, "comparison-arm\t{arm}").unwrap();
                }
                for (id, unit) in SIGNALS {
                    writeln!(receipt, "selected\t{id}\t{unit}").unwrap();
                }
            }
            if let ScenarioDocument::FictionalFactorial(plan) = &document {
                let mode = plan.factor();
                let (at, magnitude) = plan.primary();
                writeln!(
                    receipt,
                    "primary-factor\t{}\t{at}\t{magnitude}\tmodel-only",
                    mode.label()
                )
                .unwrap();
                writeln!(
                    receipt,
                    "fixed-virtual-support\t{}\tno-dose-or-device-input",
                    plan.support_ms()
                )
                .unwrap();
                if let Some(stop) = plan.withdrawal_ms() {
                    writeln!(
                        receipt,
                        "primary-withdrawal\t{stop}\tsupport-command-not-withdrawn"
                    )
                    .unwrap();
                }
                receipt.push_str("required-native-driver\tfictional-native-timeline\ncomparison\tfour-independent-arms\twithin-model-only\n");
                for arm in mode.arms() {
                    writeln!(receipt, "comparison-arm\t{arm}").unwrap();
                }
            }
            if let ScenarioDocument::FictionalTimeline(plan) = &document {
                writeln!(
                    receipt,
                    "initial-fibrosis\t{}\tmodel-coefficient-not-clinical-stage",
                    plan.condition()
                )
                .unwrap();
                receipt.push_str("required-native-driver\tfictional-native-timeline\nreference\tindependent-native-no-command\ncommand-policy\tsample-before-command\tno-dose-or-device-input\ncomparison\tmixed-program-not-isolated-effect\n");
                for change in plan.commands() {
                    writeln!(
                        receipt,
                        "scheduled-command\t{}\t{}\t{}",
                        change.at_ms,
                        change.control.id(),
                        change.control.value_token()
                    )
                    .unwrap();
                }
            }
            if let ScenarioDocument::WorkloadSupport(plan) = &document {
                let (condition, onset, support, stop, level) = plan.parameters();
                writeln!(receipt, "workload-support-window\t{condition}\t{onset}\t{support}\t{stop}\t{level}\tsample-before-action").unwrap();
                receipt.push_str("required-native-driver\tfibrosis-workload-support\nreference\tindependent-same-exercise-no-support\nfixed-action\tvirtual-support-preset\tno-dose-or-device-input\nexercise-withdrawal\tdoes-not-withdraw-support\nexternal-cohort-comparison\tnot-qualified\texternal-mechanical-workload-not-established\n");
            }
            if let ScenarioDocument::FibrosisExercise(plan) = &document {
                let (coefficient, onset, withdrawal, level) = plan.parameters();
                writeln!(
                    receipt,
                    "initial-fibrosis\t{coefficient}\tmodel-coefficient-not-clinical-stage"
                )
                .unwrap();
                writeln!(
                    receipt,
                    "exercise-window\t{onset}\t{withdrawal}\t{level}\tsample-before-action"
                )
                .unwrap();
                writeln!(receipt, "required-native-driver\t{}", plan.driver()).unwrap();
                receipt.push_str("reference\tindependent-rest-per-condition\nselected\toxygen-saturation\tfraction\nselected\tarterial-oxygen-partial-pressure\tmmHg\nselected\tvenous-oxygen-partial-pressure\tmmHg\nselected\tarterial-carbon-dioxide-partial-pressure\tmmHg\nselected\tcardiac-output\tL/min\nselected\tpulmonary-ventilation\tL/min\n");
                if plan.workload() {
                    receipt.push_str("selected\tcommanded-exercise\tfraction\nselected\trealized-work-rate\tfraction-of-model-max\nselected\tachieved-exercise\toptional-fraction-of-command\nselected\tmetabolic-power\tW\nexternal-cohort-comparison\tnot-qualified\texternal-mechanical-workload-not-established\n");
                }
            }
            if let ScenarioDocument::RhythmTransition(plan) = &document {
                use simumonde_pulse_api_probe::rhythm_transition::{DRIVER, SIGNALS};
                let (onset, reset) = plan.window();
                writeln!(receipt, "required-native-driver\t{DRIVER}").unwrap();
                writeln!(receipt, "rhythm-commands\t{onset}\tsinus-tachycardia\t{reset}\tnormal-sinus\tsample-before-action").unwrap();
                receipt.push_str("reference\tindependent-native-no-command\ninterpretation\tcommands-are-not-observations\tno-ecg-or-treatment\n");
                for (id, unit) in SIGNALS {
                    writeln!(receipt, "selected\t{id}\t{unit}").unwrap();
                }
            }
            if let ScenarioDocument::ShuntCourse(plan) = &document {
                let (onset, withdrawal, coefficient) = plan.window();
                writeln!(receipt,"shunt-window\t{onset}\t{withdrawal}\t{coefficient}\tmodel-coefficient-not-shunt-fraction").unwrap();
                receipt.push_str("required-native-driver\tshunt-course\nreference\tindependent-native-no-event\nselected\toxygen-saturation\tfraction\nselected\tarterial-oxygen-partial-pressure\tmmHg\nselected\tvenous-oxygen-partial-pressure\tmmHg\nselected\tarterial-carbon-dioxide-partial-pressure\tmmHg\nselected\tcardiac-output\tL/min\n");
            }
            if let ScenarioDocument::CardioRenal(plan) = &document {
                let (onset, stop, effort) = plan.window();
                let [lung, left, right] = plan.coefficients();
                writeln!(receipt, "initial-model\t{lung}\t{left}\t{right}").unwrap();
                writeln!(
                    receipt,
                    "exercise-window\t{onset}\t{stop}\t{effort}\tsample-before-exercise-command"
                )
                .unwrap();
                receipt.push_str("clock\tmatched-elapsed-not-identical-initial-state\n");
                receipt.push_str("renal-output-scope\tnative-signed-path-and-average-diagnostics-not-observed-kidney-function\n");
                if let Some(at) = plan.preset_at() {
                    writeln!(
                        receipt,
                        "virtual-preset\t{at}\tfixed-model-only-no-care-settings"
                    )
                    .unwrap();
                }
                if let Some(selected) = plan.projection() {
                    writeln!(receipt, "projection\trequest-selected\t{}", selected.len()).unwrap();
                }
                for (_, id, unit) in plan.selected_signals() {
                    writeln!(receipt, "selected\t{id}\t{unit}").unwrap();
                }
            }
            if let ScenarioDocument::AsthmaGrid(plan) = &document {
                let (onset, withdrawal, coefficient) = plan.window();
                writeln!(
                    receipt,
                    "asthma-window\t{onset}\t{withdrawal}\t{coefficient}\tsample-before-action"
                )
                .unwrap();
                receipt.push_str("required-native-driver\tasthma-grid\nreference\tindependent-same-provider-no-event\nselected\toxygen-saturation\tfraction\nselected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\ttidal-volume\tmL\n");
            }
            if let ScenarioDocument::CopdSupport(plan) = &document {
                use simumonde_pulse_api_probe::copd_support::{
                    PRESETS, WINDOW_DRIVER, WINDOW_PRESETS,
                };
                let presets = if let Some(off) = plan.withdrawal_ms() {
                    writeln!(
                        receipt,
                        "boundaries\t{}\t{}\t{off}\tobserved-before-actions",
                        plan.exacerbation_ms(),
                        plan.support_ms()
                    )
                    .unwrap();
                    writeln!(receipt, "required-native-driver\t{WINDOW_DRIVER}\nrequires\tmatching-native-build-no-showcase").unwrap();
                    WINDOW_PRESETS
                } else {
                    writeln!(
                        receipt,
                        "boundaries\t{}\t{}\tobserved-before-actions",
                        plan.exacerbation_ms(),
                        plan.support_ms()
                    )
                    .unwrap();
                    receipt.push_str("required-native-driver\tcopd-support-comparison\nrequires\tmatching-native-build-with-pinned-upstream-showcase\n");
                    PRESETS
                };
                for preset in presets {
                    writeln!(receipt, "support-model\t{preset}").unwrap();
                }
                receipt.push_str("selected\toxygen-saturation\tfraction\n");
            }
            if let ScenarioDocument::CopdCourse(plan) = &document {
                writeln!(
                    receipt,
                    "event-boundary\t{}\tsample-before-exacerbation",
                    plan.onset_ms()
                )
                .unwrap();
                if let Some(at) = plan.checkpoint_ms() {
                    writeln!(
                        receipt,
                        "checkpoint-boundary\t{at}\tnative-memory-only\tno-state-export"
                    )
                    .unwrap();
                    if plan.is_vertical() {
                        let required = if let Some(phase) = plan.checkpoint_phase() {
                            writeln!(receipt, "checkpoint-phase\t{phase}").unwrap();
                            simumonde_pulse_api_probe::copd_course::PHASED_DRIVER
                        } else {
                            "copd-roundtrip"
                        };
                        writeln!(receipt, "required-native-driver\tcopd-course\nrequired-native-driver\t{required}\nreference\tindependent-same-provider-no-event\ncheckpoint-claim\tobservations-only").unwrap();
                    } else {
                        receipt.push_str(
                            "required-native-driver\tcopd-roundtrip\nreference\tcontinuous-event-arm\n",
                        );
                    }
                } else {
                    receipt.push_str("required-native-driver\tcopd-course\nreference\tinitial-condition-no-exacerbation\n");
                }
                receipt.push_str("selected\theart-rate\tper-min\nselected\trespiratory-rate\tper-min\nselected\ttidal-volume\tmL\nselected\texpiratory-resistance\tcmH2O.s/L\n");
            }
            if let ScenarioDocument::FluidCourse(plan) = &document {
                writeln!(
                    receipt,
                    "fluid-model\t{}\tinitial-state-only\tno-runtime-actions",
                    plan.model_id()
                )
                .expect("writing to String is infallible");
                receipt.push_str("selected\tcore-temperature\tdegC\nselected\ttotal-fluid\tL\nselected\theart-rate\tper-min\n");
                if plan.includes_renal_rates() {
                    receipt.push_str("selected\tglomerular-filtration\tmL/min\nselected\turine-production\tmL/min\n");
                }
                if let Some((left, right)) = plan.stenosis_parameters() {
                    writeln!(
                        receipt,
                        "renal-model-parameters\t{left}\t{right}\tmodel-normalized"
                    )
                    .expect("writing to String is infallible");
                    receipt.push_str("selected\trenal-blood-flow\tmL/min\n");
                }
            }
            if let ScenarioDocument::Observations(s) = &document {
                for signal in s.selection().selected() {
                    writeln!(receipt, "selected\t{}\t{}", signal.id(), signal.unit())
                        .expect("writing to String is infallible");
                }
            }
            if let ScenarioDocument::QuietRespiratoryGrid(plan) = &document {
                writeln!(
                    receipt,
                    "quiet-grid\t{}\tposture-unspecified\tno-runtime-actions",
                    plan.sample_offsets().len()
                )
                .expect("writing to String is infallible");
                receipt.push_str(concat!(
                    "requires\tmatching-native-quiet-grid-driver\n",
                    "selected\tnative-clock\ts\nselected\trespiratory-rate\tper-min\n",
                    "selected\ttidal-volume\tmL\nselected\tnative-derived-ventilation\tL/min\n",
                ));
            }
            if let ScenarioDocument::RespiratoryBaseline(request) = &document {
                let model = if request.condition.is_some() {
                    RESPIRATORY_MODEL
                } else {
                    "plain"
                };
                append_respiratory_contract(&mut receipt, model, request.condition.is_some());
            }
            if matches!(
                document,
                ScenarioDocument::RespiratoryControls(_)
                    | ScenarioDocument::RespiratoryComparison(_)
            ) {
                append_respiratory_contract(&mut receipt, RESPIRATORY_MODEL, true);
                receipt.push_str("control\texercise\tmodel-normalized\t0\t0.3\n");
            }
            return Ok(receipt);
        };
        self.require_asthma_driver((binary, root), &document)?;
        match document {
            ScenarioDocument::Basic(s) => {
                let provider = configure(biogears, binary, root).map_err(|_| "native-failure")?;
                provider.inspect_native().map_err(|_| "native-failure")?;
                let trace = provider
                    .simulate(s.request())
                    .map_err(|_| "native-failure")?;
                Ok(format!("{}\n", row(caps.provider, trace)))
            }
            ScenarioDocument::Observations(s) => {
                observations_body(biogears, binary, root, s.request(), s.selection())
                    .map_err(|_| "native-failure")
            }
            ScenarioDocument::QuietRespiratoryGrid(request) => {
                quiet_grid_body(biogears, Path::new(binary), Path::new(root), &request)
                    .map_err(|_| "native-failure")
            }
            ScenarioDocument::RespiratoryBaseline(request) => {
                respiratory_baseline_body(binary, root, request).map_err(|_| "native-failure")
            }
            ScenarioDocument::RespiratoryComparison(request) => {
                respiratory_comparison_body(binary, root, &request).map_err(|_| "native-failure")
            }
            ScenarioDocument::RespiratoryControls(plan) => {
                respiratory_controls_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::DigestiveIntakeSet(plan) => {
                digestive_intake_set_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::DigestiveIntake(plan) => {
                digestive_intake_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::AmbientCourse(plan) => {
                ambient_course_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::InhaledExposure(plan) => {
                inhaled_exposure_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::FibrosisSupportRestore(plan) => {
                fibrosis_support_restore_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::FibrosisSupport(plan) => {
                fibrosis_support_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::FictionalFactorial(plan) => {
                factorial_local::run_configured(Path::new(binary), Path::new(root), &plan).map_err(
                    |error| match error {
                        "native-factorial-driver-unavailable" => "native-driver-unavailable",
                        _ => "native-failure",
                    },
                )
            }
            ScenarioDocument::FictionalTimeline(plan) => {
                fictional_timeline_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::WorkloadSupport(plan) => {
                workload_support_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::FibrosisExercise(plan) => {
                fibrosis_exercise_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::RhythmTransition(plan) => {
                rhythm_transition_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::ShuntCourse(plan) => {
                shunt_course_body(binary, root, &plan).map_err(|_| "native-failure")
            }
            ScenarioDocument::CardioRenal(plan) => {
                cardio_renal_local::run_study(Path::new(binary), Path::new(root), &plan)
                    .map_err(|_| "native-failure")
            }
            ScenarioDocument::AsthmaGrid(plan) => {
                asthma_grid_body(binary, root, &plan, biogears).map_err(|_| "native-failure")
            }
            ScenarioDocument::CopdSupport(plan) => {
                copd_support_body(binary, root, &plan).map_err(|error| {
                    if plan.withdrawal_ms().is_some() {
                        error.code()
                    } else {
                        "native-failure"
                    }
                })
            }
            ScenarioDocument::CopdCourse(plan) => {
                let result = if plan.is_vertical() {
                    copd_vertical_body(binary, root, &plan)
                } else if plan.checkpoint_ms().is_some() {
                    copd_roundtrip_body(binary, root, &plan)
                } else {
                    copd_course_body(binary, root, &plan)
                };
                result.map_err(|_| "native-failure")
            }
            ScenarioDocument::ExerciseCourse(request) => {
                exercise_course_body(binary, root, &request, true, false)
                    .map_err(|_| "native-failure")
            }
            ScenarioDocument::ExerciseModelCourse(request) => {
                exercise_course_body(binary, root, &request, biogears, true)
                    .map_err(|_| "native-failure")
            }
            ScenarioDocument::FluidCourse(request) => {
                fluid_course_body(binary, root, &request).map_err(|_| "native-failure")
            }
            ScenarioDocument::AirwaySupportSet(request) => {
                airway_support_set_body(binary, root, &request).map_err(|_| "native-failure")
            }
            ScenarioDocument::AirwaySupportComparison(request) => {
                airway_support_body(binary, root, &request).map_err(|_| "native-failure")
            }
            ScenarioDocument::AirwayTransition(request) => {
                airway_transition_body(binary, root, &request).map_err(|_| "native-failure")
            }
            ScenarioDocument::StartingCondition(s) => {
                condition_baseline_body(biogears, binary, root, s.request())
                    .map_err(|_| "native-failure")
            }
            ScenarioDocument::ConditionedProgram(s) => {
                let request = s
                    .request()
                    .map_err(|e| stream_error(RequestError::Format(e)))?;
                conditioned_body(biogears, binary, root, request).map_err(|_| "native-failure")
            }
            ScenarioDocument::ControlAudit(s) => {
                let request = s
                    .request()
                    .map_err(|e| stream_error(RequestError::Format(e)))?;
                let provider = configure(biogears, binary, root).map_err(|_| "native-failure")?;
                let info = provider.inspect_native().map_err(|_| "native-failure")?;
                let trace = provider
                    .audit_conditioned_program(request)
                    .map_err(|_| "native-failure")?;
                if trace.native_revision != info.revision {
                    return Err("native-failure");
                }
                let mut body = format!(
                    "simumonde-conditioned-control-audit-v1\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\tobservation-before-boundary-control\n",
                    info.provider,
                    info.version,
                    info.revision,
                    request.initial_condition.kind.id(),
                    request.initial_condition.model_parameter,
                    request.program.channel(),
                    trace.observations.len(),
                    trace.accepted.len(),
                );
                for (&offset, observation) in [0]
                    .iter()
                    .chain(request.program.samples().offsets_ms())
                    .zip(trace.observations)
                {
                    writeln!(
                        body,
                        "sample\t{offset}\t{}\t{}\t{}",
                        observation.simulation_seconds,
                        observation.heart_rate_per_min,
                        observation.breaths_per_min
                    )
                    .expect("writing to String is infallible");
                }
                for event in trace.accepted {
                    writeln!(
                        body,
                        "accepted-control\t{}\t{}\t{}",
                        event.offset_ms, event.normalized_level, event.native_clock_seconds
                    )
                    .expect("writing to String is infallible");
                }
                Ok(body)
            }
            ScenarioDocument::Witness(s) => {
                let request = s
                    .program
                    .request()
                    .map_err(|e| stream_error(RequestError::Format(e)))?;
                let provider = configure(biogears, binary, root).map_err(|_| "native-failure")?;
                let identity = provider.inspect_native().map_err(|_| "native-failure")?;
                let failed = |error| match error {
                    WitnessRequestError::Source(e) => stream_error(RequestError::Format(e)),
                    WitnessRequestError::Native(_) => "native-failure",
                    WitnessRequestError::Witness(_) => "witness-conflict",
                };
                match s.operation {
                    WitnessOperation::Capture { count } => {
                        let witness = capture_prefix(provider.as_ref(), &identity, request, count)
                            .map_err(failed)?;
                        witness.encode().map_err(|_| "witness-conflict")
                    }
                    WitnessOperation::Recompute(witness) => {
                        let suffix =
                            recompute_suffix(provider.as_ref(), &identity, request, &witness)
                                .map_err(failed)?;
                        let mut body = String::new();
                        for (elapsed, observation) in suffix {
                            writeln!(body,
                                "simumonde-conditioned-program-suffix-v1\t{}\t{}\t{elapsed}\t{:.9}\t{:.9}\t{:.9}",
                                identity.provider, request.initial_condition.kind.id(),
                                observation.simulation_seconds, observation.heart_rate_per_min,
                                observation.breaths_per_min
                            ).expect("writing to String is infallible");
                        }
                        Ok(body)
                    }
                }
            }
            ScenarioDocument::Warm(s) => {
                let provider = configure(biogears, binary, root).map_err(|_| "native-failure")?;
                let info = provider.inspect_native().map_err(|_| "native-failure")?;
                let trace = provider
                    .execute_warm_plan(s.plan())
                    .map_err(|_| "native-failure")?;
                if trace.native_revision != info.revision {
                    return Err("native-failure");
                }
                let mut body = format!(
                    "simumonde-warm-session-result-v1\t{}\t{}\t{}\t{}\t{}\tsession-ends-after-plan\n",
                    info.provider,
                    info.version,
                    info.revision,
                    trace.starting_clock_seconds,
                    trace.steps.len()
                );
                for step in trace.steps {
                    writeln!(
                        body,
                        "step\t{}\t{}\t{}\t{}\t{}\t{}",
                        step.end_ms,
                        step.normalized_level,
                        step.observation.simulation_seconds,
                        step.observation.heart_rate_per_min,
                        step.observation.breaths_per_min,
                        step.apply_and_advance_us
                    )
                    .expect("writing to String is infallible");
                }
                Ok(body)
            }
            ScenarioDocument::Comparison(s) => {
                let [r, a] = s
                    .requests()
                    .map_err(|e| stream_error(RequestError::Format(e)))?;
                let pair =
                    ConditionedComparison::new(r, a, caps).map_err(|_| "unsupported-request")?;
                let provider = configure(biogears, binary, root).map_err(|_| "native-failure")?;
                let info = provider.inspect_native().map_err(|_| "native-failure")?;
                let rows = pair.run(provider.as_ref()).map_err(|_| "native-failure")?;
                let mut body = String::new();
                writeln!(
                    body,
                    "simumonde-comparison-v1\t{}\t{}\t{}\t{}\t{}\tobserved-prefix-exact",
                    info.provider,
                    info.version,
                    info.revision,
                    pair.boundary_ms(),
                    rows.len()
                )
                .expect("writing to String is infallible");
                for row in rows {
                    let a = row.reference;
                    let b = row.alternate;
                    writeln!(
                        body,
                        "pair\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        row.offset_ms,
                        a.simulation_seconds,
                        a.heart_rate_per_min,
                        a.breaths_per_min,
                        b.simulation_seconds,
                        b.heart_rate_per_min,
                        b.breaths_per_min
                    )
                    .expect("writing to String is infallible");
                }
                Ok(body)
            }
        }
    }
}

fn digestive_intake_set_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::intake_course::IntakeSet,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .run_digestive_intake_set(plan)
        .map_err(|e| format!("{e:?}"))?;
    let mut body = format!(
        "simumonde-api-digestive-intake-set-v1\tpulse-4.4.0\t{}\t{}\t{}\tboundary-observed-before-input\tclinical-use-unsupported\n",
        trace.revision,
        trace.arms.len(),
        trace.reference.len()
    );
    body.push_str("reference\tno-input\n");
    write_intake_rows(&mut body, "reference", trace.reference);
    for arm in trace.arms {
        writeln!(
            body,
            "intake-arm\t{}\t{}\t{}\tmL",
            arm.id, arm.boundary_ms, arm.amount_ml
        )
        .unwrap();
        write_intake_rows(&mut body, &arm.id, arm.rows);
    }
    Ok(body)
}

fn write_intake_rows(
    body: &mut String,
    arm: &str,
    rows: Vec<simumonde_pulse_api_probe::intake_course::Row>,
) {
    for row in rows {
        write!(
            body,
            "observation\t{arm}\t{}\t{}",
            row.offset_ms, row.native_clock_s
        )
        .unwrap();
        for value in row.values {
            write!(body, "\t{value}").unwrap();
        }
        if let Some(glucose) = row.blood_glucose_mg_dl {
            write!(body, "\t{glucose}").unwrap();
        }
        body.push('\n');
    }
}

fn digestive_intake_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::intake_course::Intake,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .run_digestive_intake(plan)
        .map_err(|e| format!("{e:?}"))?;
    let (model, boundary, amount) = plan.plan();
    let (schema, arm) = if plan.is_carbohydrate() {
        ("simumonde-api-carbohydrate-course-v1", "carbohydrate-input")
    } else {
        ("simumonde-api-digestive-intake-v1", "water-input")
    };
    let mut body = format!(
        "{schema}\tpulse-4.4.0\t{}\t{model}\t{boundary}\t{amount}\tboundary-observed-before-input\tclinical-use-unsupported\n",
        trace.revision
    );
    write_intake_rows(&mut body, "reference", trace.reference);
    write_intake_rows(&mut body, arm, trace.intake);
    Ok(body)
}

fn copd_course_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::copd_course::Course,
) -> Result<String, String> {
    use simumonde_pulse_api_probe::copd_course::BOUNDARY;
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .run_copd_course(plan)
        .map_err(|e| format!("{e:?}"))?;
    let mut body = format!(
        "simumonde-api-copd-course-v1\tpulse-4.4.0\t{}\t{}\t{}\t{BOUNDARY}\tclinical-use-unsupported\n",
        trace.revision,
        plan.onset_ms(),
        trace.step_ms
    );
    let (a, b) = plan.shapes();
    writeln!(
        body,
        "initial-shape\t{}\t{}\t{}\tmodel-normalized",
        a[0], a[1], a[2]
    )
    .unwrap();
    writeln!(
        body,
        "exacerbated-shape\t{}\t{}\t{}\tmodel-normalized",
        b[0], b[1], b[2]
    )
    .unwrap();
    body.push_str("columns\theart-rate:per-min\trespiratory-rate:per-min\ttidal-volume:mL\texpiratory-resistance:cmH2O.s/L\n");
    for (arm, rows) in [
        ("reference", trace.reference),
        ("exacerbation", trace.exacerbation),
    ] {
        for row in rows {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.offset_ms, row.native_clock_s
            )
            .unwrap();
            for v in row.values {
                write!(body, "\t{v}").unwrap();
            }
            body.push('\n');
        }
    }
    Ok(body)
}

fn ambient_course_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::ambient_course::Plan,
) -> Result<String, String> {
    let report = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|native| native.run_ambient_course(plan))
        .map_err(|e| format!("{e:?}"))?;
    let (onset, return_at, delta) = plan.window();
    let mut body = format!(
        "simumonde-api-ambient-course-v1\tpulse-4.4.0\t{}\t{onset}\t{return_at}\t{delta}\t{}\trestored-ambient-only\tclinical-use-unsupported\n",
        report.revision, report.native_step_ms
    );
    body.push_str("columns\tambient-temperature:degC\tcore-temperature:degC\tskin-temperature:degC\tconvective-heat-loss:W\n");
    for (arm, rows) in [
        ("reference", report.reference),
        ("ambient-stimulus", report.stimulus),
    ] {
        for row in rows {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.at_ms, row.native_clock_s
            )
            .unwrap();
            for signal in row.signals {
                write!(body, "\t{signal}").unwrap();
            }
            body.push('\n');
        }
    }
    Ok(body)
}

fn inhaled_exposure_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::inhaled_exposure::Plan,
) -> Result<String, String> {
    use simumonde_pulse_api_probe::inhaled_exposure::{BOUNDARY, COMPOUND};
    let report = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|native| native.run_inhaled_exposure(plan))
        .map_err(|e| format!("{e:?}"))?;
    let mut body = format!(
        "simumonde-api-inhaled-exposure-v1\tpulse-4.4.0\t{}\t{COMPOUND}\t{}\t{}\t{BOUNDARY}\tno-dosing-input\tclinical-use-unsupported\n",
        report.revision,
        plan.onset_ms(),
        report.step_ms
    );
    body.push_str(
        "columns\tplasma-concentration:ug/L\tmass-in-blood:ug\tmass-in-tissue:ug\tmissing=-\n",
    );
    for (arm, rows) in [("reference", report.reference), ("fixture", report.fixture)] {
        for row in rows {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.offset_ms, row.native_clock_s
            )
            .unwrap();
            for signal in row.values {
                if let Some(value) = signal {
                    write!(body, "\t{value}").unwrap();
                } else {
                    body.push_str("\t-");
                }
            }
            body.push('\n');
        }
    }
    Ok(body)
}

fn fibrosis_support_restore_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::fibrosis_support::RestorePlan,
) -> Result<String, String> {
    use simumonde_pulse_api_probe::fibrosis_support::SIGNALS;
    let audit = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|native| native.audit_fibrosis_support_restore(plan))
        .map_err(|e| format!("{e:?}"))?;
    let (coefficient, onset, cut) = plan.parameters();
    let (schema, scope) = if plan.separate_processes() {
        (
            "simumonde-api-fibrosis-process-restore-v1",
            "private-native-process-pipe",
        )
    } else {
        (
            "simumonde-api-fibrosis-support-restore-v1",
            "native-memory-only",
        )
    };
    let mut body = format!(
        "{schema}\tpulse-4.4.0\t{}\t{coefficient}\t{onset}\t{cut}\t{}\tclinical-use-unsupported\n",
        audit.revision, audit.step_ms,
    );
    writeln!(
        body,
        "checkpoint\t{cut}\t{}\t{scope}",
        audit.checkpoint_bytes
    )
    .unwrap();
    body.push_str("comparison\tcontinuous-versus-restored\tno-tolerance-or-equivalence-assumed\n");
    for ((signal, unit), difference) in std::iter::once(("native-clock", "s"))
        .chain(SIGNALS)
        .zip(std::iter::once(audit.clock).chain(audit.signals))
    {
        let first = difference
            .first_different_ms
            .map_or_else(|| "-".into(), |at| at.to_string());
        writeln!(
            body,
            "difference\t{signal}\t{unit}\t{}\t{first}",
            difference.max_absolute
        )
        .unwrap();
    }
    for (continuous, restored) in audit.pairs {
        for (arm, row) in [("continuous", continuous), ("restored", restored)] {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.offset_ms, row.native_clock_s
            )
            .unwrap();
            for signal in row.signals {
                write!(body, "\t{signal}").unwrap();
            }
            body.push('\n');
        }
    }
    Ok(body)
}

fn fibrosis_support_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::fibrosis_support::Plan,
) -> Result<String, String> {
    use simumonde_pulse_api_probe::fibrosis_support::{BOUNDARY, PRESETS, RECEIPTS, SIGNALS};
    let study = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|native| native.run_fibrosis_support(plan))
        .map_err(|e| format!("{e:?}"))?;
    let (coefficient, onset) = plan.parameters();
    let mut body = format!(
        "simumonde-api-fibrosis-support-v1\tpulse-4.4.0\t{}\t{coefficient}\t{onset}\t{}\t{BOUNDARY}\tclinical-use-unsupported\n",
        study.revision, study.step_ms,
    );
    body.push_str("columns");
    for (signal, unit) in SIGNALS {
        write!(body, "\t{signal}:{unit}").unwrap();
    }
    body.push('\n');
    for (i, rows) in study.arms.into_iter().enumerate() {
        let arm = PRESETS[i];
        writeln!(body, "arm\t{arm}\t{}", RECEIPTS[i]).unwrap();
        for row in rows {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.offset_ms, row.native_clock_s
            )
            .unwrap();
            for signal in row.signals {
                write!(body, "\t{signal}").unwrap();
            }
            body.push('\n');
        }
    }
    Ok(body)
}

fn fictional_timeline_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::fictional_timeline::Plan,
) -> Result<String, String> {
    use simumonde_pulse_api_probe::{
        fibrosis_exercise::Workload,
        fictional_timeline::{ARMS, BOUNDARY},
    };
    let study = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|native| native.run_fictional_timeline(plan))
        .map_err(|e| format!("{e:?}"))?;
    let mut body = format!(
        "simumonde-api-fictional-native-timeline-v1\tpulse-4.4.0\t{}\t{}\t{}\t{}\t{BOUNDARY}\tclinical-use-unsupported\n",
        study.revision,
        plan.condition(),
        study.step_ms,
        plan.commands().len(),
    );
    body.push_str("reference\tindependent-native-no-command\ncomparison\tmixed-program-not-isolated-effect\ncolumns\toxygen-saturation:fraction\tarterial-oxygen-partial-pressure:mmHg\tvenous-oxygen-partial-pressure:mmHg\tarterial-carbon-dioxide-partial-pressure:mmHg\tcardiac-output:L/min\tpulmonary-ventilation:L/min\tcommanded-exercise:fraction\trealized-work-rate:fraction-of-model-max\tachieved-exercise:optional-fraction-of-command\tmetabolic-power:W\n");
    for (arm, samples) in ARMS.into_iter().zip(study.arms) {
        let status = if arm == "commanded" {
            "accepted-by-model"
        } else {
            "reference-no-action"
        };
        for checked in samples {
            let row = checked.native;
            let at = row.at_ms;
            let work = Workload::checked(&row, checked.commanded_exercise > 0.0)
                .map_err(|e| format!("{e:?}"))?;
            write!(body, "observation\t{arm}\t{at}\t{}", row.native_clock_s).unwrap();
            for signal in &row.signals[..6] {
                write!(body, "\t{signal}").unwrap();
            }
            let achieved = work
                .achieved_fraction_of_command
                .map_or_else(|| "-".into(), |v| v.to_string());
            writeln!(
                body,
                "\t{}\t{}\t{achieved}\t{}",
                checked.commanded_exercise, work.realized_normalized, work.metabolic_power_w
            )
            .unwrap();
            if let Some(command) = plan.commands().iter().find(|c| c.at_ms == at) {
                writeln!(
                    body,
                    "command\t{arm}\t{at}\t{}\t{}\t{status}",
                    command.control.id(),
                    command.control.value_token()
                )
                .unwrap();
            }
        }
    }
    Ok(body)
}

fn workload_support_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::fibrosis_workload_support::Plan,
) -> Result<String, String> {
    use simumonde_pulse_api_probe::{fibrosis_exercise::Workload, fibrosis_workload_support::ARMS};
    let study = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|native| native.run_fibrosis_workload_support(plan))
        .map_err(|e| format!("{e:?}"))?;
    let (condition, onset, support, stop, level) = plan.parameters();
    let mut body = format!(
        "simumonde-api-fibrosis-workload-support-v1\tpulse-4.4.0\t{}\t{condition}\t{onset}\t{support}\t{stop}\t{level}\t{}\tsample-before-action\tclinical-use-unsupported\n",
        study.revision, study.step_ms,
    );
    body.push_str("reference\tindependent-same-exercise-no-support\nexercise-withdrawal\tdoes-not-withdraw-support\nexternal-cohort-comparison\tnot-qualified\texternal-mechanical-workload-not-established\ncolumns\toxygen-saturation:fraction\tarterial-oxygen-partial-pressure:mmHg\tvenous-oxygen-partial-pressure:mmHg\tarterial-carbon-dioxide-partial-pressure:mmHg\tcardiac-output:L/min\tpulmonary-ventilation:L/min\tcommanded-exercise:fraction\trealized-work-rate:fraction-of-model-max\tachieved-exercise:optional-fraction-of-command\tmetabolic-power:W\n");
    for (arm, samples) in ARMS.into_iter().zip(study.arms) {
        for row in samples {
            let at = row.at_ms;
            let active = onset < at && at <= stop;
            let work = Workload::checked(&row, active).map_err(|e| format!("{e:?}"))?;
            write!(body, "observation\t{arm}\t{at}\t{}", row.native_clock_s).unwrap();
            for signal in &row.signals[..6] {
                write!(body, "\t{signal}").unwrap();
            }
            let command = if active { level } else { 0.0 };
            let achieved = work
                .achieved_fraction_of_command
                .map_or_else(|| "-".into(), |v| v.to_string());
            writeln!(
                body,
                "\t{command}\t{}\t{achieved}\t{}",
                work.realized_normalized, work.metabolic_power_w
            )
            .unwrap();
        }
    }
    Ok(body)
}

fn fibrosis_exercise_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::fibrosis_exercise::Plan,
) -> Result<String, String> {
    let native = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    if plan.workload() {
        let study = native
            .run_fibrosis_workload(plan)
            .map_err(|e| format!("{e:?}"))?;
        return encode_fibrosis_exercise(study, plan, |line, row, active, level| {
            let workload =
                simumonde_pulse_api_probe::fibrosis_exercise::Workload::checked(row, active)
                    .map_err(|e| format!("{e:?}"))?;
            let command = if active { level } else { 0.0 };
            let achieved = workload
                .achieved_fraction_of_command
                .map_or_else(|| "-".into(), |x| x.to_string());
            write!(
                line,
                "\t{command}\t{}\t{achieved}\t{}",
                workload.realized_normalized, workload.metabolic_power_w
            )
            .unwrap();
            Ok(())
        });
    }
    let study = native
        .run_fibrosis_exercise(plan)
        .map_err(|e| format!("{e:?}"))?;
    encode_fibrosis_exercise(study, plan, |_, _, _, _| Ok(()))
}

fn encode_fibrosis_exercise<const N: usize>(
    study: simumonde_pulse_api_probe::fibrosis_exercise::Study<N>,
    plan: &simumonde_pulse_api_probe::fibrosis_exercise::Plan,
    mut extra: impl FnMut(
        &mut String,
        &simumonde_pulse_api_probe::asthma_grid::Row<N>,
        bool,
        f64,
    ) -> Result<(), String>,
) -> Result<String, String> {
    let (coefficient, onset, withdrawal, level) = plan.parameters();
    let schema = if plan.workload() {
        "simumonde-api-fibrosis-workload-v1"
    } else {
        "simumonde-api-fibrosis-exercise-v1"
    };
    let mut body = format!(
        "{schema}\tpulse-4.4.0\t{}\t{coefficient}\t{onset}\t{withdrawal}\t{level}\t{}\tsample-before-action\tclinical-use-unsupported\n",
        study.plain.revision, study.plain.native_step_ms,
    );
    body.push_str("columns\toxygen-saturation:fraction\tarterial-oxygen-partial-pressure:mmHg\tvenous-oxygen-partial-pressure:mmHg\tarterial-carbon-dioxide-partial-pressure:mmHg\tcardiac-output:L/min\tpulmonary-ventilation:L/min");
    if plan.workload() {
        body.push_str("\tcommanded-exercise:fraction\trealized-work-rate:fraction-of-model-max\tachieved-exercise:optional-fraction-of-command\tmetabolic-power:W\nexternal-cohort-comparison\tnot-qualified\texternal-mechanical-workload-not-established");
    }
    body.push('\n');
    for (arm, has_action, rows) in [
        ("plain-rest", false, study.plain.reference),
        ("plain-exercise", true, study.plain.asthma),
        ("fibrosis-rest", false, study.fibrosis.reference),
        ("fibrosis-exercise", true, study.fibrosis.asthma),
    ] {
        for row in rows {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.at_ms, row.native_clock_s
            )
            .unwrap();
            for signal in &row.signals[..6] {
                write!(body, "\t{signal}").unwrap();
            }
            extra(
                &mut body,
                &row,
                has_action && onset < row.at_ms && row.at_ms <= withdrawal,
                level,
            )?;
            body.push('\n');
        }
    }
    Ok(body)
}

fn rhythm_transition_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::rhythm_transition::Plan,
) -> Result<String, String> {
    use simumonde_pulse_api_probe::rhythm_transition::{SIGNALS, rhythm_label};
    let trace = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|native| native.run_rhythm_transition(plan))
        .map_err(|e| format!("{e:?}"))?;
    let (onset, reset) = plan.window();
    let mut body = format!(
        "simumonde-api-sinus-rhythm-transition-v1\tpulse-4.4.0\t{}\t{onset}\t{reset}\t{}\tsample-before-action\tclinical-use-unsupported\n",
        trace.revision, trace.native_step_ms,
    );
    writeln!(
        body,
        "commands\t{onset}\tsinus-tachycardia\t{reset}\tnormal-sinus\tno-ecg-or-treatment"
    )
    .unwrap();
    body.push_str("columns");
    for (id, unit) in SIGNALS {
        write!(body, "\t{id}:{unit}").unwrap();
    }
    body.push('\n');
    for (arm, samples) in [("reference", trace.reference), ("transition", trace.asthma)] {
        for row in samples {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.at_ms, row.native_clock_s
            )
            .unwrap();
            for signal in &row.signals[..6] {
                write!(body, "\t{signal}").unwrap();
            }
            writeln!(
                body,
                "\t{}",
                rhythm_label(row.signals[6]).map_err(|e| format!("{e:?}"))?
            )
            .unwrap();
        }
    }
    Ok(body)
}

fn shunt_course_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::shunt_course::Plan,
) -> Result<String, String> {
    let report = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .and_then(|native| native.run_shunt_course(plan))
        .map_err(|e| format!("{e:?}"))?;
    let (onset, withdrawal, coefficient) = plan.window();
    let mut body = format!(
        "simumonde-api-shunt-course-v1\tpulse-4.4.0\t{}\t{onset}\t{withdrawal}\t{coefficient}\t{}\tmodel-coefficient-not-shunt-fraction\tclinical-use-unsupported\n",
        report.revision, report.native_step_ms
    );
    body.push_str("columns\toxygen-saturation:fraction\tarterial-oxygen-partial-pressure:mmHg\tvenous-oxygen-partial-pressure:mmHg\tarterial-carbon-dioxide-partial-pressure:mmHg\tcardiac-output:L/min\n");
    for (arm, rows) in [
        ("reference", report.reference),
        ("shunt-event", report.asthma),
    ] {
        for row in rows {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.at_ms, row.native_clock_s
            )
            .unwrap();
            for signal in row.signals {
                write!(body, "\t{signal}").unwrap();
            }
            body.push('\n');
        }
    }
    Ok(body)
}

fn asthma_grid_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::asthma_grid::Plan,
    biogears: bool,
) -> Result<String, String> {
    let report = if biogears {
        BioGears820::from_local_install(Path::new(binary), Path::new(root))
            .and_then(|native| native.run_asthma_grid(plan))
    } else {
        Pulse440::from_local_install(Path::new(binary), Path::new(root))
            .and_then(|native| native.run_asthma_grid(plan))
    }
    .map_err(|e| format!("{e:?}"))?;
    let (onset, withdrawal, coefficient) = plan.window();
    let mut body = format!(
        "simumonde-api-asthma-grid-v1\t{}\t{}\t{onset}\t{withdrawal}\t{coefficient}\t{}\tno-model-mixing\tclinical-use-unsupported\n",
        report.provider, report.revision, report.native_step_ms
    );
    body.push_str("columns\toxygen-saturation:fraction\theart-rate:per-min\trespiratory-rate:per-min\ttidal-volume:mL\n");
    for (arm, rows) in [("reference", report.reference), ("asthma", report.asthma)] {
        for row in rows {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.at_ms, row.native_clock_s
            )
            .unwrap();
            for signal in row.signals {
                write!(body, "\t{signal}").unwrap();
            }
            body.push('\n');
        }
    }
    Ok(body)
}

fn copd_support_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::copd_support::Plan,
) -> Result<String, simumonde_pulse_api_probe::copd_support::WindowFailure> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))?;
    let result = provider.run_copd_support_classified(plan)?;
    Ok(render_copd_support_body(plan, result))
}

fn render_copd_support_body(
    plan: &simumonde_pulse_api_probe::copd_support::Plan,
    result: simumonde_pulse_api_probe::copd_support::Study,
) -> String {
    let mut body = if let Some(off) = plan.withdrawal_ms() {
        format!(
            "simumonde-api-copd-support-window-v1\tpulse-4.4.0\t{}\t{}\t{}\t{off}\t{}\tobserved-before-actions\tno-ranking\tclinical-use-unsupported\n",
            result.revision,
            plan.exacerbation_ms(),
            plan.support_ms(),
            result.step_ms,
        )
    } else {
        format!(
            "simumonde-api-copd-support-v1\tpulse-4.4.0\t{}\t{}\t{}\t{}\tno-ranking\tclinical-use-unsupported\n",
            result.revision,
            plan.exacerbation_ms(),
            plan.support_ms(),
            result.step_ms,
        )
    };
    body.push_str("columns\theart-rate:per-min\trespiratory-rate:per-min\ttidal-volume:mL\texpiratory-resistance:cmH2O.s/L\toxygen-saturation:fraction");
    if plan.withdrawal_ms().is_some() {
        body.push_str("\tmodel-selection:id");
    }
    body.push('\n');
    for arm in result.arms {
        writeln!(body, "branch\t{}\t{}", arm.preset, arm.witness).unwrap();
        for row in arm.rows {
            let native = row.physiology;
            write!(
                body,
                "observation\t{}\t{}\t{}",
                arm.preset, native.offset_ms, native.native_clock_s
            )
            .unwrap();
            for v in native.values {
                write!(body, "\t{v}").unwrap();
            }
            write!(body, "\t{}", row.oxygen_saturation_fraction).unwrap();
            if let Some(mode) = row.modeled_selection {
                write!(body, "\t{mode}").unwrap();
            }
            body.push('\n');
        }
    }
    body
}

fn stdio_parallel_window(args: Vec<std::ffi::OsString>) -> Result<(), &'static str> {
    let [binary, control, first, second] = args.as_slice() else {
        return Err("bad-invocation");
    };
    let bytes = read_request(std::io::stdin().lock()).map_err(stream_error)?;
    let input = lower_experiment(&bytes).map_err(stream_error)?;
    let document =
        ScenarioDocument::parse(&input).map_err(|e| stream_error(RequestError::Format(e)))?;
    document
        .preflight(Pulse440::declared_capabilities())
        .map_err(stream_error)?;
    let ScenarioDocument::CopdSupport(plan) = document else {
        return Err("unsupported-request");
    };
    if plan.withdrawal_ms().is_none() {
        return Err("unsupported-request");
    }
    let result = Pulse440::run_copd_support_parallel(
        Path::new(binary),
        [Path::new(control), Path::new(first), Path::new(second)],
        &plan,
    )
    .map_err(|error| error.code())?;
    print!("{}", render_copd_support_body(&plan, result));
    Ok(())
}

fn copd_roundtrip_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::copd_course::Course,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let audit = provider
        .run_copd_roundtrip(plan)
        .map_err(|e| format!("{e:?}"))?;
    let mut body = format!(
        "simumonde-api-copd-roundtrip-v1\tpulse-4.4.0\t{}\t{}\t{}\t{}\tmeasured-observations-only\tclinical-use-unsupported\n",
        audit.revision, audit.checkpoint_ms, audit.step_ms, audit.checkpoint_bytes
    );
    let clock = if audit.exact_clocks {
        "bit-exact-observed"
    } else {
        "differs"
    };
    let signals = if audit.exact_signals {
        "bit-exact-observed"
    } else {
        "differs"
    };
    writeln!(body, "agreement\tclock:{clock}\tsignals:{signals}").unwrap();
    let [heart, rate, volume, resistance] = audit.max_absolute_gap;
    body.push_str("columns\theart-rate:per-min\trespiratory-rate:per-min\ttidal-volume:mL\texpiratory-resistance:cmH2O.s/L\n");
    writeln!(
        body,
        "max-absolute-gap\t{heart}\t{rate}\t{volume}\t{resistance}"
    )
    .unwrap();
    for (arm, rows) in [
        ("continuous", audit.continuous),
        ("restored", audit.restored),
    ] {
        for row in rows {
            write!(
                body,
                "observation\t{arm}\t{}\t{}",
                row.offset_ms, row.native_clock_s
            )
            .unwrap();
            for v in row.values {
                write!(body, "\t{v}").unwrap();
            }
            body.push('\n');
        }
    }
    Ok(body)
}

fn exercise_course_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::exercise_course::Course,
    biogears: bool,
    model_course: bool,
) -> Result<String, String> {
    let path = Path::new(binary);
    let root = Path::new(root);
    let provider = if biogears {
        "biogears-8.2.0"
    } else {
        "pulse-4.4.0"
    };
    let trace = if biogears {
        BioGears820::from_local_install(path, root).and_then(|p| p.run_exercise_course(plan))
    } else {
        Pulse440::from_local_install(path, root).and_then(|p| p.run_pulse_exercise_course(plan))
    }
    .map_err(|e| format!("{e:?}"))?;
    let schema = if model_course {
        "simumonde-api-exercise-model-course-v1"
    } else {
        "simumonde-api-exercise-course-v1"
    };
    let (start, stop, level) = plan.command();
    let mut body = format!(
        "{schema}\t{provider}\t{}\t{start}\t{stop}\t{level}\t{}\t{}\tboundary-observed-before-control\tclinical-use-unsupported\n",
        trace.revision,
        trace.native_step_ms,
        trace.reference.len()
    );
    if model_course {
        body.push_str("comparison\twithin-provider-reference\tno-model-state-sharing\n");
        for (t, [heart, breath, pressure]) in
            simumonde_pulse_api_probe::exercise_course::model_differences(&trace)
        {
            writeln!(body, "model-difference\t{t}\t{heart}\t{breath}\t{pressure}").unwrap();
        }
    }
    for (arm, rows) in [("reference", trace.reference), ("exercise", trace.exercise)] {
        for row in rows {
            let [heart, breath, pressure] = row.values;
            writeln!(
                body,
                "observation\t{arm}\t{}\t{}\t{heart}\t{breath}\t{pressure}",
                row.offset_ms, row.native_clock_s
            )
            .unwrap();
        }
    }
    Ok(body)
}

fn fluid_course_body(
    binary: &str,
    root: &str,
    request: &simumonde_pulse_api_probe::fluid_course::Course,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .run_fluid_course(request)
        .map_err(|e| format!("{e:?}"))?;
    let scope = if request.stenosis_parameters().is_some() {
        "renal-stenosis"
    } else if request.includes_renal_rates() {
        "renal-course"
    } else {
        "fluid-course"
    };
    let mut body = format!(
        "simumonde-api-{scope}-v1\tpulse-4.4.0\t{}\t{}\t{}\tno-runtime-actions\tclinical-use-unsupported\n",
        trace.revision,
        request.model_id(),
        trace.rows.len(),
    );
    if let Some((left, right)) = request.stenosis_parameters() {
        writeln!(
            body,
            "renal-model-parameters\t{left}\t{right}\tmodel-normalized"
        )
        .expect("writing to String is infallible");
    }
    for row in trace.rows {
        write!(
            body,
            "observation\t{}\t{}\t{}\t{}\t{}",
            row.offset_ms,
            row.native_clock_s,
            row.core_temperature_c,
            row.total_fluid_l,
            row.heart_rate_per_min,
        )
        .expect("writing to String is infallible");
        if let Some(renal) = row.renal {
            write!(
                body,
                "\t{}\t{}",
                renal.glomerular_filtration_ml_per_min, renal.urine_production_ml_per_min
            )
            .expect("writing to String is infallible");
            if let Some(flow) = renal.renal_blood_flow_ml_per_min {
                write!(body, "\t{flow}").expect("writing to String is infallible");
            }
        }
        body.push('\n');
    }
    Ok(body)
}

fn airway_support_set_body(
    binary: &str,
    root: &str,
    request: &AirwaySupportSet,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let result = provider
        .run_airway_support_set(request)
        .map_err(|e| format!("{e:?}"))?;
    let mut body = format!(
        "simumonde-api-airway-support-set-v1\tpulse-4.4.0\t{}\t{}\t{}\t{}\t{}\tboundary-observed-before-event\tclinical-use-unsupported\n",
        result.revision,
        request.onset_ms(),
        request.support_ms(),
        result.reference.len(),
        result.variants.len(),
    );
    let row = |body: &mut String, arm, r: &AirwayObservation| {
        writeln!(
            body,
            "observation\t{arm}\t{}\t{}\t{}\t{}\t{}\t{}",
            r.offset_ms,
            r.native_clock_s,
            r.modeled_blood_oxygen_saturation,
            r.heart_rate_per_min,
            r.respiration_per_min,
            r.tidal_volume_ml,
        )
        .expect("writing to String is infallible");
    };
    for r in &result.reference {
        row(&mut body, "none", r);
    }
    for arm in result.variants {
        let first = arm
            .first_modeled_difference_ms
            .map_or("not-observed".to_owned(), |t| t.to_string());
        let witness = if arm.preset == "pulse-showcase-inhaled-training-v1" {
            "native-actuation-observed"
        } else {
            "native-action-acknowledged"
        };
        writeln!(
            body,
            "branch\t{}\t{}\t{first}\t{witness}",
            arm.preset, arm.shared_through_support_boundary
        )
        .expect("writing to String is infallible");
        for r in &arm.observations {
            row(&mut body, arm.preset, r);
        }
    }
    Ok(body)
}

fn airway_support_body(
    binary: &str,
    root: &str,
    request: &AirwaySupportComparison,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .run_airway_support_comparison(request)
        .map_err(|e| format!("{e:?}"))?;
    let mut body = format!(
        "simumonde-api-airway-support-comparison-v1\tpulse-4.4.0\t{}\t{}\t{}\t{}\t{}\t{}\tboundary-observed-before-event\tclinical-use-unsupported\n",
        trace.revision,
        request.preset_id(),
        request.onset_ms(),
        request.support_ms(),
        trace.pairs.len(),
        trace.shared_through_support_boundary
    );
    match trace.first_modeled_difference_ms {
        Some(time) => writeln!(body, "observation-difference\t{time}"),
        None => writeln!(body, "no-observation-difference"),
    }
    .expect("writing to String is infallible");
    if request.requires_upstream_showcase() {
        body.push_str("native-actuation-observed\tinhaled-training\n");
    }
    for [reference, support] in trace.pairs {
        writeln!(
            body,
            "pair\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            reference.offset_ms,
            reference.native_clock_s,
            reference.modeled_blood_oxygen_saturation,
            reference.heart_rate_per_min,
            reference.respiration_per_min,
            reference.tidal_volume_ml,
            support.modeled_blood_oxygen_saturation,
            support.heart_rate_per_min,
            support.respiration_per_min,
            support.tidal_volume_ml,
        )
        .expect("writing to String is infallible");
    }
    Ok(body)
}

fn airway_transition_body(binary: &str, root: &str, plan: &AirwayPlan) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .run_airway_transition(plan)
        .map_err(|e| format!("{e:?}"))?;
    let mut body = format!(
        "simumonde-api-airway-transition-v1\tpulse-4.4.0\t{}\t{}\t{}\t{}\t{}\t{}\tboundary-observed-before-event\tclinical-use-unsupported\n",
        trace.revision,
        plan.event().id(),
        plan.onset_ms(),
        plan.normalized_level(),
        trace.observations.len(),
        if trace.event_accepted {
            "event-accepted"
        } else {
            "no-event"
        }
    );
    for observation in trace.observations {
        writeln!(
            body,
            "observation\t{}\t{}\t{}\t{}\t{}\t{}",
            observation.offset_ms,
            observation.native_clock_s,
            observation.modeled_blood_oxygen_saturation,
            observation.heart_rate_per_min,
            observation.respiration_per_min,
            observation.tidal_volume_ml
        )
        .expect("writing to String is infallible");
    }
    Ok(body)
}

fn append_respiratory_contract(body: &mut String, model: &str, has_condition: bool) {
    writeln!(body, "selected-model\t{model}\tinitial-only")
        .expect("writing to String is infallible");
    if has_condition {
        let (minimum, maximum) = MODEL_PARAMETER_LIMITS;
        for name in RESPIRATORY_PARAMETERS {
            writeln!(
                body,
                "parameter\t{name}\tmodel-normalized\t{minimum}\t{maximum}"
            )
            .expect("writing to String is infallible");
        }
    }
    for (id, unit) in RESPIRATORY_OUTPUTS {
        writeln!(body, "selected\t{id}\t{unit}").expect("writing to String is infallible");
    }
}

fn respiratory_baseline_body(
    binary: &str,
    root: &str,
    request: RespiratoryBaselineRequest,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let observed = provider
        .run_respiratory_baseline(request)
        .map_err(|e| format!("{e:?}"))?;
    let model = if request.condition.is_some() {
        RESPIRATORY_MODEL
    } else {
        "plain"
    };
    let mut body = format!(
        "simumonde-api-respiratory-baseline-v1\tpulse-4.4.0\t{}\t{model}\t{}\tclinical-use-unsupported\n",
        observed.native_revision, request.duration_ms
    );
    for (label, row) in [("before", observed.before), ("after", observed.after)] {
        writeln!(
            body,
            "{label}\t{}\t{}\t{}\t{}",
            row.clock_seconds,
            row.respiration_per_min,
            row.tidal_volume_ml,
            row.pulmonary_ventilation_l_per_min
        )
        .expect("writing to String is infallible");
    }
    Ok(body)
}

fn respiratory_controls_body(
    binary: &str,
    root: &str,
    plan: &RespiratoryControlPlan,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .run_respiratory_controls(plan)
        .map_err(|e| format!("{e:?}"))?;
    let sample = |row: simumonde_pulse_api_probe::respiratory_condition::RespiratorySample| {
        format!(
            "{}\t{}\t{}\t{}",
            row.clock_seconds,
            row.respiration_per_min,
            row.tidal_volume_ml,
            row.pulmonary_ventilation_l_per_min
        )
    };
    let mut out = format!(
        "simumonde-api-respiratory-controls-v1\tpulse-4.4.0\t{}\t{}\t{}\tclinical-use-unsupported\nbaseline\t{}\n",
        trace.native_revision,
        RESPIRATORY_MODEL,
        trace.observations.len(),
        sample(trace.baseline)
    );
    for (step, observed) in trace.observations {
        writeln!(
            out,
            "step\t{}\t{}\t{}",
            step.end_ms,
            step.normalized_exercise,
            sample(observed)
        )
        .expect("writing to String is infallible");
    }
    Ok(out)
}

fn respiratory_comparison_body(
    binary: &str,
    root: &str,
    request: &RespiratoryComparison,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let trace = provider
        .compare_respiratory_controls(request)
        .map_err(|e| format!("{e:?}"))?;
    let first = trace
        .first_observed_difference_ms
        .map_or_else(|| "unobserved".to_string(), |ms| ms.to_string());
    let mut body = format!(
        "simumonde-api-respiratory-comparison-v1\tpulse-4.4.0\t{}\t{RESPIRATORY_MODEL}\t{}\t{}\t{first}\tclinical-use-unsupported\n",
        trace.native_revision,
        trace.rows.len(),
        trace.common_control_steps
    );
    let common = trace.common_baseline;
    writeln!(
        body,
        "baseline\t{}\t{}\t{}\t{}",
        common.clock_seconds,
        common.respiration_per_min,
        common.tidal_volume_ml,
        common.pulmonary_ventilation_l_per_min
    )
    .expect("writing to String is infallible");
    for row in trace.rows {
        writeln!(
            body,
            "pair\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.end_ms,
            row.reference_control,
            row.alternate_control,
            row.reference.clock_seconds,
            row.reference.respiration_per_min,
            row.reference.tidal_volume_ml,
            row.reference.pulmonary_ventilation_l_per_min,
            row.alternate.respiration_per_min,
            row.alternate.tidal_volume_ml,
            row.alternate.pulmonary_ventilation_l_per_min
        )
        .expect("writing to String is infallible");
    }
    Ok(body)
}

fn run_interactive_warm_session(binary: &str, root: &str, path: &str) -> Result<(), String> {
    use std::io::{BufRead, Write};
    let bytes = read_scenario(path)?;
    let source = simumonde_pulse_api_probe::scenario::warm_session_open(&bytes)
        .map_err(|e| format!("{e:?}"))?;
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let mut session = match source.condition {
        Some(condition) => provider.open_conditioned_warm_session(source.profile, condition),
        None => provider.open_warm_session(source.profile),
    }
    .map_err(|e| format!("{e:?}"))?;
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    writeln!(
        output,
        "simumonde-interactive-warm-session-v1\tpulse-4.4.0\t{}\t{}",
        session.native_revision(),
        session.starting_clock_seconds()
    )
    .and_then(|_| output.flush())
    .map_err(|_| "output-failed")?;
    if let Some(initial) = session.initial_observation() {
        writeln!(
            output,
            "initial-condition\t{}\t{}\t{}\t{}",
            initial.condition.kind.id(),
            initial.condition.model_parameter,
            initial.modeled_hemoglobin_mass_g,
            initial.modeled_hematocrit_fraction
        )
        .and_then(|_| output.flush())
        .map_err(|_| "output-failed")?;
    }
    let mut count = 0;
    let mut elapsed = 0;
    loop {
        let mut raw = Vec::new();
        Read::take(&mut input, 128)
            .read_until(b'\n', &mut raw)
            .map_err(|_| "invalid-session-command")?;
        if raw.last() != Some(&b'\n') || !raw.is_ascii() {
            return Err("invalid-session-command".into());
        }
        let line = std::str::from_utf8(&raw)
            .map_err(|_| "invalid-session-command")?
            .trim_end_matches(['\r', '\n']);
        if line == "quit" {
            session.finish().map_err(|e| format!("{e:?}"))?;
            writeln!(output, "complete\t{count}\t{elapsed}")
                .and_then(|_| output.flush())
                .map_err(|_| "output-failed")?;
            return Ok(());
        }
        let fields = line.split('\t').collect::<Vec<_>>();
        let ["step", end, level] = fields.as_slice() else {
            return Err("invalid-session-command".into());
        };
        let step = simumonde_pulse_api_probe::warm::WarmStep {
            end_ms: end.parse().map_err(|_| "invalid-session-command")?,
            normalized_level: level.parse().map_err(|_| "invalid-session-command")?,
        };
        let row = session.advance(step).map_err(|e| format!("{e:?}"))?;
        count += 1;
        elapsed = row.end_ms;
        writeln!(
            output,
            "step\t{}\t{}\t{}\t{}\t{}\t{}",
            row.end_ms,
            row.normalized_level,
            row.observation.simulation_seconds,
            row.observation.heart_rate_per_min,
            row.observation.breaths_per_min,
            row.apply_and_advance_us
        )
        .and_then(|_| output.flush())
        .map_err(|_| "output-failed")?;
    }
}

fn fictional_copd_panel_stdio(args: &[std::ffi::OsString]) -> Result<String, &'static str> {
    use simumonde_pulse_api_probe::copd_panel::MAX_DOCUMENT;
    let native = match args {
        [verb] if verb == "check" => None,
        [verb, engine, binary, root] if verb == "run" && engine == "pulse-4.4.0" => {
            Some((binary, root))
        }
        _ => return Err("unsupported-provider-or-invocation"),
    };
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take((MAX_DOCUMENT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "invalid-panel")?;
    fictional_copd_panel_document(&bytes, native.map(|(b, r)| (Path::new(b), Path::new(r))))
}

fn fictional_copd_panel_document(
    bytes: &[u8],
    native: Option<(&Path, &Path)>,
) -> Result<String, &'static str> {
    use simumonde_pulse_api_probe::copd_panel::Panel;
    let panel = Panel::parse(bytes).map_err(|_| "invalid-panel")?;
    let Some((binary, root)) = native else {
        if let Some(withdrawal) = panel.withdrawal_ms() {
            return Ok(format!(
                "simumonde-fictional-copd-window-panel-preflight-v1\tpulse-4.4.0\t2\t3\t{}\t{withdrawal}\tno-model-executed\n",
                panel.sample_count()
            ));
        }
        return Ok(format!(
            "simumonde-fictional-copd-panel-preflight-v1\tpulse-4.4.0\t2\t3\t{}\tno-model-executed\n",
            panel.sample_count()
        ));
    };
    let provider =
        Pulse440::from_local_install(binary, root).map_err(|_| "provider-unavailable")?;
    let result = provider
        .run_fictional_copd_panel(&panel)
        .map_err(|e| e.code())?;
    let mut body = if let Some(withdrawal) = panel.withdrawal_ms() {
        format!(
            "simumonde-api-fictional-copd-window-panel-v1\tpulse-4.4.0\t2\t3\t{}\t{withdrawal}\tno-ranking\tclinical-use-unsupported\n",
            panel.sample_count()
        )
    } else {
        format!(
            "simumonde-api-fictional-copd-panel-v1\tpulse-4.4.0\t2\t3\t{}\tno-ranking\tclinical-use-unsupported\n",
            panel.sample_count()
        )
    };
    for ((label, plan), study) in panel.tracks().zip(result) {
        let residual = panel
            .withdrawal_ms()
            .map(|off| simumonde_pulse_api_probe::copd_panel::withdrawal_contrasts(&study, off))
            .transpose()
            .map_err(|_| "native-window-invalid-output")?;
        writeln!(body, "subject\t{label}").unwrap();
        body.push_str(&render_copd_support_body(plan, study));
        if let Some(residual) = residual {
            body.push_str(
                "contrast-columns\tpreset\toffset-ms\toxygen-fraction-minus-matched-reference\n",
            );
            for row in residual {
                writeln!(
                    body,
                    "after-withdrawal\t{}\t{}\t{}",
                    row.preset, row.offset_ms, row.oxygen_fraction_difference
                )
                .unwrap();
            }
        }
    }
    Ok(body)
}

fn fictional_withdrawal_timing_stdio(args: &[std::ffi::OsString]) -> Result<String, &'static str> {
    use simumonde_pulse_api_probe::copd_timing::MAX_DOCUMENT;
    let native = match args {
        [verb] if verb == "check" => None,
        [verb, engine, binary, root] if verb == "run" && engine == "pulse-4.4.0" => {
            Some((binary, root))
        }
        _ => return Err("unsupported-provider-or-invocation"),
    };
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take((MAX_DOCUMENT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "invalid-timing-pair")?;
    fictional_withdrawal_timing_document(&bytes, native.map(|(b, r)| (Path::new(b), Path::new(r))))
}

fn fictional_withdrawal_timing_document(
    bytes: &[u8],
    native: Option<(&Path, &Path)>,
) -> Result<String, &'static str> {
    use simumonde_pulse_api_probe::copd_timing::TimingPair;
    let pair = TimingPair::parse(bytes).map_err(|_| "invalid-timing-pair")?;
    let [first, second] = pair.boundaries_ms();
    let Some((binary, root)) = native else {
        return Ok(format!(
            "simumonde-fictional-copd-timing-preflight-v1\tpulse-4.4.0\t{first}\t{second}\t{}\tno-model-executed\n",
            pair.sample_count()
        ));
    };
    let provider =
        Pulse440::from_local_install(binary, root).map_err(|_| "provider-unavailable")?;
    let result = provider
        .run_fictional_withdrawal_timing_pair(&pair)
        .map_err(|e| e.code())?;
    let mut text = format!(
        "simumonde-api-fictional-copd-timing-pair-v1\tpulse-4.4.0\t{first}\t{second}\t{}\tno-ranking\tclinical-use-unsupported\n",
        pair.sample_count()
    );
    text.push_str(
        "columns\tpreset\toffset-ms\tobservation-phase\toxygen-fraction-late-minus-early\n",
    );
    for r in result {
        let phase = if r.late_still_selected {
            "early-withdrawn-only"
        } else {
            "both-withdrawn"
        };
        writeln!(
            text,
            "contrast\t{}\t{}\t{phase}\t{}",
            r.preset, r.offset_ms, r.oxygen_fraction_late_minus_early
        )
        .unwrap();
    }
    Ok(text)
}

fn main() -> Result<(), String> {
    let mut raw = std::env::args_os().skip(1);
    let command = raw.next();
    if command.as_deref() == Some(std::ffi::OsStr::new("fictional-copd-timing-pair-stdin")) {
        match fictional_withdrawal_timing_stdio(&raw.take(5).collect::<Vec<_>>()) {
            Ok(output) => print!("{output}"),
            Err(code) => {
                eprintln!("simumonde-fictional-copd-timing-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if command.as_deref() == Some(std::ffi::OsStr::new("fictional-copd-panel-stdin")) {
        match fictional_copd_panel_stdio(&raw.take(5).collect::<Vec<_>>()) {
            Ok(output) => print!("{output}"),
            Err(code) => {
                eprintln!("simumonde-fictional-copd-panel-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if command.as_deref().and_then(std::ffi::OsStr::to_str)
        == Some("cross-provider-volume-audit-stdin")
    {
        let reply = if raw.next().is_some() {
            Err("cross-provider-audit-takes-no-native-paths")
        } else {
            cross_provider_volume_local::audit()
        };
        match reply {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-pulse-cellml-volume-transfer-audit-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if command.as_deref().and_then(std::ffi::OsStr::to_str)
        == Some("cellml-feedforward-audit-stdin")
    {
        let reply = if raw.next().is_some() {
            Err("feedforward-audit-takes-no-native-paths")
        } else {
            cellml_feedforward_local::audit()
        };
        match reply {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-cellml-feedforward-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("cellml-feedforward-check-stdin" | "cellml-feedforward-run-stdin")) =
        command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args: Vec<_> = raw.take(15).collect();
        let reply =
            cellml_feedforward_local::serve(&args, mode == "cellml-feedforward-check-stdin");
        match reply {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-cellml-feedforward-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("gim-factorial-window-check-stdin" | "gim-factorial-window-run-stdin")) =
        command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args: Vec<_> = raw.take(6).collect();
        match osp_gim_profile_events_local::serve_window(&args, mode.ends_with("-check-stdin")) {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-gim-factorial-window-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if command.as_deref().and_then(std::ffi::OsStr::to_str) == Some("local-study-operator-contract")
    {
        let reply = match (raw.next(), raw.next()) {
            (Some(id), None) => id
                .to_str()
                .and_then(simumonde_pulse_api_probe::local_study_router::operator_contract_for)
                .ok_or("unknown-explicit-study-engine"),
            _ => Err("operator-contract-takes-one-engine-id"),
        };
        match reply {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-fictional-study-router-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(
        mode @ ("local-study-panel-two-workers-stdin" | "local-study-panel-four-workers-stdin"),
    ) = command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let reply = if mode == "local-study-panel-four-workers-stdin" {
            local_study_route::serve_panel_four_workers(&raw.take(6).collect::<Vec<_>>())
        } else {
            local_study_route::serve_panel_two_workers(&raw.take(4).collect::<Vec<_>>())
        };
        match reply {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-fictional-study-router-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(
        mode @ ("local-study-catalog" | "local-study-check-stdin" | "local-study-run-stdin"),
    ) = command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        // The two-model route needs two sets of seven paths or pins. Retain one extra.
        let args: Vec<_> = raw
            .take(simumonde_pulse_api_probe::cellml_feedforward::OPERATOR_ARGUMENTS + 1)
            .collect();
        let reply = if mode == "local-study-catalog" {
            local_study_route::show_catalog(&args)
        } else {
            local_study_route::serve(&args, mode == "local-study-check-stdin")
        };
        match reply {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-fictional-study-router-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("tissue-assay-check-stdin" | "tissue-assay-run-stdin")) =
        command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args: Vec<_> = raw.take(6).collect();
        match tissue_assay_local::serve(&args, mode == "tissue-assay-check-stdin") {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-tissue-assay-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("osp-transport-check-stdin" | "osp-transport-run-stdin")) =
        command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args: Vec<_> = raw.take(5).collect();
        match osp_transport_local::serve(&args, mode == "osp-transport-check-stdin") {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-osp-transport-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("cross-inert-check-stdin" | "cross-inert-run-stdin")) =
        command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args: Vec<_> = raw.take(9).collect();
        match cross_inert_local::serve(&args, mode == "cross-inert-check-stdin") {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-cross-inert-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("unitless-ledger-check-stdin" | "unitless-ledger-run-stdin")) =
        command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args: Vec<_> = raw.take(6).collect();
        match unitless_field_local::run(&args, mode == "unitless-ledger-check-stdin") {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-unitless-ledger-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if command
        .as_deref()
        .is_some_and(|mode| mode == "windkessel-reference-compare-stdin")
    {
        let args: Vec<_> = raw.take(9).collect();
        match windkessel_local::compare_capture(&args) {
            Ok((out, accepted)) => {
                print!("{out}");
                if !accepted {
                    std::io::Write::flush(&mut std::io::stdout())
                        .map_err(|error| error.to_string())?;
                    std::process::exit(1);
                }
            }
            Err(code) => {
                eprintln!("simumonde-windkessel-reference-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("windkessel-reference-check-stdin" | "windkessel-reference-run-stdin")) =
        command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args: Vec<_> = raw.take(7).collect();
        match windkessel_local::run(&args, mode == "windkessel-reference-check-stdin") {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-windkessel-reference-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(
        mode @ ("topp-reference-describe"
        | "topp-reference-check-stdin"
        | "topp-reference-run-stdin"
        | "topp-reference-contrast-stdin"
        | "topp-reference-solve-stdin"
        | "topp-reference-save-observations-stdin"
        | "topp-reference-resume-stdin"),
    ) = command.as_ref().and_then(|value| value.to_str())
    {
        let args: Vec<_> = raw.take(6).collect();
        match topp_local::serve(&args, mode) {
            Ok(reply) => print!("{reply}"),
            Err(code) => {
                eprintln!("simumonde-topp-reference-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if command.as_deref().and_then(std::ffi::OsStr::to_str) == Some("pbpk-reference-describe") {
        if raw.next().is_some() {
            eprintln!("simumonde-pbpk-reference-error-v1\tdescribe-takes-no-operator-paths");
            std::process::exit(2);
        }
        print!("{}", simumonde_pulse_api_probe::pbpk_reference::describe());
        return Ok(());
    }
    if let Some(mode @ ("pbpk-reference-check-stdin" | "pbpk-reference-run-stdin")) =
        command.as_ref().and_then(|value| value.to_str())
    {
        let args: Vec<_> = raw.take(6).collect();
        match pbpk_reference_local::serve(&args, mode == "pbpk-reference-check-stdin") {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-pbpk-reference-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("inert-sbml-check-stdin" | "inert-sbml-run-stdin")) =
        command.as_ref().and_then(|value| value.to_str())
    {
        let args: Vec<_> = raw.collect();
        match sbml_local::serve(&args, mode == "inert-sbml-check-stdin") {
            Ok(out) => print!("{out}"),
            Err(code) => {
                eprintln!("simumonde-inert-sbml-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(
        mode @ ("cardio-renal-pulmonary-check-stdin" | "cardio-renal-pulmonary-run-stdin"),
    ) = command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args = raw.take(3).collect::<Vec<_>>();
        match cardio_renal_local::run(&args, mode == "cardio-renal-pulmonary-check-stdin") {
            Ok(output) => print!("{output}"),
            Err(code) => {
                eprintln!("simumonde-cardio-renal-pulmonary-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(
        mode @ ("fictional-factorial-check-stdin"
        | "fictional-factorial-run-stdin"
        | "fictional-factorial-two-workers-stdin"),
    ) = command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        use simumonde_pulse_api_probe::fictional_factorial::ArmExecution;
        let args = raw.take(3).collect::<Vec<_>>();
        let execution = if mode == "fictional-factorial-two-workers-stdin" {
            ArmExecution::TwoIndependentWorkers
        } else {
            ArmExecution::Serial
        };
        match factorial_local::run(&args, mode == "fictional-factorial-check-stdin", execution) {
            Ok(output) => print!("{output}"),
            Err(code) => {
                eprintln!("simumonde-factorial-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if let Some(mode @ ("inert-reference-check-stdin" | "inert-reference-run-stdin")) =
        command.as_deref().and_then(std::ffi::OsStr::to_str)
    {
        let args = raw.take(5).collect::<Vec<_>>();
        match osp_local::serve(&args, mode == "inert-reference-check-stdin") {
            Ok(output) => print!("{output}"),
            Err(code) => {
                eprintln!("simumonde-inert-reference-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if command
        .as_deref()
        .is_some_and(|mode| mode == "quiet-respiratory-grid-stdin")
    {
        let args = raw.take(5).collect::<Vec<_>>();
        match quiet_grid_stdio(&args) {
            Ok(output) => print!("{output}"),
            Err(code) => {
                eprintln!("simumonde-quiet-grid-error-v1\t{code}");
                std::process::exit(2);
            }
        }
        return Ok(());
    }
    if command.as_deref() == Some(std::ffi::OsStr::new("request-window-parallel-stdin")) {
        if let Err(code) = stdio_parallel_window(raw.take(5).collect()) {
            eprintln!("simumonde-request-error-v1\t{code}");
            std::process::exit(2);
        }
        return Ok(());
    }
    if command
        .as_deref()
        .is_some_and(|mode| mode == "serve-local-fictional-copd-panel")
    {
        let args: Vec<_> = raw.take(4).collect();
        if let Err(code) = local_http::run_fictional_panel(&args) {
            eprintln!("simumonde-request-error-v1\t{code}");
            std::process::exit(2);
        }
        return Ok(());
    }
    if command
        .as_deref()
        .is_some_and(|mode| mode == "serve-local-authored-gim")
    {
        let args: Vec<_> = raw.take(8).collect();
        if let Err(code) = local_http::run_authored_gim(&args) {
            eprintln!("simumonde-request-error-v1\t{code}");
            std::process::exit(2);
        }
        return Ok(());
    }
    if command.as_deref().is_some_and(|mode| {
        mode == "request-stdin"
            || mode == "study-catalog"
            || mode == "experiment-contract"
            || mode == "study-check-stdin"
            || mode == "resolve-stdin"
            || mode == "resolve-configured-stdin"
            || mode == "resolve-run-stdin"
            || mode == "serve-local"
            || mode == "serve-local-both"
    }) {
        let args = raw
            .take(7)
            .map(std::ffi::OsString::into_string)
            .collect::<Result<Vec<_>, _>>();
        let result = args.map_err(|_| "bad-invocation").and_then(|args| {
            match command.as_deref().and_then(std::ffi::OsStr::to_str) {
                Some("study-catalog") => stdio_study_catalog(&args),
                Some("experiment-contract") => stdio_experiment_contract(&args),
                Some("study-check-stdin") => stdio_study_check(&args),
                Some("resolve-stdin") => stdio_resolve(&args),
                Some("resolve-configured-stdin") => stdio_resolve_configured(&args),
                Some("resolve-run-stdin") => stdio_resolve_run(&args),
                Some("serve-local") => local_http::run(&args, false),
                Some("serve-local-both") => local_http::run(&args, true),
                _ => stdio_request(&args),
            }
        });
        if let Err(code) = result {
            eprintln!("simumonde-request-error-v1\t{code}");
            std::process::exit(2);
        }
        return Ok(());
    }
    let a: Vec<_> = std::env::args().skip(1).take(55).collect();
    if let [mode, binary, root] = a.as_slice()
        && mode == "respiratory-contract"
    {
        let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
            .map_err(|e| format!("{e:?}"))?;
        let revision = provider
            .inspect_respiratory_condition()
            .map_err(|e| format!("{e:?}"))?;
        println!(
            "simumonde-api-respiratory-contract-v1\tpulse-4.4.0\t{revision}\t{RESPIRATORY_MODEL}\tsynthetic-technical-only"
        );
        println!(
            "parameters\t{}\tmodel-normalized\t0..=0.35",
            RESPIRATORY_PARAMETERS.join(",")
        );
        println!(
            "observations\tseconds,respiration-per-min,tidal-volume-ml,pulmonary-ventilation-l-per-min"
        );
        return Ok(());
    }
    if let [mode, binary, root, document] = a.as_slice()
        && mode == "respiratory-baseline"
    {
        let request =
            parse_respiratory_document(&read_scenario(document)?).map_err(|e| format!("{e:?}"))?;
        print!("{}", respiratory_baseline_body(binary, root, request)?);
        return Ok(());
    }
    if let [mode, binary, root, profile] = a.as_slice()
        && mode == "warm-session"
    {
        return run_interactive_warm_session(binary, root, profile);
    }
    if let [mode, provider @ ..] = a.as_slice()
        && mode == "capabilities"
    {
        let declared = match provider {
            [] => Pulse440::declared_capabilities(),
            [id] if id == Pulse440::declared_capabilities().provider => {
                Pulse440::declared_capabilities()
            }
            [id] if id == BioGears820::declared_capabilities().provider => {
                BioGears820::declared_capabilities()
            }
            _ => return Err("unavailable provider capability contract".into()),
        };
        print!("{}", describe(declared));
        return Ok(());
    }
    if let [mode, args @ ..] = a.as_slice()
        && mode == "compare-providers"
    {
        return compare_providers(args);
    }
    if let [mode, pulse_binary, pulse_data, bg_binary, bg_work, path] = a.as_slice()
        && mode == "compare-scenario"
    {
        let bytes = read_scenario(path)?;
        let scenario = Scenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        return run_pair(
            pulse_binary,
            pulse_data,
            bg_binary,
            bg_work,
            scenario.request(),
        );
    }
    if let [mode, args @ ..] = a.as_slice()
        && mode == "validate-scenario"
    {
        return validate_scenario(args);
    }
    if let [mode, args @ ..] = a.as_slice()
        && matches!(mode.as_str(), "program-witness" | "program-replay")
    {
        return program_witness(args, mode);
    }
    if let [mode, path, provider] = a.as_slice()
        && mode == "validate-condition-scenario"
    {
        let bytes = read_scenario(path)?;
        let document = ConditionScenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let caps = match provider.as_str() {
            "pulse-4.4.0" => Pulse440::declared_capabilities(),
            "biogears-8.2.0" => BioGears820::declared_capabilities(),
            _ => return Err("unavailable provider capability contract".into()),
        };
        document
            .request()
            .validate(caps)
            .map_err(|e| format!("{e:?}"))?;
        println!(
            "simumonde-condition-scenario-check-v1\t{}\tcontract-only\tnative-installation-unchecked\tnot-executed",
            caps.provider
        );
        return Ok(());
    }
    if let [mode, pulse_bin, pulse_data, bg_bin, bg_work, path] = a.as_slice()
        && mode == "compare-condition-providers"
    {
        let bytes = read_scenario(path)?;
        let document = ConditionScenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let request = document.request();
        let pulse = configure(false, pulse_bin, pulse_data)?;
        let biogears = configure(true, bg_bin, bg_work)?;
        request
            .validate(pulse.capabilities())
            .map_err(|e| format!("{e:?}"))?;
        request
            .validate(biogears.capabilities())
            .map_err(|e| format!("{e:?}"))?;
        let p = pulse.inspect_native().map_err(|e| format!("{e:?}"))?;
        let b = biogears.inspect_native().map_err(|e| format!("{e:?}"))?;
        let [first, second] =
            run_condition_independently(pulse.as_ref(), biogears.as_ref(), request)
                .map_err(|e| format!("{e:?}"))?;
        println!("{}", condition_record(&p, request, first));
        println!("{}", condition_record(&b, request, second));
        return Ok(());
    }
    if let [mode, path, provider] = a.as_slice()
        && mode == "validate-conditioned-scenario"
    {
        let bytes = read_scenario(path)?;
        let document = ConditionedScenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let caps = match provider.as_str() {
            "pulse-4.4.0" => Pulse440::declared_capabilities(),
            "biogears-8.2.0" => BioGears820::declared_capabilities(),
            _ => return Err("unavailable provider capability contract".into()),
        };
        let request = document.request().map_err(|e| format!("{e:?}"))?;
        request.validate(caps).map_err(|e| format!("{e:?}"))?;
        println!(
            "simumonde-conditioned-scenario-check-v1\t{}\tcontract-only\tnative-installation-unchecked\tnot-executed",
            caps.provider
        );
        let grid = request.program.samples();
        println!(
            "plan\t{}\t{}\t{}\t{}\t{}",
            request.initial_condition.kind.id(),
            request.program.channel(),
            request.program.changes().len(),
            grid.offsets_ms().len(),
            grid.horizon_ms()
        );
        return Ok(());
    }
    let biogears = a.first().is_some_and(|x| x == "biogears");
    let a = &a[usize::from(biogears)..];
    if let [mode, binary, root, scenario, extra] = a
        && matches!(
            mode.as_str(),
            "capture-conditioned-witness" | "recompute-conditioned-scenario"
        )
    {
        return conditioned_witness(
            biogears,
            binary,
            root,
            scenario,
            extra,
            mode == "capture-conditioned-witness",
        );
    }

    if let [
        mode,
        binary,
        root,
        sex,
        age,
        height,
        weight,
        condition,
        parameter,
        channel,
        tail @ ..,
    ] = a
        && mode == "condition-program"
    {
        let (changes, offsets) = program_fields(tail)?;
        let grid = SampleGrid::new(&offsets).map_err(|e| format!("{e:?}"))?;
        let initial_condition = InitialCondition {
            kind: ConditionKind::from_id(condition).ok_or("UnsupportedInitialCondition")?,
            model_parameter: value(parameter)?,
        };
        let program =
            ControlProgram::new(profile(sex, age, height, weight)?, channel, &changes, grid)
                .map_err(|e| format!("{e:?}"))?;
        return run_conditioned(
            biogears,
            binary,
            root,
            ConditionedProgram {
                initial_condition,
                program,
            },
        );
    }

    if let [mode, binary, root, path] = a
        && mode == "run-conditioned-scenario"
    {
        let bytes = read_scenario(path)?;
        let document = ConditionedScenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        return run_conditioned(
            biogears,
            binary,
            root,
            document.request().map_err(|e| format!("{e:?}"))?,
        );
    }
    if let [mode, binary, root, path] = a
        && mode == "compare-condition-scenario"
    {
        let bytes = read_scenario(path)?;
        let document = ConditionScenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let request = document.request();
        if request.condition.is_none() {
            return Err("InvalidComparison".into());
        }
        let provider = configure(biogears, binary, root)?;
        request
            .validate(provider.capabilities())
            .map_err(|e| format!("{e:?}"))?;
        let info = provider.inspect_native().map_err(|e| format!("{e:?}"))?;
        let pair =
            compare_starting_condition(provider.as_ref(), request).map_err(|e| format!("{e:?}"))?;
        println!(
            "reference\t{}",
            condition_record(
                &info,
                BaselineRequest {
                    condition: None,
                    ..request
                },
                pair.reference
            )
        );
        println!(
            "configured\t{}",
            condition_record(&info, request, pair.configured)
        );
        return Ok(());
    }

    if let [mode, binary, root, path] = a
        && mode == "run-condition-scenario"
    {
        let bytes = read_scenario(path)?;
        let document = ConditionScenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        return run_condition_baseline(biogears, binary, root, document.request());
    }
    if let [mode, binary, root, path] = a
        && mode == "run-scenario"
    {
        let bytes = read_scenario(path)?;
        let scenario = Scenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let provider = configure(biogears, binary, root)?;
        let request = scenario.request();
        simumonde_pulse_api_probe::validate(request, provider.capabilities())
            .map_err(|e| format!("{e:?}"))?;
        provider.inspect_native().map_err(|e| format!("{e:?}"))?;
        let trace = provider.simulate(request).map_err(|e| format!("{e:?}"))?;
        println!("{}", row(provider.capabilities().provider, trace));
        return Ok(());
    }
    if let [mode, binary, root, path] = a
        && mode == "profile-native-phases"
    {
        let bytes = read_scenario(path)?;
        let scenario = Scenario::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let provider = configure(biogears, binary, root)?;
        let identity = provider.inspect_native().map_err(|e| format!("{e:?}"))?;
        let t = provider
            .profile_native_phases(scenario.request())
            .map_err(|e| format!("{e:?}"))?;
        if t.revision != identity.revision {
            return Err("UnexpectedProvider".into());
        }
        let [before, middle, after] = t.clocks_seconds;
        println!(
            "simumonde-native-phase-profile-v1\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{before}\t{middle}\t{after}",
            t.provider,
            t.version,
            t.revision,
            t.per_advance_ms,
            t.setup_us,
            t.initialization_us,
            t.control_us,
            t.first_advance_us,
            t.second_advance_us
        );
        return Ok(());
    }

    if let [mode, binary, root, path] = a
        && mode == "observe-scenario"
    {
        let bytes = read_scenario(path)?;
        let document = simumonde_pulse_api_probe::scenario::ObservationScenario::parse(&bytes)
            .map_err(|e| format!("{e:?}"))?;
        print!(
            "{}",
            observations_body(
                biogears,
                binary,
                root,
                document.request(),
                document.selection()
            )?
        );
        return Ok(());
    }

    if let [
        mode,
        binary,
        root,
        sex,
        age,
        height,
        weight,
        event,
        level,
        duration,
        ids @ ..,
    ] = a
        && mode == "observe"
    {
        let chosen = ids
            .iter()
            .map(|s| Signal::from_id(s).ok_or("UnsupportedSignal"))
            .collect::<Result<Vec<_>, _>>()?;
        let selection = SignalSelection::new(&chosen).map_err(|e| format!("{e:?}"))?;
        let request = SimulationRequest {
            profile: profile(sex, age, height, weight)?,
            action: Action {
                id: event,
                normalized_level: value(level)?,
            },
            duration_ms: duration.parse().map_err(|_| "invalid duration")?,
        };
        print!(
            "{}",
            observations_body(biogears, binary, root, request, selection)?
        );
        return Ok(());
    }
    if let [
        mode,
        binary,
        root,
        sex,
        age,
        height,
        weight,
        id,
        parameter,
        duration,
    ] = a
        && mode == "condition-baseline"
    {
        let model_parameter = value(parameter)?;
        let condition = if id == "none" {
            if model_parameter != 0.0 {
                return Err("BadConditionParameter".into());
            }
            None
        } else {
            Some(InitialCondition {
                kind: ConditionKind::from_id(id).ok_or("UnsupportedInitialCondition")?,
                model_parameter,
            })
        };
        let request = BaselineRequest {
            profile: profile(sex, age, height, weight)?,
            condition,
            duration_ms: duration.parse().map_err(|_| "invalid duration")?,
        };
        return run_condition_baseline(biogears, binary, root, request);
    }
    if let [mode, binary, root] = a
        && mode == "probe-info"
    {
        let info = configure(biogears, binary, root)?
            .inspect_native()
            .map_err(|e| format!("{e:?}"))?;
        print!("{}", native_info_body(&info));
        return Ok(());
    }

    if let [
        mode,
        binary,
        root,
        sex,
        age,
        height,
        weight,
        channel,
        tail @ ..,
    ] = a
        && mode == "program"
    {
        let (changes, offsets) = program_fields(tail)?;
        let grid = simumonde_pulse_api_probe::series::SampleGrid::new(&offsets)
            .map_err(|e| format!("{e:?}"))?;
        let program =
            ControlProgram::new(profile(sex, age, height, weight)?, channel, &changes, grid)
                .map_err(|e| format!("{e:?}"))?;
        let provider = configure(biogears, binary, root)?;
        let data = provider
            .sample_program(program)
            .map_err(|e| format!("{e:?}"))?;
        for (offset, sample) in [0].iter().chain(grid.offsets_ms()).zip(data) {
            println!(
                "{}\t{offset}\t{:.9}\t{:.9}\t{:.9}",
                provider.capabilities().provider,
                sample.simulation_seconds,
                sample.heart_rate_per_min,
                sample.breaths_per_min
            );
        }
        return Ok(());
    }
    if let [
        mode,
        binary,
        root,
        sex,
        age,
        height,
        weight,
        event,
        level,
        offsets @ ..,
    ] = a
        && mode == "series"
    {
        let offsets = offsets
            .iter()
            .map(|x| x.parse::<u32>().map_err(|_| "invalid sample offset"))
            .collect::<Result<Vec<_>, _>>()?;
        let grid = simumonde_pulse_api_probe::series::SampleGrid::new(&offsets)
            .map_err(|e| format!("{e:?}"))?;
        let provider = configure(biogears, binary, root)?;
        let request = SimulationRequest {
            profile: profile(sex, age, height, weight)?,
            action: Action {
                id: event,
                normalized_level: value(level)?,
            },
            duration_ms: grid.horizon_ms(),
        };
        let data = provider
            .sample(request, grid)
            .map_err(|e| format!("{e:?}"))?;
        for (offset, sample) in [0].iter().chain(grid.offsets_ms()).zip(data) {
            println!(
                "{}\t{offset}\t{:.9}\t{:.9}\t{:.9}",
                provider.capabilities().provider,
                sample.simulation_seconds,
                sample.heart_rate_per_min,
                sample.breaths_per_min
            );
        }
        return Ok(());
    }
    if let [
        mode,
        binary,
        data,
        sex,
        age,
        height,
        weight,
        duration,
        events @ ..,
    ] = a
        && mode == "compare"
    {
        if !(4..=16).contains(&events.len()) || events.len() % 2 != 0 {
            return Err("expected two to eight ACTION LEVEL alternatives".into());
        }
        let profile = profile(sex, age, height, weight)?;
        let duration_ms = duration
            .parse()
            .map_err(|_| "invalid duration".to_string())?;
        let alternatives = events
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                Ok(Action {
                    id: &p[0],
                    normalized_level: value(&p[1])?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let provider = configure(biogears, binary, data)?;
        let providers: [&dyn SimulationProvider; 1] = [provider.as_ref()];
        let catalog = ProviderCatalog::new(&providers).map_err(|e| format!("{e:?}"))?;
        let results = catalog
            .compare(
                provider.capabilities().provider,
                profile,
                &alternatives,
                duration_ms,
            )
            .map_err(|e| format!("{e:?}"))?;
        for alt in results {
            println!(
                "{}\t{}\t{}",
                alt.action.id,
                alt.action.normalized_level,
                row(provider.capabilities().provider, alt.trace)
            );
        }
        return Ok(());
    }

    let [
        binary,
        data,
        sex,
        age,
        height,
        weight,
        event,
        level,
        duration,
    ] = a
    else {
        return Err("expected BINARY DATA_ROOT male|female AGE HEIGHT_M WEIGHT_KG ACTION LEVEL DURATION_MS, or compare mode".into());
    };
    let provider = configure(biogears, binary, data)?;
    let request = SimulationRequest {
        profile: profile(sex, age, height, weight)?,
        action: Action {
            id: event,
            normalized_level: value(level)?,
        },
        duration_ms: duration
            .parse()
            .map_err(|_| "invalid duration".to_string())?,
    };
    let actual = provider.simulate(request).map_err(|e| format!("{e:?}"))?;
    println!("{}", row(provider.capabilities().provider, actual));
    Ok(())
}

fn copd_vertical_body(
    binary: &str,
    root: &str,
    plan: &simumonde_pulse_api_probe::copd_course::Course,
) -> Result<String, String> {
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
        .map_err(|e| format!("{e:?}"))?;
    let proof = provider
        .run_copd_vertical(plan)
        .map_err(|e| format!("{e:?}"))?;
    let audit = proof.audit;
    let mut body = if let Some(phase) = plan.checkpoint_phase() {
        format!(
            "simumonde-api-copd-phased-vertical-proof-v1\tpulse-4.4.0\t{}\t{}\t{}\t{}\t{phase}\tclinical-use-unsupported\n",
            audit.revision,
            plan.onset_ms(),
            audit.checkpoint_ms,
            audit.step_ms,
        )
    } else {
        format!(
            "simumonde-api-copd-vertical-proof-v1\tpulse-4.4.0\t{}\t{}\t{}\t{}\tclinical-use-unsupported\n",
            audit.revision,
            plan.onset_ms(),
            audit.checkpoint_ms,
            audit.step_ms,
        )
    };
    let [a, b, c, d] = audit.max_absolute_gap;
    writeln!(
        body,
        "checkpoint\t{}\tnative-memory-only\tno-state-export\ncomparison\t{}\tsame-provider-separated\nreplay-observed\t{}\t{}\nmax-absolute-gap\t{a}\t{b}\t{c}\t{d}",
        audit.checkpoint_bytes, proof.post_event_differences, audit.exact_clocks, audit.exact_signals
    )
    .unwrap();
    body.push_str("columns\theart-rate:per-min\trespiratory-rate:per-min\ttidal-volume:mL\texpiratory-resistance:cmH2O.s/L\n");
    for (arm, series) in [
        ("reference", proof.reference),
        ("event-continuous", proof.event),
        ("event-restored", audit.restored),
    ] {
        for row in series {
            let [h, r, v, s] = row.values;
            writeln!(
                body,
                "observation\t{arm}\t{}\t{}\t{h}\t{r}\t{v}\t{s}",
                row.offset_ms, row.native_clock_s
            )
            .unwrap();
        }
    }
    Ok(body)
}
