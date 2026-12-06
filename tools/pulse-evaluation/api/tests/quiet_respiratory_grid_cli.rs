use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const REQUEST: &str = "simumonde-synthetic-quiet-respiratory-grid-v1\nprofile\tfemale\t21\t1.65\t66\nposture\tunspecified\nsample-ms\t0\nsample-ms\t10000\nsample-ms\t120000\n";

fn command(args: &[&str]) -> Command {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"));
    child.arg("quiet-respiratory-grid-stdin").args(args);
    child
}

fn supplied(args: &[&str], request: &str) -> Output {
    // All callers in this helper select an admissible command before input
    // parsing. The child consumes the complete bounded request before deciding.
    let mut p = command(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin
        .take()
        .unwrap()
        .write_all(request.as_bytes())
        .unwrap();
    p.wait_with_output().unwrap()
}

#[test]
fn quiet_grid_stdio_is_nonexecuting_on_check_and_refuses_seated_posture() {
    let check = supplied(&["check"], REQUEST);
    assert!(check.status.success() && check.stderr.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&check.stdout),
        "simumonde-quiet-respiratory-preflight-v1\tpulse-4.4.0\tposture-unspecified\tnative-derived-ventilation\t3\tno-model-executed\n"
    );
    let refused = supplied(
        &["run", "pulse-4.4.0", "no-native-path", "no-data-root"],
        &REQUEST.replace("unspecified", "seated"),
    );
    assert!(!refused.status.success() && refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("unsupported-posture"));
}

#[test]
fn quiet_grid_stdio_never_falls_back_when_the_named_native_provider_is_absent() {
    let wrong = command(&["run", "biogears-8.2.0", "no-native-path", "no-data-root"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!wrong.status.success() && wrong.stdout.is_empty());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("unsupported-provider"));
    let unavailable = supplied(
        &["run", "pulse-4.4.0", "no-native-path", "no-data-root"],
        REQUEST,
    );
    assert!(!unavailable.status.success() && unavailable.stdout.is_empty());
    assert!(String::from_utf8_lossy(&unavailable.stderr).contains("native-unavailable"));
}
