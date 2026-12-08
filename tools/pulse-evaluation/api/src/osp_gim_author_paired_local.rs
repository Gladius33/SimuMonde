use crate::{
    osp_gim_profile_events_local::require_reader,
    osp_local::{bounded_child_for, trusted_path},
};
use simumonde_pulse_api_probe::osp_gim_author_paired::{SCOPE, accepts, verify};
use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    request: &[u8],
) -> Result<String, &'static str> {
    if !accepts(request) {
        return Err("unsupported-authored-gim-paired-reference");
    }
    if checking {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-gim-author-paired-preflight-v1\t{SCOPE}\tno-model-executed\ngrids\t1001\t351\tminute\n"
        ));
    }
    let [python, script, archive, model, table, author] = args else {
        return Err("expected-six-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let archive = trusted_path(archive, false)?;
    let model = trusted_path(model, false)?;
    let table = trusted_path(table, false)?;
    let author = trusted_path(author, false)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("run_gim_author_ogtt.py") {
        return Err("unexpected-operator-helper");
    }
    let cwd = script.parent().ok_or("operator-path-invalid")?;
    require_reader(&python, &script)?;
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s"])
        .arg(&script)
        .arg("--paired-proof-wire")
        .arg("--operator-runtime-archive")
        .arg(archive)
        .arg("--operator-model-reference")
        .arg(model)
        .arg("--operator-parameter-table")
        .arg(table)
        .arg("--operator-author-script")
        .arg(author)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let raw = bounded_child_for(child, b"", 1024, Duration::from_secs(340))?;
    if !verify(&raw) {
        return Err("native-authored-gim-paired-proof-did-not-verify");
    }
    String::from_utf8(raw).map_err(|_| "native-authored-gim-paired-proof-did-not-verify")
}
