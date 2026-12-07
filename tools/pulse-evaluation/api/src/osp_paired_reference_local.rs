use crate::osp_local::{bounded_child_for, trusted_path};
use simumonde_pulse_api_probe::osp_paired_reference::{LIMIT, SCOPE, parse, verify};
use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    input: &[u8],
) -> Result<String, &'static str> {
    let plan = parse(input).ok_or("unsupported-known-pkml-paired-input")?;
    if checking {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-known-pkml-paired-input-router-preflight-v1\t{SCOPE}\trequest-check-only-no-model-loaded\n"
        ));
    }
    let [python, script, archive, reference, sdk] = args else {
        return Err("expected-five-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let archive = trusted_path(archive, false)?;
    let reference = trusted_path(reference, false)?;
    let sdk = trusted_path(sdk, true)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("run_adult_profile.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s", "-S"])
        .arg(&script)
        .args([
            "--paired-wire",
            "--projection",
            "compare",
            "--fixture-inputs",
        ])
        .arg(plan.first.to_string())
        .arg(plan.second.to_string())
        .arg("--operator-archive")
        .arg(archive)
        .arg("--approved-reference")
        .arg(reference)
        .arg("--verified-dotnet-sdk")
        .arg(sdk)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let receipt = bounded_child_for(child, plan.profile_wire, LIMIT, Duration::from_secs(90))?;
    if !verify(&plan, &receipt) {
        return Err("native-known-pkml-paired-input-did-not-verify");
    }
    String::from_utf8(receipt).map_err(|_| "native-known-pkml-paired-input-did-not-verify")
}
