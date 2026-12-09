use simumonde_pulse_api_probe::local_study_router::{Engine, RouteError, declared_catalog, parse};

const BODY: &str = concat!(
    "simumonde-fictional-copd-panel-v1\n",
    "subject\talpha\tfemale\t43\t1.68\t65\n",
    "subject\tbeta\tmale\t39\t1.76\t72\n",
    "initial-shape\t0.1\t0.08\t0.06\n",
    "exacerbation\t1000\t0.35\t0.22\t0.18\n",
    "support\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t10000\n",
);

fn envelope(engine: &str, body: &str) -> String {
    format!("simumonde-fictional-study-router-v1\nengine\t{engine}\n\n{body}")
}

#[test]
fn fictional_copd_panel_route_requires_exact_pulse_and_both_valid_profiles() {
    let offered = declared_catalog();
    assert!(offered.contains("input-family\tpulse-4.4.0\tsimumonde-fictional-copd-panel-v1"));
    assert!(!offered.contains("input-family\tbiogears-8.2.0\tsimumonde-fictional-copd-panel-v1"));
    let request = envelope("pulse-4.4.0", BODY);
    let routed = parse(request.as_bytes()).unwrap();
    assert_eq!(routed.engine, Engine::Pulse);
    assert_eq!(routed.payload, BODY.as_bytes());
    assert!(matches!(
        parse(envelope("biogears-8.2.0", BODY).as_bytes()),
        Err(RouteError::UnsupportedPayload)
    ));
    assert!(matches!(
        parse(envelope("pulse-4.4.0", &BODY.replace("\tbeta\t", "\talpha\t")).as_bytes()),
        Err(RouteError::InvalidPayload)
    ));
}

#[test]
fn fictional_panel_contract_completes_without_any_native_bindings() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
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
        .write_all(envelope("pulse-4.4.0", BODY).as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "{:?}", result.stderr);
    let response = String::from_utf8(result.stdout).unwrap();
    assert!(response.contains("contract-only-not-executed"));
    assert!(response.contains(
        "simumonde-fictional-copd-panel-preflight-v1\tpulse-4.4.0\t2\t3\t4\tno-model-executed"
    ));
}

#[test]
fn fictional_window_panel_local_route_is_pulse_only_and_preflights_without_native_paths() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let window = BODY
        .replace("fictional-copd-panel-v1", "fictional-copd-window-panel-v1")
        .replace("support\t2000", "support-window\t2000\t6000")
        .replace("sample\t10000", "sample\t6000\nsample\t10000");
    assert!(matches!(
        parse(envelope("biogears-8.2.0", &window).as_bytes()),
        Err(RouteError::UnsupportedPayload)
    ));
    assert!(
        declared_catalog()
            .contains("input-family\tpulse-4.4.0\tsimumonde-fictional-copd-window-panel-v1")
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg("local-study-check-stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(envelope("pulse-4.4.0", &window).as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout)
        .contains("simumonde-fictional-copd-window-panel-preflight-v1\tpulse-4.4.0\t2\t3\t5\t6000\tno-model-executed"));
}
