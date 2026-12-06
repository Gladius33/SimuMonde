use crate::osp_local::{bounded_child_for, trusted_path};
use simumonde_pulse_api_probe::tissue_assay::{LIMIT, SCOPE, WIRE_LIMIT, parse, verify};
use std::ffi::OsString;
use std::io::Read as _;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(crate) fn serve(args: &[OsString], checking: bool) -> Result<String, &'static str> {
    let mut request = Vec::new();
    std::io::stdin()
        .lock()
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut request)
        .map_err(|_| "tissue-assay-request-read-failed")?;
    examine(args, checking, &request)
}

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    request: &[u8],
) -> Result<String, &'static str> {
    let assay = parse(request).ok_or("unsupported-fictional-tissue-assay")?;
    if checking {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-tissue-assay-preflight-v1\t{SCOPE}\tnot-executed\nseeds\t{}\t{}\nhorizon-min\t{}\n",
            assay.seeds[0], assay.seeds[1], assay.end_min
        ));
    }
    let [python, helper, binary, expected, config] = args else {
        return Err("expected-operator-runtime-and-fixture");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let expected = expected
        .to_str()
        .filter(|v| {
            v.len() == 64
                && v.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .ok_or("expected-trusted-binary-digest")?;
    let python = trusted_path(python, false)?;
    let helper = trusted_path(helper, false)?;
    let binary = trusted_path(binary, false)?;
    let config = trusted_path(config, false)?;
    if helper.file_name().and_then(|n| n.to_str()) != Some("bridge_tissue_stdio.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .args(["-B", "-E", "-s", "-S"])
        .arg(&helper)
        .arg("--binary")
        .arg(binary)
        .arg("--binary-sha256")
        .arg(expected)
        .arg("--upstream-config")
        .arg(config)
        .current_dir(helper.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-tissue-worker-unavailable")?;
    // The operator helper runs four children, each with a separate lower budget.
    let response = bounded_child_for(child, request, WIRE_LIMIT as u64, Duration::from_secs(200))?;
    if !verify(&response, &assay) {
        return Err("native-tissue-matrix-did-not-verify");
    }
    String::from_utf8(response).map_err(|_| "native-tissue-matrix-did-not-verify")
}
