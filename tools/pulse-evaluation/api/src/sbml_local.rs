use crate::osp_local::{bounded_child, trusted_path};
use simumonde_pulse_api_probe::sbml_reference::{
    NumericSample, REQUEST_LIMIT, RESPONSE_LIMIT, SCOPE, parse, verify,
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
