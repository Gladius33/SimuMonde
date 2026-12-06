use crate::osp_local::{bounded_child, trusted_path};
use simumonde_pulse_api_probe::sbml_reference::{
    NumericSample, PAIR_SCHEMA, ProgramPair, REQUEST_LIMIT, RESPONSE_LIMIT, SCOPE, parse,
    parse_program_pair, verify,
};
use std::{
    ffi::OsString,
    io::Read as _,
    process::{Command, Stdio},
};

pub fn serve(args: &[OsString], check: bool) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(REQUEST_LIMIT as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "inert-request-read-failed")?;
    examine(args, check, &raw)
}

pub(crate) fn examine(args: &[OsString], check: bool, raw: &[u8]) -> Result<String, &'static str> {
    if raw.split(|b| *b == b'\n').next() == Some(PAIR_SCHEMA.as_bytes()) {
        let pair = parse_program_pair(raw).ok_or("invalid-inert-program-pair")?;
        if check {
            if !args.is_empty() {
                return Err("preflight-takes-no-native-paths");
            }
            return Ok(format!(
                "simumonde-inert-program-pair-preflight-v1\t{SCOPE}\tnot-executed\t{}\n",
                pair.first_distinct_interval_start_ms
            ));
        }
        let (_, control) = read_native(args, pair.control)?;
        let (_, alternative) = read_native(args, pair.alternative)?;
        return compare_pair(pair, control, alternative);
    }
    let case = parse(raw).ok_or("invalid-inert-request")?;
    if check {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        if !case.changes.is_empty() {
            return Ok(format!(
                "simumonde-inert-sbml-program-preflight-v1\t{SCOPE}\tnot-executed\t{}\t{}\tsample-before-rate-change\n",
                case.grid.len(),
                case.changes.len()
            ));
        }
        return Ok(format!(
            "simumonde-inert-sbml-preflight-v1\t{SCOPE}\tnot-executed\t{}\n",
            case.grid.len()
        ));
    }
    let (reply, _) = read_native(args, raw)?;
    String::from_utf8(reply).map_err(|_| "native-sbml-reference-did-not-verify")
}

pub(crate) fn read_native(
    args: &[OsString],
    raw: &[u8],
) -> Result<(Vec<u8>, Vec<NumericSample>), &'static str> {
    let case = parse(raw).ok_or("invalid-inert-request")?;
    let [python, script, installed_module, python_lib] = args else {
        return Err("expected-four-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let installed_module = trusted_path(installed_module, true)?;
    let python_lib = trusted_path(python_lib, true)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("worker_inert_stdio.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PYTHONPATH", installed_module)
        .env("LD_LIBRARY_PATH", python_lib)
        .args(["-B", "-s"])
        .arg(&script)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let reply = bounded_child(child, raw, RESPONSE_LIMIT as u64)?;
    let samples = verify(&reply, &case).ok_or("native-sbml-reference-did-not-verify")?;
    Ok((reply, samples))
}

fn compare_pair(
    pair: ProgramPair<'_>,
    control: Vec<NumericSample>,
    alternative: Vec<NumericSample>,
) -> Result<String, &'static str> {
    use std::fmt::Write as _;
    if control.len() != alternative.len() {
        return Err("native-inert-pair-grid-differs");
    }
    let frontier = pair.first_distinct_interval_start_ms;
    let mut output = format!(
        "simumonde-inert-program-pair-result-v1\t{SCOPE}\ttwo-independent-runs\t{frontier}\n"
    );
    output.push_str("columns\telapsed-ms\tcontrol-a-mol\tcontrol-b-mol\talternative-a-mol\talternative-b-mol\talternative-minus-control-a-mol\talternative-minus-control-b-mol\n");
    for (a, b) in control.into_iter().zip(alternative) {
        if a.offset_ms != b.offset_ms {
            return Err("native-inert-pair-grid-differs");
        }
        if a.offset_ms <= frontier
            && (a.a.to_bits() != b.a.to_bits() || a.b.to_bits() != b.b.to_bits())
        {
            return Err("native-inert-pair-shared-prefix-differs");
        }
        writeln!(
            output,
            "compare\t{}\t{:.17e}\t{:.17e}\t{:.17e}\t{:.17e}\t{:.17e}\t{:.17e}",
            a.offset_ms,
            a.a,
            a.b,
            b.a,
            b.b,
            b.a - a.a,
            b.b - a.b
        )
        .map_err(|_| "native-inert-pair-format-failed")?;
    }
    Ok(output)
}
