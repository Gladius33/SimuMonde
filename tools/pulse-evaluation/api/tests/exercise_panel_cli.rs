use std::{
    io::Write as _,
    process::{Command, Output, Stdio},
};

const STUDY: &str = concat!(
    "simumonde-fictional-study-router-v1\nengine\tpulse-4.4.0\n\n",
    "simumonde-fictional-exercise-panel-v1\nengine\tpulse-4.4.0\n",
    "subject\tplum\tmale\t37\t1.81\t78\n",
    "subject\tlavender\tfemale\t48\t1.68\t65\n",
    "window-ms\t1000\t5000\nlevel\t0.09\nlevel\t0.25\n",
    "sample-ms\t0\nsample-ms\t1000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t10000\n",
);

fn run(mode: &str, body: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let sent = child.stdin.take().unwrap().write_all(body.as_bytes());
    let result = child.wait_with_output().unwrap();
    assert!(sent.is_ok() || !result.status.success());
    result
}

#[test]
fn shared_study_api_exposes_matched_panel_preflight_without_starting_or_switching_providers() {
    for provider in ["pulse-4.4.0", "biogears-8.2.0"] {
        let authored = STUDY.replace("pulse-4.4.0", provider);
        let valid = run("local-study-check-stdin", &authored);
        assert!(valid.status.success(), "{:?}", valid.stderr);
        let output = String::from_utf8(valid.stdout).unwrap();
        assert!(output.contains("contract-only-not-executed"));
        assert!(output.contains(&format!(
            "simumonde-fictional-exercise-panel-preflight-v1\t{provider}\t2\t2\t5\tno-model-executed"
        )));
        let no_native = run("local-study-run-stdin", &authored);
        assert!(!no_native.status.success() && no_native.stdout.is_empty());
    }
    for malformed in [
        STUDY.replacen("pulse-4.4.0", "biogears-8.2.0", 1),
        STUDY.replace("level\t0.09", "diagnosis\tfictional"),
        STUDY.replace("subject\tplum", "dose\tplum"),
    ] {
        let result = run("local-study-check-stdin", &malformed);
        assert!(!result.status.success() && result.stdout.is_empty());
    }
    let catalog = run("local-study-catalog", "");
    assert!(catalog.status.success());
    assert_eq!(
        String::from_utf8(catalog.stdout)
            .unwrap()
            .matches("fictional-panel-matched-within-profile-only")
            .count(),
        2
    );
}

#[test]
fn two_panel_workers_refuse_unsupported_inputs_and_aliased_or_mismatched_roots() {
    fn check(request: &str, paths: &[&std::path::Path], error: &[u8]) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
            .arg("local-study-panel-two-workers-stdin")
            .args(paths)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let sent = child.stdin.take().unwrap().write_all(request.as_bytes());
        let reply = child.wait_with_output().unwrap();
        assert!(sent.is_ok() || !reply.status.success());
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert!(
            reply.stderr.windows(error.len()).any(|x| x == error),
            "{:?}",
            reply.stderr
        );
    }
    let root =
        std::env::temp_dir().join(format!("simumonde-panel-isolation-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let guard = Scratch(root);
    let left = guard.0.join("left");
    let right = guard.0.join("right");
    let nested = left.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::create_dir(&right).unwrap();
    let missing_probe = guard.0.join("does-not-exist");
    check(
        &STUDY.replace("pulse-4.4.0", "biogears-8.2.0"),
        &[],
        b"two-workers-requires-pulse-exercise-panel",
    );
    check(STUDY, &[], b"expected-probe-and-two-operator-roots");
    check(
        STUDY,
        &[&missing_probe, &left, &left],
        b"panel-worker-roots-not-distinct",
    );
    check(
        STUDY,
        &[&missing_probe, &left, &nested],
        b"panel-worker-roots-not-distinct",
    );
    std::fs::write(left.join("technical-data-manifest.json"), b"one").unwrap();
    std::fs::write(right.join("technical-data-manifest.json"), b"two").unwrap();
    check(
        STUDY,
        &[&missing_probe, &left, &right],
        b"panel-worker-manifests-differ",
    );
    std::fs::write(right.join("technical-data-manifest.json"), b"one").unwrap();
    check(
        STUDY,
        &[&missing_probe, &left, &right],
        b"operator-path-unavailable",
    );
}

#[test]
fn four_panel_worker_route_refuses_the_last_root_before_any_execution() {
    fn check(request: &str, paths: &[&std::path::Path], expected: &str) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-pulse-api-probe"))
            .arg("local-study-panel-four-workers-stdin")
            .args(paths)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(request.as_bytes());
        let reply = child.wait_with_output().unwrap();
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert!(String::from_utf8_lossy(&reply.stderr).contains(expected));
    }
    let root = std::env::temp_dir().join(format!("simumonde-panel-four-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let work = Scratch(root);
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|name| {
        let child = work.0.join(name);
        std::fs::create_dir(&child).unwrap();
        std::fs::write(child.join("technical-data-manifest.json"), b"same").unwrap();
        child
    });
    let missing = work.0.join("missing");
    assert!(!missing.exists());
    check(
        &STUDY.replace("pulse-4.4.0", "biogears-8.2.0"),
        &[],
        "four-workers-requires-pulse-exercise-panel",
    );
    check(
        STUDY,
        &[&missing, &a, &b, &c],
        "expected-probe-and-four-operator-roots",
    );
    check(
        STUDY,
        &[&missing, &a, &b, &c, &a],
        "panel-worker-roots-not-distinct",
    );
    std::fs::write(d.join("technical-data-manifest.json"), b"different").unwrap();
    check(
        STUDY,
        &[&missing, &a, &b, &c, &d],
        "panel-worker-manifests-differ",
    );
    std::fs::write(d.join("technical-data-manifest.json"), b"same").unwrap();
    check(
        STUDY,
        &[&missing, &a, &b, &c, &d],
        "operator-path-unavailable",
    );
}
