use simumonde_pulse_api_probe::osp_pkml_reference::{ENGINE, REQUEST, SCOPE};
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
fn shared_osp_pkml_api_accepts_only_one_fixed_fixture_and_never_uses_fallback() {
    let doc = format!("simumonde-fictional-study-router-v1\nengine\t{ENGINE}\n\n{REQUEST}");
    let out = run("local-study-check-stdin", &doc, &[]);
    assert!(out.status.success(), "{:?}", out.stderr);
    let response = String::from_utf8(out.stdout).unwrap();
    assert!(response.contains(SCOPE));
    assert!(response.contains("contract-only-not-executed"));
    assert!(response.contains("reference\tfixed-osp-fixture\t491\t2"));
    assert!(!response.contains("managed\t"));
    let catalog = run("local-study-catalog", "", &[]);
    assert!(catalog.status.success());
    assert!(
        String::from_utf8(catalog.stdout)
            .unwrap()
            .contains(&format!(
                "engine\t{ENGINE}\tsimumonde-known-pkml-reference-request-v1\t{SCOPE}\t5"
            ))
    );
    for bad in [
        doc.replace(ENGINE, "osp-simmodel-native"),
        doc.replace("osp-r-aciclovir-export-570728bf", "/user/model.pkml"),
        doc.replace("fixture", "patient"),
        format!("{doc}dose\t1\n"),
    ] {
        let out = run("local-study-check-stdin", &bad, &[]);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    let out = run("local-study-run-stdin", &doc, &[]);
    assert!(!out.status.success() && out.stdout.is_empty());
    let out = run("local-study-check-stdin", &doc, &["extra"]);
    assert!(!out.status.success() && out.stdout.is_empty());
}
