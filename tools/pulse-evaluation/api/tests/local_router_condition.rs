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
