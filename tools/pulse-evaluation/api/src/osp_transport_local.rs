use crate::osp_local::{bounded_child, trusted_path};
use simumonde_pulse_api_probe::osp_transport_reference::{LIMIT, REQUEST, SCOPE, accepts, verify};
use std::ffi::OsString;
use std::io::Read as _;
use std::process::{Command, Stdio};

pub(crate) fn serve(args: &[OsString], check: bool) -> Result<String, &'static str> {
    let mut request = Vec::new();
    std::io::stdin()
        .lock()
        .take(REQUEST.len() as u64 + 1)
        .read_to_end(&mut request)
        .map_err(|_| "transport-request-read-failed")?;
    examine(args, check, &request)
}

pub(crate) fn examine(
    args: &[OsString],
    check: bool,
    request: &[u8],
) -> Result<String, &'static str> {
    if !accepts(request) {
        return Err("unsupported-transport-reference");
    }
    if check {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-osp-transport-preflight-v1\t{SCOPE}\tnot-executed\nreference\ttwo-immutable-vendor-cases\t241\t35\n"
        ));
    }
    let [python, script, runtime, fixtures] = args else {
        return Err("expected-four-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let runtime = trusted_path(runtime, true)?;
    let fixtures = trusted_path(fixtures, true)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("bridge_transport_stdio.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s", "-S"])
        .arg(&script)
        .arg("--runtime")
        .arg(runtime)
        .arg("--fixtures")
        .arg(fixtures)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let response = bounded_child(child, request, LIMIT as u64)?;
    let proof = verify(&response).ok_or("native-transport-reference-did-not-verify")?;
    Ok(format!(
        concat!(
            "simumonde-osp-transport-rust-proof-v1\tosp-simmodel-native\t{}\n",
            "verified\t2\t{}\t{}\t{}\tdata-matches-between-immutable-cases\n",
            "max-residual\t{}\t{}\tnative-model-quantity-unspecified\n",
            "scope\tlocal-mathematical-reference-only\tno-patient-treatment-or-outcomes-inferred\n"
        ),
        SCOPE,
        proof.dates_per_case,
        proof.states,
        proof.observers,
        proof.max_mass_residual,
        proof.max_observer_residual,
    ))
}
