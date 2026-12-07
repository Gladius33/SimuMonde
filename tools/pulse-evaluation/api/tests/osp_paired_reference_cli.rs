use simumonde_pulse_api_probe::osp_paired_reference::{ENGINE, SCHEMA};
use std::io::Write as _;
use std::process::{Command, Output, Stdio};

fn check(mode: &str, body: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let sent = child.stdin.take().unwrap().write_all(body.as_bytes());
    let out = child.wait_with_output().unwrap();
    assert!(sent.is_ok() || !out.status.success());
    out
}

#[test]
fn shared_paired_pkml_route_refuses_unknown_inputs_without_a_model_or_fallback() {
    let request = format!(
        "simumonde-fictional-study-router-v1\nengine\t{ENGINE}\n\n{SCHEMA}\nfixture\tosp-r-aciclovir-export-570728bf\ninput-a-permille\t0\ninput-b-permille\t500\n\nsimumonde-osp-fictional-adult-profile-v1\nsex-model\tfemale\nage-years\t44\nheight-cm\t164\nweight-kg\t67\nseed\t42\n"
    );
    let ready = check("local-study-check-stdin", &request);
    assert!(ready.status.success(), "{:?}", ready.stderr);
    let response = String::from_utf8(ready.stdout).unwrap();
    assert!(response.contains("no-fallback-explicit-fixed-paired-numerical-input"));
    assert!(response.contains("request-check-only-no-model-loaded"));
    assert!(!response.contains("trace-a\t"));
    for rejected in [
        request.replace(ENGINE, "osp-profile-known-pkml-12.3.173"),
        request.replace("osp-r-aciclovir-export-570728bf", "/tmp/model.pkml"),
        request.replace("input-a-permille\t0", "input-a-permille\t500"),
        request.replace("input-b-permille\t500", "input-b-permille\t1001"),
        request.replace("input-b-permille\t500", "dose-mg\t500"),
        format!("{request}diagnosis\tfiction\n"),
        format!("{request}raw-outputs\tconcentration\n"),
    ] {
        let out = check("local-study-check-stdin", &rejected);
        assert!(out.stdout.is_empty() && !out.status.success());
    }
    let missing = check("local-study-run-stdin", &request);
    assert!(missing.stdout.is_empty() && !missing.status.success());
}
