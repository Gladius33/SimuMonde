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
