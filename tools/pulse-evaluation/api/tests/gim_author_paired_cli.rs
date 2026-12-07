use simumonde_pulse_api_probe::{local_study_router::ROUTER_SCHEMA, osp_gim_author_paired as pair};
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn cli(mode: &str, body: &[u8], args: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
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

fn request(engine: &str, document: &[u8]) -> Vec<u8> {
    let mut raw = format!("{ROUTER_SCHEMA}\nengine\t{engine}\n\n").into_bytes();
    raw.extend_from_slice(document);
    raw
}

#[test]
fn authored_pair_route_reports_its_grids_without_executing_a_model() {
    let x = cli(
        "local-study-check-stdin",
        &request(pair::ENGINE, pair::REQUEST),
        &[],
    );
    assert!(x.status.success() && x.stderr.is_empty());
    let reply = String::from_utf8(x.stdout).unwrap();
    assert!(reply.contains("contract-only-not-executed\tno-fallback-no-coupling"));
    assert!(reply.ends_with("no-model-executed\ngrids\t1001\t351\tminute\n"));
    assert!(!reply.contains("private-receipt"));
}

#[test]
fn authored_pair_route_rejects_profile_changes_and_missing_operator_bindings() {
    let mut changed = pair::REQUEST.to_vec();
    changed.extend_from_slice(b"profile\tcustom\n");
    for (mode, body, args, err) in [
        (
            "local-study-check-stdin",
            request(pair::ENGINE, &changed),
            vec![],
            "invalid-study-input-for-selected-engine",
        ),
        (
            "local-study-run-stdin",
            request(pair::ENGINE, pair::REQUEST),
            vec!["/not-read"; 5],
            "wrong-runtime-arguments-for-selected-engine",
        ),
    ] {
        let x = cli(mode, &body, &args);
        assert_eq!(x.status.code(), Some(2));
        assert!(x.stdout.is_empty());
        assert_eq!(
            String::from_utf8(x.stderr).unwrap(),
            format!("simumonde-fictional-study-router-error-v1\t{err}\n")
        );
    }
}
