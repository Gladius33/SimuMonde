use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const BASIC: &[u8] =
    b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\nrequest\texercise\t0\t2000\n";
const CONDITIONED: &[u8] = b"simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.2\ncontrol\texercise\nevent\t0\t0.2\nsample\t2000\n";

fn request(args: &[&str], payload: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg("request-stdin")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(payload).unwrap();
    child.wait_with_output().unwrap()
}

fn error(output: Output, code: &str) {
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        output.stderr,
        format!("simumonde-request-error-v1\t{code}\n").as_bytes()
    );
}

#[test]
fn public_process_contract_distinguishes_preflight_and_native_failure() {
    let ok = request(&["check", "pulse-4.4.0"], BASIC);
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(
        ok.stdout,
        b"simumonde-request-check-v1\tpulse-4.4.0\tbasic\tcontract-only\tnot-executed\n"
    );
    error(
        request(&["run", "pulse-4.4.0", "never-an-executable", "."], BASIC),
        "native-failure",
    );
}

#[test]
fn rejected_input_is_not_echoed_and_precedes_native_configuration() {
    let bio = ["run", "biogears-8.2.0", "never-an-executable", "."];
    error(request(&bio, CONDITIONED), "unsupported-request");
    error(
        request(&bio, b"this input should not enter output\n"),
        "invalid-document",
    );
    error(request(&bio, &vec![b'x'; 4097]), "input-too-large");
}
