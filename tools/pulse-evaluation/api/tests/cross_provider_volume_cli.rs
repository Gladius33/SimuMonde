use simumonde_pulse_api_probe::cross_provider_volume as bridge;
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn inner() -> String {
    format!(
        "{}\nboundary-ms\t2000\ntarget-profile-sha256\t{}\ntarget-grid-ms\t100\t5\ntarget-initial\tincoming\tl\ntarget-observe\treading\tl\nsource-begin\nsimumonde-synthetic-observations-v1\nprofile\tmale\t30\t1.78\t75\nrequest\tnone\t0\t2000\nobserve\ttidal-volume\nsource-end\n",
        bridge::SCHEMA,
        "a".repeat(64)
    )
}
fn outer(inner: &str) -> String {
    format!(
        "simumonde-fictional-study-router-v1\nengine\t{}\n\n{inner}",
        bridge::ROUTE_ID
    )
}
fn run(mode: &str, body: &str, args: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let sent = input.write_all(body.as_bytes());
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(sent.is_ok() || !out.status.success());
    out
}
#[test]
fn shared_route_preflight_requires_one_declared_pulse_sample_and_a_strict_litre_target() {
    let doc = inner();
    let plan = bridge::parse(doc.as_bytes()).unwrap();
    assert_eq!(plan.boundary_ms, 2000);
    assert_eq!(plan.target_initial, "incoming");
    let out = run("local-study-check-stdin", &outer(&doc), &[]);
    assert!(out.status.success() && out.stderr.is_empty());
    assert!(String::from_utf8_lossy(&out.stdout).contains("no-native-model-executed"));
    for mismatch in [
        doc.replace("boundary-ms\t2000", "boundary-ms\t1999"),
        doc.replace("observe\ttidal-volume", "observe\theart-rate"),
        doc.replace("request\tnone\t0", "request\texercise\t0.1"),
        doc.replace("incoming\tl", "incoming\tml"),
        doc.replace("source-end", "source-end\nextra\tfield"),
        doc.replace(&"a".repeat(64), "../model"),
    ] {
        let q = run("local-study-check-stdin", &outer(&mismatch), &[]);
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}
