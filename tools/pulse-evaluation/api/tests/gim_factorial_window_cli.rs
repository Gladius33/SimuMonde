use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(mode: &str, body: &[u8], args: &[&str]) -> Output {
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

#[test]
fn operator_factorial_window_preflight_checks_before_native_paths() {
    let valid = b"simumonde-gim-factorial-window-request-v1\nprofiles\tHealthy\tT1DM\narms\tcontrol\tsource-event\nwindow-minute\t30\t180\n";
    let good = run("gim-factorial-window-check-stdin", valid, &[]);
    assert!(good.status.success() && good.stderr.is_empty());
    assert_eq!(good.stdout,b"simumonde-gim-factorial-window-preflight-v1\tfixed-source-virtual-profile-event-numeric-contrast-only\tno-model-executed\nwindow-minute\t30\t180\t151\n");
    for (mode, body, args, code) in [
        (
            "gim-factorial-window-check-stdin",
            &valid[..],
            &["not-a-native-path"][..],
            "preflight-takes-no-native-paths",
        ),
        (
            "gim-factorial-window-run-stdin",
            &valid[..],
            &[][..],
            "expected-five-operator-paths",
        ),
        (
            "gim-factorial-window-run-stdin",
            &b"arbitrary-model\n"[..],
            &["q", "w", "e", "r", "t"][..],
            "unsupported-factorial-window-request",
        ),
        (
            "gim-factorial-window-check-stdin",
            &b""[..],
            &[][..],
            "unsupported-factorial-window-request",
        ),
    ] {
        let out = run(mode, body, args);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            format!("simumonde-gim-factorial-window-error-v1\t{code}\n")
        );
    }
}
