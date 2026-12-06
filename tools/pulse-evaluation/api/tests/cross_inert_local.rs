use std::{
    io::Write,
    process::{Command, Stdio},
};

const VALID: &str =
    "simumonde-cross-solver-inert-decay-v1\nreference\t7\t0.25\nalternative\t7\t1.1\n";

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
fn inert_cross_solver_cli_preflights_without_native_and_never_renders_partial_results() {
    let result = invoke(&["cross-inert-check-stdin"], VALID);
    assert!(result.status.success());
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .ends_with("\tnot-executed\t42\n")
    );
    for (args, request) in [
        (
            vec!["cross-inert-check-stdin", "unexpected"],
            VALID.to_owned(),
        ),
        (
            vec!["cross-inert-run-stdin", "unsupported"],
            VALID.to_owned(),
        ),
        (
            vec![
                "cross-inert-run-stdin",
                "a",
                "b",
                "c",
                "d",
                "e",
                "f",
                "g",
                "h",
            ],
            VALID.replace("reference", "treatment"),
        ),
        (
            vec![
                "cross-inert-run-stdin",
                "a",
                "b",
                "c",
                "d",
                "e",
                "f",
                "g",
                "h",
                "i",
            ],
            VALID.to_owned(),
        ),
    ] {
        let output = invoke(&args, &request);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
}
