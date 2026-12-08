use simumonde_core::command_checkpoint::CheckpointWriter;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("simumonde-writer-cli-{}-{now}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(action: &str, path: &Path, args: &[&str], input: Option<&[u8]>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_simumonde-clock"));
    command.arg(action).arg(path).args(args);
    let Some(input) = input else {
        return command.output().unwrap();
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn successful(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn cli_mutations_share_one_lease_without_blocking_read_only_status() {
    let temp = Scratch::new();
    let path = temp.0.join("clock.chk");
    successful(invoke("init", &path, &[], None));
    let before = fs::read(&path).unwrap();

    let lease = CheckpointWriter::acquire(&path).unwrap();
    let read = successful(invoke("status", &path, &[], None));
    assert!(read.contains(r#""ticks":0"#));
    let commands = b"advance leased-script-command 100\n";
    for denied in [
        invoke("advance", &path, &["leased-single-command", "100"], None),
        invoke("script", &path, &[], Some(commands)),
        invoke("script-atomic", &path, &[], Some(commands)),
    ] {
        assert!(!denied.status.success());
        assert!(denied.stdout.is_empty());
        let message = String::from_utf8(denied.stderr).unwrap();
        assert!(
            message.contains("clock writer busy") || message.contains("WriterBusy"),
            "{message}"
        );
    }
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(lease);

    let apply = successful(invoke(
        "advance",
        &path,
        &["leased-single-command", "100"],
        None,
    ));
    assert!(apply.contains(r#""outcome":"applied","ticks":1"#));
    let more = successful(invoke("script", &path, &[], Some(commands)));
    assert!(more.contains(r#""outcome":"applied","ticks":1"#));
    let committed = fs::read(&path).unwrap();
    let replay = successful(invoke("script-atomic", &path, &[], Some(commands)));
    assert!(replay.contains(r#""outcome":"replayed","ticks":1"#));
    assert_eq!(fs::read(&path).unwrap(), committed);
    let status = successful(invoke("status", &path, &[], None));
    assert!(status.contains(r#""ticks":2"#));
    assert_eq!(
        fs::read(temp.0.join(".simumonde-writer-lock")).unwrap(),
        b""
    );
}
