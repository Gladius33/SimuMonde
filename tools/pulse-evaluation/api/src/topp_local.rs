use crate::osp_local::{bounded_child, trusted_path};
use simumonde_pulse_api_probe::{
    topp_numerics::{self, MAX_REPLY},
    topp_reference::{CLOCK, LIMIT, SCOPE, parse},
};
use std::{
    ffi::OsString,
    io::Read as _,
    process::{Command, Stdio},
};

pub(crate) fn serve(args: &[OsString], check: bool) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "metabolic-reference-input-unavailable")?;
    let case = parse(&raw).ok_or("invalid-metabolic-reference-request")?;
    if check {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-topp-reference-preflight-v1\t{SCOPE}\t{CLOCK}\tnot-executed\t{}\t{}\n",
            case.frontier(),
            case.grid().len()
        ));
    }
    let [python, script, installed_module, python_lib, external_model] = args else {
        return Err("expected-five-local-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let installed_module = trusted_path(installed_module, true)?;
    let python_lib = trusted_path(python_lib, true)?;
    let external_model = trusted_path(external_model, false)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("worker_topp_stdio.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PYTHONPATH", installed_module)
        .env("LD_LIBRARY_PATH", python_lib)
        .args(["-B", "-s"])
        .arg(&script)
        .arg(external_model)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "metabolic-reference-worker-unavailable")?;
    let reply = bounded_child(child, &raw, MAX_REPLY as u64)?;
    topp_numerics::verify(&reply, &case).ok_or("metabolic-reference-did-not-verify")?;
    String::from_utf8(reply).map_err(|_| "metabolic-reference-did-not-verify")
}
