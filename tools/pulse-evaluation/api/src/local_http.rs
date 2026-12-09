//! Finite, authenticated HTTP/1.1 diagnostic transport on IPv4 loopback.
//! This is not a network service suitable for exposure or real patient inputs.
use crate::{
    Configured, RequestPlan, configured_catalog, describe, native_info_body, resolution_receipt,
    resolve_declarations, resolved_run,
};
use simumonde_pulse_api_probe::{
    Pulse440,
    local_study_router::{self, ENGINES, Engine},
    reconstruction::{MAX_PREFIX_RECORD_BYTES, WarmPrefix},
    scenario::{MAX_SCENARIO_BYTES, warm_session_open},
    warm::WarmStep,
    warm_owner::{OwnerError, WarmCursor, WarmOwner, WarmStatus},
};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fmt::Write as _,
    io::{self, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::Path,
    thread,
    time::{Duration, Instant},
};

const CONTENT: &str = "application/vnd.simumonde.scenario+tsv";
const RECEIPT: &str = "application/vnd.simumonde.result+tsv";
const HEAD_LIMIT: usize = 4096;
const MAX_CONNECTIONS: usize = 32;
const IO_LIMIT: Duration = Duration::from_secs(2);
const IDLE_LIMIT: Duration = Duration::from_secs(60);

pub(crate) fn run(args: &[String], two: bool) -> Result<(), &'static str> {
    let (port, connections, providers) = if two {
        let [port, n, pulse, pulse_root, bio, bio_root] = args else {
            return Err("bad-invocation");
        };
        (
            port,
            n,
            vec![
                Configured {
                    plan: RequestPlan::new("pulse-4.4.0")?,
                    native: Some((pulse.as_str(), pulse_root.as_str())),
                },
                Configured {
                    plan: RequestPlan::new("biogears-8.2.0")?,
                    native: Some((bio.as_str(), bio_root.as_str())),
                },
            ],
        )
    } else {
        let (provider, port, connections, native) = match args {
            [provider, port, n] => (provider, port, n, None),
            [provider, port, n, bin, root] => {
                (provider, port, n, Some((bin.as_str(), root.as_str())))
            }
            _ => return Err("bad-invocation"),
        };
        let configured = Configured {
            plan: RequestPlan::new(provider)?,
            native,
        };
        (port, connections, vec![configured])
    };
    let port = port.parse::<u16>().map_err(|_| "bad-invocation")?;
    let connections = connections
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=MAX_CONNECTIONS).contains(n))
        .ok_or("bad-invocation")?;
    serve(
        port,
        connections,
        WarmOwner::default(),
        |warm, request| dispatch(request, &providers, warm),
        |warm| {
            warm.expire();
        },
    )
}

pub(crate) fn run_authored_gim(args: &[OsString]) -> Result<(), &'static str> {
    let [port, native @ ..] = args else {
        return Err("bad-invocation");
    };
    if native.len() != Engine::OspGimAuthorPaired.operator_arguments() {
        return Err("bad-invocation");
    }
    let port = port
        .to_str()
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or("bad-invocation")?;
    serve(
        port,
        1,
        (),
        |_, request| {
            if !matches!(request.route, Route::AuthoredGimRun) {
                return Err(ROUTE);
            }
            crate::local_study_route::run_authored_gim_document(native, &request.body)
                .map_err(response_problem)
        },
        |_| {},
    )
}

pub(crate) fn run_fictional_panel(args: &[OsString]) -> Result<(), &'static str> {
    let [port, native @ ..] = args else {
        return Err("bad-invocation");
    };
    if native.len() != 2 {
        return Err("bad-invocation");
    }
    let port = port
        .to_str()
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or("bad-invocation")?;
    serve(
        port,
        1,
        (),
        |_, request| {
            if !matches!(request.route, Route::FictionalPanelRun) {
                return Err(ROUTE);
            }
            crate::local_study_route::run_fictional_panel_document(native, &request.body)
                .map_err(response_problem)
        },
        |_| {},
    )
}

fn serve<S>(
    port: u16,
    connections: usize,
    mut state: S,
    mut respond: impl FnMut(&mut S, WireRequest) -> Result<String, Problem>,
    mut maintain: impl FnMut(&mut S),
) -> Result<(), &'static str> {
    // The operator sends 32 lowercase hex digits plus LF on the startup pipe.
    // The token is not an environment variable or an argument inherited by probes.
    let mut line = [0; 33];
    io::stdin()
        .lock()
        .read_exact(&mut line)
        .map_err(|_| "bad-token-input")?;
    if line[32] != b'\n'
        || !line[..32]
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        return Err("bad-token-input");
    }

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|_| "bind-failed")?;
    listener.set_nonblocking(true).map_err(|_| "bind-failed")?;
    let host = listener
        .local_addr()
        .map_err(|_| "bind-failed")?
        .to_string();
    {
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "simumonde-local-http-v1\t{host}")
            .and_then(|_| stdout.flush())
            .map_err(|_| "output-failed")?;
    }

    for _ in 0..connections {
        let deadline = Instant::now() + IDLE_LIMIT;
        let mut stream = loop {
            maintain(&mut state);
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return Ok(());
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err("accept-failed"),
            }
        };
        if stream.set_nonblocking(false).is_err()
            || stream.set_write_timeout(Some(IO_LIMIT)).is_err()
        {
            continue;
        }
        let result = read_request(&mut stream, &host, &line[..32])
            .and_then(|request| respond(&mut state, request));
        let (code, label, body) = match result {
            Ok(body) => (200, "OK", body),
            Err(Problem(status, label, code)) => (
                status,
                label,
                format!("simumonde-request-error-v1\t{code}\n"),
            ),
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {code} {label}\r\nContent-Type: {RECEIPT}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
            body.len()
        ).and_then(|_| stream.write_all(body.as_bytes()));
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Problem(u16, &'static str, &'static str);
const BAD: Problem = Problem(400, "Bad Request", "bad-http-request");
const IO: Problem = Problem(408, "Request Timeout", "bad-http-stream");

const ROUTE: Problem = Problem(404, "Not Found", "route-unavailable");
const DISABLED: Problem = Problem(503, "Service Unavailable", "native-disabled");

#[derive(Clone, Copy)]
enum Operation {
    Contract,
    Inspect,
    RespiratoryContract,
    StudyCatalog,
    StudyCheck,
    WarmOpen,
    WarmStep,
    WarmStatus,
    WarmClose,
    WarmExport,
    WarmRebuild,
    Check,
    Run,
}

#[derive(Clone, Copy)]
enum Route {
    Catalog,
    ExperimentContract,
    StudyRouterCatalog,
    StudyRouterCheck,
    AuthoredGimRun,
    FictionalPanelRun,
    StudyOperatorContract(Engine),
    ExperimentModelContract(&'static str),
    Readiness,
    IndependentCheck,
    IndependentStudyCheck,
    Independent,
    ResolveCheck,
    ResolveRun,
    Provider {
        provider: Option<&'static str>,
        operation: Operation,
    },
}

impl Route {
    fn body_required(self) -> bool {
        matches!(
            self,
            Self::StudyRouterCheck
                | Self::AuthoredGimRun
                | Self::FictionalPanelRun
                | Self::IndependentCheck
                | Self::IndependentStudyCheck
                | Self::Independent
                | Self::ResolveCheck
                | Self::ResolveRun
                | Self::Provider {
                    operation: Operation::Check
                        | Operation::StudyCheck
                        | Operation::Run
                        | Operation::WarmOpen
                        | Operation::WarmStep
                        | Operation::WarmClose
                        | Operation::WarmExport
                        | Operation::WarmRebuild,
                    ..
                }
        )
    }
}

struct WireRequest {
    route: Route,
    body: Vec<u8>,
}

fn response_problem(code: &'static str) -> Problem {
    match code {
        "unsupported-request"
        | "unsupported-model"
        | "explicit-provider-required"
        | "unsupported-posture"
        | "unknown-explicit-study-engine"
        | "study-input-not-supported-by-selected-engine"
        | "server-engine-mismatch" => Problem(422, "Unprocessable Content", code),
        "native-failure" | "native-window-invalid-output" | "native-window-unmatched-baseline" => {
            Problem(502, "Bad Gateway", code)
        }
        "native-window-deadline" => Problem(504, "Gateway Timeout", code),
        "native-window-unavailable" => Problem(503, "Service Unavailable", code),
        "witness-conflict" => Problem(409, "Conflict", code),
        "invalid-catalog" => Problem(500, "Internal Server Error", code),
        "ambiguous-provider" => Problem(409, "Conflict", code),
        "no-provider-match" => Problem(422, "Unprocessable Content", code),
        "native-disabled" => DISABLED,
        "native-driver-unavailable" => Problem(503, "Service Unavailable", code),
        _ => Problem(400, "Bad Request", code),
    }
}

const WARM_ACTIVE: Problem = Problem(409, "Conflict", "warm-session-active");
const WARM_ABSENT: Problem = Problem(409, "Conflict", "warm-session-absent");
const WARM_STALE: Problem = Problem(409, "Conflict", "stale-warm-cursor");
const WARM_INPUT: Problem = Problem(400, "Bad Request", "invalid-warm-document");

fn owner_problem(error: OwnerError) -> Problem {
    match error {
        OwnerError::Occupied => WARM_ACTIVE,
        OwnerError::Empty => WARM_ABSENT,
        OwnerError::StaleCursor => WARM_STALE,
        OwnerError::InvalidStep => WARM_INPUT,
        OwnerError::PrefixMismatch => Problem(409, "Conflict", "warm-prefix-mismatch"),
        OwnerError::Exhausted => Problem(503, "Service Unavailable", "warm-session-exhausted"),
        OwnerError::Native(_) => response_problem("native-failure"),
    }
}

fn labeled_status(label: &str, status: &WarmStatus) -> String {
    let mut body = format!(
        "{label}\tpulse-4.4.0\t{}\t{}\t{}\t{}\t{}\n",
        status.native_revision,
        status.cursor.generation,
        status.cursor.elapsed_ms,
        status.accepted_steps,
        status.native_clock_seconds
    );
    if let Some(initial) = status.initial_observation {
        writeln!(
            body,
            "initial-condition\t{}\t{}\t{}\t{}",
            initial.condition.kind.id(),
            initial.condition.model_parameter,
            initial.modeled_hemoglobin_mass_g,
            initial.modeled_hematocrit_fraction,
        )
        .expect("writing to String is infallible");
    }
    if let Some(row) = status.last_observation {
        writeln!(
            body,
            "step\t{}\t{}\t{}\t{}\t{}\t{}",
            row.end_ms,
            row.normalized_level,
            row.observation.simulation_seconds,
            row.observation.heart_rate_per_min,
            row.observation.breaths_per_min,
            row.apply_and_advance_us
        )
        .expect("writing to String is infallible");
    }
    body
}

fn labeled_cursor(body: &[u8], label: &str) -> Result<WarmCursor, Problem> {
    let text = std::str::from_utf8(body).map_err(|_| WARM_INPUT)?;
    if !text.ends_with('\n') || !text.is_ascii() {
        return Err(WARM_INPUT);
    }
    let mut lines = text.lines();
    if lines.next() != Some(label) {
        return Err(WARM_INPUT);
    }
    let cursor = warm_cursor(lines.next().ok_or(WARM_INPUT)?)?;
    if lines.next().is_some() {
        return Err(WARM_INPUT);
    }
    Ok(cursor)
}

const RECORD_HEADER: &str = "simumonde-synthetic-warm-record-v1";

fn record_body(prefix: &WarmPrefix) -> String {
    let mut body = format!("{RECORD_HEADER}\nrecord\t");
    for byte in prefix.to_record() {
        write!(body, "{byte:02x}").expect("writing to String is infallible");
    }
    body.push('\n');
    body
}

fn read_record_body(body: &[u8]) -> Result<WarmPrefix, Problem> {
    let text = std::str::from_utf8(body).map_err(|_| WARM_INPUT)?;
    let mut rows = text.strip_suffix('\n').ok_or(WARM_INPUT)?.split('\n');
    if rows.next() != Some(RECORD_HEADER) {
        return Err(WARM_INPUT);
    }
    let hex = rows
        .next()
        .ok_or(WARM_INPUT)?
        .strip_prefix("record\t")
        .ok_or(WARM_INPUT)?;
    if rows.next().is_some()
        || hex.is_empty()
        || hex.len() > MAX_PREFIX_RECORD_BYTES * 2
        || !hex.len().is_multiple_of(2)
    {
        return Err(WARM_INPUT);
    }
    fn nibble(x: u8) -> Result<u8, Problem> {
        match x {
            b'0'..=b'9' => Ok(x - b'0'),
            b'a'..=b'f' => Ok(x - b'a' + 10),
            _ => Err(WARM_INPUT),
        }
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().as_chunks::<2>().0 {
        bytes.push(nibble(pair[0])? * 16 + nibble(pair[1])?);
    }
    WarmPrefix::from_record(&bytes).map_err(|_| WARM_INPUT)
}

fn warm_cursor(row: &str) -> Result<WarmCursor, Problem> {
    let fields = row.split('\t').collect::<Vec<_>>();
    let ["cursor", generation, elapsed] = fields.as_slice() else {
        return Err(WARM_INPUT);
    };
    if generation.is_empty()
        || elapsed.is_empty()
        || !generation.bytes().all(|x| x.is_ascii_digit())
        || !elapsed.bytes().all(|x| x.is_ascii_digit())
    {
        return Err(WARM_INPUT);
    }
    Ok(WarmCursor {
        generation: generation.parse().map_err(|_| WARM_INPUT)?,
        elapsed_ms: elapsed.parse().map_err(|_| WARM_INPUT)?,
    })
}

fn warm_step(body: &[u8]) -> Result<(WarmCursor, WarmStep), Problem> {
    let text = std::str::from_utf8(body).map_err(|_| WARM_INPUT)?;
    if !text.ends_with('\n') || !text.is_ascii() {
        return Err(WARM_INPUT);
    }
    let mut rows = text.lines();
    if rows.next() != Some("simumonde-synthetic-warm-step-v1") {
        return Err(WARM_INPUT);
    }
    let cursor = warm_cursor(rows.next().ok_or(WARM_INPUT)?)?;
    let fields = rows
        .next()
        .ok_or(WARM_INPUT)?
        .split('\t')
        .collect::<Vec<_>>();
    let ["step", end, level] = fields.as_slice() else {
        return Err(WARM_INPUT);
    };
    if rows.next().is_some() || end.is_empty() || !end.bytes().all(|n| n.is_ascii_digit()) {
        return Err(WARM_INPUT);
    }
    let step = WarmStep {
        end_ms: end.parse().map_err(|_| WARM_INPUT)?,
        normalized_level: level.parse().map_err(|_| WARM_INPUT)?,
    };
    Ok((cursor, step))
}

fn dispatch(
    request: WireRequest,
    providers: &[Configured<'_>],
    warm: &mut WarmOwner,
) -> Result<String, Problem> {
    if matches!(request.route, Route::ExperimentContract) {
        return Ok(simumonde_pulse_api_probe::experiment::neutral_contract());
    }
    if let Route::ExperimentModelContract(model) = request.route {
        return simumonde_pulse_api_probe::experiment::neutral_model_contract(model).ok_or(ROUTE);
    }
    if matches!(request.route, Route::StudyRouterCatalog) {
        return Ok(local_study_router::declared_catalog());
    }
    if let Route::StudyOperatorContract(engine) = request.route {
        return local_study_router::operator_contract_for(engine.id()).ok_or(ROUTE);
    }
    if matches!(
        request.route,
        Route::AuthoredGimRun | Route::FictionalPanelRun
    ) {
        return Err(ROUTE);
    }
    if matches!(request.route, Route::StudyRouterCheck) {
        return crate::local_study_route::check_document(&request.body).map_err(response_problem);
    }
    if matches!(request.route, Route::Readiness) {
        let mut receipt = String::from("simumonde-native-readiness-v1\tno-model-executed\n");
        for configured in providers {
            let id = configured.plan.caps.provider;
            match configured.native {
                None => writeln!(receipt, "provider\t{id}\tnative-disabled\t-\t-\t-"),
                Some(paths) => match configured.plan.inspect(paths) {
                    Ok(info) => writeln!(
                        receipt,
                        "provider\t{id}\tidentity-verified\t{}\t{}\t{}",
                        info.version, info.revision, info.checked_local_layout
                    ),
                    Err(_) => writeln!(receipt, "provider\t{id}\tnative-unavailable\t-\t-\t-"),
                },
            }
            .expect("writing to String is infallible");
        }
        return Ok(receipt);
    }
    if matches!(request.route, Route::ResolveCheck | Route::ResolveRun) {
        let catalog = configured_catalog(providers).map_err(response_problem)?;
        let resolution = resolve_declarations(&catalog, &request.body).map_err(response_problem)?;
        if matches!(request.route, Route::ResolveCheck) {
            return Ok(resolution_receipt(&resolution));
        }
        if warm.status().is_some() {
            return Err(WARM_ACTIVE);
        }
        return resolved_run(providers, &resolution, &request.body).map_err(response_problem);
    }
    if matches!(
        request.route,
        Route::Independent | Route::IndependentCheck | Route::IndependentStudyCheck
    ) {
        let declared_only = matches!(request.route, Route::IndependentCheck);
        let run = matches!(request.route, Route::Independent);
        if run && warm.status().is_some() {
            return Err(WARM_ACTIVE);
        }
        let [first, second] = providers else {
            return Err(Problem(409, "Conflict", "two-providers-required"));
        };
        let configs = [first, second];
        // Entrances with incompatible declarations do no native work, not even
        // on the first provider. Do not emit results until both runs finish.
        let mut checks = String::from(
            "simumonde-independent-local-preflight-v1\t2\tdeclared-only\tno-model-executed\n",
        );
        for configured in configs {
            let check = configured
                .plan
                .respond(None, &request.body)
                .map_err(response_problem)?;
            if declared_only {
                writeln!(
                    checks,
                    "provider\t{}\t{}",
                    configured.plan.caps.provider,
                    check.len()
                )
                .expect("writing to String is infallible");
                checks.push_str(&check);
            }
        }
        if declared_only {
            return Ok(checks);
        }
        if !run {
            let mut receipt = String::from(
                "simumonde-independent-local-study-readiness-v1\t2\tno-model-executed\n",
            );
            for configured in configs {
                let report = configured
                    .plan
                    .study_check(configured.native, &request.body)
                    .map_err(response_problem)?;
                writeln!(
                    receipt,
                    "provider\t{}\t{}",
                    configured.plan.caps.provider,
                    report.len()
                )
                .expect("writing to String is infallible");
                receipt.push_str(&report);
            }
            return Ok(receipt);
        }
        let paths = [
            first.native.ok_or(DISABLED)?,
            second.native.ok_or(DISABLED)?,
        ];
        // If either configured native adapter is absent or mismatched, do
        // not simulate through the other. The execution path rechecks identity
        // as part of its own run and never fakes a missing result.
        for (configured, path) in configs.into_iter().zip(paths) {
            configured.plan.inspect(path).map_err(response_problem)?;
            configured
                .plan
                .require_shared_study_driver(path, &request.body)
                .map_err(response_problem)?;
        }
        let mut body = String::from("simumonde-independent-local-http-v1\t2\tnot-combined\n");
        for (configured, path) in configs.into_iter().zip(paths) {
            let output = configured
                .plan
                .respond(Some(path), &request.body)
                .map_err(response_problem)?;
            writeln!(
                body,
                "provider\t{}\t{}",
                configured.plan.caps.provider,
                output.len()
            )
            .expect("writing to String is infallible");
            body.push_str(&output);
        }
        return Ok(body);
    }
    let Route::Provider {
        provider,
        operation,
    } = request.route
    else {
        let mut doc = String::from("simumonde-provider-catalog-v1\tinstallation-unchecked\n");
        for configured in providers {
            writeln!(
                doc,
                "provider\t{}\t{}",
                configured.plan.caps.provider,
                if configured.native.is_some() {
                    "native-paths-supplied"
                } else {
                    "native-disabled"
                }
            )
            .expect("writing to String is infallible");
        }
        return Ok(doc);
    };
    let chosen = match provider {
        Some(id) => providers
            .iter()
            .find(|p| p.plan.caps.provider == id)
            .ok_or(ROUTE)?,
        None => match providers {
            [one] => one,
            _ => return Err(Problem(409, "Conflict", "explicit-provider-required")),
        },
    };
    if matches!(operation, Operation::Contract) {
        return Ok(describe(chosen.plan.caps));
    }
    if matches!(operation, Operation::RespiratoryContract) {
        return chosen.plan.declared_respiratory().map_err(response_problem);
    }
    if matches!(operation, Operation::StudyCheck) {
        return chosen
            .plan
            .study_check(chosen.native, &request.body)
            .map_err(response_problem);
    }
    if matches!(operation, Operation::StudyCatalog) {
        if chosen.plan.caps.provider != "pulse-4.4.0" {
            return Err(response_problem("unsupported-request"));
        }
        return crate::pulse_study_catalog(chosen.native).map_err(response_problem);
    }
    if matches!(operation, Operation::Inspect) {
        let config = chosen.native.ok_or(DISABLED)?;
        let info = chosen.plan.inspect(config).map_err(response_problem)?;
        return Ok(native_info_body(&info));
    }
    if matches!(
        operation,
        Operation::WarmOpen
            | Operation::WarmStep
            | Operation::WarmStatus
            | Operation::WarmClose
            | Operation::WarmExport
            | Operation::WarmRebuild
    ) {
        if chosen.plan.caps.provider != "pulse-4.4.0" {
            return Err(response_problem("unsupported-request"));
        }
        let (binary, root) = chosen.native.ok_or(DISABLED)?;
        match operation {
            Operation::WarmOpen => {
                if warm.status().is_some() {
                    return Err(WARM_ACTIVE);
                }
                let input = warm_session_open(&request.body).map_err(|_| WARM_INPUT)?;
                if let Some(condition) = input.condition {
                    simumonde_pulse_api_probe::conditions::BaselineRequest {
                        profile: input.profile,
                        condition: Some(condition),
                        duration_ms: 100,
                    }
                    .validate(chosen.plan.caps)
                    .map_err(|_| WARM_INPUT)?;
                }
                let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
                    .map_err(|_| response_problem("native-failure"))?;
                let result = match input.condition {
                    Some(condition) => warm.open_conditioned(&provider, input.profile, condition),
                    None => warm.open(&provider, input.profile),
                }
                .map_err(owner_problem)?;
                return Ok(labeled_status("simumonde-api-warm-ready-v1", &result));
            }
            Operation::WarmStep => {
                let (cursor, step) = warm_step(&request.body)?;
                let (status, _) = warm.advance(cursor, step).map_err(owner_problem)?;
                return Ok(labeled_status("simumonde-api-warm-ack-v1", &status));
            }
            Operation::WarmStatus => {
                let status = warm.status().ok_or(WARM_ABSENT)?;
                return Ok(labeled_status("simumonde-api-warm-status-v1", &status));
            }
            Operation::WarmExport => {
                let cursor = labeled_cursor(&request.body, "simumonde-synthetic-warm-export-v1")?;
                let prefix = warm.replay_record(cursor).map_err(owner_problem)?;
                return Ok(record_body(&prefix));
            }
            Operation::WarmRebuild => {
                if warm.status().is_some() {
                    return Err(WARM_ACTIVE);
                }
                let record = read_record_body(&request.body)?;
                let provider = Pulse440::from_local_install(Path::new(binary), Path::new(root))
                    .map_err(|_| response_problem("native-failure"))?;
                let status = warm.rebuild(&provider, &record).map_err(owner_problem)?;
                return Ok(labeled_status("simumonde-api-warm-rebuilt-v1", &status));
            }
            Operation::WarmClose => {
                let cursor = labeled_cursor(&request.body, "simumonde-synthetic-warm-close-v1")?;
                let status = warm.close(cursor).map_err(owner_problem)?;
                return Ok(labeled_status("simumonde-api-warm-closed-v1", &status));
            }
            _ => return Err(ROUTE),
        }
    }
    let paths = if matches!(operation, Operation::Run) {
        if warm.status().is_some() {
            return Err(WARM_ACTIVE);
        }
        Some(chosen.native.ok_or(DISABLED)?)
    } else {
        None
    };
    chosen
        .plan
        .respond(paths, &request.body)
        .map_err(response_problem)
}

fn parse_route(line: &str) -> Result<Route, Problem> {
    let mut fields = line.split(' ');
    let (Some(method), Some(path), Some("HTTP/1.1"), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(ROUTE);
    };
    let rest = path.strip_prefix("/v1/synthetic/").ok_or(ROUTE)?;
    if method == "GET" && rest == "providers" {
        return Ok(Route::Catalog);
    }
    if method == "GET" && rest == "experiment-contract" {
        return Ok(Route::ExperimentContract);
    }
    if method == "GET"
        && let Some(model) = rest.strip_prefix("experiment-contract/")
    {
        return simumonde_pulse_api_probe::experiment::declared_model_id(model)
            .map(Route::ExperimentModelContract)
            .ok_or(ROUTE);
    }
    if method == "GET" && rest == "local-study-catalog" {
        return Ok(Route::StudyRouterCatalog);
    }
    if method == "GET"
        && let Some(id) = rest.strip_prefix("local-study-operator-contract/")
    {
        return ENGINES
            .into_iter()
            .find(|engine| engine.id() == id)
            .map(Route::StudyOperatorContract)
            .ok_or(ROUTE);
    }
    if method == "GET" && rest == "readiness" {
        return Ok(Route::Readiness);
    }
    if method == "POST" && rest == "local-study/run-authored-gim" {
        return Ok(Route::AuthoredGimRun);
    }
    if method == "POST" && rest == "local-study/run-fictional-copd-panel" {
        return Ok(Route::FictionalPanelRun);
    }
    if method == "POST" && rest == "local-study/check" {
        return Ok(Route::StudyRouterCheck);
    }
    if method == "POST" && rest == "resolve/check" {
        return Ok(Route::ResolveCheck);
    }
    if method == "POST" && rest == "resolve/run" {
        return Ok(Route::ResolveRun);
    }
    if method == "POST" && rest == "independent/check" {
        return Ok(Route::IndependentCheck);
    }
    if method == "POST" && rest == "independent/study-check" {
        return Ok(Route::IndependentStudyCheck);
    }
    if method == "POST" && rest == "independent/run" {
        return Ok(Route::Independent);
    }
    let (provider, suffix) = match rest.split_once('/') {
        Some(("pulse-4.4.0", suffix)) => (Some("pulse-4.4.0"), suffix),
        Some(("biogears-8.2.0", suffix)) => (Some("biogears-8.2.0"), suffix),
        Some(_) => return Err(ROUTE),
        None => (None, rest),
    };
    let operation = match (method, suffix) {
        ("GET", "contract") => Operation::Contract,
        ("GET", "native-info") => Operation::Inspect,
        ("GET", "respiratory-contract") if provider.is_some() => Operation::RespiratoryContract,
        ("GET", "study-catalog") if provider.is_some() => Operation::StudyCatalog,
        ("POST", "check") => Operation::Check,
        ("POST", "study-check") if provider.is_some() => Operation::StudyCheck,
        ("POST", "run") => Operation::Run,
        ("POST", "warm/open") if provider.is_some() => Operation::WarmOpen,
        ("POST", "warm/step") if provider.is_some() => Operation::WarmStep,
        ("GET", "warm/status") if provider.is_some() => Operation::WarmStatus,
        ("POST", "warm/close") if provider.is_some() => Operation::WarmClose,
        ("POST", "warm/export") if provider.is_some() => Operation::WarmExport,
        ("POST", "warm/rebuild") if provider.is_some() => Operation::WarmRebuild,
        _ => return Err(ROUTE),
    };
    Ok(Route::Provider {
        provider,
        operation,
    })
}

struct Deadline<'a> {
    stream: &'a mut TcpStream,
    ends: Instant,
}
impl Read for Deadline<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let remains = self.ends.saturating_duration_since(Instant::now());
        if remains.is_zero() {
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        self.stream.set_read_timeout(Some(remains))?;
        self.stream.read(buf)
    }
}

fn authorized(token: &[u8], provided: Option<&&str>) -> bool {
    let Some(value) = provided.and_then(|value| value.strip_prefix("Bearer ")) else {
        return false;
    };
    if value.len() != token.len() {
        return false;
    }
    value
        .as_bytes()
        .iter()
        .zip(token)
        .fold(0, |diff, (a, b)| diff | (a ^ b))
        == 0
}

fn read_request(stream: &mut TcpStream, host: &str, token: &[u8]) -> Result<WireRequest, Problem> {
    let mut reader = BufReader::new(Deadline {
        stream,
        ends: Instant::now() + IO_LIMIT,
    });
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() == HEAD_LIMIT {
            return Err(Problem(
                431,
                "Request Header Fields Too Large",
                "header-too-large",
            ));
        }
        let mut byte = [0];
        reader.read_exact(&mut byte).map_err(|_| IO)?;
        head.push(byte[0]);
    }

    let text = std::str::from_utf8(&head[..head.len() - 4]).map_err(|_| BAD)?;
    let mut lines = text.split("\r\n");
    let route = parse_route(lines.next().ok_or(ROUTE)?)?;
    let mut headers = BTreeMap::new();
    for line in lines {
        let (key, val) = line.split_once(':').ok_or(BAD)?;
        if key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !val
                .bytes()
                .all(|b| b == b'\t' || (0x20..=0x7e).contains(&b))
            || headers.len() == 32
            || headers
                .insert(key.to_ascii_lowercase(), val.trim_ascii())
                .is_some()
        {
            return Err(BAD);
        }
    }
    if headers.get("host") != Some(&host)
        || [
            "transfer-encoding",
            "expect",
            "origin",
            "upgrade",
            "content-encoding",
        ]
        .iter()
        .any(|key| headers.contains_key(*key))
    {
        return Err(BAD);
    }
    if !authorized(token, headers.get("authorization")) {
        return Err(Problem(403, "Forbidden", "token-required"));
    }
    if !route.body_required() {
        if headers.get("content-length").is_some_and(|n| *n != "0") {
            return Err(BAD);
        }
        return Ok(WireRequest {
            route,
            body: Vec::new(),
        });
    }
    if headers.get("content-type") != Some(&CONTENT) {
        return Err(Problem(
            415,
            "Unsupported Media Type",
            "scenario-media-required",
        ));
    }
    let raw = headers.get("content-length").ok_or(BAD)?;
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BAD);
    }
    let n: usize = raw.parse().map_err(|_| BAD)?;
    let limit = if matches!(
        route,
        Route::StudyRouterCheck | Route::AuthoredGimRun | Route::FictionalPanelRun
    ) {
        local_study_router::MAX_DOCUMENT
    } else {
        MAX_SCENARIO_BYTES
    };
    if n > limit {
        return Err(Problem(413, "Content Too Large", "input-too-large"));
    }
    if n == 0 {
        return Err(BAD);
    }
    let mut body = vec![0; n];
    reader.read_exact(&mut body).map_err(|_| IO)?;
    Ok(WireRequest { route, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_window_failures_use_gateway_status_without_partial_results() {
        for (code, status) in [
            ("native-window-unavailable", 503),
            ("native-window-deadline", 504),
            ("native-window-invalid-output", 502),
            ("native-window-unmatched-baseline", 502),
        ] {
            let problem = response_problem(code);
            assert_eq!(problem.0, status);
            assert_eq!(problem.2, code);
        }
    }
    #[test]
    fn independent_preflight_checks_both_declarations_before_native_access() {
        let providers = [
            Configured {
                plan: RequestPlan::new("pulse-4.4.0").unwrap(),
                native: Some(("never-access-this-path", ".")),
            },
            Configured {
                plan: RequestPlan::new("biogears-8.2.0").unwrap(),
                native: None,
            },
        ];
        let preflight = |providers: &[Configured<'_>], body: &[u8]| {
            dispatch(
                WireRequest {
                    route: parse_route("POST /v1/synthetic/independent/check HTTP/1.1")
                        .map_err(|_| ())
                        .unwrap(),
                    body: body.to_vec(),
                },
                providers,
                &mut WarmOwner::default(),
            )
        };
        let body = b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\nrequest\texercise\t0.15\t10000\n";
        let result = preflight(&providers, body).map_err(|_| ()).unwrap();
        assert!(result.starts_with(
            "simumonde-independent-local-preflight-v1\t2\tdeclared-only\tno-model-executed\n"
        ));
        assert!(result.contains("\nprovider\tpulse-4.4.0\t"));
        assert!(result.contains("\nprovider\tbiogears-8.2.0\t"));
        assert!(matches!(
            preflight(&providers[..1], body),
            Err(Problem(409, _, "two-providers-required"))
        ));
        let unknown = b"simumonde-fictional-experiment-v1\nprofile\tmale\t35\t1.78\t75\nmodel\tunknown-v1\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\n";
        assert!(matches!(
            preflight(&providers, unknown),
            Err(Problem(422, _, "unsupported-model"))
        ));
    }

    #[test]
    fn multi_condition_preflight_and_installed_readiness_are_distinct() {
        let input = concat!(
            "simumonde-fictional-cardio-renal-pulmonary-v1\nprofile\tfemale\t43\t1.68\t65\n",
            "initial-model\t0.17\t0.2\t0.3\nexercise-window\t1000\t4000\t0.13\n",
            "sample-ms\t0\nsample-ms\t1000\nsample-ms\t2500\nsample-ms\t4000\nsample-ms\t4200\nsample-ms\t5500\n"
        );
        let providers = [Configured {
            plan: RequestPlan::new("pulse-4.4.0").unwrap(),
            native: None,
        }];
        let receive = |operation: &str| {
            let req = format!("POST /v1/synthetic/pulse-4.4.0/{operation} HTTP/1.1");
            dispatch(
                WireRequest {
                    route: parse_route(&req).map_err(|_| ()).unwrap(),
                    body: input.as_bytes().to_vec(),
                },
                &providers,
                &mut WarmOwner::default(),
            )
        };
        let check = receive("check").map_err(|_| ()).unwrap();
        assert!(check.contains("contract-only\tnot-executed"));
        assert!(check.contains("selected\tnative-glomerular-net-path-flow\tmL/min"));
        let readiness = receive("study-check").map_err(|_| ()).unwrap();
        assert!(readiness.contains("native-disabled\tno-model-executed"));
        assert!(matches!(
            receive("run"),
            Err(Problem(503, _, "native-disabled"))
        ));
    }

    #[test]
    fn operator_token_is_required_for_an_exact_header() {
        let token = b"0123456789abcdef0123456789abcdef";
        assert!(authorized(
            token,
            Some(&"Bearer 0123456789abcdef0123456789abcdef")
        ));
        assert!(!authorized(
            token,
            Some(&"Bearer 1023456789abcdef0123456789abcdef")
        ));
        assert!(!authorized(token, Some(&"Bearer short")));
        assert!(!authorized(token, None));
    }
}

#[cfg(test)]
mod fictional_panel_http_tests {
    use super::*;

    #[test]
    fn fictional_panel_execution_is_not_enabled_by_the_general_local_listener() {
        let route = parse_route("POST /v1/synthetic/local-study/run-fictional-copd-panel HTTP/1.1")
            .unwrap_or_else(|_| panic!("missing route"));
        assert!(matches!(route, Route::FictionalPanelRun));
        assert!(route.body_required());
        assert!(matches!(
            dispatch(
                WireRequest {
                    route,
                    body: Vec::new()
                },
                &[],
                &mut WarmOwner::default()
            ),
            Err(Problem(404, _, _))
        ));
        assert!(run_fictional_panel(&[OsString::from("0")]).is_err());
    }
}
