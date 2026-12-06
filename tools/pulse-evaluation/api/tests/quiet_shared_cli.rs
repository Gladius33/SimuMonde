use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const REQUEST: &str = "simumonde-synthetic-quiet-respiratory-grid-v1\nprofile\tfemale\t21\t1.65\t66\nposture\tunspecified\nsample-ms\t0\nsample-ms\t10000\nsample-ms\t120000\n";

fn invoke(args: &[&str], wire: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // These arguments are all valid modes, so the child reads the complete
    // request before resolving or rejecting any document.
    child
        .stdin
        .take()
        .unwrap()
        .write_all(wire.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn check_declared() -> Output {
    invoke(&["request-stdin", "check", "pulse-4.4.0"], REQUEST)
}

fn refused(out: Output, reason: &str) {
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("simumonde-request-error-v1\t{reason}\n")
    );
}

#[test]
fn shared_quiet_grid_contract_exports_units_and_no_model_execution() {
    let r = check_declared();
    assert!(r.status.success() && r.stderr.is_empty());
    let declared = invoke(&["study-catalog", "declared"], "");
    assert!(declared.status.success() && declared.stderr.is_empty());
    let catalog = String::from_utf8_lossy(&declared.stdout);
    assert!(catalog.contains("study\tsimumonde-synthetic-quiet-respiratory-grid-v1\tfictional-quiet-grid-posture-unspecified\t20\t120000\t13\n"));
    assert!(!catalog.contains("native-optional-driver"));
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        concat!(
            "simumonde-request-check-v1\tpulse-4.4.0\tquiet-respiratory-grid\tcontract-only\tnot-executed\n",
            "quiet-grid\t3\tposture-unspecified\tno-runtime-actions\n",
            "requires\tmatching-native-quiet-grid-driver\n",
            "selected\tnative-clock\ts\nselected\trespiratory-rate\tper-min\n",
            "selected\ttidal-volume\tmL\nselected\tnative-derived-ventilation\tL/min\n"
        )
    );
}

#[test]
fn shared_quiet_grid_requires_explicit_provider_and_refuses_unsupported_posture() {
    let r = invoke(&["request-stdin", "check", "biogears-8.2.0"], REQUEST);
    assert!(r.status.success() && r.stderr.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        String::from_utf8_lossy(&check_declared().stdout).replace("pulse-4.4.0", "biogears-8.2.0")
    );
    refused(
        invoke(&["resolve-stdin"], REQUEST),
        "explicit-provider-required",
    );
    refused(
        invoke(
            &["request-stdin", "run", "pulse-4.4.0", "no-probe", "no-root"],
            &REQUEST.replace("unspecified", "seated"),
        ),
        "unsupported-posture",
    );
    refused(
        invoke(
            &["request-stdin", "run", "pulse-4.4.0", "no-probe", "no-root"],
            REQUEST,
        ),
        "native-failure",
    );
}

#[test]
fn shared_quiet_grid_readiness_distinguishes_declared_disabled_from_unavailable() {
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        for (args, status) in [
            (&["study-check-stdin", provider][..], "native-disabled"),
            (
                &["study-check-stdin", provider, "no-probe", "no-root"][..],
                "native-unavailable",
            ),
        ] {
            let r = invoke(args, REQUEST);
            assert!(r.status.success() && r.stderr.is_empty());
            assert_eq!(
                String::from_utf8_lossy(&r.stdout),
                format!(
                    "simumonde-native-study-readiness-v1\t{provider}\tquiet-respiratory-grid\tquiet-respiratory-grid\t{status}\tno-model-executed\n"
                )
            );
        }
    }
}
