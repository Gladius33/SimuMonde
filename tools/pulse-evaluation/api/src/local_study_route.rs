use crate::{
    RequestPlan, cellml_feedforward_local, cellml_passive_local, cellml_reviewed_local,
    osp_local::trusted_path, osp_transport_local, pbpk_reference_local, sbml_local,
    tissue_assay_local,
};
use simumonde_pulse_api_probe::local_study_router::{
    Engine, MAX_DOCUMENT, RouteError, declared_catalog, parse,
};
use simumonde_pulse_api_probe::{BioGears820, Pulse440, exercise_panel};
use std::ffi::OsString;
use std::io::Read as _;
use std::{fs, path::Path};

const RESPONSE_LIMIT: usize = 512 * 1024;

pub(crate) fn show_catalog(args: &[OsString]) -> Result<String, &'static str> {
    if !args.is_empty() {
        return Err("catalog-takes-no-native-paths");
    }
    Ok(declared_catalog())
}

pub(crate) fn serve(args: &[OsString], checking: bool) -> Result<String, &'static str> {
    let mut body = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_DOCUMENT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| "study-router-input-unavailable")?;
    if checking && args.is_empty() {
        return check_document(&body);
    }
    examine(args, checking, &body)
}

pub(crate) fn check_document(body: &[u8]) -> Result<String, &'static str> {
    examine(&[], true, body)
}

pub(crate) fn run_authored_gim_document(
    args: &[OsString],
    body: &[u8],
) -> Result<String, &'static str> {
    let request = parse_document(body)?;
    if request.engine != Engine::OspGimAuthorPaired {
        return Err("server-engine-mismatch");
    }
    examine_routed(args, false, request)
}

pub(crate) fn run_fictional_panel_document(
    args: &[OsString],
    body: &[u8],
) -> Result<String, &'static str> {
    let request = parse_document(body)?;
    if request.engine != Engine::Pulse
        || !simumonde_pulse_api_probe::copd_panel::is_panel_document(request.payload)
    {
        return Err("server-engine-mismatch");
    }
    examine_routed(args, false, request)
}

/// Explicit local opt-in. The existing serial and HTTP contracts are unchanged.
pub(crate) fn serve_panel_two_workers(args: &[OsString]) -> Result<String, &'static str> {
    let mut body = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_DOCUMENT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| "study-router-input-unavailable")?;
    let request = parse_document(&body)?;
    if request.engine != Engine::Pulse
        || !request
            .payload
            .starts_with(exercise_panel::SCHEMA.as_bytes())
    {
        return Err("two-workers-requires-pulse-exercise-panel");
    }
    let study =
        exercise_panel::Panel::parse(request.payload).map_err(|_| "invalid-panel-request")?;
    let [binary, a, b] = args else {
        return Err("expected-probe-and-two-operator-roots");
    };
    let roots = [trusted_path(a, true)?, trusted_path(b, true)?];
    let [a, b] = &roots;
    if a.starts_with(b) || b.starts_with(a) {
        return Err("panel-worker-roots-not-distinct");
    }
    let manifest = read_panel_manifest(a)?;
    if manifest != read_panel_manifest(b)? {
        return Err("panel-worker-manifests-differ");
    }
    let probe = trusted_path(binary, false)?;
    let left = Pulse440::from_local_install(&probe, a).map_err(|_| "native-panel-unavailable")?;
    let right = Pulse440::from_local_install(&probe, b).map_err(|_| "native-panel-unavailable")?;
    let result = exercise_panel::run_two_workers(
        &study,
        |course| left.run_pulse_exercise_course(course),
        |course| right.run_pulse_exercise_course(course),
    )
    .map_err(|_| "selected-native-panel-rejected")?;
    if manifest != read_panel_manifest(a)? || manifest != read_panel_manifest(b)? {
        return Err("panel-worker-manifests-differ");
    }
    render_route(request.engine, false, result)
}

/// Explicit local opt-in for one independent process per profile/control.
pub(crate) fn serve_panel_four_workers(args: &[OsString]) -> Result<String, &'static str> {
    let mut body = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_DOCUMENT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| "study-router-input-unavailable")?;
    let request = parse_document(&body)?;
    if request.engine != Engine::Pulse
        || !request
            .payload
            .starts_with(exercise_panel::SCHEMA.as_bytes())
    {
        return Err("four-workers-requires-pulse-exercise-panel");
    }
    let study =
        exercise_panel::Panel::parse(request.payload).map_err(|_| "invalid-panel-request")?;
    let [binary, a, b, c, d] = args else {
        return Err("expected-probe-and-four-operator-roots");
    };
    let roots = [
        trusted_path(a, true)?,
        trusted_path(b, true)?,
        trusted_path(c, true)?,
        trusted_path(d, true)?,
    ];
    for (index, left) in roots.iter().enumerate() {
        for right in &roots[index + 1..] {
            if left.starts_with(right) || right.starts_with(left) {
                return Err("panel-worker-roots-not-distinct");
            }
        }
    }
    let manifest = read_panel_manifest(&roots[0])?;
    for root in &roots[1..] {
        if read_panel_manifest(root)? != manifest {
            return Err("panel-worker-manifests-differ");
        }
    }
    let probe = trusted_path(binary, false)?;
    let owner = |root: &Path| {
        Pulse440::from_local_install(&probe, root).map_err(|_| "native-panel-unavailable")
    };
    let workers = [
        owner(&roots[0])?,
        owner(&roots[1])?,
        owner(&roots[2])?,
        owner(&roots[3])?,
    ];
    let result = exercise_panel::run_four_workers(
        &study,
        workers.map(|worker| {
            move |course: &simumonde_pulse_api_probe::exercise_course::Course| {
                worker.run_pulse_exercise_course(course)
            }
        }),
    )
    .map_err(|_| "selected-native-panel-rejected")?;
    for root in &roots {
        if read_panel_manifest(root)? != manifest {
            return Err("panel-worker-manifests-differ");
        }
    }
    render_route(request.engine, false, result)
}

fn read_panel_manifest(root: &Path) -> Result<Vec<u8>, &'static str> {
    const LIMIT: u64 = 2 * 1024 * 1024;
    let path = root.join("technical-data-manifest.json");
    let invalid = |_| "panel-worker-manifest-unavailable";
    let stat = fs::symlink_metadata(&path).map_err(invalid)?;
    if !stat.is_file() || stat.len() == 0 || stat.len() > LIMIT {
        return Err("panel-worker-manifest-invalid");
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(invalid)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(invalid)?;
    if bytes.len() as u64 != stat.len() {
        return Err("panel-worker-manifest-invalid");
    }
    Ok(bytes)
}

fn examine(args: &[OsString], checking: bool, body: &[u8]) -> Result<String, &'static str> {
    examine_routed(args, checking, parse_document(body)?)
}

fn parse_document(
    body: &[u8],
) -> Result<simumonde_pulse_api_probe::local_study_router::Routed<'_>, &'static str> {
    parse(body).map_err(|error| match error {
        RouteError::InvalidEnvelope => "invalid-study-router-envelope",
        RouteError::UnsupportedEngine => "unknown-explicit-study-engine",
        RouteError::InvalidPayload => "invalid-study-input-for-selected-engine",
        RouteError::UnsupportedPayload => "study-input-not-supported-by-selected-engine",
    })
}

fn examine_routed(
    args: &[OsString],
    checking: bool,
    request: simumonde_pulse_api_probe::local_study_router::Routed<'_>,
) -> Result<String, &'static str> {
    if checking && !args.is_empty() {
        return Err("preflight-takes-no-native-paths");
    }
    let separate_timing_roots = request.engine == Engine::Pulse
        && simumonde_pulse_api_probe::copd_timing_panel::is_panel_document(request.payload)
        && args.len() == 4;
    if !checking && !separate_timing_roots && args.len() != request.engine.operator_arguments() {
        return Err("wrong-runtime-arguments-for-selected-engine");
    }
    let engine = request.engine;
    let result = match engine {
        Engine::PhysiCell => tissue_assay_local::examine(args, checking, request.payload),
        Engine::PhysiPkpdField => {
            crate::physipkpd_handoff_local::examine(args, checking, request.payload)
        }
        Engine::OspTransport => osp_transport_local::examine(args, checking, request.payload),
        Engine::OspAdultProfile => {
            crate::osp_adult_profile_local::examine(args, checking, request.payload)
        }
        Engine::OspProfileToKnownPkml => {
            crate::osp_profile_projection_local::examine(args, checking, request.payload)
        }
        Engine::OspPairedKnownPkml => {
            crate::osp_paired_reference_local::examine(args, checking, request.payload)
        }
        Engine::OspKnownPkml => crate::osp_pkml_local::examine(args, checking, request.payload),
        Engine::OspGimAuthorPaired => {
            crate::osp_gim_author_paired_local::examine(args, checking, request.payload)
        }
        Engine::OspGimProfileEvents => {
            crate::osp_gim_profile_events_local::examine(args, checking, request.payload)
        }
        Engine::RoadRunner => sbml_local::examine(args, checking, request.payload),
        Engine::RoadRunnerPbpk => pbpk_reference_local::examine(args, checking, request.payload),
        Engine::LibOpenCor => cellml_passive_local::examine(args, checking, request.payload),
        Engine::LibOpenCorReviewed => {
            cellml_reviewed_local::examine(args, checking, request.payload)
        }
        Engine::LibOpenCorFeedforward => {
            cellml_feedforward_local::examine(args, checking, request.payload)
        }
        Engine::PulseCellmlVolume => {
            crate::cross_provider_volume_local::examine(args, checking, request.payload)
        }
        Engine::Pulse
            if simumonde_pulse_api_probe::copd_panel::is_panel_document(request.payload) =>
        {
            if checking {
                crate::fictional_copd_panel_document(request.payload, None)
            } else {
                let [binary, root] = args else {
                    return Err("expected-two-operator-paths");
                };
                let binary = trusted_path(binary, false)?;
                let root = trusted_path(root, true)?;
                crate::fictional_copd_panel_document(request.payload, Some((&binary, &root)))
            }
        }
        Engine::Pulse
            if simumonde_pulse_api_probe::copd_timing_panel::is_panel_document(request.payload) =>
        {
            timing_panel(args, checking, request.payload)
        }
        Engine::Pulse
            if simumonde_pulse_api_probe::copd_timing::is_timing_document(request.payload) =>
        {
            if checking {
                crate::fictional_withdrawal_timing_document(request.payload, None)
            } else {
                let [binary, root] = args else {
                    return Err("expected-two-operator-paths");
                };
                let binary = trusted_path(binary, false)?;
                let root = trusted_path(root, true)?;
                crate::fictional_withdrawal_timing_document(request.payload, Some((&binary, &root)))
            }
        }
        Engine::Pulse | Engine::BioGears
            if request
                .payload
                .starts_with(exercise_panel::SCHEMA.as_bytes()) =>
        {
            panel(args, checking, request.payload)
        }
        Engine::Pulse | Engine::BioGears => {
            let plan = RequestPlan::new(engine.id())?;
            if checking {
                plan.respond(None, request.payload)
            } else {
                let [binary, root] = args else {
                    return Err("expected-two-operator-paths");
                };
                let binary = trusted_path(binary, false)?;
                let root = trusted_path(root, true)?;
                plan.respond(
                    Some((
                        binary.to_str().ok_or("operator-path-invalid")?,
                        root.to_str().ok_or("operator-path-invalid")?,
                    )),
                    request.payload,
                )
            }
        }
    }?;
    render_route(engine, checking, result)
}

fn render_route(engine: Engine, checking: bool, result: String) -> Result<String, &'static str> {
    if result.len() > RESPONSE_LIMIT || !result.ends_with('\n') {
        return Err("invalid-study-router-response");
    }
    let phase = if checking {
        "contract-only-not-executed"
    } else {
        "native-result"
    };
    let coupling = if engine == Engine::PulseCellmlVolume {
        "no-fallback-explicit-cross-provider-volume"
    } else if engine == Engine::OspProfileToKnownPkml {
        "no-fallback-explicit-fixed-profile-overlay"
    } else if engine == Engine::OspPairedKnownPkml {
        "no-fallback-explicit-fixed-paired-numerical-input"
    } else if engine == Engine::PhysiPkpdField {
        "no-fallback-explicit-numerical-handoff"
    } else if engine == Engine::LibOpenCorFeedforward {
        "no-fallback-explicit-scalar-feedforward"
    } else {
        "no-fallback-no-coupling"
    };
    Ok(format!(
        "simumonde-fictional-study-route-v1\t{}\t{}\t{phase}\t{coupling}\n{result}",
        engine.id(),
        engine.scope()
    ))
}

fn panel(args: &[OsString], checking: bool, input: &[u8]) -> Result<String, &'static str> {
    let study = exercise_panel::Panel::parse(input).map_err(|_| "invalid-panel-request")?;
    if checking {
        return Ok(format!(
            "simumonde-fictional-exercise-panel-preflight-v1\t{}\t2\t2\t{}\tno-model-executed\n",
            study.provider.id(),
            study.sample_count,
        ));
    }
    let [binary, root] = args else {
        return Err("expected-two-operator-paths");
    };
    let binary = trusted_path(binary, false)?;
    let root = trusted_path(root, true)?;
    let run = match study.provider {
        exercise_panel::Provider::Pulse => {
            let worker = Pulse440::from_local_install(&binary, &root)
                .map_err(|_| "native-panel-unavailable")?;
            exercise_panel::run(&study, |course| worker.run_pulse_exercise_course(course))
        }
        exercise_panel::Provider::BioGears => {
            let worker = BioGears820::from_local_install(&binary, &root)
                .map_err(|_| "native-panel-unavailable")?;
            exercise_panel::run(&study, |course| worker.run_exercise_course(course))
        }
    };
    run.map_err(|_| "selected-native-panel-rejected")
}

fn timing_panel(args: &[OsString], checking: bool, bytes: &[u8]) -> Result<String, &'static str> {
    use simumonde_pulse_api_probe::copd_timing_panel::TimingPanel;
    use std::fmt::Write as _;
    let panel = TimingPanel::parse(bytes).map_err(|_| "invalid-timing-panel")?;
    let [early, late] = panel.boundaries_ms();
    if checking {
        let tag = if panel.exposes_observations() {
            "simumonde-fictional-copd-timing-panel-trajectory-preflight-v2"
        } else {
            "simumonde-fictional-copd-timing-panel-preflight-v1"
        };
        return Ok(format!(
            "{tag}\tpulse-4.4.0\t2\t{early}\t{late}\t{}\tno-model-executed\n",
            panel.sample_count()
        ));
    }
    let result = match args {
        [binary, root] => {
            let binary = trusted_path(binary, false)?;
            let root = trusted_path(root, true)?;
            let provider =
                Pulse440::from_local_install(&binary, &root).map_err(|_| "provider-unavailable")?;
            provider.run_fictional_withdrawal_timing_panel(&panel)
        }
        [binary, first, second, third] => {
            let binary = trusted_path(binary, false)?;
            let [first, second, third] = [
                trusted_path(first, true)?,
                trusted_path(second, true)?,
                trusted_path(third, true)?,
            ];
            Pulse440::run_fictional_withdrawal_timing_panel_parallel(
                &binary,
                [&first, &second, &third],
                &panel,
            )
        }
        _ => return Err("expected-two-or-four-operator-paths"),
    }
    .map_err(|e| e.code())?;
    let tag = if panel.exposes_observations() {
        "simumonde-api-fictional-copd-timing-panel-trajectory-v2"
    } else {
        "simumonde-api-fictional-copd-timing-panel-v1"
    };
    let mut text = format!(
        "{tag}\tpulse-4.4.0\t{}\t{}\t{early}\t{late}\t{}\tno-ranking\tclinical-use-unsupported\n",
        result.revision,
        result.step_ms,
        panel.sample_count()
    );
    text.push_str(
        "columns\tsubject\tpreset\toffset-ms\tobservation-phase\toxygen-fraction-late-minus-early\n",
    );
    for (subject, group) in panel.labels().into_iter().zip(result.contrasts) {
        for row in group {
            let phase = if row.late_still_selected {
                "early-withdrawn-only"
            } else {
                "both-withdrawn"
            };
            writeln!(
                text,
                "contrast\t{subject}\t{}\t{}\t{phase}\t{}",
                row.preset, row.offset_ms, row.oxygen_fraction_late_minus_early
            )
            .unwrap();
        }
    }
    if panel.exposes_observations() {
        text.push_str("columns\tsubject\tpreset\tschedule\toffset-ms\tnative-clock-s\tmodeled-selection\theart-per-min\tbreaths-per-min\ttidal-volume-ml\texpiratory-resistance-cmH2O.s/L\toxygen-saturation-fraction\n");
        for (subject, group) in panel.labels().into_iter().zip(result.observations) {
            for pair in group {
                for (schedule, sample) in [("early", pair.early), ("late", pair.late)] {
                    let [heart, breaths, volume, resistance] = sample.physiology.values;
                    writeln!(text, "sample\t{subject}\t{}\t{schedule}\t{}\t{}\t{}\t{heart}\t{breaths}\t{volume}\t{resistance}\t{}",
                        pair.preset, sample.physiology.offset_ms, sample.physiology.native_clock_s,
                        sample.modeled_selection, sample.oxygen_saturation_fraction).unwrap();
                }
            }
        }
    }
    Ok(text)
}
