use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const VALID: &[u8] = b"simumonde-inert-reference-v1\nreference\t7\t.25\nalternative\t12\t1.1\n";

fn invoke(mode: &str, paths: &[&str], request: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
        .args(paths)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(request).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn inert_osp_local_preflight_is_portable_and_does_not_open_a_provider() {
    let result = invoke("inert-reference-check-stdin", &[], VALID);
    assert!(result.status.success());
    assert_eq!(
        result.stdout,
        b"simumonde-inert-reference-preflight-v1\taccepted\tsynthetic-mathematical-reference-only\tnot-executed\n"
    );
    assert!(result.stderr.is_empty());
    let attempted = invoke("inert-reference-check-stdin", &["operator-path"], VALID);
    assert!(!attempted.status.success());
    assert!(attempted.stdout.is_empty());
}

#[test]
fn inert_osp_local_refusal_is_atomic_and_does_not_echo_arbitrary_fields() {
    let mut wrong = VALID.to_vec();
    wrong.extend_from_slice(b"diagnosis\tprivate-value-to-not-copy\n");
    let result = invoke(
        "inert-reference-run-stdin",
        &["missing", "no", "helper", "needed"],
        &wrong,
    );
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert_eq!(
        result.stderr,
        b"simumonde-inert-reference-error-v1\tinert-request-not-supported\n"
    );
}

#[test]
fn inert_osp_local_worker_rejects_missing_explicit_provisioning() {
    let result = invoke("inert-reference-run-stdin", &[], VALID);
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert_eq!(
        result.stderr,
        b"simumonde-inert-reference-error-v1\texpected-four-operator-paths\n"
    );
}
