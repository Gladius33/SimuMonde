use crate::osp_local::{bounded_child_for, trusted_path};
use simumonde_pulse_api_probe::osp_pkml_reference::{SCOPE, WORKER_LIMIT, accepts, verify};
use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    request: &[u8],
) -> Result<String, &'static str> {
    if !accepts(request) {
        return Err("unsupported-known-pkml-reference");
    }
    if checking {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-known-pkml-preflight-v1\t{SCOPE}\tno-model-executed\nreference\tfixed-osp-fixture\t491\t2\n"
        ));
    }
    let [python, script, archive, model, sdk] = args else {
        return Err("expected-five-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let archive = trusted_path(archive, false)?;
    let model = trusted_path(model, false)?;
    let sdk = trusted_path(sdk, true)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("run_pkml_reference.py") {
        return Err("unexpected-operator-helper");
    }
    // No contents, paths, command arguments, or variables supplied by the
    // request reach the worker. The operator owns the whole local installation.
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s", "-S"])
        .arg(&script)
        .arg("--proof-wire")
        .arg("--operator-archive")
        .arg(archive)
        .arg("--operator-model")
        .arg(model)
        .arg("--verified-dotnet-sdk")
        .arg(sdk)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let response = bounded_child_for(child, b"", WORKER_LIMIT, Duration::from_secs(60))?;
    if !verify(&response) {
        return Err("native-known-pkml-proof-did-not-verify");
    }
    String::from_utf8(response).map_err(|_| "native-known-pkml-proof-did-not-verify")
}
