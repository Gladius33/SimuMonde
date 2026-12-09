use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const SOURCE: &str = "simumonde-fictional-copd-panel-v1\nsubject\talpha\tfemale\t43\t1.68\t65\nsubject\tbeta\tmale\t39\t1.76\t72\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nsupport\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t10000\n";

fn request(args: &[&str], body: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg("fictional-copd-panel-stdin")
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
        .write_all(body.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn fictional_copd_panel_preflights_both_profiles_before_loading_the_provider() {
    let check = request(&["check"], SOURCE);
    assert!(check.status.success());
    assert_eq!(
        check.stdout,
        b"simumonde-fictional-copd-panel-preflight-v1\tpulse-4.4.0\t2\t3\t4\tno-model-executed\n"
    );
    let run = [
        "run",
        "pulse-4.4.0",
        "fictional-missing-executable",
        "fictional-missing-data",
    ];
    let bad = request(&run, &SOURCE.replace("beta\tmale\t39", "beta\tmale\tNaN"));
    assert!(!bad.status.success() && bad.stdout.is_empty());
    assert_eq!(
        bad.stderr,
        b"simumonde-fictional-copd-panel-error-v1\tinvalid-panel\n"
    );
    let absent = request(&run, SOURCE);
    assert!(!absent.status.success() && absent.stdout.is_empty());
    assert_eq!(
        absent.stderr,
        b"simumonde-fictional-copd-panel-error-v1\tprovider-unavailable\n"
    );
}
