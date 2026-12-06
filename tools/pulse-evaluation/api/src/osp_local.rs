use simumonde_pulse_api_probe::osp_reference::{
    PROVIDER_ARCHIVE, Pair, REQUEST_BYTES, RESPONSE_BYTES, Sample, canonical, parse_request,
    verify_response,
};
use std::{
    ffi::OsString,
    fmt::Write as _,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(40);

pub(crate) fn trusted_path(raw: &OsString, directory: bool) -> Result<PathBuf, &'static str> {
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err("absolute-operator-path-required");
    }
    let path = path
        .canonicalize()
        .map_err(|_| "operator-path-unavailable")?;
    let info = path.metadata().map_err(|_| "operator-path-unavailable")?;
    if (directory && !info.is_dir()) || (!directory && !info.is_file()) {
        return Err("operator-path-invalid");
    }
    Ok(path)
}

fn bounded(pipe: impl Read + Send + 'static, limit: u64) -> mpsc::Receiver<Option<Vec<u8>>> {
    let (writer, reader) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let data = pipe
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .ok()
            .filter(|&n| n as u64 <= limit)
            .map(|_| bytes);
        let _ = writer.send(data);
    });
    reader
}

pub(crate) fn read_native(args: &[OsString], pair: Pair) -> Result<Vec<Sample>, &'static str> {
    let [python, script, runtime, fixture] = args else {
        return Err("expected-four-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let runtime = trusted_path(runtime, true)?;
    let fixture = trusted_path(fixture, false)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("bridge_inert_stdio.py") {
        return Err("unexpected-operator-helper");
    }
    let helper = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s", "-S"])
        .arg(&script)
        .arg("--runtime")
        .arg(runtime)
        .arg("--upstream-fixture")
        .arg(fixture)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;

    let output = bounded_child(helper, canonical(pair).as_bytes(), RESPONSE_BYTES)?;
    verify_response(&output, pair).ok_or("native-result-did-not-verify")
}

pub(crate) fn bounded_child(
    helper: Child,
    input: &[u8],
    response_limit: u64,
) -> Result<Vec<u8>, &'static str> {
    bounded_child_for(helper, input, response_limit, LIMIT)
}

pub(crate) fn bounded_child_for(
    mut helper: Child,
    input: &[u8],
    response_limit: u64,
    time_limit: Duration,
) -> Result<Vec<u8>, &'static str> {
    // Both pipes are drained independently. The operator helper never receives
    // user-chosen paths or flags and cannot inherit service credentials.
    let output = bounded(
        helper.stdout.take().ok_or("native-worker-output")?,
        response_limit,
    );
    let diagnostics = bounded(helper.stderr.take().ok_or("native-worker-output")?, 2048);
    let sent = helper
        .stdin
        .take()
        .ok_or("native-worker-input")?
        .write_all(input)
        .is_ok();
    let deadline = Instant::now() + time_limit;
    if !sent {
        let _ = helper.kill();
        let _ = helper.wait();
        return Err("native-worker-input");
    }
    let result = loop {
        match helper.try_wait() {
            Ok(Some(exit)) => break exit,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = helper.kill();
                let _ = helper.wait();
                return Err("native-worker-deadline-or-exit");
            }
        }
    };
    if !result.success() {
        return Err("native-worker-rejected");
    }
    let capture = |pipe: mpsc::Receiver<Option<Vec<u8>>>| {
        pipe.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()
            .flatten()
            .ok_or("native-worker-output")
    };
    if !capture(diagnostics)?.is_empty() {
        return Err("native-worker-diagnostics");
    }
    capture(output)
}

pub fn serve(args: &[OsString], check_only: bool) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(REQUEST_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "inert-request-read-failed")?;
    let pair = parse_request(&raw).ok_or("inert-request-not-supported")?;
    if check_only {
        if !args.is_empty() {
            return Err("no-operator-paths-accepted-for-preflight");
        }
        return Ok("simumonde-inert-reference-preflight-v1\taccepted\tsynthetic-mathematical-reference-only\tnot-executed\n".into());
    }
    let data = read_native(args, pair)?;
    let mut output = format!(
        "simumonde-inert-reference-result-v1\tosp-simmodel-native\t{PROVIDER_ARCHIVE}\tsynthetic-mathematical-reference-only\n"
    );
    output.push_str("units\tsynthetic-model-time-milli\tsynthetic-quantity\n");
    for sample in data {
        writeln!(
            &mut output,
            "sample\t{}\t{}\t{}\t{}",
            sample.time_milli,
            sample.reference,
            sample.alternative,
            sample.alternative - sample.reference,
        )
        .expect("writing to a String is infallible");
    }
    output.push_str("complete\t21\tnot-clinically-validated\n");
    Ok(output)
}
