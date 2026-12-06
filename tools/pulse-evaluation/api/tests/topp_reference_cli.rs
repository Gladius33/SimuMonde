use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const REQUEST: &str = concat!(
    "simumonde-topp-reference-v1\nclock\ttopp-source-model-day\n",
    "synthetic-initial\t240\t3\t44\nsensitivity-factor\t0.45\n",
    "compare-after\t7\nsample-model-day\t0\nsample-model-day\t7\n",
    "sample-model-day\t30\n",
);

fn invoke(args: &[&str], body: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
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

#[test]
fn topp_cli_preflight_reports_source_day_without_importing_a_provider() {
    let a = invoke(&["topp-reference-check-stdin"], REQUEST.as_bytes());
    assert!(a.status.success() && a.stderr.is_empty());
    assert_eq!(
        a.stdout,
        b"simumonde-topp-reference-preflight-v1\tfictional-metabolic-subsystem-only\ttopp-source-model-day\tnot-executed\t7\t3\n"
    );
}

#[test]
fn topp_cli_refuses_unsupported_clock_and_implicit_native_execution() {
    let bad = REQUEST.replace("topp-source-model-day", "hours");
    for (args, body) in [
        (vec!["topp-reference-check-stdin"], bad.as_bytes()),
        (
            vec!["topp-reference-check-stdin", "untrusted"],
            REQUEST.as_bytes(),
        ),
        (vec!["topp-reference-run-stdin"], REQUEST.as_bytes()),
    ] {
        let q = invoke(&args, body);
        assert_eq!(q.status.code(), Some(2));
        assert!(q.stdout.is_empty());
        assert!(q.stderr.starts_with(b"simumonde-topp-reference-error-v1\t"));
    }
}
