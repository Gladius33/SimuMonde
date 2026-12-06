use crate::osp_local::{bounded_child_for, trusted_path};
use simumonde_pulse_api_probe::windkessel_reference::{
    MAX_INPUT, MAX_NATIVE, parse, valid_sha256, verify,
};
use std::{
    ffi::OsString,
    io::Read as _,
    process::{Command, Stdio},
    time::Duration,
};

pub fn run(args: &[OsString], check: bool) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "fixed-reference-request-read-failed")?;
    let setting = parse(&raw).ok_or("unsupported-fixed-component-request")?;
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
    let trace = bounded_child_for(child, &raw, MAX_NATIVE as u64, Duration::from_secs(60))?;
    verify(&trace, setting, digest).ok_or("fixed-reference-wire-did-not-verify")?;
    String::from_utf8(trace).map_err(|_| "fixed-reference-wire-did-not-verify")
}
