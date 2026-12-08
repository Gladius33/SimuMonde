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
    if !checking && args.len() != request.engine.operator_arguments() {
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
