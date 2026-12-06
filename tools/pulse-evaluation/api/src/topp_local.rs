use crate::osp_local::{bounded_child, trusted_path};
use simumonde_pulse_api_probe::{
    topp_checkpoint::{self, MAX_RECORD},
    topp_contrast,
    topp_numerics::{self, MAX_REPLY},
    topp_reference::{CLOCK, LIMIT, SCOPE, parse},
};
use std::{
    ffi::OsString,
    io::Read as _,
    process::{Command, Stdio},
};

fn input(limit: usize) -> Result<Vec<u8>, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(limit as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "metabolic-reference-input-unavailable")?;
    if raw.len() > limit {
        return Err("metabolic-reference-input-too-large");
    }
    Ok(raw)
}

pub(crate) fn serve(args: &[OsString], mode: &str) -> Result<String, &'static str> {
    if mode == "topp-reference-describe" {
        if !args.is_empty() {
            return Err("declaration-takes-no-native-paths");
        }
        return Ok(simumonde_pulse_api_probe::topp_reference::describe());
    }
    let raw = input(match mode {
        "topp-reference-save-observations-stdin" | "topp-reference-resume-stdin" => MAX_RECORD,
        "topp-reference-contrast-stdin" => topp_contrast::MAX_INPUT,
        _ => LIMIT,
    })?;
    match mode {
        "topp-reference-solve-stdin" => {
            if !args.is_empty() {
                return Err("local-refinement-takes-no-native-paths");
            }
            let case = parse(&raw).ok_or("invalid-metabolic-reference-request")?;
            topp_numerics::render_refined(&case).ok_or("metabolic-local-refinement-not-established")
        }
        "topp-reference-contrast-stdin" => {
            if !args.is_empty() {
                return Err("contrast-takes-no-native-paths");
            }
            topp_contrast::compare(&raw).ok_or("invalid-metabolic-contrast-evidence")
        }
        "topp-reference-save-observations-stdin" => {
            if !args.is_empty() {
                return Err("save-takes-no-native-paths");
            }
            let bytes = topp_checkpoint::save(&raw).ok_or("invalid-metabolic-observation-save")?;
            String::from_utf8(bytes).map_err(|_| "invalid-metabolic-observation-save")
        }
        "topp-reference-resume-stdin" => {
            let record =
                topp_checkpoint::read(&raw).ok_or("invalid-metabolic-observation-checkpoint")?;
            let reply = run_native(args, &record.worker_input(), true)?;
            if record.expected_suffix().as_deref() != Some(reply.as_slice()) {
                return Err("metabolic-observation-suffix-differs");
            }
            String::from_utf8(reply).map_err(|_| "metabolic-observation-suffix-differs")
        }
        "topp-reference-check-stdin" | "topp-reference-run-stdin" => {
            let case = parse(&raw).ok_or("invalid-metabolic-reference-request")?;
            if mode == "topp-reference-check-stdin" {
                if !args.is_empty() {
                    return Err("preflight-takes-no-native-paths");
                }
                return Ok(format!(
                    "simumonde-topp-reference-preflight-v1\t{SCOPE}\t{CLOCK}\tnot-executed\t{}\t{}\n",
                    case.frontier(),
                    case.grid().len()
                ));
            }
            let reply = run_native(args, &raw, false)?;
            topp_numerics::verify(&reply, &case).ok_or("metabolic-reference-did-not-verify")?;
            String::from_utf8(reply).map_err(|_| "metabolic-reference-did-not-verify")
        }
        _ => Err("unknown-metabolic-reference-mode"),
    }
}

fn run_native(args: &[OsString], raw: &[u8], reconstruct: bool) -> Result<Vec<u8>, &'static str> {
    let [python, script, installed_module, python_lib, external_model] = args else {
        return Err("expected-five-local-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let installed_module = trusted_path(installed_module, true)?;
    let python_lib = trusted_path(python_lib, true)?;
    let external_model = trusted_path(external_model, false)?;
    if script.file_name().and_then(|v| v.to_str()) != Some("worker_topp_stdio.py") {
        return Err("unexpected-operator-helper");
    }
    let mut command = Command::new(python);
    command
        .env_clear()
        .env("LC_ALL", "C")
        .env("PYTHONPATH", installed_module)
        .env("LD_LIBRARY_PATH", python_lib)
        .args(["-B", "-s"])
        .arg(&script)
        .arg(external_model);
    if reconstruct {
        command.arg("--reconstruct");
    }
    let child = command
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "metabolic-reference-worker-unavailable")?;
    bounded_child(child, raw, MAX_REPLY as u64)
}
