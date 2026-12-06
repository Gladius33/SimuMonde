use crate::osp_local::{bounded_child_for, trusted_path};
use simumonde_pulse_api_probe::windkessel_reference::{
    FLOW_BOUND_M3S, MAX_INPUT, MAX_NATIVE, PRESSURE_BOUND_PA, Sample, Setting, compare, parse,
    valid_sha256, verify, verify_direct,
};
use std::{
    ffi::OsString,
    io::Read as _,
    process::{Command, Stdio},
    time::Duration,
};

fn request() -> Result<(Vec<u8>, Setting), &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "fixed-reference-request-read-failed")?;
    let setting = parse(&raw).ok_or("unsupported-fixed-component-request")?;
    Ok((raw, setting))
}

fn native(
    args: &[OsString],
    raw: &[u8],
    setting: Setting,
) -> Result<(Vec<u8>, Vec<Sample>), &'static str> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let [python, helper, artifact, artifact_sha, bindings, runtime] = args else {
        return Err("expected-explicit-worker-artifact-digest-and-local-runtime");
    };
    let digest = artifact_sha
        .to_str()
        .filter(|x| valid_sha256(x))
        .ok_or("expected-trusted-artifact-digest")?;
    let python = trusted_path(python, false)?;
    let helper = trusted_path(helper, false)?;
    let artifact = trusted_path(artifact, false)?;
    let bindings = trusted_path(bindings, true)?;
    let runtime = trusted_path(runtime, true)?;
    if helper.file_name().and_then(|v| v.to_str()) != Some("windkessel-local-worker.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PYTHONPATH", bindings)
        .env("LD_LIBRARY_PATH", runtime)
        .args(["-B", "-s"])
        .arg(&helper)
        .arg("--fmu")
        .arg(artifact)
        .arg("--expect-sha256")
        .arg(digest)
        .current_dir(helper.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "reference-worker-unavailable")?;
    let trace = bounded_child_for(child, raw, MAX_NATIVE as u64, Duration::from_secs(60))?;
    let verified = verify(&trace, setting, digest).ok_or("fixed-reference-wire-did-not-verify")?;
    Ok((trace, verified))
}

pub fn run(args: &[OsString], check: bool) -> Result<String, &'static str> {
    let (raw, setting) = request()?;
    if check {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-windkessel-reference-preflight-v1\t{}\t{}\tfixed-educational-component-only\tnot-executed\n",
            setting.label(),
            setting.call_count()
        ));
    }
    let (trace, _) = native(args, &raw, setting)?;
    String::from_utf8(trace).map_err(|_| "fixed-reference-wire-did-not-verify")
}

pub fn compare_capture(args: &[OsString]) -> Result<(String, bool), &'static str> {
    let (raw, setting) = request()?;
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let [python, helper, _, artifact_sha, _, _, capture, manifest_sha] = args else {
        return Err("expected-native-setup-and-trusted-direct-private-capture");
    };
    let artifact = artifact_sha
        .to_str()
        .filter(|x| valid_sha256(x))
        .ok_or("expected-trusted-artifact-digest")?;
    let manifest = manifest_sha
        .to_str()
        .filter(|x| valid_sha256(x))
        .ok_or("expected-trusted-direct-manifest-digest")?;
    let python = trusted_path(python, false)?;
    let native_helper = trusted_path(helper, false)?;
    if native_helper.file_name().and_then(|x| x.to_str()) != Some("windkessel-local-worker.py") {
        return Err("unexpected-operator-helper");
    }
    let folder = native_helper.parent().ok_or("operator-path-invalid")?;
    let verifier = trusted_path(
        &folder.join("windkessel-direct-wire.py").into_os_string(),
        false,
    )?;
    let direct = trusted_path(capture, true)?;
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-s"])
        .arg(&verifier)
        .arg(direct)
        .arg("--expect-manifest-sha256")
        .arg(manifest)
        .arg("--expect-artifact-sha256")
        .arg(artifact)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "direct-capture-worker-unavailable")?;
    let trace = bounded_child_for(child, &[], MAX_NATIVE as u64, Duration::from_secs(30))?;
    let reference =
        verify_direct(&trace, manifest, artifact).ok_or("fixed-direct-capture-did-not-verify")?;
    let (_, fmi) = native(&args[..6], &raw, setting)?;
    let difference = compare(&reference, &fmi).ok_or("fixed-comparison-grid-did-not-verify")?;
    let accepted = difference.accepts_numeric_fixture;
    let status = if accepted { "accepted" } else { "rejected" };
    Ok((
        format!(
            "simumonde-windkessel-reference-comparison-v1\t{}\t{artifact}\t{manifest}\tfixed-educational-component-only\noriginal-bounds\t{PRESSURE_BOUND_PA}\t{FLOW_BOUND_M3S}\nmax-pressure-Pa\t{}\t{}\nmax-flow-m3-s\t{}\t{}\ncomplete\t251\t{status}\tnot-clinical-validation\n",
            setting.label(),
            difference.max_pressure_error_pa,
            difference.pressure_error_time_ms,
            difference.max_flow_error_m3s,
            difference.flow_error_time_ms
        ),
        accepted,
    ))
}
