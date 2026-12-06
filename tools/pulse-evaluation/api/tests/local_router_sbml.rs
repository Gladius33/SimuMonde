use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const PAYLOAD: &str = concat!(
    "simumonde-inert-exchange-request-v1\ninitial-inert-amount\t4\t8\n",
    "forward-rate-per-sec\t0.27\nsample-ms\t0\nsample-ms\t700\n"
);
const LABEL: &str =
    "simumonde-fictional-study-route-v1\troadrunner-2.11.0\tbounded-inert-sbml-mathematics-only";

fn request() -> String {
    format!("simumonde-fictional-study-router-v1\nengine\troadrunner-2.11.0\n\n{PAYLOAD}")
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
fn inert_roadrunner_router_uses_same_read_only_contract_without_native_paths() {
    let direct = invoke(&["inert-sbml-check-stdin"], PAYLOAD.as_bytes());
    let routed = invoke(&["local-study-check-stdin"], request().as_bytes());
    assert!(direct.status.success() && routed.status.success());
    assert!(direct.stderr.is_empty() && routed.stderr.is_empty());
    assert_eq!(
        routed.stdout,
        [
            format!("{LABEL}\tcontract-only-not-executed\tno-fallback-no-coupling\n").as_bytes(),
            &direct.stdout,
        ]
        .concat()
    );
}

#[test]
fn inert_roadrunner_router_refuses_mismatched_selection_before_native_startup() {
    for (doc, cli, failure) in [
        (
            request(),
            vec!["local-study-run-stdin"],
            "wrong-runtime-arguments-for-selected-engine",
        ),
        (
            request().replace("roadrunner-2.11.0", "biogears-8.2.0"),
            vec![
                "local-study-run-stdin",
                "unused",
                "unused",
                "unused",
                "unused",
            ],
            "invalid-study-input-for-selected-engine",
        ),
        (
            request().replace("initial-inert-amount", "patient-mass"),
            vec![
                "local-study-run-stdin",
                "unused",
                "unused",
                "unused",
                "unused",
            ],
            "invalid-study-input-for-selected-engine",
        ),
    ] {
        let q = invoke(&cli, doc.as_bytes());
        assert_eq!(q.status.code(), Some(2));
        assert!(q.stdout.is_empty());
        assert!(String::from_utf8_lossy(&q.stderr).contains(failure));
    }
}
