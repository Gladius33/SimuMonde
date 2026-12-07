use simumonde_pulse_api_probe::osp_gim_profile_events::{ENGINE, REQUEST, SCHEMA, SCOPE};
use std::io::Write as _;
use std::process::{Command, Output, Stdio};

fn run(mode: &str, body: &str, args: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
        .args(args)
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
fn shared_gim_event_reference_preflight_refuses_unpaired_or_individual_inputs() {
    let doc = format!("simumonde-fictional-study-router-v1\nengine\t{ENGINE}\n\n{REQUEST}");
    let out = run("local-study-check-stdin", &doc, &[]);
    assert!(out.status.success());
    let response = String::from_utf8(out.stdout).unwrap();
    assert!(response.contains(SCOPE));
    assert!(response.contains("contract-only-not-executed"));
    assert!(response.contains("reference\t301\t4\t3\tminute"));
    assert!(!response.contains("arm\t"));
    let catalog = run("local-study-catalog", "", &[]);
    assert!(catalog.status.success());
    assert!(
        String::from_utf8(catalog.stdout)
            .unwrap()
            .contains(&format!("engine\t{ENGINE}\t{SCHEMA}\t{SCOPE}\t5"))
    );
    for bad in [
        doc.replace(ENGINE, "osp-pkml-reference-12.4.5"),
        doc.replace("Healthy\tT1DM", "stock\tT1DM"),
        doc.replace("source-event", "treatment"),
        format!("{doc}person\tfictional\n"),
        format!("{doc}profile-path\tignored\n"),
    ] {
        let out = run("local-study-check-stdin", &bad, &[]);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    for (mode, args) in [
        ("local-study-run-stdin", &[][..]),
        ("local-study-check-stdin", &["ignored"][..]),
        ("local-study-run-stdin", &["not-absolute"; 5][..]),
    ] {
        let out = run(mode, &doc, args);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
}
