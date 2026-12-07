use simumonde_pulse_api_probe::osp_adult_profile::{ENGINE, SCHEMA};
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
fn shared_osp_adult_profile_api_separates_anatomy_from_any_drug_or_patient_request() {
    let plan = format!(
        "simumonde-fictional-study-router-v1\nengine\t{ENGINE}\n\n{SCHEMA}\nsex-model\tfemale\nage-years\t55\nheight-cm\t162\nweight-kg\t68\nseed\t11221\n"
    );
    let response = check("local-study-check-stdin", &plan);
    assert!(response.status.success(), "{:?}", response.stderr);
    let output = String::from_utf8(response.stdout).unwrap();
    assert!(output.contains("fictional-adult-anatomy-generation-only"));
    assert!(output.contains("contract-only-not-executed"));
    assert!(output.contains("groups\t96\t53") && !output.contains("liver_volume"));
    for bad in [
        plan.replace(ENGINE, "osp-pkml-reference-12.4.5"),
        plan.replace("age-years", "date-of-birth"),
        format!("{plan}disease\tfiction\n"),
        format!("{plan}dose\t1\n"),
        format!("{plan}pkml\t/file\n"),
    ] {
        let out = check("local-study-check-stdin", &bad);
        assert!(out.stdout.is_empty() && !out.status.success());
    }
    let empty = check("local-study-run-stdin", &plan);
    assert!(empty.stdout.is_empty() && !empty.status.success());
}
