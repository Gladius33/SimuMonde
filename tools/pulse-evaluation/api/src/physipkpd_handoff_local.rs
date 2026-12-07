use crate::osp_local::{bounded_child_for, trusted_path};
use simumonde_pulse_api_probe::physipkpd_handoff::{LIMIT, SCOPE, parse, verify};
use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    input: &[u8],
) -> Result<String, &'static str> {
    let plan = parse(input).ok_or("unsupported-inert-handoff")?;
    if checking {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-inert-handoff-preflight-v1\t{SCOPE}\tno-model-executed\n{}",
            plan.fields()
        ));
    }
    let [python, script, binary, digest] = args else {
        return Err("expected-four-operator-arguments");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let digest = digest
        .to_str()
        .filter(|value| {
            value.len() == 64
                && value
                    .bytes()
                    .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
        })
        .ok_or("expected-native-probe-pin")?;
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let binary = trusted_path(binary, false)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("inert_handoff.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s", "-S"])
        .arg(&script)
        .arg("--trace-wire")
        .arg("--binary")
        .arg(binary)
        .arg("--binary-sha256")
        .arg(digest)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let response = bounded_child_for(child, input, LIMIT, Duration::from_secs(30))?;
    let evidence = verify(plan, &response).ok_or("native-inert-handoff-did-not-verify")?;
    let trace =
        std::str::from_utf8(&response).map_err(|_| "native-inert-handoff-did-not-verify")?;
    Ok(format!(
        "simumonde-inert-handoff-rust-proof-v1\t{SCOPE}\t{}\t{}\n{trace}",
        evidence.numerical_values, evidence.worst_residual
    ))
}
