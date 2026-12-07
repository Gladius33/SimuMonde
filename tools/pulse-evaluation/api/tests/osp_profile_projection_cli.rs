use simumonde_pulse_api_probe::osp_profile_projection::{ENGINE, SCHEMA};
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
fn shared_osp_profile_to_pkml_route_preflight_refuses_paths_other_providers_and_interventions() {
    let request = format!(
        "simumonde-fictional-study-router-v1\nengine\t{ENGINE}\n\n{SCHEMA}\nfixture\tosp-r-aciclovir-export-570728bf\n\nsimumonde-osp-fictional-adult-profile-v1\nsex-model\tfemale\nage-years\t55\nheight-cm\t162\nweight-kg\t68\nseed\t11221\n"
    );
    let ready = check("local-study-check-stdin", &request);
    assert!(ready.status.success(), "{:?}", ready.stderr);
    let response = String::from_utf8(ready.stdout).unwrap();
    assert!(response.contains("no-fallback-explicit-fixed-profile-overlay"));
    assert!(response.contains("request-check-only-no-model-loaded"));
    assert!(!response.contains("projected\t"));
    for rejected in [
        request.replace(ENGINE, "osp-adult-physiology-12.3.173"),
        request.replace("osp-r-aciclovir-export-570728bf", "/tmp/model.pkml"),
        format!("{request}diagnosis\tfiction\n"),
        format!("{request}dose\t1\n"),
        request.replace("height-cm", "patient-height-m"),
    ] {
        let out = check("local-study-check-stdin", &rejected);
        assert!(out.stdout.is_empty() && !out.status.success());
    }
    let missing = check("local-study-run-stdin", &request);
    assert!(missing.stdout.is_empty() && !missing.status.success());
}
