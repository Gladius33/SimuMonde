use crate::osp_local::{bounded_child, trusted_path};
use simumonde_pulse_api_probe::cellml_reviewed_series::{
    MAX_REPLY, digest, parse, preflight, verify,
};
use std::ffi::OsString;
use std::process::{Command, Stdio};

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    input: &[u8],
) -> Result<String, &'static str> {
    let request = parse(input).ok_or("invalid-reviewed-cellml-study-request")?;
    if checking {
        return if args.is_empty() {
            Ok(preflight(&request))
        } else {
            Err("reviewed-cellml-preflight-takes-no-native-paths")
        };
    }
    let [
        python,
        script,
        snapshot,
        pins,
        profile,
        expected_profile,
        wheel,
    ] = args
    else {
        return Err("wrong-reviewed-cellml-runtime-arguments");
    };
    let expected = expected_profile
        .to_str()
        .filter(|value| digest(value))
        .ok_or("invalid-operator-reviewed-cellml-profile-pin")?;
    if expected != request.profile_sha256 {
        return Err("operator-reviewed-cellml-profile-pin-mismatch");
    }
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("reviewed-cellml-native-platform-not-qualified");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let snapshot = trusted_path(snapshot, false)?;
    let pins = trusted_path(pins, false)?;
    let profile = trusted_path(profile, false)?;
    let wheel = trusted_path(wheel, false)?;
    if script.file_name().and_then(|name| name.to_str())
        != Some("worker_cellml_reviewed_series_stdio.py")
    {
        return Err("unexpected-reviewed-cellml-worker");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PATH", "/does-not-exist")
        .args(["-I", "-B"])
        .arg(&script)
        .arg(snapshot)
        .arg(pins)
        .arg(profile)
        .arg(expected)
        .arg(wheel)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "reviewed-cellml-worker-unavailable")?;
    let result = bounded_child(child, input, MAX_REPLY as u64)?;
    if !verify(&request, &result) {
        return Err("reviewed-cellml-native-trace-did-not-verify");
    }
    String::from_utf8(result).map_err(|_| "reviewed-cellml-native-trace-did-not-verify")
}
