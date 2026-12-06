use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const BASELINE: &str = concat!(
    "simumonde-synthetic-condition-scenario-v1\nprofile\tmale\t35\t1.78\t75\n",
    "condition\tchronic-anemia\t0.15\nbaseline\t10000\n"
);

fn route(provider: &str, body: &str) -> String {
    format!("simumonde-fictional-study-router-v1\nengine\t{provider}\n\n{body}")
}

fn invoke(args: &[&str], body: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn starting_condition_router_admits_only_declared_fictional_providers() {
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        let q = invoke(
            &["local-study-check-stdin"],
            route(provider, BASELINE).as_bytes(),
        );
        assert!(q.status.success() && q.stderr.is_empty());
        assert!(
            String::from_utf8_lossy(&q.stdout).contains(
                &format!("simumonde-request-check-v1\t{provider}\tstarting-condition\tcontract-only\tnot-executed")
            )
        );
    }
    let q = invoke(
        &["local-study-check-stdin"],
        route("roadrunner-2.11.0", BASELINE).as_bytes(),
    );
    assert_eq!(q.status.code(), Some(2));
    assert!(q.stdout.is_empty());
}

const PROGRAM: &str = concat!(
    "simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\n",
    "condition\tchronic-anemia\t0.15\ncontrol\texercise\n",
    "event\t0\t0\nevent\t1000\t0.15\nevent\t5000\t0\n",
    "sample\t200\nsample\t1000\nsample\t5000\nsample\t10000\n"
);

#[test]
fn starting_condition_router_never_infers_control_capability_from_baseline() {
    let dry = invoke(
        &["local-study-check-stdin"],
        route("pulse-4.4.0", PROGRAM).as_bytes(),
    );
    assert!(dry.status.success() && dry.stderr.is_empty());
    assert!(String::from_utf8_lossy(&dry.stdout).contains(
        "simumonde-request-check-v1\tpulse-4.4.0\tconditioned-program\tcontract-only\tnot-executed"
    ));
    let missing = invoke(
        &["local-study-run-stdin", "unresolved", "unresolved"],
        route("biogears-8.2.0", PROGRAM).as_bytes(),
    );
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&missing.stderr)
            .contains("study-input-not-supported-by-selected-engine")
    );
}

#[test]
fn starting_condition_router_validates_pair_before_any_native_run() {
    let source = concat!(
        "simumonde-synthetic-conditioned-comparison-v1\nprofile\tmale\t35\t1.78\t75\n",
        "condition\tchronic-anemia\t0.15\ncontrol\texercise\n",
        "reference\t0\t0\nalternate\t0\t0\nalternate\t1000\t0.15\n",
        "sample\t200\nsample\t1000\nsample\t5000\nsample\t10000\n"
    );
    let ready = invoke(
        &["local-study-check-stdin"],
        route("pulse-4.4.0", source).as_bytes(),
    );
    assert!(ready.status.success() && ready.stderr.is_empty());
    assert!(String::from_utf8_lossy(&ready.stdout).contains(
        "simumonde-request-check-v1\tpulse-4.4.0\tconditioned-comparison\tcontract-only\tnot-executed"
    ));
    for (provider, source) in [
        ("biogears-8.2.0", source.into()),
        (
            "pulse-4.4.0",
            source.replace("chronic-anemia", "unspecified"),
        ),
        ("pulse-4.4.0", source.replace("alternate\t1000\t0.15\n", "")),
    ] {
        let q = invoke(
            &["local-study-run-stdin", "unresolved", "unresolved"],
            route(provider, &source).as_bytes(),
        );
        assert_eq!(q.status.code(), Some(2));
        assert!(q.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&q.stderr).contains("absolute-operator-path-required"));
    }
}
