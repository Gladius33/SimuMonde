use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const REQUEST: &str = "simumonde-fictional-copd-timing-pair-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nwithdrawal-pair\t2000\t4000\t6000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t4000\nsample\t6000\nsample\t10000\n";

fn invoke(args: &[&str], data: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg("fictional-copd-timing-pair-stdin")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(data.as_bytes());
    child.wait_with_output().unwrap()
}

#[test]
fn fictional_timing_stdin_returns_no_results_without_complete_pinned_local_execution() {
    let pre = invoke(&["check"], REQUEST);
    assert!(pre.status.success() && pre.stderr.is_empty());
    assert_eq!(
        String::from_utf8(pre.stdout).unwrap(),
        "simumonde-fictional-copd-timing-preflight-v1\tpulse-4.4.0\t4000\t6000\t6\tno-model-executed\n"
    );
    for (args, req, error) in [
        (
            ["run", "pulse-4.4.0", "", ""],
            REQUEST.replace("sample\t6000\n", ""),
            "invalid-timing-pair",
        ),
        (
            ["run", "biogears-8.2.0", "", ""],
            REQUEST.to_owned(),
            "unsupported-provider-or-invocation",
        ),
        (
            ["run", "pulse-4.4.0", "", ""],
            REQUEST.to_owned(),
            "provider-unavailable",
        ),
    ] {
        let out = invoke(&args, &req);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            format!("simumonde-fictional-copd-timing-error-v1\t{error}\n")
        );
    }
}

#[test]
fn fictional_timing_uses_explicit_owner_on_the_shared_headless_route() {
    use simumonde_pulse_api_probe::local_study_router::{RouteError, declared_catalog, parse};
    let route = |owner: &str, body: &str| {
        format!("simumonde-fictional-study-router-v1\nengine\t{owner}\n\n{body}")
    };
    let payload = route("pulse-4.4.0", REQUEST);
    assert_eq!(
        parse(payload.as_bytes()).unwrap().payload,
        REQUEST.as_bytes()
    );
    assert!(matches!(
        parse(route("biogears-8.2.0", REQUEST).as_bytes()),
        Err(RouteError::UnsupportedPayload)
    ));
    assert!(matches!(
        parse(payload.replace("sample\t6000\n", "").as_bytes()),
        Err(RouteError::InvalidPayload)
    ));
    assert!(declared_catalog().lines().any(|r| {
        r.starts_with("input-family\tpulse-4.4.0\tsimumonde-fictional-copd-timing-pair-v1\t")
    }));
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg("local-study-check-stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let pre = child.wait_with_output().unwrap();
    assert!(pre.status.success() && pre.stderr.is_empty());
    let result = String::from_utf8(pre.stdout).unwrap();
    assert!(result.contains("\tcontract-only-not-executed\tno-fallback-no-coupling\n"));
    assert!(result.ends_with("simumonde-fictional-copd-timing-preflight-v1\tpulse-4.4.0\t4000\t6000\t6\tno-model-executed\n"));
}

#[test]
fn fictional_timing_panel_uses_only_the_explicit_headless_owner() {
    use simumonde_pulse_api_probe::local_study_router::{RouteError, declared_catalog, parse};
    let route = |owner: &str, body: &str| {
        format!("simumonde-fictional-study-router-v1\nengine\t{owner}\n\n{body}")
    };
    let payload = include_str!("../../../../fixtures/p01/fictional-native-timing-panel.tsv");
    let (_, request) = payload.split_once("\n\n").unwrap();
    assert_eq!(
        parse(payload.as_bytes()).unwrap().payload,
        request.as_bytes()
    );
    assert!(matches!(
        parse(route("biogears-8.2.0", request).as_bytes()),
        Err(RouteError::UnsupportedPayload)
    ));
    assert!(matches!(
        parse(payload.replace("sample\t6000\n", "").as_bytes()),
        Err(RouteError::InvalidPayload)
    ));
    assert!(declared_catalog().lines().any(|r| {
        r.starts_with("input-family\tpulse-4.4.0\tsimumonde-fictional-copd-timing-panel-v1\t")
    }));
    let invoke = |command: &str, args: &[&str], body: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
            .arg(command)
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
            .write_all(body.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let pre = invoke("local-study-check-stdin", &[], payload);
    assert!(pre.status.success() && pre.stderr.is_empty());
    assert!(String::from_utf8(pre.stdout).unwrap().ends_with(
        "simumonde-fictional-copd-timing-panel-preflight-v1\tpulse-4.4.0\t2\t4000\t6000\t6\tno-model-executed\n"
    ));
    for body in [payload.to_owned(), route("biogears-8.2.0", request)] {
        let out = invoke("local-study-run-stdin", &[], &body);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn fictional_parallel_timing_refuses_root_reuse_or_a_different_study_before_execution() {
    let program = env!("CARGO_BIN_EXE_simumonde-pulse-api-probe");
    let root = std::env::temp_dir();
    let roots = [root.as_os_str(); 3];
    let invoke = |body: &str| {
        let mut child = Command::new(program)
            .arg("local-study-run-stdin")
            .arg(program)
            .args(roots)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let other = format!("simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n\n{REQUEST}");
    let out = invoke(&other);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("wrong-runtime-arguments"));
    if cfg!(target_os = "linux") {
        let payload = include_str!("../../../../fixtures/p01/fictional-native-timing-panel.tsv");
        let out = invoke(payload);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("native-window-parallel-roots"));
    }
}
