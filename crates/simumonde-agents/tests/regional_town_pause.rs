#![cfg(feature = "legacy-full")]

use std::{
    ffi::OsStr,
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn command(args: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-regional-town"))
        .args(args)
        .output()
        .unwrap()
}

fn run(args: &[&OsStr]) -> String {
    let output = command(args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn explicit_pause_and_resume_serialize_only_the_flag_before_due_time() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "simumonde-regional-pause-{}-{nonce}",
        std::process::id()
    )));
    fs::create_dir(&scratch.0).unwrap();
    let path = scratch.0.join("checkpoint");
    let other = scratch.0.join("not-created");
    let arg = |word: &'static str| OsStr::new(word);
    let path = path.as_os_str();
    let other = other.as_os_str();

    let init = run(&[arg("init"), path]);
    assert!(init.contains(r#""sim_time_s":86399"#));
    assert!(init.contains(r#""paused":false"#));
    let pause = run(&[arg("set-paused"), path, arg("pause")]);
    assert_eq!(pause, init.replace(r#""paused":false"#, r#""paused":true"#));
    let paused_bytes = fs::read(path).unwrap();
    assert_eq!(run(&[arg("status"), path]), pause);
    assert_eq!(run(&[arg("set-paused"), path, arg("pause")]), pause);
    for args in [
        vec![arg("advance"), path, arg("2")],
        vec![arg("split"), path, other, arg("2")],
        vec![arg("set-paused"), path, arg("toggle")],
    ] {
        let failure = command(&args);
        assert!(!failure.status.success());
        assert!(failure.stdout.is_empty());
        assert_eq!(fs::read(path).unwrap(), paused_bytes);
        assert!(!std::path::Path::new(other).exists());
    }
    assert_eq!(run(&[arg("set-paused"), path, arg("resume")]), init);
    assert_eq!(run(&[arg("status"), path]), init);
    let after = run(&[arg("advance"), path, arg("2")]);
    assert!(after.contains(r#""sim_time_s":86400"#));
    assert!(after.contains(r#""paused":false"#));
    assert!(after.contains(r#""regional_commits":1"#));
}
