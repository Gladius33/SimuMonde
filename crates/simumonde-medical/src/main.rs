use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "Usage: simumonde-medical <capabilities|model-capabilities|fixture|demo-circulation|demo-ventilation|passive-respiration|arterial-reservoir|passive-scenario|calculated-scenario|transfer-audit|synthetic-feedback|coupled-feedback|named-inert-exchange|arterial-rcr-cycle|parallel-respiration|synthetic-cardiorespiratory|synthetic-joint-budget|shared-pressure-fixture|closed-shared-pressure|closed-shared-pressure-cycle|chest-wall-closed-fixture|chest-wall-resolution-fixture|closed-return-fixture|chest-wall-reciprocal-fixture|steady-inert-circulation|transient-inert-advection|directional-inert-advection|reciprocal-volume-gate-fixture|reciprocal-inert-fixture>\n       simumonde-medical synthetic-reservoir-ramp < program.tsv\n       simumonde-medical synthetic-reservoir-ramp-observe <ms[,ms...]> < program.tsv\n       simumonde-medical synthetic-reservoir-ramp-save <phases> <new-path> < program.tsv\n       simumonde-medical synthetic-reservoir-ramp-resume <path> < program.tsv\n       simumonde-medical reciprocal-inert-run < program.tsv\n       simumonde-medical reciprocal-inert-retune <after-phases> <r0> <r1> <c0> <c1> <wall-compliance> < program.tsv\n       simumonde-medical reciprocal-inert-retune-save <after-phases> <r0> <r1> <c0> <c1> <wall-compliance> <steps> <path> < program.tsv\n       simumonde-medical reciprocal-inert-retune-resume <after-phases> <r0> <r1> <c0> <c1> <wall-compliance> <path> < program.tsv\n       simumonde-medical reciprocal-inert-reference <reference.tsv> < program.tsv\n       simumonde-medical reciprocal-inert-refined-run <max-substeps> <air-tol-l> <liquid-a-tol-ml> <tracer-a-tol> < program.tsv\n       simumonde-medical reciprocal-inert-refined-save <max-substeps> <air-tol-l> <liquid-a-tol-ml> <tracer-a-tol> <steps> <path> < program.tsv\n       simumonde-medical reciprocal-inert-refined-resume <max-substeps> <air-tol-l> <liquid-a-tol-ml> <tracer-a-tol> <path> < program.tsv\n       simumonde-medical reciprocal-inert-save <steps> <path> < program.tsv\n       simumonde-medical reciprocal-inert-resume <path> < program.tsv\n       simumonde-medical reciprocal-inert-branch <path> < alternate.tsv\n       simumonde-medical reciprocal-inert-compare <channel> <path> <alternate.tsv> < baseline.tsv\n       simumonde-medical reciprocal-inert-observe <period-ms> <channel> < program.tsv\n       simumonde-medical reciprocal-gated-run <lower-l> <upper-l> <correction-cmh2o> < program.tsv\n       simumonde-medical reciprocal-gated-observe <lower-l> <upper-l> <correction-cmh2o> <period-ms> <channel> < program.tsv\n       simumonde-medical reciprocal-gated-save <lower-l> <upper-l> <correction-cmh2o> <steps> <path> < program.tsv\n       simumonde-medical reciprocal-gated-resume <lower-l> <upper-l> <correction-cmh2o> <path> < program.tsv\n       simumonde-medical reciprocal-wall-run < program.tsv\n       simumonde-medical reciprocal-wall-refined-run <max-coarse> <air-tol-l> <liquid-a-tol-ml> <wall-tol-cmh2o> < program.tsv\n       simumonde-medical reciprocal-wall-benchmark <reference.tsv> < program.tsv\n       simumonde-medical reciprocal-wall-save <steps> <path> < program.tsv\n       simumonde-medical reciprocal-wall-resume <path> < program.tsv\n       simumonde-medical reciprocal-wall-branch <path> < alternate.tsv\n       simumonde-medical shared-pressure-run < program.tsv\n       simumonde-medical wall-energy-run < program.tsv\n       simumonde-medical reciprocal-passive-work-fixture\n       simumonde-medical joint-passive-reference-fixture\n       simumonde-medical joint-passive-work-run [--setup setup.tsv] < program.tsv\n       simumonde-medical joint-passive-work-save <phases> <new-path> [--setup setup.tsv] < program.tsv\n       simumonde-medical joint-passive-work-resume <path> [--setup setup.tsv] < program.tsv\n       simumonde-medical joint-passive-work-compare <path> <alternate.tsv> [--setup setup.tsv] < baseline.tsv\n       simumonde-medical joint-passive-work-compare-common <path> <alternate.tsv> [--setup setup.tsv] < baseline.tsv\n       simumonde-medical synthetic-joint-budget-save <1|2|3> <path>\n       simumonde-medical synthetic-joint-budget-resume <path>\n       simumonde-medical named-exchange-run\n       simumonde-medical named-exchange-save <1|2> <path>\n       simumonde-medical named-exchange-resume <path>\n       simumonde-medical closed-loop-run <initial-a> <initial-b> <duration-ms> <drive-per-s> <return-per-s> [...]\n       simumonde-medical passive-three-store <duration-ms> <rate-per-s> <left> <center> <right>\n       simumonde-medical passive-save <1|2> <path>\n       simumonde-medical passive-resume <path>\n       simumonde-medical passive-prefix <path>\n       simumonde-medical authored-run < program.tsv\n       simumonde-medical authored-trigger <synthetic-threshold-cmh2o> < program.tsv\n       simumonde-medical authored-trigger-run <synthetic-threshold-cmh2o> < program.tsv\n       simumonde-medical authored-trigger-save <synthetic-threshold-cmh2o> <steps> <path> < program.tsv\n       simumonde-medical authored-trigger-resume <synthetic-threshold-cmh2o> <path> < program.tsv\n       simumonde-medical authored-adjust <start-ms> <airway-cmh2o> <inflow-ml-per-s> < program.tsv\n       simumonde-medical authored-observe <period-ms> <channel> < program.tsv\n       simumonde-medical authored-save <steps> <path> < program.tsv\n       simumonde-medical authored-resume <path> < program.tsv\n       simumonde-medical benchmark <passive-respiration|calculated-scenario> <repetitions>";

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    match command.as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("synthetic-reservoir-ramp-save" | "synthetic-reservoir-ramp-resume") => {
            use simumonde_medical::arterial_ramp_program::{MAX_INPUT, resume, save};
            let completed = if command.as_deref().and_then(std::ffi::OsStr::to_str)
                == Some("synthetic-reservoir-ramp-save")
            {
                let Some(count) = args.next().and_then(|raw| {
                    let s = raw.to_str()?;
                    s.parse::<usize>().ok().filter(|n| n.to_string() == s)
                }) else {
                    return usage_error();
                };
                Some(count)
            } else {
                None
            };
            let Some(path) = args.next().filter(|p| !p.is_empty()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let mut source = Vec::new();
            if let Err(error) = io::stdin()
                .lock()
                .take((MAX_INPUT + 1) as u64)
                .read_to_end(&mut source)
            {
                eprintln!("unable to read synthetic reservoir ramp: {error}");
                return ExitCode::FAILURE;
            }
            let path = Path::new(&path);
            let result = match completed {
                Some(count) => save(&source, count, path),
                None => resume(&source, path),
            };
            return match result {
                Ok(report) => emit(&report),
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("synthetic-reservoir-ramp-observe") => {
            use simumonde_medical::arterial_ramp_program::{MAX_INPUT, observe};
            let Some(grid) = args.next() else {
                return usage_error();
            };
            let Some(grid) = grid.to_str().filter(|s| s.len() <= 1024) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let Some(grid) = grid
                .split(',')
                .map(|s| s.parse::<u64>().ok().filter(|n| n.to_string() == s))
                .collect::<Option<Vec<_>>>()
            else {
                return usage_error();
            };
            let mut bytes = Vec::new();
            if let Err(error) = io::stdin()
                .lock()
                .take((MAX_INPUT + 1) as u64)
                .read_to_end(&mut bytes)
            {
                eprintln!("unable to read synthetic reservoir ramp: {error}");
                return ExitCode::FAILURE;
            }
            return match observe(&bytes, &grid) {
                Ok(report) => emit(&report),
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(kind @ ("joint-passive-work-compare" | "joint-passive-work-compare-common")) => {
            use simumonde_medical::{
                authored_joint_comparison::{
                    compare_joint_common_boundaries_from_files, compare_joint_suffixes_from_files,
                },
                authored_joint_passive::AuthoredJointPassive,
            };
            let (Some(checkpoint), Some(alternate)) = (
                args.next().filter(|p| !p.is_empty()),
                args.next().filter(|p| !p.is_empty()),
            ) else {
                return usage_error();
            };
            let initial = match selected_joint_setup(&mut args) {
                Ok(value) => value,
                Err(code) => return code,
            };
            let source = match read_authored_program() {
                Ok(source) => source,
                Err(code) => return code,
            };
            let base = match AuthoredJointPassive::parse(&source) {
                Ok(p) => p,
                Err(error) => {
                    eprintln!("invalid baseline joint work: {error:?}");
                    return ExitCode::FAILURE;
                }
            };
            if kind == "joint-passive-work-compare-common" {
                return match compare_joint_common_boundaries_from_files(
                    Path::new(&checkpoint),
                    Path::new(&alternate),
                    &base,
                    initial,
                ) {
                    Ok(comparison) => emit_joint_common_comparison(comparison),
                    Err(error) => {
                        eprintln!("synthetic common-boundary comparison refused: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            return match compare_joint_suffixes_from_files(
                Path::new(&checkpoint),
                Path::new(&alternate),
                &base,
                initial,
            ) {
                Ok(comparison) => emit_joint_comparison(comparison),
                Err(error) => {
                    eprintln!("joint comparison refused: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(
            kind @ ("joint-passive-work-run"
            | "joint-passive-work-save"
            | "joint-passive-work-resume"),
        ) => {
            use simumonde_medical::{
                authored_joint_checkpoint::{
                    resume_joint_checkpoint_file, save_new_joint_checkpoint,
                },
                authored_joint_passive::AuthoredJointPassive,
            };
            let count = if kind == "joint-passive-work-save" {
                let Some(count) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|s| s.parse::<usize>().ok().filter(|n| n.to_string() == s))
                else {
                    return usage_error();
                };
                count
            } else {
                0
            };
            let path = if kind == "joint-passive-work-run" {
                None
            } else {
                let Some(path) = args.next().filter(|p| !p.is_empty()) else {
                    return usage_error();
                };
                Some(path)
            };
            let initial = match selected_joint_setup(&mut args) {
                Ok(value) => value,
                Err(code) => return code,
            };
            let source = match read_authored_program() {
                Ok(source) => source,
                Err(code) => return code,
            };
            let program = match AuthoredJointPassive::parse(&source) {
                Ok(p) => p,
                Err(error) => {
                    eprintln!("invalid authored joint work: {error:?}");
                    return ExitCode::FAILURE;
                }
            };
            return match (kind, path.as_deref()) {
                ("joint-passive-work-save", Some(path)) => {
                    match save_new_joint_checkpoint(Path::new(path), &program, initial, count) {
                        Ok(()) => emit(&format!("saved\tjoint-passive-work-be-v1\t{count}\n")),
                        Err(error) => {
                            eprintln!("joint checkpoint not written: {error:?}");
                            ExitCode::FAILURE
                        }
                    }
                }
                ("joint-passive-work-resume", Some(path)) => {
                    match resume_joint_checkpoint_file(Path::new(path), &program, initial) {
                        Ok(run) => emit_joint_work_rows(run),
                        Err(error) => {
                            eprintln!("joint checkpoint not resumed: {error:?}");
                            ExitCode::FAILURE
                        }
                    }
                }
                ("joint-passive-work-run", None) => match program.run(initial) {
                    Ok(run) => emit_joint_work_rows(run),
                    Err(error) => {
                        eprintln!("joint work run unverified: {error:?}");
                        ExitCode::FAILURE
                    }
                },
                _ => usage_error(),
            };
        }
        Some("joint-passive-reference-fixture") => {
            if args.next().is_some() {
                return usage_error();
            }
            return emit_joint_passive_reference();
        }
        Some("reciprocal-passive-work-fixture") => {
            if args.next().is_some() {
                return usage_error();
            }
            return emit_passive_work_fixture();
        }
        Some("wall-energy-run") => {
            if args.next().is_some() {
                return usage_error();
            }
            return match read_authored_program() {
                Ok(source) => emit_wall_energy(&source),
                Err(code) => code,
            };
        }
        Some(
            kind @ ("reciprocal-inert-retune"
            | "reciprocal-inert-retune-save"
            | "reciprocal-inert-retune-resume"),
        ) => {
            use simumonde_medical::authored_inert_retune::AuthoredAirRetune;
            let Some(after_phases) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|s| {
                    let n = s.parse::<usize>().ok()?;
                    (n > 0 && n.to_string() == s).then_some(n)
                })
            else {
                return usage_error();
            };
            let number = |value: Option<std::ffi::OsString>| -> Option<f64> {
                let v: f64 = value.as_deref()?.to_str()?.parse().ok()?;
                v.is_finite().then_some(v)
            };
            let (Some(r0), Some(r1), Some(c0), Some(c1), Some(wall_compliance)) = (
                number(args.next()),
                number(args.next()),
                number(args.next()),
                number(args.next()),
                number(args.next()),
            ) else {
                return usage_error();
            };
            let update = AuthoredAirRetune {
                after_phases,
                resistance: [r0, r1],
                compliance: [c0, c1],
                wall_compliance,
            };
            let parse_steps = |value: Option<std::ffi::OsString>| -> Option<usize> {
                let s = value.as_deref()?.to_str()?;
                let count = s.parse::<usize>().ok()?;
                (count > 0 && count.to_string() == s).then_some(count)
            };
            let steps = if kind == "reciprocal-inert-retune-save" {
                let Some(count) = parse_steps(args.next()) else {
                    return usage_error();
                };
                Some(count)
            } else {
                None
            };
            let path = if kind == "reciprocal-inert-retune" {
                None
            } else {
                let Some(raw) = args.next().filter(|value| !value.is_empty()) else {
                    return usage_error();
                };
                Some(raw)
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            let operation = match (path.as_deref(), steps) {
                (Some(path), Some(steps)) => InertOperation::RetuneSave {
                    update,
                    steps,
                    path: Path::new(path),
                },
                (Some(path), None) => InertOperation::RetuneResume {
                    update,
                    path: Path::new(path),
                },
                (None, _) => InertOperation::Retune(update),
            };
            return emit_authored_reciprocal_inert(&source, operation);
        }
        Some("reciprocal-inert-reference") => {
            let Some(reference) = args.next().filter(|value| !value.is_empty()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            return emit_inert_terminal_reference(&source, Path::new(&reference));
        }
        Some(
            kind @ ("reciprocal-inert-refined-run"
            | "reciprocal-inert-refined-save"
            | "reciprocal-inert-refined-resume"),
        ) => {
            use simumonde_medical::{
                authored_inert_refined_program::InertProgramRefinementPlan,
                authored_inert_refinement::InertRefinementTolerance,
                authored_inert_subdivision::MAX_INERT_SUBSTEPS,
            };
            let Some(max_substeps) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|s| {
                    let n = s.parse::<usize>().ok()?;
                    ((2..=MAX_INERT_SUBSTEPS).contains(&n) && n.to_string() == s).then_some(n)
                })
            else {
                return usage_error();
            };
            let number = |value: Option<std::ffi::OsString>| -> Option<f64> {
                let v: f64 = value.as_deref()?.to_str()?.parse().ok()?;
                (v.is_finite() && v > 0.0).then_some(v)
            };
            let (Some(air_l), Some(liquid_a_ml), Some(tracer_a)) = (
                number(args.next()),
                number(args.next()),
                number(args.next()),
            ) else {
                return usage_error();
            };
            let steps = if kind == "reciprocal-inert-refined-save" {
                let Some(count) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|s| {
                        let n = s.parse::<usize>().ok()?;
                        (n > 0 && n.to_string() == s).then_some(n)
                    })
                else {
                    return usage_error();
                };
                Some(count)
            } else {
                None
            };
            let path = if kind == "reciprocal-inert-refined-run" {
                None
            } else {
                let Some(value) = args.next().filter(|value| !value.is_empty()) else {
                    return usage_error();
                };
                Some(value)
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            let operation = match (path.as_deref(), steps) {
                (Some(path), Some(steps)) => InertRefinedOperation::Save {
                    steps,
                    path: Path::new(path),
                },
                (Some(path), None) => InertRefinedOperation::Resume(Path::new(path)),
                (None, _) => InertRefinedOperation::Run,
            };
            let plan = match InertProgramRefinementPlan::new(
                max_substeps,
                InertRefinementTolerance {
                    air_l,
                    liquid_a_ml,
                    tracer_a,
                },
            ) {
                Ok(value) => value,
                Err(error) => {
                    eprintln!("invalid fictional inert refinement plan: {error:?}");
                    return ExitCode::FAILURE;
                }
            };
            return emit_inert_refined(&source, plan, operation);
        }
        Some("reciprocal-inert-compare") => {
            use simumonde_medical::authored_reciprocal_inert_observation::InertTrialChannel;
            let Some(channel) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(InertTrialChannel::from_id)
            else {
                return usage_error();
            };
            let (Some(checkpoint), Some(alternate)) = (
                args.next().filter(|value| !value.is_empty()),
                args.next().filter(|value| !value.is_empty()),
            ) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            return emit_inert_counterfactual(
                &source,
                channel,
                Path::new(&checkpoint),
                Path::new(&alternate),
            );
        }
        Some(
            kind @ ("reciprocal-inert-run"
            | "reciprocal-inert-observe"
            | "reciprocal-inert-save"
            | "reciprocal-inert-resume"
            | "reciprocal-inert-branch"),
        ) => {
            use simumonde_medical::authored_reciprocal_inert_observation::InertTrialChannel;
            let sample = if kind == "reciprocal-inert-observe" {
                let Some(period_ms) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|s| {
                        let n = s.parse::<u64>().ok()?;
                        (n > 0 && n.to_string() == s).then_some(n)
                    })
                else {
                    return usage_error();
                };
                let Some(channel) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(InertTrialChannel::from_id)
                else {
                    return usage_error();
                };
                Some((period_ms, channel))
            } else {
                None
            };
            let steps = if kind == "reciprocal-inert-save" {
                let Some(count) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|s| {
                        let n = s.parse::<usize>().ok()?;
                        (n > 0 && n.to_string() == s).then_some(n)
                    })
                else {
                    return usage_error();
                };
                Some(count)
            } else {
                None
            };
            let path = if matches!(
                kind,
                "reciprocal-inert-save" | "reciprocal-inert-resume" | "reciprocal-inert-branch"
            ) {
                let Some(value) = args.next().filter(|value| !value.is_empty()) else {
                    return usage_error();
                };
                Some(value)
            } else {
                None
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            let operation = match (path.as_deref(), steps, sample) {
                (Some(path), Some(steps), _) => InertOperation::Save {
                    steps,
                    path: Path::new(path),
                },
                (Some(path), None, _) if kind == "reciprocal-inert-branch" => {
                    InertOperation::Branch(Path::new(path))
                }
                (Some(path), None, _) => InertOperation::Resume(Path::new(path)),
                (None, _, Some((period_ms, channel))) => {
                    InertOperation::Observe { period_ms, channel }
                }
                (None, _, None) => InertOperation::Run,
            };
            return emit_authored_reciprocal_inert(&source, operation);
        }
        Some(
            kind @ ("reciprocal-gated-run"
            | "reciprocal-gated-save"
            | "reciprocal-gated-resume"
            | "reciprocal-gated-observe"),
        ) => {
            use simumonde_medical::reciprocal_volume_gate::ReciprocalVolumeGate;
            use simumonde_medical::regulated_reciprocal_observation::ReciprocalObservationChannel;
            let number = |value: Option<std::ffi::OsString>| -> Option<f64> {
                value.as_deref()?.to_str()?.parse().ok()
            };
            let (Some(lower), Some(upper), Some(correction)) = (
                number(args.next()),
                number(args.next()),
                number(args.next()),
            ) else {
                return usage_error();
            };
            let gate = match ReciprocalVolumeGate::new(lower, upper, correction) {
                Ok(value) => value,
                Err(error) => {
                    eprintln!("invalid fictional reciprocal gate: {error:?}");
                    return ExitCode::FAILURE;
                }
            };
            let count = if kind == "reciprocal-gated-save" {
                let Some(count) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|s| {
                        let n = s.parse::<usize>().ok()?;
                        (n > 0 && n.to_string() == s).then_some(n)
                    })
                else {
                    return usage_error();
                };
                Some(count)
            } else {
                None
            };
            let observe = if kind == "reciprocal-gated-observe" {
                let Some(period_ms) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|s| {
                        let n = s.parse::<u64>().ok()?;
                        (n > 0 && n.to_string() == s).then_some(n)
                    })
                else {
                    return usage_error();
                };
                let Some(channel) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(ReciprocalObservationChannel::from_id)
                else {
                    return usage_error();
                };
                Some(RegulatedOperation::Observe { period_ms, channel })
            } else {
                None
            };
            let path = if matches!(kind, "reciprocal-gated-run" | "reciprocal-gated-observe") {
                None
            } else {
                let Some(value) = args.next().filter(|value| !value.is_empty()) else {
                    return usage_error();
                };
                Some(value)
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            let op = match (path.as_deref(), count) {
                (Some(path), Some(steps)) => RegulatedOperation::Save {
                    steps,
                    path: Path::new(path),
                },
                (Some(path), None) => RegulatedOperation::Resume(Path::new(path)),
                (None, _) => observe.unwrap_or(RegulatedOperation::Run),
            };
            return emit_regulated_reciprocal(&source, gate, op);
        }
        Some("reciprocal-wall-refined-run") => {
            use simumonde_medical::chest_wall_phase_refinement::RefinementTolerance;
            let number = |value: Option<std::ffi::OsString>| -> Option<f64> {
                let v: f64 = value.as_deref()?.to_str()?.parse().ok()?;
                (v.is_finite() && v > 0.0).then_some(v)
            };
            let Some(max_coarse) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|s| {
                    let n = s.parse::<usize>().ok()?;
                    (n.is_power_of_two() && n <= 64 && n.to_string() == s).then_some(n)
                })
            else {
                return usage_error();
            };
            let (Some(air_l), Some(liquid_a_ml), Some(pleural_cmh2o)) = (
                number(args.next()),
                number(args.next()),
                number(args.next()),
            ) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            return emit_refined_reciprocal(
                &source,
                max_coarse,
                RefinementTolerance {
                    air_l,
                    liquid_a_ml,
                    pleural_cmh2o,
                },
            );
        }
        Some("reciprocal-wall-benchmark") => {
            let Some(reference) = args.next().filter(|value| !value.is_empty()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            return emit_reciprocal_benchmark(&source, Path::new(&reference));
        }
        Some("reciprocal-wall-save" | "reciprocal-wall-resume" | "reciprocal-wall-branch") => {
            let save = command.as_deref().and_then(std::ffi::OsStr::to_str)
                == Some("reciprocal-wall-save");
            let count = if save {
                let Some(count) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|s| {
                        let n = s.parse::<usize>().ok()?;
                        (n > 0 && n.to_string() == s).then_some(n)
                    })
                else {
                    return usage_error();
                };
                Some(count)
            } else {
                None
            };
            let Some(path) = args.next().filter(|value| !value.is_empty()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            let path = Path::new(&path);
            let mode = if let Some(steps) = count {
                ReciprocalOperation::Save { steps, path }
            } else if command.as_deref().and_then(std::ffi::OsStr::to_str)
                == Some("reciprocal-wall-branch")
            {
                ReciprocalOperation::Branch(path)
            } else {
                ReciprocalOperation::Resume(path)
            };
            return emit_authored_reciprocal(&source, mode);
        }
        Some("synthetic-joint-budget-save" | "synthetic-joint-budget-resume") => {
            use simumonde_medical::synthetic_cardiorespiratory_fixture::{
                resume_joint_budget_fixture, save_joint_budget_fixture,
            };
            let save = command.as_deref().and_then(std::ffi::OsStr::to_str)
                == Some("synthetic-joint-budget-save");
            let completed = if save {
                match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
                    Some("1") => Some(1),
                    Some("2") => Some(2),
                    Some("3") => Some(3),
                    _ => return usage_error(),
                }
            } else {
                None
            };
            let Some(path) = args.next().filter(|value| !value.is_empty()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let path = Path::new(&path);
            let result = if let Some(split) = completed {
                save_joint_budget_fixture(split, path)
            } else {
                resume_joint_budget_fixture(path)
            };
            return match result {
                Ok(view) => emit(&view),
                Err(error) => {
                    eprintln!("unable to save or resume fictional joint budget: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("named-exchange-run" | "named-exchange-save" | "named-exchange-resume") => {
            use simumonde_medical::named_exchange_restart;
            let command = command.as_deref().and_then(std::ffi::OsStr::to_str);
            let completed = if command == Some("named-exchange-save") {
                match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
                    Some("1") => Some(1),
                    Some("2") => Some(2),
                    _ => return usage_error(),
                }
            } else {
                None
            };
            let path = if command == Some("named-exchange-run") {
                None
            } else {
                let Some(path) = args.next().filter(|value| !value.is_empty()) else {
                    return usage_error();
                };
                Some(path)
            };
            if args.next().is_some() {
                return usage_error();
            }
            let result = match (path.as_deref(), completed) {
                (Some(path), Some(split)) => named_exchange_restart::save(Path::new(path), split),
                (Some(path), None) => named_exchange_restart::resume(Path::new(path)),
                (None, _) => named_exchange_restart::run(),
            };
            return match result {
                Ok(view) => emit(&view.to_string()),
                Err(error) => {
                    eprintln!("unable to execute or resume named fictional exchange: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("closed-loop-run") => {
            use simumonde_medical::{
                closed_hydraulic_loop::ClosedLoop,
                closed_loop_timeline::{HeldLoopStep, MAX_LOOP_STEPS, run_loop_timeline},
                units::StepMs,
            };
            use std::fmt::Write as _;
            fn quantity(value: Option<std::ffi::OsString>) -> Option<f64> {
                value.as_deref()?.to_str()?.parse().ok()
            }
            let (Some(a), Some(b)) = (quantity(args.next()), quantity(args.next())) else {
                return usage_error();
            };
            let mut steps = Vec::new();
            while let Some(value) = args.next() {
                if steps.len() == MAX_LOOP_STEPS {
                    return usage_error();
                }
                let Some(duration) = value.to_str().and_then(|value| {
                    let parsed = value.parse::<u64>().ok()?;
                    (parsed.to_string() == value)
                        .then(|| StepMs::from_millis(parsed))
                        .flatten()
                }) else {
                    return usage_error();
                };
                let (Some(drive_per_s), Some(return_per_s)) =
                    (quantity(args.next()), quantity(args.next()))
                else {
                    return usage_error();
                };
                steps.push(HeldLoopStep {
                    duration,
                    drive_per_s,
                    return_per_s,
                });
            }
            let initial = match ClosedLoop::new([a, b]) {
                Ok(value) => value,
                Err(error) => {
                    eprintln!("invalid fictional liquid loop: {error:?}");
                    return ExitCode::FAILURE;
                }
            };
            return match run_loop_timeline(initial, &steps) {
                Ok(frames) => {
                    let mut view = String::from(
                        "schema=1\nmodel=closed-liquid-loop\nintended_use=fictional-simulation\nclinical_use=unsupported\nunits=arbitrary\nelapsed_ms\tamount_a\tamount_b\n",
                    );
                    for frame in frames {
                        let [a, b] = frame.amounts;
                        writeln!(view, "{}\t{a}\t{b}", frame.elapsed_ms).unwrap();
                    }
                    emit(&view)
                }
                Err(error) => {
                    eprintln!("invalid fictional liquid loop timeline: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("passive-three-store") => {
            use simumonde_medical::{passive_three_store::ThreeStore, units::StepMs};
            let Some(duration) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|value| {
                    let parsed = value.parse::<u64>().ok()?;
                    (parsed.to_string() == value).then_some(parsed)
                })
            else {
                return usage_error();
            };
            let Some(step) = StepMs::from_millis(duration) else {
                return usage_error();
            };
            let mut quantity = || {
                args.next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|value| value.parse::<f64>().ok())
            };
            let (Some(rate), Some(left), Some(center), Some(right)) =
                (quantity(), quantity(), quantity(), quantity())
            else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            return match ThreeStore::new([left, center, right])
                .and_then(|initial| initial.advance(rate, step))
            {
                Ok(final_state) => {
                    let [left, center, right] = final_state.amounts();
                    emit(&format!(
                        "schema=1\nmodel=passive-three-store\nintended_use=fictional-simulation\nclinical_use=unsupported\nunits=arbitrary\nduration_ms={duration}\nleft={left}\ncenter={center}\nright={right}\n"
                    ))
                }
                Err(error) => {
                    eprintln!("invalid fictional three-store scenario: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("authored-run") => {
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            return emit_authored_run(&source);
        }
        Some("authored-trigger") => {
            use simumonde_medical::authored_trigger_fixture::trigger_program;
            let Some(threshold) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|value| {
                    let parsed = value.parse::<f64>().ok()?;
                    (parsed.is_finite() && parsed > 0.0).then_some(parsed)
                })
            else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            return match trigger_program(&source, threshold) {
                Ok(view) => emit(&view.to_string()),
                Err(error) => {
                    eprintln!("unable to execute synthetic causal trigger: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("authored-trigger-run" | "authored-trigger-save" | "authored-trigger-resume") => {
            use simumonde_medical::authored_trigger_restart;
            let name = command
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .unwrap_or_default();
            let Some(threshold) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|value| {
                    let parsed = value.parse::<f64>().ok()?;
                    (parsed.is_finite() && parsed > 0.0).then_some(parsed)
                })
            else {
                return usage_error();
            };
            let completed = if name == "authored-trigger-save" {
                let Some(count) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|value| {
                        let count = value.parse::<usize>().ok()?;
                        (count.to_string() == value && (1..128).contains(&count)).then_some(count)
                    })
                else {
                    return usage_error();
                };
                Some(count)
            } else {
                None
            };
            let path = if name == "authored-trigger-run" {
                None
            } else {
                let Some(path) = args.next().filter(|value| !value.is_empty()) else {
                    return usage_error();
                };
                Some(path)
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            let result = match (path.as_deref(), completed) {
                (Some(path), Some(count)) => {
                    authored_trigger_restart::save(Path::new(path), &source, threshold, count)
                }
                (Some(path), None) => {
                    authored_trigger_restart::resume(Path::new(path), &source, threshold)
                }
                (None, _) => authored_trigger_restart::run(&source, threshold),
            };
            return match result {
                Ok(view) => emit(&view.to_string()),
                Err(error) => {
                    eprintln!("unable to execute or resume synthetic trigger program: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("authored-adjust") => {
            use simumonde_medical::{
                arterial_reservoir::FlowMlPerS, authored_adjustment::BoundaryAdjustment,
                authored_adjustment_fixture::compare_program,
                respiratory_mechanics::HeldAirwayPressure,
            };
            let Some(start_ms) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|value| {
                    let parsed = value.parse::<u64>().ok()?;
                    (parsed.to_string() == value).then_some(parsed)
                })
            else {
                return usage_error();
            };
            let mut quantity = || {
                args.next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|value| value.parse::<f64>().ok())
            };
            let Some(airway) = quantity().and_then(|v| HeldAirwayPressure::from_cmh2o(v).ok())
            else {
                return usage_error();
            };
            let Some(hydraulic_inflow) = quantity().and_then(|v| FlowMlPerS::new(v).ok()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            return match compare_program(
                &source,
                BoundaryAdjustment {
                    start_ms,
                    airway,
                    hydraulic_inflow,
                },
            ) {
                Ok(view) => emit(&view.to_string()),
                Err(error) => {
                    eprintln!("unable to compare synthetic boundary adjustment: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("authored-observe") => {
            use simumonde_medical::{
                authored_observe::observe_authored, synthetic_observation::ObservationChannel,
            };
            let Some(period) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|value| {
                    let parsed = value.parse::<u64>().ok()?;
                    (parsed != 0 && parsed.to_string() == value).then_some(parsed)
                })
            else {
                return usage_error();
            };
            let Some(channel) = args
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(ObservationChannel::from_id)
            else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            return match observe_authored(&source, period, channel) {
                Ok(view) => emit(&view.to_string()),
                Err(error) => {
                    eprintln!("unable to observe synthetic boundary program: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("authored-save" | "authored-resume") => {
            use simumonde_medical::authored_restart;
            let is_save = command.as_deref() == Some(std::ffi::OsStr::new("authored-save"));
            let completed = if is_save {
                let Some(count) = args
                    .next()
                    .as_deref()
                    .and_then(std::ffi::OsStr::to_str)
                    .and_then(|value| {
                        let count = value.parse::<usize>().ok()?;
                        (count.to_string() == value && (1..128).contains(&count)).then_some(count)
                    })
                else {
                    return usage_error();
                };
                Some(count)
            } else {
                None
            };
            let Some(path) = args.next().filter(|value| !value.is_empty()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let source = match read_authored_program() {
                Ok(value) => value,
                Err(code) => return code,
            };
            let path = Path::new(&path);
            let result = if let Some(count) = completed {
                authored_restart::save(path, &source, count)
            } else {
                authored_restart::resume(path, &source)
            };
            return match result {
                Ok(observations) => emit(&observations.to_string()),
                Err(error) => {
                    eprintln!("unable to save or resume synthetic boundary program: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("benchmark") => {
            use simumonde_medical::passive_bench::{BenchWorkload, MAX_REPETITIONS, run};
            let workload = args.next();
            let repetitions = args.next();
            let workload = match workload.as_deref().and_then(std::ffi::OsStr::to_str) {
                Some("passive-respiration") => BenchWorkload::Respiration,
                Some("calculated-scenario") => BenchWorkload::CalculatedScenario,
                _ => return usage_error(),
            };
            let Some(repetitions) = repetitions
                .as_deref()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|value| {
                    let parsed = value.parse::<u32>().ok()?;
                    (parsed.to_string() == value && (1..=MAX_REPETITIONS).contains(&parsed))
                        .then_some(parsed)
                })
            else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            return match run(workload, repetitions) {
                Ok(value) => emit(&value.to_string()),
                Err(error) => {
                    eprintln!("unable to benchmark fixed fixture: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("passive-save") => {
            let count = args.next();
            let path = args.next();
            let steps = match count.as_deref().and_then(std::ffi::OsStr::to_str) {
                Some("1") => 1,
                Some("2") => 2,
                _ => return usage_error(),
            };
            let Some(path) = path.filter(|value| !value.is_empty()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            return match simumonde_medical::scenario_restart::write_scenario_checkpoint(
                Path::new(&path),
                steps,
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("unable to save fixed scenario: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some("passive-resume" | "passive-prefix") => {
            let Some(path) = args.next().filter(|value| !value.is_empty()) else {
                return usage_error();
            };
            if args.next().is_some() {
                return usage_error();
            }
            let path = Path::new(&path);
            let record = if command.as_deref() == Some(std::ffi::OsStr::new("passive-prefix")) {
                simumonde_medical::scenario_restart::replay_scenario_prefix(path)
            } else {
                simumonde_medical::scenario_restart::resume_scenario(path)
            };
            return match record {
                Ok(record) => emit(&record.to_string()),
                Err(error) => {
                    eprintln!("unable to inspect or resume fixed scenario: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        _ => {}
    }
    if args.next().is_none() {
        match command.as_deref().and_then(std::ffi::OsStr::to_str) {
            Some("capabilities") => return emit(&simumonde_medical::capability_record()),
            Some("model-capabilities") => {
                return emit(&simumonde_medical::model_capabilities::model_capability_record());
            }

            Some("fixture") => {
                let subject = simumonde_medical::subject::BUILTIN_ADULT.id();
                return emit(&format!(
                    "schema=1\nsubject={subject}\nkind=fictional-adult\n"
                ));
            }
            Some("demo-circulation") => return emit_demo(Demo::Circulation),
            Some("demo-ventilation") => return emit_demo(Demo::Ventilation),
            Some("passive-respiration") => {
                return emit_physical(simumonde_medical::physical_demo::passive_respiration());
            }
            Some("synthetic-reservoir-ramp") => {
                use simumonde_medical::arterial_ramp_program::{MAX_INPUT, run};
                let mut bytes = Vec::new();
                if let Err(error) = io::stdin()
                    .lock()
                    .take((MAX_INPUT + 1) as u64)
                    .read_to_end(&mut bytes)
                {
                    eprintln!("unable to read synthetic reservoir ramp: {error}");
                    return ExitCode::FAILURE;
                }
                return match run(&bytes) {
                    Ok(report) => {
                        if io::stdout().lock().write_all(report.as_bytes()).is_ok() {
                            ExitCode::SUCCESS
                        } else {
                            ExitCode::FAILURE
                        }
                    }
                    Err(error) => {
                        eprintln!("{error}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("arterial-reservoir") => {
                return emit_physical(simumonde_medical::physical_demo::arterial_reservoir());
            }
            Some("passive-scenario") => {
                return match simumonde_medical::passive_scenario::passive_scenario() {
                    Ok(record) => emit(&record.to_string()),
                    Err(error) => {
                        eprintln!("unable to run fixed passive scenario: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("calculated-scenario") => {
                return match simumonde_medical::calculated_scenario::calculated_scenario() {
                    Ok(record) => emit(&record.to_string()),
                    Err(error) => {
                        eprintln!("unable to run calculated synthetic scenario: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("transfer-audit") => return emit_transfer_audit(),
            Some("coupled-feedback") => return emit_coupled_feedback(),
            Some("reciprocal-wall-run") => {
                let source = match read_authored_program() {
                    Ok(value) => value,
                    Err(code) => return code,
                };
                return emit_authored_reciprocal(&source, ReciprocalOperation::Run);
            }
            Some("shared-pressure-run") => {
                let source = match read_authored_program() {
                    Ok(value) => value,
                    Err(code) => return code,
                };
                return emit_authored_shared_pressure(&source);
            }
            Some("reciprocal-inert-fixture") => {
                return match simumonde_medical::reciprocal_inert_fixture::run_reciprocal_inert_fixture() {
                    Ok(value) => emit(&value),
                    Err(error) => {
                        eprintln!("unable to execute fictional reciprocal inert fixture: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("reciprocal-volume-gate-fixture") => {
                return match simumonde_medical::reciprocal_regulated_fixture::run_regulated_reciprocal_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional regulated fixture: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("directional-inert-advection") => {
                return match simumonde_medical::directional_advective_tracer_fixture::run_directional_tracer_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional directional advection: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("transient-inert-advection") => {
                return match simumonde_medical::transient_advective_tracer_fixture::run_transient_tracer_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional tracer advection: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("steady-inert-circulation") => {
                return match simumonde_medical::steady_circulating_tracer_fixture::run_steady_tracer_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional tracer circulation: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("chest-wall-reciprocal-fixture") => {
                return match simumonde_medical::chest_wall_reciprocal_fixture::run_reciprocal_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional reciprocal wall fixture: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("closed-return-fixture") => {
                return match simumonde_medical::chest_wall_closed_return_fixture::run_closed_return_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional return fixture: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("chest-wall-resolution-fixture") => {
                return match simumonde_medical::chest_wall_resolution_fixture::run_chest_wall_resolution_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to compare fictional wall resolution: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("chest-wall-closed-fixture") => {
                return match simumonde_medical::chest_wall_closed_fixture::run_chest_wall_closed_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional chest wall fixture: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("closed-shared-pressure-cycle") => {
                return match simumonde_medical::closed_shared_pressure_cycle::run_closed_shared_pressure_cycle() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional closed pressure cycle: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("closed-shared-pressure") => {
                return match simumonde_medical::closed_shared_pressure_fixture::run_closed_shared_pressure_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional closed pressure fixture: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("shared-pressure-fixture") => {
                return match simumonde_medical::shared_pressure_system::run_shared_pressure_fixture(
                ) {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to execute fictional shared pressure fixture: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("synthetic-joint-budget") => {
                return match simumonde_medical::synthetic_cardiorespiratory_fixture::run_joint_budget_fixture() {
                    Ok(view) => emit(&view),
                    Err(error) => {
                        eprintln!("unable to audit fictional joint phases: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("synthetic-cardiorespiratory") => {
                return match simumonde_medical::synthetic_cardiorespiratory_fixture::run_paired_cardiorespiratory_fixture() {
                    Ok(view) => emit(&view.to_string()),
                    Err(error) => {
                        eprintln!("unable to execute paired fictional coupling: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("parallel-respiration") => {
                return match simumonde_medical::parallel_respiration_fixture::run_parallel_respiration_fixture() {
                    Ok(view) => emit(&view.to_string()),
                    Err(error) => {
                        eprintln!("unable to execute fictional parallel respiration: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("arterial-rcr-cycle") => {
                return match simumonde_medical::arterial_rcr_fixture::run_periodic_rcr_fixture() {
                    Ok(view) => emit(&view.to_string()),
                    Err(error) => {
                        eprintln!("unable to execute fictional arterial RCR cycle: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("named-inert-exchange") => {
                return match simumonde_medical::named_exchange_fixture::compare_named_exchange() {
                    Ok(view) => emit(&view.to_string()),
                    Err(error) => {
                        eprintln!("unable to execute named fictional exchange: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("synthetic-feedback") => {
                return match simumonde_medical::feedback_fixture::feedback_fixture() {
                    Ok(record) => emit(&record.to_string()),
                    Err(error) => {
                        eprintln!("unable to run synthetic feedback fixture: {error:?}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }
    usage_error()
}

fn read_authored_program() -> Result<Vec<u8>, ExitCode> {
    use simumonde_medical::authored_program::MAX_AUTHORED_PROGRAM_BYTES;
    let mut buffer = Vec::new();
    if let Err(error) = io::stdin()
        .lock()
        .take(MAX_AUTHORED_PROGRAM_BYTES as u64 + 1)
        .read_to_end(&mut buffer)
    {
        eprintln!("unable to read synthetic boundary program: {error}");
        return Err(ExitCode::FAILURE);
    }
    Ok(buffer)
}

fn emit_authored_run(source: &[u8]) -> ExitCode {
    use simumonde_medical::{authored_restart::authored_boundaries, authored_runner::run_authored};
    let drives = match authored_boundaries(source) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("invalid synthetic boundary program: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    match run_authored(&drives) {
        Ok(observations) => emit(&observations.to_string()),
        Err(error) => {
            eprintln!("unable to run synthetic boundary program: {error:?}");
            ExitCode::FAILURE
        }
    }
}

fn selected_joint_setup(
    args: &mut impl Iterator<Item = std::ffi::OsString>,
) -> Result<simumonde_medical::chest_wall_reciprocal_pair::ChestWallReciprocalPair, ExitCode> {
    use simumonde_medical::{
        authored_joint_passive::demonstration_initial, authored_joint_setup::read_joint_setup,
    };
    let Some(flag) = args.next() else {
        return Ok(demonstration_initial());
    };
    if flag != "--setup" {
        return Err(usage_error());
    }
    let Some(path) = args.next().filter(|x| !x.is_empty()) else {
        return Err(usage_error());
    };
    if args.next().is_some() {
        return Err(usage_error());
    }
    read_joint_setup(Path::new(&path)).map_err(|error| {
        eprintln!("invalid mechanical joint setup: {error:?}");
        ExitCode::FAILURE
    })
}

fn emit_joint_common_comparison(
    comparison: simumonde_medical::authored_joint_comparison::JointCommonBoundaryComparison,
) -> ExitCode {
    use std::fmt::Write as _;
    let mut out =
        String::from("simumonde-joint-common-boundaries-v1\texact-endpoints-only\tnot-clinical\n");
    writeln!(out, "fork_elapsed_ms\t{}", comparison.fork_elapsed_ms).unwrap();
    writeln!(
        out,
        "unpaired_endpoints\t{}\t{}",
        comparison.baseline_only_endpoints, comparison.alternate_only_endpoints
    )
    .unwrap();
    out.push_str(concat!(
        "elapsed_ms\tbaseline_steps\talternate_steps\tbaseline_A_ml\talternate_A_ml\t",
        "baseline_cumulative_external_J\talternate_cumulative_external_J\t",
        "baseline_cumulative_physical_loss_J\talternate_cumulative_physical_loss_J\t",
        "baseline_cumulative_implicit_loss_J\talternate_cumulative_implicit_loss_J\n",
    ));
    for row in comparison.rows {
        write!(
            out,
            "{}\t{}\t{}",
            row.elapsed_ms, row.baseline_steps, row.alternate_steps
        )
        .unwrap();
        for value in row
            .liquid_a_ml
            .into_iter()
            .chain(row.external_work_j)
            .chain(row.physical_loss_j)
            .chain(row.implicit_loss_j)
        {
            write!(out, "\t{value:.17e}").unwrap();
        }
        out.push('\n');
    }
    out.push_str("complete\n");
    emit(&out)
}

fn emit_joint_comparison(
    comparison: simumonde_medical::authored_joint_comparison::JointComparison,
) -> ExitCode {
    use std::fmt::Write as _;
    let mut out =
        String::from("simumonde-joint-comparison-v1\talternate-minus-baseline\tnot-clinical\n");
    writeln!(out, "fork_elapsed_ms\t{}", comparison.fork_elapsed_ms).unwrap();
    out.push_str(concat!(
        "elapsed_ms\tbaseline_A_ml\talternate_A_ml\tdelta_A_ml\t",
        "baseline_external_J\talternate_external_J\tdelta_external_J\t",
        "baseline_physical_loss_J\talternate_physical_loss_J\tdelta_physical_loss_J\n",
    ));
    for r in comparison.rows {
        write!(out, "{}", r.baseline.frame.elapsed_ms).unwrap();
        for x in [
            r.baseline.frame.liquid_ml[0],
            r.alternate.frame.liquid_ml[0],
            r.liquid_a_delta_ml,
            r.baseline.external_work_j,
            r.alternate.external_work_j,
            r.external_work_delta_j,
            r.baseline.physical_loss_j,
            r.alternate.physical_loss_j,
            r.physical_loss_delta_j,
        ] {
            write!(out, "\t{x:.17e}").unwrap();
        }
        out.push('\n');
    }
    out.push_str("complete\n");
    emit(&out)
}

fn emit_joint_work_rows(run: simumonde_medical::authored_joint_passive::JointRun) -> ExitCode {
    use simumonde_medical::authored_joint_passive::JOINT_EXECUTION_POLICY;
    use std::fmt::Write as _;
    let mut out =
        format!("simumonde-authored-joint-work-v1\t{JOINT_EXECUTION_POLICY}\tnot-clinical\n");
    out.push_str("elapsed_ms\tair0_L\tair1_L\tliquid_a_ml\tliquid_b_ml\texternal_J\tstored_J\tphysical_loss_J\timplicit_loss_J\tuncorrected_residual_J\tbound_J\n");
    for r in run.rows {
        write!(out, "{}", r.frame.elapsed_ms).unwrap();
        for v in [
            r.frame.air_excursion_l[0],
            r.frame.air_excursion_l[1],
            r.frame.liquid_ml[0],
            r.frame.liquid_ml[1],
            r.external_work_j,
            r.stored_change_j,
            r.physical_loss_j,
            r.implicit_loss_j,
            r.uncorrected_residual_j,
            r.bound_j,
        ] {
            write!(out, "\t{v:.17e}").unwrap();
        }
        out.push('\n');
    }
    out.push_str("complete\n");
    emit(&out)
}

fn emit_joint_passive_reference() -> ExitCode {
    use simumonde_medical::{
        chest_wall_closed_system::HeldChestWallPhase, chest_wall_mechanics::ChestWallMechanics,
        chest_wall_reciprocal_pair::ChestWallReciprocalPair,
        closed_compliant_pair::ClosedCompliantPair, joint_passive_work::advance_joint_passive_work,
        respiratory_mechanics::HeldAirwayPressure, shared_gauge_pressure::GaugePressurePa,
        units::StepMs,
    };
    use std::fmt::Write as _;
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2])
        .expect("fixed fixture air coefficients");
    let liquid = ClosedCompliantPair::new(120.0, 80.0, 2.0, 2.0, 0.5)
        .expect("fixed fixture liquid coefficients");
    let mut joint =
        ChestWallReciprocalPair::new(air, liquid, 120.0).expect("fixed fixture compatible owners");
    let mut sampled = joint;
    let mut out = String::from(concat!(
        "simumonde-joint-passive-reference-v1\tdiscrete-closure-only\tmedical-use-unsupported\n",
        "elapsed_ms\tjoint_air0_L\tjoint_air1_L\tjoint_liquid_A_ml\tjoint_liquid_B_ml\t",
        "sampled_liquid_A_ml\tjoint_external_J\tjoint_stored_change_J\tjoint_physical_loss_J\t",
        "joint_implicit_loss_J\tjoint_uncorrected_residual_J\tjoint_bound_J\tsampled_interface_defect_J\n",
    ));
    for (ms, airway, muscle, external_b) in [
        (1000, 1.0, 0.0, 0.0),
        (500, 0.75, 0.15, -2.0),
        (1250, -0.2, -0.1, 1.0),
    ] {
        let held = HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(airway).expect("fixed fixture airway"),
            muscle: HeldAirwayPressure::from_cmh2o(muscle).expect("fixed fixture muscle"),
            external_b: GaugePressurePa::from_pa(external_b).expect("fixed fixture B gauge"),
        };
        let dt = StepMs::from_millis(ms).unwrap();
        let row = match advance_joint_passive_work(&mut joint, dt, held) {
            Ok(row) => row,
            Err(error) => {
                eprintln!("fictional joint work not verified: {error:?}");
                return ExitCode::FAILURE;
            }
        };
        let other = match sampled.advance_passive_work(dt, held) {
            Ok(row) => row,
            Err(error) => {
                eprintln!("fictional sampled reference not verified: {error:?}");
                return ExitCode::FAILURE;
            }
        };
        write!(out, "{}", row.frame.elapsed_ms).unwrap();
        for v in [
            row.frame.air_excursion_l[0],
            row.frame.air_excursion_l[1],
            row.frame.liquid_ml[0],
            row.frame.liquid_ml[1],
            other.liquid.step.a_ml,
            row.external_work_j,
            row.stored_change_j,
            row.physical_loss_j,
            row.implicit_loss_j,
            row.uncorrected_residual_j,
            row.bound_j,
            other.sampled_interface_defect_j,
        ] {
            write!(out, "\t{v:.17e}").unwrap();
        }
        out.push('\n');
    }
    out.push_str("complete\t3\n");
    emit(&out)
}

fn emit_passive_work_fixture() -> ExitCode {
    use simumonde_medical::{
        chest_wall_closed_system::HeldChestWallPhase, chest_wall_mechanics::ChestWallMechanics,
        chest_wall_reciprocal_pair::ChestWallReciprocalPair,
        closed_compliant_pair::ClosedCompliantPair, respiratory_mechanics::HeldAirwayPressure,
        shared_gauge_pressure::GaugePressurePa, units::StepMs,
    };
    use std::fmt::Write as _;
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2])
        .expect("fixed fixture air coefficients");
    let liquid = ClosedCompliantPair::new(120.0, 80.0, 2.0, 2.0, 0.5)
        .expect("fixed fixture liquid coefficients");
    let mut model =
        ChestWallReciprocalPair::new(air, liquid, 120.0).expect("fixed fixture compatible owners");
    let mut out = String::from(concat!(
        "simumonde-sampled-passive-work-v1\tmedical-use-unsupported\tnot-conservation\n",
        "elapsed_ms\tliquid_a_ml\tliquid_b_ml\theld_L\tnext_L\tA_gauge_Pa\t",
        "wall_rebase_J\telastic_A_work_J\tinterface_defect_J\texternal_J\tstored_change_J\t",
        "dissipated_J\tresidual_accounted_J\tresidual_bound_J\tliquid_muscle_work_J\n",
    ));
    for (ms, airway, muscle, external_b) in [
        (1000, 1.0, 0.0, 0.0),
        (500, 0.75, 0.15, -2.0),
        (1250, -0.2, -0.1, 1.0),
    ] {
        let held = HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(airway).expect("fixed fixture airway"),
            muscle: HeldAirwayPressure::from_cmh2o(muscle).expect("fixed fixture muscle"),
            external_b: GaugePressurePa::from_pa(external_b).expect("fixed fixture B gauge"),
        };
        let row = match model.advance_passive_work(StepMs::from_millis(ms).unwrap(), held) {
            Ok(row) => row,
            Err(error) => {
                eprintln!("fictional passive work not verified: {error:?}");
                return ExitCode::FAILURE;
            }
        };
        write!(out, "{}", row.liquid.step.elapsed_ms).unwrap();
        for value in [
            row.liquid.step.a_ml,
            row.liquid.step.b_ml,
            row.held_displacement_l,
            row.next_displacement_l,
            row.applied_external_a.pascals(),
            row.air_wall_rebase_j,
            row.sampled_internal_liquid_work_j,
            row.sampled_interface_defect_j,
            row.external_work_j,
            row.stored_change_j,
            row.dissipated_j,
            row.residual_after_defect_j,
            row.residual_bound_j,
            row.liquid_muscle_work_j,
        ] {
            write!(out, "\t{value:.17e}").unwrap();
        }
        out.push('\n');
    }
    out.push_str("complete\t3\n");
    emit(&out)
}

fn emit_wall_energy(source: &[u8]) -> ExitCode {
    use simumonde_medical::authored_wall_energy::WallEnergyProgram;
    let program = match WallEnergyProgram::parse(source) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("invalid fictional wall energy program: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let report = match program.run() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("fictional wall energy phase not verified: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut record = String::new();
    if report.render(&mut record).is_err() {
        eprintln!("unable to format wall ledger");
        return ExitCode::FAILURE;
    }
    emit(&record)
}

fn emit_authored_shared_pressure(source: &[u8]) -> ExitCode {
    use simumonde_medical::{
        authored_shared_pressure::AuthoredSharedPressureProgram,
        authored_shared_pressure_run::run_authored_shared_pressure,
        shared_pressure_system::demo_shared_pressure_state,
    };
    use std::fmt::Write as _;
    let program = match AuthoredSharedPressureProgram::parse(source) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("invalid fictional shared pressure program: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut system = match demo_shared_pressure_state() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to initialize fictional model: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let rows = match run_authored_shared_pressure(&mut system, &program) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to run fictional shared pressure program: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut record = String::from(concat!(
        "schema=1\nmodel=authored-shared-pressure\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "start_ms\tend_ms\texternal_pa\tairway_pa\tliquid_source_pa\tliquid_sink_pa\tdrive_cmh2o\tregion_0_l\tregion_1_l\tliquid_ml\tliquid_pressure_pa\tentered_ml\texited_ml\tclosure_error_ml\n"
    ));
    for row in rows {
        let o = row.observation;
        writeln!(
            record,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.start_ms,
            row.end_ms,
            row.held.external.pascals(),
            row.held.airway.pascals(),
            row.held.liquid_source.pascals(),
            row.held.liquid_sink.pascals(),
            o.airway_minus_external_cmh2o,
            o.respiratory.regions[0].volume_excursion_l,
            o.respiratory.regions[1].volume_excursion_l,
            o.liquid.volume_ml,
            o.liquid.chamber.pascals(),
            o.liquid.entered_ml,
            o.liquid.exited_ml,
            o.liquid_balance_error_ml,
        )
        .expect("writing to a String is infallible");
    }
    emit(&record)
}

#[derive(Clone, Copy)]
enum RegulatedOperation<'a> {
    Run,
    Observe {
        period_ms: u64,
        channel: simumonde_medical::regulated_reciprocal_observation::ReciprocalObservationChannel,
    },
    Save {
        steps: usize,
        path: &'a Path,
    },
    Resume(&'a Path),
}

fn emit_regulated_reciprocal(
    source: &[u8],
    gate: simumonde_medical::reciprocal_volume_gate::ReciprocalVolumeGate,
    mode: RegulatedOperation<'_>,
) -> ExitCode {
    use simumonde_medical::{
        authored_reciprocal_program::AuthoredReciprocalProgram,
        authored_reciprocal_regulated::run_regulated_reciprocal,
        authored_reciprocal_regulated_restart::{
            resume_regulated_reciprocal, save_regulated_reciprocal,
        },
        reciprocal_volume_gate::GateState,
    };
    use std::fmt::Write as _;
    let mut system = match new_cli_reciprocal_model() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to initialize fictional regulated reciprocal wall: {error}");
            return ExitCode::FAILURE;
        }
    };
    let result = match mode {
        RegulatedOperation::Run | RegulatedOperation::Observe { .. } => {
            AuthoredReciprocalProgram::parse(source)
                .map_err(|error| format!("{error:?}"))
                .and_then(|program| {
                    let mut initial_gate = GateState::Idle;
                    run_regulated_reciprocal(&mut system, &mut initial_gate, gate, &program)
                        .map_err(|error| format!("{error:?}"))
                })
        }
        RegulatedOperation::Save { steps, path } => {
            save_regulated_reciprocal(system, gate, source, steps, path)
                .map_err(|error| format!("{error:?}"))
        }
        RegulatedOperation::Resume(path) => resume_regulated_reciprocal(system, gate, source, path)
            .map_err(|error| format!("{error:?}")),
    };
    let trace = match result {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to execute fictional regulated reciprocal program: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let RegulatedOperation::Observe { period_ms, channel } = mode {
        return emit_regulated_observations(&trace, period_ms, channel);
    }
    let mut record = String::from(concat!(
        "schema=1\nmodel=authored-regulated-reciprocal-wall\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "start_ms\tend_ms\tobserved_air_l\tgate_before\tgate_after\tauthored_airway_cmh2o\t",
        "applied_airway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\tend_air_l\ta_ml\tb_ml\n"
    ));
    let gate_name = |state| match state {
        GateState::Idle => "idle",
        GateState::Engaged => "engaged",
    };
    for row in trace {
        let o = row.observation;
        let l = o.liquid.state;
        let [a, b] = o.air.volumes_l;
        writeln!(
            record,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.start_ms,
            row.end_ms,
            row.observed_total_air_l,
            gate_name(row.gate_before),
            gate_name(row.gate_after),
            row.authored.held.airway.get(),
            row.applied_airway.get(),
            row.authored.held.muscle.get(),
            row.authored.held.external_b.pascals(),
            row.authored.return_ml_per_s,
            a + b,
            l.a_ml,
            l.b_ml,
        )
        .expect("writing to a String is infallible");
    }
    emit(&record)
}

fn emit_regulated_observations(
    frames: &[simumonde_medical::authored_reciprocal_regulated::RegulatedReciprocalFrame],
    period_ms: u64,
    channel: simumonde_medical::regulated_reciprocal_observation::ReciprocalObservationChannel,
) -> ExitCode {
    use simumonde_medical::{
        regulated_reciprocal_sampling::sample_regulated_reciprocal,
        synthetic_observation::Availability,
    };
    use std::fmt::Write as _;
    let sample = match sample_regulated_reciprocal(frames, period_ms, channel) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to sample fictional regulated observations: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut record = format!(
        concat!(
            "schema=1\nmodel=regulated-reciprocal-observation\n",
            "intended_use=fictional-simulation\nclinical_use=unsupported\n",
            "period_ms={}\nchannel={}\nunit={}\nsampled_ms\tsource_ms\tstatus\tvalue\n"
        ),
        period_ms,
        channel.as_str(),
        channel.unit(),
    );
    for row in sample {
        let t = row.sampled_ms;
        match row.reading {
            None => writeln!(record, "{t}\t\tno-source\t"),
            Some(reading) => match reading.availability {
                Availability::Available(value) => {
                    writeln!(record, "{t}\t{}\tavailable\t{value}", reading.source_ms)
                }
                Availability::Unavailable => {
                    writeln!(record, "{t}\t{}\tunavailable\t", reading.source_ms)
                }
            },
        }
        .expect("writing to a String is infallible");
    }
    emit(&record)
}

enum ReciprocalOperation<'a> {
    Run,
    Save { steps: usize, path: &'a Path },
    Resume(&'a Path),
    Branch(&'a Path),
}

fn emit_authored_reciprocal(source: &[u8], mode: ReciprocalOperation<'_>) -> ExitCode {
    use simumonde_medical::{
        authored_reciprocal_program::AuthoredReciprocalProgram,
        authored_reciprocal_restart::{
            branch_authored_reciprocal, resume_authored_reciprocal, save_authored_reciprocal,
        },
        authored_reciprocal_runner::run_authored_reciprocal,
    };
    use std::fmt::Write as _;
    let mut system = match new_cli_reciprocal_model() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to initialize fictional reciprocal wall: {error}");
            return ExitCode::FAILURE;
        }
    };
    let result = match mode {
        ReciprocalOperation::Run => AuthoredReciprocalProgram::parse(source)
            .map_err(|error| format!("{error:?}"))
            .and_then(|program| {
                run_authored_reciprocal(&mut system, &program).map_err(|error| format!("{error:?}"))
            }),
        ReciprocalOperation::Save { steps, path } => {
            save_authored_reciprocal(system, source, steps, path)
                .map_err(|error| format!("{error:?}"))
        }
        ReciprocalOperation::Resume(path) => {
            resume_authored_reciprocal(system, source, path).map_err(|error| format!("{error:?}"))
        }
        ReciprocalOperation::Branch(path) => {
            branch_authored_reciprocal(system, source, path).map_err(|error| format!("{error:?}"))
        }
    };
    let trace = match result {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to execute fictional reciprocal wall program: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut record = String::from(concat!(
        "schema=1\nmodel=authored-reciprocal-wall\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "start_ms\tend_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\toccupancy_displacement_l\texternal_a_pa\tair_region_0_l\tair_region_1_l\ta_ml\tb_ml\tpassive_a_to_b_ml\treturn_b_to_a_ml\tnet_a_to_b_ml\n"
    ));
    for row in trace {
        let o = row.observation;
        let l = o.liquid;
        writeln!(
            record,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.start_ms,
            row.end_ms,
            row.phase.held.airway.get(),
            row.phase.held.muscle.get(),
            row.phase.held.external_b.pascals(),
            row.phase.return_ml_per_s,
            o.held_liquid_displacement_l,
            o.applied_external_a.pascals(),
            o.air.volumes_l[0],
            o.air.volumes_l[1],
            l.state.a_ml,
            l.state.b_ml,
            l.state.transferred_a_to_b_ml,
            l.returned_b_to_a_ml,
            l.net_transferred_a_to_b_ml,
        )
        .expect("writing to a String is infallible");
    }
    emit(&record)
}

fn new_cli_reciprocal_model()
-> Result<simumonde_medical::chest_wall_reciprocal_pair::ChestWallReciprocalPair, String> {
    use simumonde_medical::{
        chest_wall_mechanics::ChestWallMechanics,
        chest_wall_reciprocal_pair::ChestWallReciprocalPair,
        closed_compliant_pair::ClosedCompliantPair,
    };
    use std::f64::consts::LN_2;
    // Fixed fictional engineering parameters, not a medical configuration.
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2])
        .map_err(|error| format!("{error:?}"))?;
    let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, LN_2 / 2.0)
        .map_err(|error| format!("{error:?}"))?;
    ChestWallReciprocalPair::new(air, liquid, 100.0).map_err(|error| format!("{error:?}"))
}

fn emit_reciprocal_benchmark(source: &[u8], reference_path: &Path) -> ExitCode {
    use simumonde_medical::{
        authored_program::MAX_AUTHORED_PROGRAM_BYTES,
        authored_reciprocal_program::AuthoredReciprocalProgram,
        authored_reciprocal_runner::run_authored_reciprocal,
        reciprocal_benchmark_compare::compare_reciprocal_benchmark,
        reciprocal_benchmark_reference::ReciprocalBenchmarkReference,
    };
    use std::fs::{File, symlink_metadata};
    let compare = || -> Result<_, String> {
        if !symlink_metadata(reference_path)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_file()
        {
            return Err("reference must be a regular file".into());
        }
        let file = File::open(reference_path).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("reference must be a regular file".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_AUTHORED_PROGRAM_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let reference =
            ReciprocalBenchmarkReference::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let program = AuthoredReciprocalProgram::parse(source).map_err(|e| format!("{e:?}"))?;
        let trace = run_authored_reciprocal(&mut new_cli_reciprocal_model()?, &program)
            .map_err(|e| format!("{e:?}"))?;
        compare_reciprocal_benchmark(&trace, &reference).map_err(|e| format!("{e:?}"))
    };
    let report = match compare() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to compare fictional reciprocal benchmark: {error}");
            return ExitCode::FAILURE;
        }
    };
    let matched = report.first_mismatch_ms.is_none();
    let code = emit(&format!(
        concat!(
            "schema=1\nmodel=reciprocal-wall-benchmark\n",
            "intended_use=fictional-simulation\nclinical_use=unsupported\n",
            "matched={}\nrows_compared={}\nmax_air_error_l={}\nmax_liquid_a_error_ml={}\n",
            "max_held_a_error_pa={}\nfirst_mismatch_ms={}\n"
        ),
        matched,
        report.rows_compared,
        report.max_air_error_l,
        report.max_liquid_a_error_ml,
        report.max_held_a_error_pa,
        report
            .first_mismatch_ms
            .map_or_else(|| String::from("none"), |time| time.to_string())
    ));
    if matched { code } else { ExitCode::FAILURE }
}

fn emit_refined_reciprocal(
    source: &[u8],
    max_coarse: usize,
    tolerance: simumonde_medical::chest_wall_phase_refinement::RefinementTolerance,
) -> ExitCode {
    use simumonde_medical::{
        authored_reciprocal_program::AuthoredReciprocalProgram,
        authored_reciprocal_refined::run_refined_reciprocal_program,
    };
    use std::fmt::Write as _;
    let result = (|| -> Result<_, String> {
        let program = AuthoredReciprocalProgram::parse(source).map_err(|e| format!("{e:?}"))?;
        let mut model = new_cli_reciprocal_model()?;
        run_refined_reciprocal_program(&mut model, &program, max_coarse, tolerance)
            .map_err(|e| format!("{e:?}"))
    })();
    let phases = match result {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to refine fictional reciprocal wall program: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut record = String::from(concat!(
        "schema=1\nmodel=authored-refined-reciprocal-wall\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "agreement=coarse-fine-terminal-difference\n",
        "start_ms\tend_ms\tfine_substeps\tair_0_l\tair_1_l\tliquid_a_ml\twall_cmh2o\tair_0_delta_l\tair_1_delta_l\tliquid_a_delta_ml\twall_delta_cmh2o\tpassive_a_to_b_ml\treturned_b_to_a_ml\tnet_a_to_b_ml\n"
    ));
    for row in phases {
        writeln!(
            record,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.start_ms,
            row.end_ms,
            row.fine_substeps,
            row.fine.air.volumes_l[0],
            row.fine.air.volumes_l[1],
            row.fine.liquid.state.a_ml,
            row.fine.air.pleural_end_cmh2o,
            row.deltas.air_l[0],
            row.deltas.air_l[1],
            row.deltas.liquid_a_ml,
            row.deltas.pleural_cmh2o,
            row.passive_transferred_a_to_b_ml,
            row.returned_b_to_a_ml,
            row.net_transferred_a_to_b_ml
        )
        .expect("writing to a String is infallible");
    }
    emit(&record)
}

fn usage_error() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn emit(record: &str) -> ExitCode {
    match io::stdout().lock().write_all(record.as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("unable to write record: {error}");
            ExitCode::FAILURE
        }
    }
}

enum Demo {
    Circulation,
    Ventilation,
}

fn emit_demo(demo: Demo) -> ExitCode {
    use simumonde_medical::{
        circulation_demo::{ExchangeRates, RedistributionDemo},
        units::StepMs,
        ventilation_demo::{MixingInput, MixingState},
    };

    let record = match demo {
        Demo::Circulation => {
            let time = StepMs::from_millis(1000).expect("fixed positive step");
            let rate = core::f64::consts::LN_2 / 2000.0;
            ExchangeRates::from_per_millisecond(rate, rate)
                .and_then(|rates| RedistributionDemo::new(rates, 8.0, 0.0))
                .and_then(|mut model| {
                    model.advance(time)?;
                    let (a, b) = model.quantities();
                    Ok(format!(
                        "schema=1\nmodel=fictional-circulation-arithmetic\nunits=arbitrary\nelapsed_ms={}\na={a:.9}\nb={b:.9}\n",
                        model.elapsed().as_millis()
                    ))
                })
                .map_err(|error| format!("{error:?}"))
        }
        Demo::Ventilation => {
            let time = StepMs::from_millis(1000).expect("fixed positive step");
            MixingState::new(2.0)
                .and_then(|state| {
                    let step = state.step(time, MixingInput::new(10.0, core::f64::consts::LN_2)?);
                    Ok(format!(
                        "schema=1\nmodel=fictional-ventilation-arithmetic\nunits=arbitrary\nelapsed_ms={}\nscalar={:.9}\nnet_exchange={:.9}\n",
                        time.as_millis(),
                        step.state.scalar(),
                        step.state.net_exchange()
                    ))
                })
                .map_err(|error| format!("{error:?}"))
        }
    };
    match record {
        Ok(value) => emit(&value),
        Err(error) => {
            eprintln!("unable to run fixed demonstration: {error}");
            ExitCode::FAILURE
        }
    }
}

fn emit_physical<T: std::fmt::Display>(
    record: Result<T, simumonde_medical::physical_demo::PhysicalDemoError>,
) -> ExitCode {
    match record {
        Ok(value) => emit(&value.to_string()),
        Err(error) => {
            eprintln!("unable to run fixed physical fixture: {error:?}");
            ExitCode::FAILURE
        }
    }
}

fn emit_transfer_audit() -> ExitCode {
    use std::fmt::Write as _;
    let rows = match simumonde_medical::transfer_audit::audit_fixed_transfer() {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("unable to audit fixed synthetic transfer: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut record = String::from(concat!(
        "schema=1\nfixture=transfer-audit\nintended_use=fictional-simulation\n",
        "scope=fixed-volume-integer-rounding\n",
        "partitions\tstep_ms\tfinal_air_nmol\tanalytical_air_nmol\terror_nmol\tbound_nmol\n"
    ));
    for row in rows {
        writeln!(
            &mut record,
            "{}\t{}\t{}\t{}\t{}\t{}",
            row.partitions,
            row.step_ms,
            row.final_air_nmol,
            row.analytical_air_nmol,
            row.error_nmol,
            row.bound_nmol,
        )
        .expect("formatting into a string cannot fail");
    }
    emit(&record)
}

fn emit_coupled_feedback() -> ExitCode {
    use simumonde_medical::{
        coupled_feedback::coupled_feedback_fixture, exchange_contract::ExchangeDirection,
    };
    use std::fmt::Write as _;

    let fixture = match coupled_feedback_fixture() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to run coupled synthetic feedback fixture: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let mut buffer = format!(
        "schema={}\nfixture=coupled-feedback\nintended_use=fictional-simulation\nsubject={}\n",
        fixture.schema, fixture.subject
    );
    buffer.push_str(concat!(
        "branch\telapsed_ms\tdisturbance_cmh2o\tcommand_cmh2o\tair_excursion_l\t",
        "transfer_direction\ttransfer_nmol\tair_nmol\tfluid_nmol\ttotal_nmol\n"
    ));
    for row in fixture.observations {
        for (branch, command, report) in [
            ("open", row.open_command.get(), row.open),
            ("corrected", row.corrected_command.get(), row.corrected),
        ] {
            let frame = report.committed;
            let amount = report.proposal.amount.get();
            let direction = match (amount, report.proposal.direction) {
                (0, _) => "none",
                (_, ExchangeDirection::AirToFluid) => "air-to-fluid",
                (_, ExchangeDirection::FluidToAir) => "fluid-to-air",
            };
            writeln!(
                &mut buffer,
                "{branch}\t{}\t{}\t{command}\t{}\t{direction}\t{amount}\t{}\t{}\t{}",
                frame.elapsed.as_millis(),
                row.disturbance.get(),
                frame.respiratory.volume_excursion_l,
                frame.exchange.air().get(),
                frame.exchange.fluid().get(),
                frame.exchange.total_nanomoles(),
            )
            .expect("writing to an owned String cannot fail");
        }
    }
    emit(&buffer)
}

#[derive(Clone, Copy)]
enum InertOperation<'a> {
    Run,
    Observe {
        period_ms: u64,
        channel: simumonde_medical::authored_reciprocal_inert_observation::InertTrialChannel,
    },
    Save {
        steps: usize,
        path: &'a Path,
    },
    Resume(&'a Path),
    Branch(&'a Path),
    Retune(simumonde_medical::authored_inert_retune::AuthoredAirRetune),
    RetuneSave {
        update: simumonde_medical::authored_inert_retune::AuthoredAirRetune,
        steps: usize,
        path: &'a Path,
    },
    RetuneResume {
        update: simumonde_medical::authored_inert_retune::AuthoredAirRetune,
        path: &'a Path,
    },
}

fn emit_authored_reciprocal_inert(source: &[u8], operation: InertOperation<'_>) -> ExitCode {
    use simumonde_medical::{
        authored_inert_retune::run_authored_inert_retune,
        authored_inert_retune_restart::{resume_authored_inert_retune, save_authored_inert_retune},
        authored_reciprocal_inert::run_authored_reciprocal_inert,
        authored_reciprocal_inert_observation::sample_authored_reciprocal_inert,
        authored_reciprocal_inert_restart::{
            branch_authored_reciprocal_inert, resume_authored_reciprocal_inert,
            save_authored_reciprocal_inert,
        },
        authored_reciprocal_program::AuthoredReciprocalProgram,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
        synthetic_observation::Availability,
    };
    use std::fmt::Write as _;
    let mut trial = match new_reciprocal_inert_fixture_trial() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to initialize fictional authored inert trial: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let trace = match operation {
        InertOperation::Run | InertOperation::Observe { .. } => {
            AuthoredReciprocalProgram::parse(source)
                .map_err(|error| format!("{error:?}"))
                .and_then(|program| {
                    run_authored_reciprocal_inert(&mut trial, &program)
                        .map_err(|error| format!("{error:?}"))
                })
        }
        InertOperation::Save { steps, path } => {
            save_authored_reciprocal_inert(trial, source, steps, path)
                .map_err(|error| format!("{error:?}"))
        }
        InertOperation::Resume(path) => resume_authored_reciprocal_inert(trial, source, path)
            .map_err(|error| format!("{error:?}")),
        InertOperation::Branch(path) => branch_authored_reciprocal_inert(trial, source, path)
            .map_err(|error| format!("{error:?}")),
        InertOperation::RetuneSave {
            update,
            steps,
            path,
        } => save_authored_inert_retune(trial, source, update, steps, path)
            .map_err(|error| format!("{error:?}")),
        InertOperation::RetuneResume { update, path } => {
            resume_authored_inert_retune(trial, source, update, path)
                .map_err(|error| format!("{error:?}"))
        }
        InertOperation::Retune(update) => AuthoredReciprocalProgram::parse(source)
            .map_err(|error| format!("{error:?}"))
            .and_then(|program| {
                run_authored_inert_retune(&mut trial, &program, update)
                    .map_err(|error| format!("{error:?}"))
            }),
    };
    let rows = match trace {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to execute fictional authored inert trial: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let InertOperation::Observe { period_ms, channel } = operation {
        let points = match sample_authored_reciprocal_inert(&rows, period_ms, channel) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("unable to observe fictional authored inert trial: {error:?}");
                return ExitCode::FAILURE;
            }
        };
        let mut record = format!(
            concat!(
                "schema=1\nmodel=authored-reciprocal-inert-observation\n",
                "intended_use=fictional-simulation\nclinical_use=unsupported\n",
                "period_ms={}\nchannel={}\nunit={}\nsampled_ms\tsource_ms\tstatus\tvalue\n"
            ),
            period_ms,
            channel.as_str(),
            channel.unit()
        );
        for row in points {
            let t = row.sampled_ms;
            match row.reading {
                None => writeln!(record, "{t}\t\tno-source\t"),
                Some(reading) => match reading.availability {
                    Availability::Available(value) => {
                        writeln!(record, "{t}\t{}\tavailable\t{value}", reading.source_ms)
                    }
                    Availability::Unavailable => {
                        writeln!(record, "{t}\t{}\tunavailable\t", reading.source_ms)
                    }
                },
            }
            .expect("writing to a String is infallible");
        }
        return emit(&record);
    }
    let mut record = String::from(concat!(
        "schema=1\nmodel=authored-reciprocal-inert-trial\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "mixing=explicit-old-donor-per-held-phase\n",
    ));
    if let InertOperation::Retune(update) = operation {
        let changed_at = rows[update.after_phases - 1].end_ms;
        writeln!(record, "retune_after_phases={}\nretune_at_ms={}\nnew_coefficients_r0_r1_c0_c1_wall={},{},{},{},{}",
            update.after_phases, changed_at, update.resistance[0], update.resistance[1],
            update.compliance[0], update.compliance[1], update.wall_compliance,
        ).expect("writing to a String is infallible");
    }
    record.push_str(concat!(
        "start_ms\tend_ms\tauthored_airway_cmh2o\tauthored_muscle_cmh2o\tauthored_external_b_pa\t",
        "authored_return_ml_per_s\theld_liquid_displacement_l\tstart_reference_a_pa\tend_air_l\t",
        "a_ml\tb_ml\tpassive_ab_ml\tpassive_ba_ml\treturn_ba_ml\tnet_ab_ml\tinert_ab\tinert_ba\tinert_a\tinert_b\n"
    ));
    for row in rows {
        let m = row.observation.mechanics;
        let l = m.liquid.liquid;
        let i = row.observation.tracer;
        let [a, b] = m.air.volumes_l;
        writeln!(
            record,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.start_ms,
            row.end_ms,
            row.phase.held.airway.get(),
            row.phase.held.muscle.get(),
            row.phase.held.external_b.pascals(),
            row.phase.return_ml_per_s,
            m.held_liquid_displacement_l,
            m.applied_external_a.pascals(),
            a + b,
            l.state.a_ml,
            l.state.b_ml,
            m.liquid.forward_a_to_b_ml,
            m.liquid.reverse_b_to_a_ml,
            l.returned_b_to_a_ml,
            l.net_transferred_a_to_b_ml,
            i.moved_a_to_b_amount,
            i.moved_b_to_a_amount,
            i.state.a_amount,
            i.state.b_amount,
        )
        .expect("writing to a String is infallible");
    }
    emit(&record)
}

fn emit_inert_counterfactual(
    baseline: &[u8],
    channel: simumonde_medical::authored_reciprocal_inert_observation::InertTrialChannel,
    checkpoint: &Path,
    alternate_path: &Path,
) -> ExitCode {
    use simumonde_medical::{
        authored_program::MAX_AUTHORED_PROGRAM_BYTES,
        authored_reciprocal_inert_compare::compare_authored_inert_traces,
        authored_reciprocal_inert_restart::compare_prefix_authored_reciprocal_inert,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
        synthetic_observation::Availability,
    };
    use std::{
        fmt::Write as _,
        fs::{File, symlink_metadata},
    };
    let view = (|| {
        if !symlink_metadata(alternate_path)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_file()
        {
            return Err("alternate must be a regular file".to_owned());
        }
        let file = File::open(alternate_path).map_err(|e| e.to_string())?;
        let initial_size = file.metadata().map_err(|e| e.to_string())?;
        if !initial_size.is_file() || initial_size.len() > MAX_AUTHORED_PROGRAM_BYTES as u64 {
            return Err("alternate source exceeds bounds".to_owned());
        }
        let mut alternate = Vec::new();
        file.take(MAX_AUTHORED_PROGRAM_BYTES as u64 + 1)
            .read_to_end(&mut alternate)
            .map_err(|e| e.to_string())?;
        if alternate.len() as u64 != initial_size.len() {
            return Err("alternate size changed during read".to_owned());
        }
        let trial = new_reciprocal_inert_fixture_trial().map_err(|error| format!("{error:?}"))?;
        let (a, b) =
            compare_prefix_authored_reciprocal_inert(trial, baseline, &alternate, checkpoint)
                .map_err(|error| format!("{error:?}"))?;
        compare_authored_inert_traces(&a, &b, channel).map_err(|error| format!("{error:?}"))
    })();
    let view = match view {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to compare fictional inert alternatives: {error}");
            return ExitCode::FAILURE;
        }
    };
    let first = view
        .first_difference
        .map_or_else(|| "none".to_owned(), |i| i.to_string());
    let mut report = format!(
        concat!(
            "schema=1\nmodel=authored-reciprocal-inert-counterfactual\n",
            "intended_use=fictional-simulation\nclinical_use=unsupported\n",
            "channel={}\nunit={}\nfirst_difference_index={}\n",
            "start_ms\tend_ms\tbaseline_status\tbaseline\talternate_status\talternate\tdelta\n"
        ),
        channel.as_str(),
        channel.unit(),
        first,
    );
    let cell = |entry| match entry {
        Availability::Available(value) => ("available", value.to_string()),
        Availability::Unavailable => ("unavailable", String::new()),
    };
    for row in view.rows {
        let (left_status, left) = cell(row.baseline);
        let (right_status, right) = cell(row.alternate);
        let delta = row
            .delta
            .map_or_else(String::new, |value| value.to_string());
        writeln!(
            report,
            "{}\t{}\t{left_status}\t{left}\t{right_status}\t{right}\t{delta}",
            row.start_ms, row.end_ms
        )
        .expect("writing to a String is infallible");
    }
    emit(&report)
}

enum InertRefinedOperation<'a> {
    Run,
    Save { steps: usize, path: &'a Path },
    Resume(&'a Path),
}

fn emit_inert_refined(
    source: &[u8],
    plan: simumonde_medical::authored_inert_refined_program::InertProgramRefinementPlan,
    operation: InertRefinedOperation<'_>,
) -> ExitCode {
    use simumonde_medical::{
        authored_inert_refined_program::run_refined_inert_program,
        authored_inert_refined_restart::{
            resume_refined_authored_inert, save_refined_authored_inert,
        },
        authored_reciprocal_program::AuthoredReciprocalProgram,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };
    use std::fmt::Write as _;
    let mut trial = match new_reciprocal_inert_fixture_trial() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to initialize fictional refined inert trial: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let result = match operation {
        InertRefinedOperation::Run => AuthoredReciprocalProgram::parse(source)
            .map_err(|error| format!("{error:?}"))
            .and_then(|program| {
                run_refined_inert_program(&mut trial, &program, plan)
                    .map_err(|error| format!("{error:?}"))
            }),
        InertRefinedOperation::Save { steps, path } => {
            save_refined_authored_inert(trial, source, plan, steps, path)
                .map_err(|error| format!("{error:?}"))
        }
        InertRefinedOperation::Resume(path) => {
            resume_refined_authored_inert(trial, source, plan, path)
                .map_err(|error| format!("{error:?}"))
        }
    };
    let rows = match result {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to refine fictional authored inert trial: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut record = String::from(concat!(
        "schema=1\nmodel=authored-reciprocal-inert-refined\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "evidence=paired-grid-agreement-not-convergence-proof\n",
        "start_ms\tend_ms\tcoarse_substeps\tfine_substeps\tdelta_air_a_l\tdelta_air_b_l\t",
        "delta_liquid_a_ml\tdelta_inert_a\tphase_passive_ab_ml\tphase_passive_ba_ml\t",
        "phase_return_ba_ml\tphase_inert_ab\tphase_inert_ba\tend_liquid_a_ml\tend_liquid_b_ml\t",
        "end_inert_a\tend_inert_b\n"
    ));
    for row in rows {
        let fine = row.fine;
        let l = fine.final_step.mechanics.liquid.liquid.state;
        let i = fine.final_step.tracer.state;
        writeln!(
            record,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            fine.start_ms,
            fine.end_ms,
            row.coarse.substeps,
            fine.substeps,
            row.deltas.air_l[0],
            row.deltas.air_l[1],
            row.deltas.liquid_a_ml,
            row.deltas.tracer_a,
            fine.passive_a_to_b_ml,
            fine.passive_b_to_a_ml,
            fine.returned_b_to_a_ml,
            fine.inert_a_to_b,
            fine.inert_b_to_a,
            l.a_ml,
            l.b_ml,
            i.a_amount,
            i.b_amount,
        )
        .expect("writing to a String is infallible");
    }
    emit(&record)
}

fn emit_inert_terminal_reference(source: &[u8], reference_file: &Path) -> ExitCode {
    use simumonde_medical::{
        authored_inert_reference_terminal::{
            InertTerminalReference, InertTerminalTolerance, check_inert_terminal_reference,
        },
        authored_reciprocal_inert::run_authored_reciprocal_inert,
        authored_reciprocal_program::AuthoredReciprocalProgram,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };
    use std::{
        fmt::Write as _,
        fs::{File, symlink_metadata},
    };
    const LIMIT: u64 = 4096;
    let compared = (|| {
        if !symlink_metadata(reference_file)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_file()
        {
            return Err("reference must be a regular file".to_owned());
        }
        let file = File::open(reference_file).map_err(|e| e.to_string())?;
        let initial_size = file.metadata().map_err(|e| e.to_string())?;
        if !initial_size.is_file() || !(1..=LIMIT).contains(&initial_size.len()) {
            return Err("reference size outside bounds".to_owned());
        }
        let mut bytes = Vec::new();
        file.take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 != initial_size.len() || !bytes.is_ascii() {
            return Err("reference size changed or input was not ASCII".to_owned());
        }
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        let mut lines = text.lines();
        if lines.next() != Some("p01-inert-terminal-reference-v1")
            || lines.next()
                != Some(
                    "elapsed_ms\ttotal_air_l\tliquid_a_ml\tinert_a\tabs_air_l\tabs_liquid_ml\tabs_inert",
                )
        {
            return Err("unknown terminal reference format".to_owned());
        }
        let Some(row) = lines.next().filter(|_| lines.next().is_none()) else {
            return Err("expected exactly one terminal reference row".to_owned());
        };
        let values = row.split('\t').collect::<Vec<_>>();
        let [ms, a, l, i, ta, tl, ti] = values.as_slice() else {
            return Err("invalid terminal reference row".to_owned());
        };
        let ms_lexical = *ms;
        let end_ms = ms.parse::<u64>().map_err(|e| e.to_string())?;
        if end_ms.to_string() != ms_lexical {
            return Err("terminal time must be an exact unsigned decimal".to_owned());
        }
        let number = |s: &str| s.parse::<f64>().map_err(|e| e.to_string());
        let reference = InertTerminalReference {
            end_ms,
            air_l: number(a)?,
            liquid_a_ml: number(l)?,
            inert_a: number(i)?,
        };
        let tolerance = InertTerminalTolerance {
            air_l: number(ta)?,
            liquid_a_ml: number(tl)?,
            inert_a: number(ti)?,
        };
        let program = AuthoredReciprocalProgram::parse(source).map_err(|e| format!("{e:?}"))?;
        let mut trial = new_reciprocal_inert_fixture_trial().map_err(|e| format!("{e:?}"))?;
        let frames =
            run_authored_reciprocal_inert(&mut trial, &program).map_err(|e| format!("{e:?}"))?;
        let outcome = check_inert_terminal_reference(&frames, reference, tolerance)
            .map_err(|e| format!("{e:?}"))?;
        Ok::<_, String>((outcome, tolerance))
    })();
    let (result, tolerance) = match compared {
        Ok(value) => value,
        Err(error) => {
            eprintln!("unable to verify fictional inert terminal reference: {error}");
            return ExitCode::FAILURE;
        }
    };
    let matched = result.matches();
    let mut report = format!(
        concat!(
            "schema=1\nmodel=authored-inert-terminal-reference\n",
            "intended_use=fictional-simulation\nclinical_use=unsupported\n",
            "elapsed_ms={}\nmatch={}\ncoordinate\tunit\tobserved\treference\tabs_error\tabs_tol\twithin\n"
        ),
        result.observed.end_ms, matched,
    );
    let observed = [
        result.observed.air_l,
        result.observed.liquid_a_ml,
        result.observed.inert_a,
    ];
    let expected = [
        result.reference.air_l,
        result.reference.liquid_a_ml,
        result.reference.inert_a,
    ];
    let limits = [tolerance.air_l, tolerance.liquid_a_ml, tolerance.inert_a];
    for (i, (name, unit)) in [
        ("total-air-excursion", "L"),
        ("liquid-a", "mL"),
        ("inert-a", "arbitrary"),
    ]
    .into_iter()
    .enumerate()
    {
        writeln!(
            report,
            "{name}\t{unit}\t{}\t{}\t{}\t{}\t{}",
            observed[i], expected[i], result.absolute_errors[i], limits[i], result.within[i],
        )
        .expect("writing to a String is infallible");
    }
    let status = emit(&report);
    if status == ExitCode::SUCCESS && !matched {
        ExitCode::from(3)
    } else {
        status
    }
}
