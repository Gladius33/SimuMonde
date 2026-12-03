use simumonde_core::scheduler::Config;
use simumonde_core::scheduler_checkpoint::PersistentClock;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clock-pause-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Server {
    process: Child,
    port: String,
}

impl Server {
    fn start(path: &Path) -> Self {
        let process = Command::new(env!("CARGO_BIN_EXE_simumonde-clock-http"))
            .arg(path)
            .arg("0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut server = Self {
            process,
            port: String::new(),
        };
        let mut address = String::new();
        BufReader::new(server.process.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        server.port = address
            .trim()
            .parse::<SocketAddr>()
            .unwrap()
            .port()
            .to_string();
        server
    }

    fn call(&self, action: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_simumonde-clock-client"))
            .arg(action)
            .arg(&self.port)
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn reply(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    output.stdout
}

#[test]
fn http_pause_preserves_debt_and_replays_unchanged_after_restart() {
    const ADVANCE: &str = "clock-command-01";
    const PAUSE: &str = "clock-command-02";
    let dir = Scratch::new();
    let path = dir.0.join("clock");
    PersistentClock::create(&path, Config::default()).unwrap();

    let pause_reply;
    {
        let server = Server::start(&path);
        let advance = reply(server.call("advance", &[ADVANCE, "650"]));
        assert_eq!(advance, b"{\"ticks\":4}\n");
        pause_reply = reply(server.call("pause", &[PAUSE, "1000"]));
        assert_eq!(pause_reply, b"{\"ticks\":0}\n");
    }
    let paused = fs::read(&path).unwrap();
    let server = Server::start(&path);
    assert_eq!(reply(server.call("pause", &[PAUSE, "1e3"])), pause_reply);
    for (mode, key, elapsed) in [
        ("advance", PAUSE, "1000"),
        ("pause", ADVANCE, "650"),
        ("pause", PAUSE, "1001"),
    ] {
        let conflict = server.call(mode, &[key, elapsed]);
        assert!(!conflict.status.success());
        assert!(conflict.stdout.is_empty());
        assert!(
            String::from_utf8(conflict.stderr)
                .unwrap()
                .contains("HTTP 409")
        );
    }
    assert_eq!(fs::read(&path).unwrap(), paused);
    let status = String::from_utf8(reply(server.call("status", &[]))).unwrap();
    assert!(status.contains(r#""ticks":4,"last_batch":0,"debt_ms":250"#));
    let resume = reply(server.call("advance", &["clock-command-03", "50"]));
    assert_eq!(resume, b"{\"ticks\":3}\n");
    let status = String::from_utf8(reply(server.call("status", &[]))).unwrap();
    assert!(status.contains(r#""ticks":7,"last_batch":3,"debt_ms":0"#));
}
