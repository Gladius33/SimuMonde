use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};
const DOC: &str = "simumonde-fictional-native-factorial-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\ncommand\t4000\tfixed-virtual-support\t-\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t6000\n";
fn invoke(mode: &str, paths: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
        .args(paths)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn fictional_factorial_local_cli_distinguishes_preflight_from_native_execution() {
    let check = invoke("fictional-factorial-check-stdin", &[], DOC);
    assert!(check.status.success() && check.stderr.is_empty());
    assert_eq!(check.stdout,b"simumonde-factorial-preflight-v1\tpulse-4.4.0\tfictional-model-only\tnot-executed\nexercise\t1000\t0.23\nfixed-virtual-support\t4000\nsamples\t6\n");
    let missing = invoke("fictional-factorial-run-stdin", &[], DOC);
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    assert_eq!(
        missing.stderr,
        b"simumonde-factorial-error-v1\texpected-two-operator-paths\n"
    );
}

#[test]
fn fictional_factorial_local_cli_refuses_unmodeled_control_before_native_access() {
    let input = DOC.replace("fixed-virtual-support\t-", "treatment\t0.2");
    let result = invoke(
        "fictional-factorial-run-stdin",
        &["missing", "missing"],
        &input,
    );
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert_eq!(
        result.stderr,
        b"simumonde-factorial-error-v1\tfictional-factorial-input-invalid\n"
    );
}

#[test]
fn fictional_factorial_preflight_marks_only_exercise_withdrawal() {
    let entered = DOC
        .replace(
            "sample-ms\t0",
            "command\t6000\texercise-level\t0\nsample-ms\t0",
        )
        .replace(
            "sample-ms\t6000\n",
            "sample-ms\t6000\nsample-ms\t7000\nsample-ms\t8000\n",
        );
    let r = invoke("fictional-factorial-check-stdin", &[], &entered);
    assert!(r.status.success());
    assert!(
        r.stdout
            .ends_with(b"exercise-withdrawal\t6000\tsupport-command-not-withdrawn\n")
    );
}
