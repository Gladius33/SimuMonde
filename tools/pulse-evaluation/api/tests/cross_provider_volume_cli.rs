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

const SOURCE: &str = "simumonde-selected-observation-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\ttidal-volume\tmL\t0.000000000\t2.000000000\t500.000000000\t511.857518664\n";
#[test]
fn pulse_volume_conversion_checks_the_native_owner_clock_and_rounds_once_in_integer_space() {
    let doc = inner();
    let plan = bridge::parse(doc.as_bytes()).unwrap();
    let sample = bridge::inspect_pulse(&plan, SOURCE).unwrap();
    assert_eq!(sample.microlitres, 511858);
    assert!(bridge::cellml_request(&plan, sample).contains("initial-micro\tincoming\tl\t511858"));
    for (raw, want) in [
        ("511.856500000", 511856),
        ("511.857500000", 511858),
        ("0.000000000", 0),
    ] {
        let wire = SOURCE.replace("511.857518664", raw);
        assert_eq!(
            bridge::inspect_pulse(&plan, &wire).unwrap().microlitres,
            want
        );
    }
    for bad in [
        SOURCE.replace("2.000000000", "2.000000001"),
        SOURCE.replace("mL", "L"),
        SOURCE.replace("5e29e5b", "another"),
        SOURCE.replace("511.857518664", "2000.000000001"),
        SOURCE.replace("511.857518664", "-511.857518664"),
        SOURCE.replace("511.857518664", "5.11857518664e2"),
        format!("{SOURCE}{SOURCE}"),
    ] {
        assert!(bridge::inspect_pulse(&plan, &bad).is_none());
    }
}

#[test]
fn cross_provider_route_checks_the_operator_target_pin_before_opening_any_native_path() {
    let out = run(
        "local-study-run-stdin",
        &outer(&inner()),
        &["not-a-provider"; 9],
    );
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("cross-provider-volume-target-profile-pin-mismatch")
    );
}

#[test]
fn offline_cross_provider_audit_rechecks_the_numeric_boundary_and_independent_target_pin() {
    use simumonde_pulse_api_probe::{
        cellml_reviewed_series as series, cross_provider_volume_audit as audit,
    };
    let p = "a".repeat(64);
    let pin = "b".repeat(64);
    let rows = (0..=5)
        .map(|i| format!("row\t{}\t0.511858\t0.511858\n", 2000 + i * 100))
        .collect::<String>();
    let target = format!(
        "{}\t{}\t{p}\t{pin}\t{}\nsegment-start-ms\t2000\napplied-initial-micro\tincoming\tl\t511858\nobserve\treading\tl\n{rows}complete\t6\tno-patient-treatment-or-outcomes\n",
        series::SEGMENT_RESULT,
        series::ENGINE,
        series::SCOPE
    );
    let request = outer(&inner());
    let receipt = format!(
        "{}\ntarget-bundle-sha256\t{pin}\nrequest-begin\n{request}result-begin\nsimumonde-fictional-study-route-v1\t{}\t{}\tnative-result\tno-fallback-explicit-cross-provider-volume\nsimumonde-pulse-cellml-volume-transfer-result-v1\tone-way-inert-receiver-no-clinical-use\ntransfer\t2000\ttidal-volume\tmL\t511.857518664\tmicrolitres\t511858\tnearest-ties-even\nsource-begin\n{SOURCE}source-end\ntarget-begin\n{target}target-end\n",
        audit::SCHEMA,
        bridge::ROUTE_ID,
        bridge::SCOPE
    );
    let ok = run("cross-provider-volume-audit-stdin", &receipt, &[]);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert!(String::from_utf8_lossy(&ok.stdout).contains("no-native-execution-no-authentication"));
    for tampered in [
        receipt.replacen(&pin, &"c".repeat(64), 1),
        receipt.replace("511858\tnearest", "511857\tnearest"),
        receipt.replace("2.000000000", "1.999999999"),
        receipt.replace("observe\treading\tl", "observe\treading\tml"),
        format!("{receipt}extra"),
    ] {
        let bad = run("cross-provider-volume-audit-stdin", &tampered, &[]);
        assert!(!bad.status.success() && bad.stdout.is_empty());
    }
}
