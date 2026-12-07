use crate::osp_local::{bounded_child_for, trusted_path};
use simumonde_pulse_api_probe::osp_adult_profile::{LIMIT, SCOPE, parse, verify};
use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    input: &[u8],
) -> Result<String, &'static str> {
    let profile = parse(input).ok_or("unsupported-fictional-adult-profile")?;
    if checking {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-osp-adult-profile-preflight-v1\t{SCOPE}\tno-model-executed\ngroups\t96\t53\n"
        ));
    }
    let [python, script, archive, sdk] = args else {
        return Err("expected-four-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let archive = trusted_path(archive, false)?;
    let sdk = trusted_path(sdk, true)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("run_adult_profile.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s", "-S"])
        .arg(&script)
        .arg("--profile-wire")
        .arg("--operator-archive")
        .arg(archive)
        .arg("--verified-dotnet-sdk")
        .arg(sdk)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let receipt = bounded_child_for(child, input, LIMIT, Duration::from_secs(90))?;
    if !verify(profile, &receipt) {
        return Err("native-adult-profile-did-not-verify");
    }
    String::from_utf8(receipt).map_err(|_| "native-adult-profile-did-not-verify")
}
