use std::{
    io::Write as _,
    process::{Command, Stdio},
};
const GOOD: &str = "simumonde-windkessel-reference-stdin-v1\nsetting\tknown-phase\n";
fn command(args: &[&str], request: &str) -> std::process::Output {
    let mut process = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process
        .stdin
        .take()
        .unwrap()
        .write_all(request.as_bytes())
        .unwrap();
    process.wait_with_output().unwrap()
}

#[test]
fn windkessel_reference_cli_preflight_is_nonexecuting_and_invalid_requests_never_emit_rows() {
    let ok = command(&["windkessel-reference-check-stdin"], GOOD);
    assert!(ok.status.success());
    assert!(
        String::from_utf8(ok.stdout)
            .unwrap()
            .ends_with("\t5034\tfixed-educational-component-only\tnot-executed\n")
    );
    for (args, request) in [
        (
            vec!["windkessel-reference-check-stdin", "unexpected"],
            GOOD.to_owned(),
        ),
        (
            vec!["windkessel-reference-run-stdin", "missing"],
            GOOD.to_owned(),
        ),
        (
            vec![
                "windkessel-reference-run-stdin",
                "a",
                "b",
                "c",
                "d",
                "e",
                "f",
            ],
            GOOD.replace("known-phase", "invalid"),
        ),
        (
            vec!["windkessel-reference-check-stdin"],
            format!("{GOOD}generic\tvalue\n"),
        ),
    ] {
        let result = command(&args, &request);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn windkessel_reference_comparison_needs_a_trusted_private_direct_capture() {
    for paths in [
        vec!["windkessel-reference-compare-stdin"],
        vec![
            "windkessel-reference-compare-stdin",
            "a",
            "b",
            "c",
            "d",
            "e",
            "f",
            "g",
        ],
        vec![
            "windkessel-reference-compare-stdin",
            "a",
            "b",
            "c",
            "d",
            "e",
            "f",
            "g",
            "h",
        ],
    ] {
        let result = command(&paths, GOOD);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
    }
}
