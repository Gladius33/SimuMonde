use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const REQUEST: &str = concat!(
    "simumonde-topp-reference-v1\nclock\ttopp-source-model-day\n",
    "synthetic-initial\t240\t3\t44\nsensitivity-factor\t0.45\n",
    "compare-after\t7\nsample-model-day\t0\nsample-model-day\t7\n",
    "sample-model-day\t30\n",
);

fn invoke(args: &[&str], body: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn topp_cli_preflight_reports_source_day_without_importing_a_provider() {
    let a = invoke(&["topp-reference-check-stdin"], REQUEST.as_bytes());
    assert!(a.status.success() && a.stderr.is_empty());
    assert_eq!(
        a.stdout,
        b"simumonde-topp-reference-preflight-v1\tfictional-metabolic-subsystem-only\ttopp-source-model-day\tnot-executed\t7\t3\n"
    );
}

#[test]
fn topp_cli_refuses_unsupported_clock_and_implicit_native_execution() {
    let bad = REQUEST.replace("topp-source-model-day", "hours");
    for (args, body) in [
        (vec!["topp-reference-check-stdin"], bad.as_bytes()),
        (
            vec!["topp-reference-check-stdin", "untrusted"],
            REQUEST.as_bytes(),
        ),
        (vec!["topp-reference-run-stdin"], REQUEST.as_bytes()),
    ] {
        let q = invoke(&args, body);
        assert_eq!(q.status.code(), Some(2));
        assert!(q.stdout.is_empty());
        assert!(q.stderr.starts_with(b"simumonde-topp-reference-error-v1\t"));
    }
}

const FULL_REQUEST: &str = concat!(
    "simumonde-topp-reference-v1\nclock\ttopp-source-model-day\n",
    "synthetic-initial\t250\t2.8\t37\nsensitivity-factor\t0.45\n",
    "compare-after\t7\nsample-model-day\t0\nsample-model-day\t1\n",
    "sample-model-day\t7\nsample-model-day\t8\nsample-model-day\t30\n",
    "sample-model-day\t100\nsample-model-day\t365\n",
);
const TRACE: &str = include_str!("data/topp-validated-fictional-observations.tsv");

fn draft(day: u16, trace: &str) -> Vec<u8> {
    format!(
        "simumonde-topp-save-observations-v1\t{day}\t{}\t{}\n{FULL_REQUEST}{trace}",
        FULL_REQUEST.len(),
        trace.len()
    )
    .into_bytes()
}

#[test]
fn topp_save_validates_the_full_observed_trace_and_preserves_exact_source_bytes() {
    use simumonde_pulse_api_probe::topp_checkpoint;
    for (day, phase, rows) in [
        (7, "parameter-change-not-applied", 12),
        (30, "parameter-change-applied", 6),
    ] {
        let checkpoint = invoke(
            &["topp-reference-save-observations-stdin"],
            &draft(day, TRACE),
        );
        assert!(checkpoint.status.success() && checkpoint.stderr.is_empty());
        let c = topp_checkpoint::read(&checkpoint.stdout).unwrap();
        assert_eq!(c.day(), day);
        assert_eq!(c.phase(), phase);
        assert_eq!(c.original_request, FULL_REQUEST.as_bytes());
        assert_eq!(c.prior_result, TRACE.as_bytes());
        let suffix = String::from_utf8(c.expected_suffix().unwrap()).unwrap();
        assert_eq!(
            suffix.lines().filter(|x| x.starts_with("sample\t")).count(),
            rows
        );
        assert!(suffix.ends_with(&format!("complete\t{rows}\n")));
    }
}

#[test]
fn topp_checkpoint_refuses_inconsistent_phase_forged_result_and_nonboundary() {
    for case in [
        draft(0, TRACE),
        draft(31, TRACE),
        draft(365, TRACE),
        draft(
            7,
            &TRACE.replace("337.01501498729101", "777.01501498729101"),
        ),
        draft(7, &TRACE.replace("complete\t21", "complete\t22")),
    ] {
        let q = invoke(&["topp-reference-save-observations-stdin"], &case);
        assert_eq!(q.status.code(), Some(2));
        assert!(q.stdout.is_empty());
    }
    let saved = invoke(
        &["topp-reference-save-observations-stdin"],
        &draft(7, TRACE),
    );
    let text = String::from_utf8(saved.stdout).unwrap();
    let corrupted = text.replace("parameter-change-not-applied", "parameter-change-applied");
    let q = invoke(&["topp-reference-resume-stdin"], corrupted.as_bytes());
    assert_eq!(q.status.code(), Some(2));
    assert!(q.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&q.stderr).contains("invalid-metabolic-observation-checkpoint")
    );
}

#[test]
fn topp_resume_requires_explicit_runtime_after_checkpoint_verification() {
    let saved = invoke(
        &["topp-reference-save-observations-stdin"],
        &draft(30, TRACE),
    );
    assert!(saved.status.success());
    let q = invoke(&["topp-reference-resume-stdin"], &saved.stdout);
    assert_eq!(q.status.code(), Some(2));
    assert!(q.stdout.is_empty());
    assert!(String::from_utf8_lossy(&q.stderr).contains("expected-five-local-operator-paths"));
}

#[test]
fn topp_describe_uses_shared_parser_bounds_without_native_setup() {
    let out = invoke(&["topp-reference-describe"], b"");
    assert!(out.status.success() && out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("provider-not-inspected\n"));
    assert!(text.contains("input\tproduction_ratio\tdimensionless\t0.6\t1.2\tv2-only\n"));
    assert!(text.contains("input\tresponse_ratio\tdimensionless\t0.7\t1.8\tv2-only\n"));
    assert!(text.contains("legacy-defaults\t0.7\t1.6\n"));
    assert_eq!(text.lines().filter(|x| x.starts_with("input\t")).count(), 6);
    let rejected = invoke(&["topp-reference-describe", "untrusted"], b"");
    assert_eq!(rejected.status.code(), Some(2));
    assert!(rejected.stdout.is_empty());
}

#[test]
fn topp_contrast_is_provider_free_and_reports_only_signed_numerical_deltas() {
    use simumonde_pulse_api_probe::topp_contrast::REQUEST;
    let input = |trace: &str| {
        format!(
            "{REQUEST}\t{}\t{}\n{FULL_REQUEST}{trace}",
            FULL_REQUEST.len(),
            trace.len()
        )
    };
    let out = invoke(&["topp-reference-contrast-stdin"], input(TRACE).as_bytes());
    assert!(out.status.success() && out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("delta\tproduction-factor\t7\t0.0000000000000000e0\t0.0000000000000000e0\t0.0000000000000000e0"));
    assert!(text.contains("first-nonzero-sampled-delta\tproduction-factor\t8\n"));
    assert!(text.contains("first-nonzero-sampled-delta\tresponse-factor\t8\n"));
    assert!(text.ends_with("complete\t14\n"));
    for (argv, case) in [
        (
            vec!["topp-reference-contrast-stdin"],
            input(&TRACE.replace("337.01501498729101", "777.01501498729101")),
        ),
        (
            vec!["topp-reference-contrast-stdin", "untrusted"],
            input(TRACE),
        ),
    ] {
        let q = invoke(&argv, case.as_bytes());
        assert_eq!(q.status.code(), Some(2));
        assert!(q.stdout.is_empty());
    }
}

#[test]
fn topp_local_refined_trace_is_computed_without_native_inputs_or_receipt_impersonation() {
    let a = invoke(&["topp-reference-solve-stdin"], FULL_REQUEST.as_bytes());
    assert!(a.status.success() && a.stderr.is_empty());
    let body = String::from_utf8(a.stdout).unwrap();
    assert!(body.starts_with("simumonde-topp-local-refinement-v1\t"));
    assert!(body.contains(
        "no-native-provider\nmethod\tfixed-rk4\t1000\t2000\t4000\tmaximum-sampled-gap-not-error-bound\n"
    ));
    assert_eq!(
        body.lines().filter(|x| x.starts_with("max-gap\t")).count(),
        3
    );
    assert_eq!(
        body.lines().filter(|x| x.starts_with("sample\t")).count(),
        21
    );
    assert!(body.ends_with("complete\t21\n"));
    let bad = invoke(
        &["topp-reference-solve-stdin", "untrusted"],
        FULL_REQUEST.as_bytes(),
    );
    assert_eq!(bad.status.code(), Some(2));
    assert!(bad.stdout.is_empty());
    let counterfeit = draft(7, &body);
    let refused = invoke(&["topp-reference-save-observations-stdin"], &counterfeit);
    assert_eq!(refused.status.code(), Some(2));
    assert!(refused.stdout.is_empty());
}
