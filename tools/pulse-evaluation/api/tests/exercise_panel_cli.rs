use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const STUDY: &str = concat!(
    "simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n\n",
    "simumonde-fictional-exercise-panel-v1\nengine\tpulse-4.4.0\n",
    "subject\tplum\tmale\t37\t1.81\t78\n",
    "subject\tlavender\tfemale\t48\t1.68\t65\n",
    "window-ms\t1000\t5000\nlevel\t0.09\nlevel\t0.25\n",
    "sample-ms\t0\nsample-ms\t1000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t10000\n",
);

fn run(mode: &str, body: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let sent = child.stdin.take().unwrap().write_all(body.as_bytes());
    let result = child.wait_with_output().unwrap();
    assert!(sent.is_ok() || !result.status.success());
    result
}

#[test]
fn shared_study_api_exposes_matched_panel_preflight_without_starting_or_switching_providers() {
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        let authored = STUDY.replace("pulse-4.4.0", provider);
        let valid = run("local-study-check-stdin", &authored);
        assert!(valid.status.success(), "{:?}", valid.stderr);
        let output = String::from_utf8(valid.stdout).unwrap();
        assert!(output.contains("contract-only-not-executed"));
        assert!(output.contains(&format!(
            "simumonde-fictional-exercise-panel-preflight-v1\t{provider}\t2\t2\t5\tno-model-executed"
        )));
        let no_native = run("local-study-run-stdin", &authored);
        assert!(!no_native.status.success() && no_native.stdout.is_empty());
    }
    for malformed in [
        STUDY.replacen("pulse-4.4.0", "biogears-8.2.0", 1),
        STUDY.replace("level\t0.09", "diagnosis\tfictional"),
        STUDY.replace("subject\tplum", "dose\tplum"),
    ] {
        let result = run("local-study-check-stdin", &malformed);
        assert!(!result.status.success() && result.stdout.is_empty());
    }
    let catalog = run("local-study-catalog", "");
    assert!(catalog.status.success());
    assert_eq!(
        String::from_utf8(catalog.stdout)
            .unwrap()
            .matches("fictional-panel-matched-within-profile-only")
            .count(),
        2
    );
}
