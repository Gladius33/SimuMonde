use crate::osp_local::{bounded_child, trusted_path};
use simumonde_pulse_api_probe::cellml_passive::{MAX_REPLY, parse, preflight, verify};
use std::ffi::OsString;
use std::process::{Command, Stdio};

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    raw: &[u8],
) -> Result<String, &'static str> {
    let request = parse(raw).ok_or("invalid-cellml-passive-request")?;
    if checking {
        return if args.is_empty() {
            Ok(preflight(request))
        } else {
            Err("cellml-preflight-takes-no-native-paths")
        };
    }
    let [python, worker, module] = args else {
        return Err("expected-three-cellml-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("cellml-native-platform-not-qualified");
    }
    let python = trusted_path(python, false)?;
    let worker = trusted_path(worker, false)?;
    let module = trusted_path(module, true)?;
    if worker.file_name().and_then(|name| name.to_str()) != Some("worker_cellml_passive_stdio.py") {
        return Err("unexpected-cellml-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PYTHONPATH", module)
        .args(["-B", "-s"])
        .arg(&worker)
        .current_dir(worker.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "cellml-native-worker-unavailable")?;
    let result = bounded_child(child, raw, MAX_REPLY as u64)?;
    if !verify(request, &result) {
        return Err("cellml-native-result-did-not-verify");
    }
    String::from_utf8(result).map_err(|_| "cellml-native-result-did-not-verify")
}
