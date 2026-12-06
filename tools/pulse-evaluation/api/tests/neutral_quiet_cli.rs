use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const TYPED: &str = "simumonde-synthetic-quiet-respiratory-grid-v1\nprofile\tfemale\t21\t1.65\t66\nposture\tunspecified\nsample-ms\t0\nsample-ms\t10000\nsample-ms\t120000\n";
const NEUTRAL: &str = "simumonde-fictional-experiment-v1\nprofile\tfemale\t21\t1.65\t66\nmodel\tquiet-respiratory-grid-v1\nposture\tunspecified\nsample-ms\t0\nsample-ms\t10000\nsample-ms\t120000\n";

fn invoke(args: &[&str], wire: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(wire.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn refused(out: Output, reason: &str) {
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        format!("simumonde-request-error-v1\t{reason}\n").as_bytes()
    );
}

#[test]
fn neutral_quiet_grid_lowers_to_identical_typed_bytes_and_declared_preflight() {
    let lowered = simumonde_pulse_api_probe::request::lower_experiment(NEUTRAL.as_bytes()).unwrap();
    assert_eq!(lowered.as_ref(), TYPED.as_bytes());
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        let args = ["request-stdin", "check", provider];
        let neutral = invoke(&args, NEUTRAL);
        let native = invoke(&args, TYPED);
        assert!(neutral.status.success() && native.status.success());
        assert!(neutral.stderr.is_empty() && native.stderr.is_empty());
        assert_eq!(neutral.stdout, native.stdout);
    }
}

#[test]
fn neutral_quiet_grid_rejects_missing_or_unsupported_qualifiers_without_touching_a_probe() {
    let args = ["request-stdin", "run", "pulse-4.4.0", "no-probe", "no-root"];
    refused(
        invoke(&args, &NEUTRAL.replace("unspecified", "seated")),
        "unsupported-posture",
    );
    for variant in [
        NEUTRAL.replace("posture\tunspecified\n", ""),
        NEUTRAL.replace(
            "posture\tunspecified\n",
            "posture\tunspecified\nposture\tunspecified\n",
        ),
        NEUTRAL.replace(
            "posture\tunspecified\n",
            "posture\tunspecified\nparameter\tshape\t0\n",
        ),
        NEUTRAL.replace("sample-ms\t120000", "sample-ms\t120020"),
    ] {
        refused(invoke(&args, &variant), "invalid-document");
    }
    refused(
        invoke(
            &[
                "request-stdin",
                "run",
                "biogears-8.2.0",
                "no-probe",
                "no-root",
            ],
            &NEUTRAL.replace("unspecified", "seated"),
        ),
        "unsupported-posture",
    );
    refused(
        invoke(&["resolve-stdin"], NEUTRAL),
        "explicit-provider-required",
    );
}

#[test]
fn neutral_quiet_grid_named_contract_does_not_claim_installed_support() {
    let r = invoke(&["experiment-contract", "quiet-respiratory-grid-v1"], "");
    assert!(r.status.success() && r.stderr.is_empty());
    let wire = String::from_utf8_lossy(&r.stdout);
    assert!(wire.contains(
        "required-model-row\tquiet-respiratory-grid-v1\tposture\tunspecified\tbefore-samples\n"
    ));
    assert!(wire.contains("requires-explicit-provider\tquiet-respiratory-grid-v1\tpulse-4.4.0\tinstalled-driver-unchecked\n"));
    assert!(wire.contains("requires-explicit-provider\tquiet-respiratory-grid-v1\tbiogears-8.2.0\tinstalled-driver-unchecked\n"));
    assert!(!wire.contains("native-contract-verified"));
}
