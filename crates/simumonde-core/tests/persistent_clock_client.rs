use simumonde_core::scheduler::Config;
use simumonde_core::scheduler_checkpoint::PersistentClock;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clock-client-{}-{}",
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

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn client(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-clock-client"))
        .args(args)
        .output()
        .unwrap()
}

fn successful(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    String::from_utf8(result.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

#[test]
fn cli_observes_and_advances_a_running_loopback_clock() {
    let root = Scratch::new();
    let path = root.0.join("clock");
    PersistentClock::create(&path, Config::default()).unwrap();
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_simumonde-clock-http"))
            .arg(&path)
            .arg("0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut address = String::new();
    BufReader::new(server.0.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let address: SocketAddr = address.trim().parse().unwrap();
    let port = address.port().to_string();

    assert!(successful(client(&["status", &port])).contains(r#""ticks":0"#));
    let first = successful(client(&["advance", &port, "clock-command-01", "650"]));
    assert_eq!(first, r#"{"ticks":4}"#);
    let unchanged = fs::read(&path).unwrap();
    assert_eq!(
        successful(client(&["advance", &port, "clock-command-01", "650.00"])),
        first
    );
    let conflict = client(&["advance", &port, "clock-command-01", "651"]);
    assert!(!conflict.status.success());
    assert!(conflict.stdout.is_empty());
    assert!(
        String::from_utf8(conflict.stderr)
            .unwrap()
            .contains("HTTP 409")
    );
    assert_eq!(fs::read(&path).unwrap(), unchanged);
    assert!(
        successful(client(&["status", &port]))
            .contains(r#""ticks":4,"last_batch":4,"debt_ms":250"#)
    );
}

#[test]
fn cli_help_describes_loopback_only_and_rejects_non_numeric_port() {
    assert!(successful(client(&["--help"])).contains("Only connects to 127.0.0.1"));
    let rejected = client(&["status", "not-a-port"]);
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert!(
        String::from_utf8(rejected.stderr)
            .unwrap()
            .contains("loopback port must be a number")
    );
}
