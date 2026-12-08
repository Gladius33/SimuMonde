use crate::osp_local::{bounded_child_for, trusted_path};
use simumonde_pulse_api_probe::gim_factorial_window::{
    MAX_DOCUMENT, MAX_RECEIPT, NUMERIC_SCOPE, Window,
};
use simumonde_pulse_api_probe::osp_gim_profile_events::{SCOPE, WORKER_LIMIT, accepts, verify};
use std::ffi::OsString;
use std::io::Read as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

const READER_FRAME: &[u8] = b"simumonde-gim-workbook-reader-v1\txlrd\t2.0.1\tno-model-executed\n";
const READER_REFUSAL: &str = "gim-operator-workbook-reader-unavailable";

fn verify_reader_frame(raw: &[u8]) -> Result<(), &'static str> {
    (raw == READER_FRAME).then_some(()).ok_or(READER_REFUSAL)
}

pub(crate) fn require_reader(python: &Path, script: &Path) -> Result<(), &'static str> {
    let cwd = script.parent().ok_or("operator-path-invalid")?;
    // Check exactly the operator-selected interpreter, without reading the
    // requested workbook or passing any user-controlled text to the probe.
    let reader = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s"])
        .arg(script)
        .arg("--workbook-reader-check")
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| READER_REFUSAL)?;
    let observed =
        bounded_child_for(reader, b"", 128, Duration::from_secs(8)).map_err(|_| READER_REFUSAL)?;
    verify_reader_frame(&observed)
}

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    request: &[u8],
) -> Result<String, &'static str> {
    if !accepts(request) {
        return Err("unsupported-gim-profile-event-reference");
    }
    if checking {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-gim-profile-event-preflight-v1\t{SCOPE}\tno-model-executed\nreference\t301\t4\t3\tminute\n"
        ));
    }
    execute(args, None)
}

pub(crate) fn serve_window(args: &[OsString], checking: bool) -> Result<String, &'static str> {
    let mut body = Vec::new();
    std::io::stdin()
        .lock()
        .take((MAX_DOCUMENT + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|_| "factorial-window-input-unavailable")?;
    let window = Window::parse(&body).ok_or("unsupported-factorial-window-request")?;
    if checking {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-gim-factorial-window-preflight-v1\t{NUMERIC_SCOPE}\tno-model-executed\nwindow-minute\t{}\t{}\t{}\n",
            window.start(),
            window.end(),
            window.samples()
        ));
    }
    execute(args, Some(window))
}

fn execute(args: &[OsString], window: Option<Window>) -> Result<String, &'static str> {
    let [python, script, archive, model, table] = args else {
        return Err("expected-five-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let archive = trusted_path(archive, false)?;
    let model = trusted_path(model, false)?;
    let table = trusted_path(table, false)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("run_gim_profile_events.py") {
        return Err("unexpected-operator-helper");
    }
    let cwd = script.parent().ok_or("operator-path-invalid")?;
    require_reader(&python, &script)?;
    // The operator owns all paths. Only validated integer minutes can affect flags.
    let mut child = Command::new(python);
    child
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s"])
        .arg(&script);
    let (cap, timeout) = if let Some(window) = window {
        child
            .arg("--numerical-window-proof-wire")
            .arg(window.start().to_string())
            .arg(window.end().to_string());
        (MAX_RECEIPT, 220)
    } else {
        child.arg("--proof-wire");
        (WORKER_LIMIT, 150)
    };
    let child = child
        .arg("--operator-runtime-archive")
        .arg(archive)
        .arg("--operator-model-reference")
        .arg(model)
        .arg("--operator-parameter-table")
        .arg(table)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let response = bounded_child_for(child, b"", cap, Duration::from_secs(timeout))?;
    if !window.map_or_else(|| verify(&response), |select| select.validates(&response)) {
        return Err("native-gim-profile-event-proof-did-not-verify");
    }
    String::from_utf8(response).map_err(|_| "native-gim-profile-event-proof-did-not-verify")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbook_reader_contract_rejects_unexpected_or_extra_worker_output() {
        assert_eq!(verify_reader_frame(READER_FRAME), Ok(()));
        for malformed in [
            &b""[..],
            &b"simumonde-gim-workbook-reader-v1\txlrd\t2.0.2\tno-model-executed\n"[..],
            &b"simumonde-gim-workbook-reader-v1\txlrd\t2.0.1\tno-model-executed\npath\tprivate\n"[..],
        ] {
            assert_eq!(verify_reader_frame(malformed), Err(READER_REFUSAL));
        }
    }
}
