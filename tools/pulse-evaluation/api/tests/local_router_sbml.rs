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

#[test]
fn inert_roadrunner_router_checks_program_without_launching_an_engine() {
    let request = concat!(
        "simumonde-fictional-study-router-v1\nengine\troadrunner-2.11.0\n\n",
        "simumonde-inert-exchange-program-v1\ninitial-inert-amount\t4\t8\nforward-rate-per-sec\t0.27\n",
        "change-rate\t500\t0\nchange-rate\t1000\t1.3\n",
        "sample-ms\t0\nsample-ms\t500\nsample-ms\t700\nsample-ms\t1000\nsample-ms\t1400\n"
    );
    let q = invoke(&["local-study-check-stdin"], request.as_bytes());
    assert!(q.status.success() && q.stderr.is_empty());
    assert!(q.stdout.ends_with(b"simumonde-inert-sbml-program-preflight-v1\tinert-mathematical-reference-only\tnot-executed\t5\t2\tsample-before-rate-change\n"));
}

#[test]
fn inert_pair_router_preflights_only_matched_programs_without_runtime_paths() {
    let source = concat!(
        "simumonde-inert-exchange-program-v1\ninitial-inert-amount\t4\t8\n",
        "forward-rate-per-sec\t0.27\nchange-rate\t500\t0\n",
        "sample-ms\t0\nsample-ms\t500\nsample-ms\t700\n"
    );
    let pair = |alternative: &str| {
        format!(
            "simumonde-fictional-study-router-v1\nengine\troadrunner-2.11.0\n\nsimumonde-inert-program-pair-v1\ncontrol\n{source}alternative\n{alternative}"
        )
    };
    let alternate = source.replace("500\t0", "500\t0.4");
    let ready = invoke(&["local-study-check-stdin"], pair(&alternate).as_bytes());
    assert!(ready.status.success() && ready.stderr.is_empty());
    assert!(ready.stdout.ends_with(b"simumonde-inert-program-pair-preflight-v1\tinert-mathematical-reference-only\tnot-executed\t500\n"));
    let bad = invoke(
        &[
            "local-study-run-stdin",
            "unresolved",
            "unresolved",
            "unresolved",
            "unresolved",
        ],
        pair(&alternate.replace("amount\t4", "amount\t5")).as_bytes(),
    );
    assert_eq!(bad.status.code(), Some(2));
    assert!(bad.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("invalid-study-input-for-selected-engine")
    );
}

const PBPK: &str = concat!(
    "simumonde-pbpk-reference-pair-v1\nreference-circulation-permille\t940\n",
    "alternate-circulation-permille\t1060\n"
);
const BOUND_PBPK: &str = "roadrunner-pbpk-reference-2.11.0";

fn pbpk_route(engine: &str, body: &str) -> String {
    format!("simumonde-fictional-study-router-v1\nengine\t{engine}\n\n{body}")
}

#[test]
fn shared_pbpk_router_preflight_matches_the_isolated_reference() {
    let a = invoke(&["pbpk-reference-check-stdin"], PBPK.as_bytes());
    let b = invoke(
        &["local-study-check-stdin"],
        pbpk_route(BOUND_PBPK, PBPK).as_bytes(),
    );
    let response_header = concat!(
        "simumonde-fictional-study-route-v1\troadrunner-pbpk-reference-2.11.0\t",
        "published-pbpk-fictional-numerical-reference-only\t",
        "contract-only-not-executed\tno-fallback-no-coupling\n"
    );
    assert!(a.status.success() && b.status.success());
    assert!(a.stderr.is_empty() && b.stderr.is_empty());
    assert_eq!(b.stdout, [response_header.as_bytes(), &a.stdout].concat());
}

#[test]
fn shared_pbpk_router_refuses_wrong_family_or_missing_operator_paths() {
    for (doc, expected) in [
        (
            pbpk_route("roadrunner-2.11.0", PBPK),
            "invalid-study-input-for-selected-engine",
        ),
        (
            pbpk_route(BOUND_PBPK, PAYLOAD),
            "invalid-study-input-for-selected-engine",
        ),
        (
            pbpk_route(BOUND_PBPK, &PBPK.replace("1060", "940")),
            "invalid-study-input-for-selected-engine",
        ),
        (
            pbpk_route(BOUND_PBPK, PBPK),
            "wrong-runtime-arguments-for-selected-engine",
        ),
    ] {
        let q = invoke(&["local-study-run-stdin"], doc.as_bytes());
        assert_eq!(q.status.code(), Some(2));
        assert!(q.stdout.is_empty());
        assert!(String::from_utf8_lossy(&q.stderr).contains(expected));
    }
}

#[test]
fn pbpk_describes_the_normalized_channel_order_without_a_worker_or_profile() {
    fn describe(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
            .arg("pbpk-reference-describe")
            .args(args)
            .env_clear()
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
    let out = describe(&[]);
    assert!(out.status.success() && out.stderr.is_empty());
    let result = String::from_utf8(out.stdout).unwrap();
    let mut rows = result.lines();
    assert_eq!(
        rows.next().unwrap(),
        "simumonde-pbpk-reference-contract-v1\tfictional-numerical-reference-only\tnot-executed"
    );
    let remaining: Vec<_> = rows.collect();
    assert!(remaining.contains(&"engine\troadrunner\t2.11.0\tprovider-availability-unchecked"));
    assert!(remaining.contains(&"grid\thalf-model-minute\t0\t40\t1"));
    assert_eq!(
        remaining
            .into_iter()
            .filter(|r| r.starts_with("channel\t"))
            .collect::<Vec<_>>(),
        [
            "channel\t0\tvenous-plasma\tCve_icg\tnormalized-ratio",
            "channel\t1\tarterial-plasma\tCar_icg\tnormalized-ratio",
            "channel\t2\tliver-plasma\tCli_plasma_icg\tnormalized-ratio",
            "channel\t3\tliver-cell\tLI__icg\tnormalized-ratio"
        ]
    );
    let refused = describe(&["no-worker-path"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(refused.stdout.is_empty());
}
