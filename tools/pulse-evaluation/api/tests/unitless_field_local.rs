use std::{
    io::Write as _,
    process::{Command, Stdio},
};

const VALID: &str = "simumonde-unitless-field-ledger-study-v1\nsource-coefficient-milli\t250\n";

fn invoke(args: &[&str], request: &str) -> std::process::Output {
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
        .write_all(request.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn unitless_ledger_cli_refuses_incomplete_native_setup_and_malformed_requests_atomically() {
    let result = invoke(&["unitless-ledger-check-stdin"], VALID);
    assert!(result.status.success());
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .ends_with("\t9\t8\tnot-executed\n")
    );
    for (args, request) in [
        (
            vec!["unitless-ledger-check-stdin", "unwanted"],
            VALID.to_owned(),
        ),
        (
            vec!["unitless-ledger-run-stdin", "a", "b", "c", "d"],
            VALID.to_owned(),
        ),
        (
            vec!["unitless-ledger-run-stdin", "a", "b", "c", "d", "e", "f"],
            VALID.to_owned(),
        ),
        (
            vec!["unitless-ledger-run-stdin", "a", "b", "c", "d", "e"],
            VALID.replace("250", "251"),
        ),
    ] {
        let failure = invoke(&args, &request);
        assert_eq!(failure.status.code(), Some(2));
        assert!(failure.stdout.is_empty());
    }
}
