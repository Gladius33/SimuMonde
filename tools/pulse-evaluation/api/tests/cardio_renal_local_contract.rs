use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};
const DOC: &str = "simumonde-fictional-cardio-renal-pulmonary-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-model\t0.21\t0.23\t0.19\nexercise-window\t2000\t5000\t0.16\nsample-ms\t0\nsample-ms\t2000\nsample-ms\t3500\nsample-ms\t5000\nsample-ms\t5500\nsample-ms\t6000\n";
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
fn cardio_renal_cli_preflight_keeps_pulmonary_and_renal_names_and_does_not_run_provider() {
    let result = invoke("cardio-renal-pulmonary-check-stdin", &[], DOC);
    assert!(result.status.success() && result.stderr.is_empty());
    assert_eq!(result.stdout,b"simumonde-cardio-renal-pulmonary-preflight-v1\tpulse-4.4.0\tfictional-model-only\tnot-executed\ninitial-model\t0.21\t0.23\t0.19\nexercise-window\t2000\t5000\t0.16\nsamples\t6\n");
}

#[test]
fn cardio_renal_cli_rejects_diagnosis_before_the_native_path() {
    let input = DOC.replace("initial-model", "diagnosis");
    let result = invoke(
        "cardio-renal-pulmonary-run-stdin",
        &["invalid", "invalid"],
        &input,
    );
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert_eq!(
        result.stderr,
        b"simumonde-cardio-renal-pulmonary-error-v1\tfictional-multi-condition-input-invalid\n"
    );
}
