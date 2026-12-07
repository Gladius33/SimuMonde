use simumonde_pulse_api_probe::{cellml_feedforward as transfer, cellml_reviewed_series as series};
use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

fn plan() -> String {
    format!(
        "{}\nsource-profile-sha256\t{}\ntarget-profile-sha256\t{}\nsource-grid-ms\t100\t10\nhandoff-ms\t1000\ntarget-grid-ms\t50\t20\nsource-observe\tvalue\tdimensionless\ntarget-initial\tseed\tdimensionless\ntarget-observe\treading\tdimensionless\n",
        transfer::REQUEST,
        "a".repeat(64),
        "b".repeat(64),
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
    let output = child.wait_with_output().unwrap();
    assert!(sent.is_ok() || !output.status.success());
    output
}

#[test]
fn feedforward_plan_binds_a_causal_boundary_and_two_explicit_dimensionless_selectors() {
    let body = plan();
    let p = transfer::parse(body.as_bytes()).unwrap();
    assert_eq!(p.handoff_ms, 1000);
    let left = transfer::source_request(&p);
    let from = series::parse(left.as_bytes()).unwrap();
    assert_eq!(from.start_ms + from.step_ms * from.steps, p.handoff_ms);
    assert_eq!(from.channels[0].id, "value");
    assert!(from.initial.is_empty());
    let right = transfer::target_request(&p, 900000).unwrap();
    let into = series::parse(right.as_bytes()).unwrap();
    assert_eq!(into.start_ms, p.handoff_ms);
    assert_eq!(into.initial[0].micros, 900000);
    assert_eq!(into.initial[0].id, "seed");
    assert_eq!(into.channels[0].id, "reading");

    let out = run("cellml-feedforward-check-stdin", &body, &[]);
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let result = String::from_utf8(out.stdout).unwrap();
    assert!(result.contains("contract-only-no-native-model-executed"));
    assert!(result.contains("transfer\tvalue\tseed\tdimensionless\tfixed-micros-both-solvers"));
}

#[test]
fn feedforward_preflight_refuses_lookahead_units_duplicate_profiles_and_external_paths() {
    let body = plan();
    for invalid in [
        body.replace("handoff-ms\t1000", "handoff-ms\t999"),
        body.replace("source-grid-ms\t100\t10", "source-grid-ms\t100\t11"),
        body.replace("target-grid-ms\t50\t20", "target-grid-ms\t50\t0"),
        body.replace("target-grid-ms\t50\t20", "target-grid-ms\t50\t020"),
        body.replace(&"b".repeat(64), &"a".repeat(64)),
        body.replace("seed\tdimensionless", "seed\tper-sec"),
        body.replace("source-observe\tvalue", "source-observe\t../value"),
        format!("{body}checkpoint-file\t/tmp/simumonde\n"),
    ] {
        let out = run("cellml-feedforward-check-stdin", &invalid, &[]);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    let out = run(
        "cellml-feedforward-check-stdin",
        &body,
        &["unexpected-model"],
    );
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
}

#[test]
fn feedforward_fixed_quantization_requires_both_solvers_and_refuses_ambiguous_bins() {
    assert_eq!(
        transfer::transfer_micros([0.90000000001, 0.89999999991]),
        Some(900000)
    );
    assert_eq!(
        transfer::transfer_micros([-0.90000000001, -0.89999999991]),
        Some(-900000)
    );
    assert_eq!(transfer::transfer_micros([-0.0, 0.0]), Some(0));
    for values in [
        [0.9000005, 0.9000005],
        [-0.900000500001, -0.900000500001],
        [0.9000006, 0.9000004],
        [f64::INFINITY, f64::INFINITY],
        [f64::NAN, 1.0],
        [2000.000001, 2000.000001],
    ] {
        assert_eq!(transfer::transfer_micros(values), None, "{values:?}");
    }
}

#[test]
fn feedforward_native_route_rejects_operator_pin_mismatch_before_opening_paths() {
    let body = plan();
    let wrong = run("cellml-feedforward-run-stdin", &body, &["irrelevant"; 14]);
    assert!(!wrong.status.success());
    assert!(wrong.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&wrong.stderr)
            .contains("feedforward-operator-profile-pin-mismatch")
    );
    let extra = run("cellml-feedforward-run-stdin", &body, &["irrelevant"; 15]);
    assert!(!extra.status.success());
    assert!(extra.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&extra.stderr)
            .contains("wrong-reviewed-cellml-feedforward-runtime-arguments")
    );
}

#[test]
fn feedforward_contrast_requires_a_distinct_explicit_fixed_input_contract() {
    let source = plan();
    let contrast = format!(
        "{}unlinked-initial-micro\t-700000\n",
        source.replacen(transfer::REQUEST, transfer::CONTRAST, 1)
    );
    let parsed = transfer::parse(contrast.as_bytes()).unwrap();
    assert_eq!(parsed.unlinked_control_micros, Some(-700000));
    let out = run("cellml-feedforward-check-stdin", &contrast, &[]);
    assert!(out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains("unlinked-control-micro\t-700000\tsame-target-and-absolute-grid")
    );
    for malformed in [
        source.replacen(transfer::REQUEST, transfer::CONTRAST, 1),
        format!("{source}unlinked-initial-micro\t700000\n"),
        contrast.replace("-700000", "-0"),
        contrast.replace("-700000", "2000000001"),
        format!("{contrast}unlinked-initial-micro\t0\n"),
    ] {
        let out = run("cellml-feedforward-check-stdin", &malformed, &[]);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn shared_local_router_lists_explicit_feedforward_and_does_not_substitute_other_engines() {
    let inner = plan();
    let outer = format!(
        "simumonde-fictional-study-router-v1\nengine\t{}\n\n{inner}",
        transfer::ROUTE_ID
    );
    let ready = run("local-study-check-stdin", &outer, &[]);
    assert!(ready.status.success());
    assert!(
        String::from_utf8_lossy(&ready.stdout)
            .contains("contract-only-not-executed\tno-fallback-explicit-scalar-feedforward")
    );
    let catalog = run("local-study-catalog", "", &[]);
    assert!(catalog.status.success());
    assert!(String::from_utf8_lossy(&catalog.stdout).contains(&format!(
        "engine\t{}\t{}\t{}\t14",
        transfer::ROUTE_ID,
        transfer::REQUEST,
        transfer::ROUTE_SCOPE,
    )));
    for id in [
        "auto",
        "pulse-4.4.0",
        "libopencor-reviewed-series-1.20261113.0",
    ] {
        let wrong = outer.replace(transfer::ROUTE_ID, id);
        let denied = run("local-study-check-stdin", &wrong, &[]);
        assert!(!denied.status.success());
        assert!(denied.stdout.is_empty());
    }
    let missing = run("local-study-run-stdin", &outer, &["unused"; 13]);
    let extra = run("local-study-run-stdin", &outer, &["unused"; 15]);
    for bad in [missing, extra] {
        assert!(!bad.status.success() && bad.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&bad.stderr)
                .contains("wrong-runtime-arguments-for-selected-engine")
        );
    }
}

fn illustrative_audit_envelope() -> String {
    let request = plan();
    let source_profile = "a".repeat(64);
    let target_profile = "b".repeat(64);
    let source_pin = "c".repeat(64);
    let target_pin = "d".repeat(64);
    let source = format!(
        "{}\t{}\t{source_profile}\t{source_pin}\t{}\nobserve\tvalue\tdimensionless\n{}complete\t11\tno-patient-treatment-or-outcomes\n",
        series::RESULT,
        series::ENGINE,
        series::SCOPE,
        (0..=10)
            .map(|i| format!("row\t{}\t0.9\t0.9\n", i * 100))
            .collect::<String>(),
    );
    let target = format!(
        "{}\t{}\t{target_profile}\t{target_pin}\t{}\nsegment-start-ms\t1000\napplied-initial-micro\tseed\tdimensionless\t900000\nobserve\treading\tdimensionless\n{}complete\t21\tno-patient-treatment-or-outcomes\n",
        series::SEGMENT_RESULT,
        series::ENGINE,
        series::SCOPE,
        (0..=20)
            .map(|i| format!("row\t{}\t0.9\t0.9\n", 1000 + i * 50))
            .collect::<String>(),
    );
    format!(
        "simumonde-cellml-feedforward-audit-v1\nsource-bundle-sha256\t{source_pin}\ntarget-bundle-sha256\t{target_pin}\nrequest-begin\n{request}result-begin\nsimumonde-cellml-feedforward-result-v1\tone-direction-no-feedback-no-patient-treatment-or-outcomes\ntransfer\t1000\tvalue\tseed\tdimensionless\t900000\nsource-begin\n{source}source-end\ntarget-begin\n{target}target-end\n"
    )
}

#[test]
fn offline_feedforward_audit_binds_both_bundle_pins_and_emits_no_solver_attestation() {
    let frame = illustrative_audit_envelope();
    let out = run("cellml-feedforward-audit-stdin", &frame, &[]);
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    let report = String::from_utf8(out.stdout).unwrap();
    assert!(report.contains("no-native-execution-no-authentication"));
    assert!(report.contains("handoff\t1000\tdimensionless-micros\t900000"));
    assert!(report.contains("samples\t11\t21\t0"));
    for tampered in [
        frame.replace("transfer\t1000", "transfer\t999"),
        frame.replace(
            "value\tseed\tdimensionless\t900000",
            "value\tseed\tdimensionless\t900001",
        ),
        frame.replace(
            "applied-initial-micro\tseed\tdimensionless\t900000",
            "applied-initial-micro\tseed\tdimensionless\t800000",
        ),
        frame.replace("row\t1000\t0.9\t0.9", "row\t1000\t0.9000005\t0.9"),
        frame.replacen(&"c".repeat(64), &"e".repeat(64), 1),
        format!("{frame}control-begin\n"),
    ] {
        let refused = run("cellml-feedforward-audit-stdin", &tampered, &[]);
        assert!(!refused.status.success() && refused.stdout.is_empty());
    }
}

#[test]
fn shared_cellml_router_exposes_one_strict_builtin_litre_observation_without_model_loading() {
    let request = format!(
        "simumonde-fictional-study-router-v1\nengine\t{}\n\n{}\nreviewed-profile-sha256\t{}\ngrid-ms\t100\t10\nobserve\ttank\tl\n",
        series::ENGINE,
        series::VOLUME_SCHEMA,
        "a".repeat(64),
    );
    let answer = run("local-study-check-stdin", &request, &[]);
    assert!(answer.status.success());
    assert!(String::from_utf8_lossy(&answer.stdout).contains(series::VOLUME_SCOPE));
    for malformed in [
        request.replace("tank\tl", "tank\tpa"),
        format!("{request}observe\textra\tl\n"),
        request.replace("observe\ttank", "initial-micro\ttank"),
    ] {
        let q = run("local-study-check-stdin", &malformed, &[]);
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}

#[test]
fn shared_cellml_router_only_accepts_nonnegative_fixed_initial_volume_in_litres() {
    let request = format!(
        "simumonde-fictional-study-router-v1\nengine\t{}\n\n{}\nreviewed-profile-sha256\t{}\nsegment-start-ms\t1000\ngrid-ms\t100\t10\ninitial-micro\tstarting\tl\t900000\nobserve\ttank\tl\n",
        series::ENGINE,
        series::SEGMENT_SCHEMA,
        "a".repeat(64),
    );
    let answer = run("local-study-check-stdin", &request, &[]);
    assert!(answer.status.success());
    assert!(String::from_utf8_lossy(&answer.stdout).contains("initial-micro\tstarting\tl\t900000"));
    for malformed in [
        request.replace("starting\tl\t900000", "starting\tl\t-1"),
        request.replace("starting\tl\t900000", "starting\tml\t900000"),
    ] {
        let q = run("local-study-check-stdin", &malformed, &[]);
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}

#[test]
fn routed_volume_handoff_requires_strict_source_and_an_exact_litre_target() {
    let litres = plan()
        .replace(transfer::REQUEST, transfer::VOLUME)
        .replace("dimensionless", "l");
    let p = transfer::parse(litres.as_bytes()).unwrap();
    assert_eq!(p.unit, transfer::Unit::Litre);
    let from = transfer::source_request(&p);
    assert!(series::parse(from.as_bytes()).unwrap().strict_volume);
    let into = transfer::target_request(&p, 900000).unwrap();
    assert_eq!(series::parse(into.as_bytes()).unwrap().initial[0].unit, "l");
    assert!(transfer::target_request(&p, -1).is_none());
    let outer = format!(
        "simumonde-fictional-study-router-v1\nengine\t{}\n\n{litres}",
        transfer::ROUTE_ID,
    );
    let ready = run("local-study-check-stdin", &outer, &[]);
    assert!(ready.status.success());
    assert!(
        String::from_utf8_lossy(&ready.stdout).contains("\tseed\tl\tfixed-micros-both-solvers")
    );
    for mismatch in [
        outer.replace("seed\tl", "seed\tml"),
        outer.replace("value\tl", "value\tdimensionless"),
        outer.replace(transfer::VOLUME, transfer::REQUEST),
        format!(
            "{}unlinked-initial-micro\t-1\n",
            outer.replace(transfer::VOLUME, transfer::VOLUME_CONTRAST)
        ),
    ] {
        let q = run("local-study-check-stdin", &mismatch, &[]);
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}

#[test]
fn reviewed_clocked_volume_source_uses_an_explicit_operator_reviewed_model_minute() {
    let source = format!(
        "simumonde-fictional-study-router-v1\nengine\t{}\n\n{}\nreviewed-profile-sha256\t{}\nmodel-clock\tminute\ngrid-ms\t100\t10\nobserve\ttank\tl\n",
        series::ENGINE,
        series::CLOCKED_VOLUME_SCHEMA,
        "a".repeat(64)
    );
    let out = run("local-study-check-stdin", &source, &[]);
    assert!(out.status.success() && out.stderr.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains("model-clock\tminute\toperator-source-unit-not-yet-verified")
    );
    for bad in [
        source.replace("model-clock\tminute", ""),
        source.replace("model-clock\tminute", "model-clock\thour"),
        source.replace(series::CLOCKED_VOLUME_SCHEMA, series::VOLUME_SCHEMA),
    ] {
        let q = run("local-study-check-stdin", &bad, &[]);
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}

#[test]
fn reviewed_clocked_cellml_segment_binds_physical_origin_and_one_litre_setting() {
    let source = format!(
        "simumonde-fictional-study-router-v1\nengine\t{}\n\n{}\nreviewed-profile-sha256\t{}\nmodel-clock\tminute\nsegment-start-ms\t2000\ngrid-ms\t100\t5\ninitial-micro\tstarting\tl\t900000\nobserve\ttank\tl\n",
        series::ENGINE,
        series::CLOCKED_SEGMENT_SCHEMA,
        "b".repeat(64)
    );
    let out = run("local-study-check-stdin", &source, &[]);
    assert!(out.status.success() && out.stderr.is_empty());
    assert!(String::from_utf8_lossy(&out.stdout).contains("segment-start-ms\t2000"));
    for bad in [
        source.replace("segment-start-ms\t2000", "segment-start-ms\t0"),
        source.replace("starting\tl", "starting\tdimensionless"),
        source.replace("tank\tl", "tank\tpa"),
        source.replace("model-clock\tminute", "model-clock\tsecond\t60"),
        source.replace(series::CLOCKED_SEGMENT_SCHEMA, series::SEGMENT_SCHEMA),
    ] {
        let q = run("local-study-check-stdin", &bad, &[]);
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}

#[test]
fn explicit_mixed_model_clocks_preserve_one_physical_handoff_without_implicit_fallback() {
    let source = plan()
        .replace(transfer::REQUEST, transfer::CLOCKED_VOLUME)
        .replace("dimensionless", "l")
        .replace(
            "source-observe",
            "source-model-clock\tminute\ntarget-model-clock\tsecond\nsource-observe",
        );
    let parsed = transfer::parse(source.as_bytes()).unwrap();
    assert_eq!(parsed.source_clock, Some("minute"));
    assert_eq!(parsed.target_clock, Some("second"));
    let from = transfer::source_request(&parsed);
    let to = transfer::target_request(&parsed, 900000).unwrap();
    let clocked_from = series::parse(from.as_bytes()).unwrap();
    let clocked_to = series::parse(to.as_bytes()).unwrap();
    assert_eq!(
        clocked_from.step_ms * clocked_from.steps,
        clocked_to.start_ms
    );
    assert_eq!(clocked_from.model_clock, Some("minute"));
    assert_eq!(clocked_to.model_clock, Some("second"));
    let outer = format!(
        "simumonde-fictional-study-router-v1\nengine\t{}\n\n{source}",
        transfer::ROUTE_ID
    );
    let ready = run("local-study-check-stdin", &outer, &[]);
    assert!(
        ready.status.success()
            && String::from_utf8_lossy(&ready.stdout).contains("target-model-clock\tsecond")
    );
    for bad in [
        outer.replace("target-model-clock\tsecond\n", ""),
        outer.replace("source-model-clock\tminute", "source-model-clock\tdays"),
        outer.replace(transfer::CLOCKED_VOLUME, transfer::VOLUME),
        outer.replace("target-observe\treading\tl", "target-observe\treading\tpa"),
    ] {
        let q = run("local-study-check-stdin", &bad, &[]);
        assert!(!q.status.success() && q.stdout.is_empty());
    }
}
