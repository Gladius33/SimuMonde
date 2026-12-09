use simumonde_core::command_checkpoint::CheckpointWriter;
use simumonde_core::scheduler::Config;
use simumonde_core::scheduler_checkpoint::PersistentClock;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clock-http-{}-{}",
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
    child: Child,
    address: SocketAddr,
}

impl Server {
    fn start(path: &Path) -> Self {
        Self::start_with_review(path, None)
    }

    fn start_with_review(path: &Path, reviewed: Option<&Path>) -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_simumonde-clock-http"));
        process.arg(path).arg("0");
        if let Some(reviewed) = reviewed {
            process.arg("--expect-publication").arg(reviewed);
        }
        let mut child = process
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut announce = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut announce)
            .unwrap();
        let address: SocketAddr = announce
            .trim()
            .parse()
            .expect("server must announce its address");
        assert_eq!(address.ip(), Ipv4Addr::LOCALHOST);
        Self { child, address }
    }

    fn request(&self, action: &str, body: Option<&str>) -> (u16, String) {
        let mut stream = TcpStream::connect_timeout(&self.address, Duration::from_secs(3)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let addr = self.address;
        match body {
            Some(data) => write!(stream, "POST {action} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/vnd.simumonde.clock-command\r\nContent-Length: {}\r\n\r\n{data}", data.len()).unwrap(),
            None => write!(stream, "GET {action} HTTP/1.1\r\nHost: {addr}\r\n\r\n").unwrap(),
        }
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        let status = headers
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            headers
                .lines()
                .any(|line| line == format!("Content-Length: {}", body.len()))
        );
        (status, body.to_owned())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn http_advance_replays_the_same_response_after_server_restart() {
    let dir = Scratch::new();
    let path = dir.0.join("clock");
    PersistentClock::create(&path, Config::default()).unwrap();
    let original_reply;
    {
        let server = Server::start(&path);
        let (status, body) = server.request("/status", None);
        assert_eq!(status, 200);
        assert!(body.contains(r#""ticks":0"#));
        original_reply = server.request("/advance", Some("clock-command-01 650"));
        assert_eq!(original_reply, (200, r#"{"ticks":4}"#.to_owned()));
    }
    let committed = fs::read(&path).unwrap();
    let restarted = Server::start(&path);
    assert_eq!(
        restarted.request("/advance", Some("clock-command-01 650.0")),
        original_reply
    );
    assert_eq!(
        restarted
            .request("/advance", Some("clock-command-01 651"))
            .0,
        409
    );
    assert_eq!(fs::read(&path).unwrap(), committed);
    let status = restarted.request("/status", None);
    assert_eq!(status.0, 200);
    assert!(
        status
            .1
            .contains(r#""ticks":4,"last_batch":4,"debt_ms":250"#)
    );
    assert_eq!(
        restarted.request("/advance", Some("clock-command-02 50")),
        (200, r#"{"ticks":3}"#.to_owned())
    );
    assert!(
        restarted
            .request("/status", None)
            .1
            .contains(r#""ticks":7,"last_batch":3,"debt_ms":0"#)
    );
}

#[test]
fn http_storage_failure_requires_reopen_of_exact_published_clock() {
    let dir = Scratch::new();
    let live = dir.0.join("live");
    let held = dir.0.join("held");
    fs::create_dir(&live).unwrap();
    let path = live.join("clock");
    PersistentClock::create(&path, Config::default()).unwrap();
    let mut server = Server::start(&path);
    let known = "clock-durable-before 100";
    let failed = "clock-durable-denied 100";
    let reply = server.request("/advance", Some(known));
    assert_eq!(reply, (200, r#"{"ticks":1}"#.to_owned()));
    let bytes = fs::read(&path).unwrap();

    // Remove the destination's parent from this process's private test
    // namespace, but retain the exact published bytes for later inspection.
    fs::rename(&live, &held).unwrap();
    let denied = Command::new(env!("CARGO_BIN_EXE_simumonde-clock-client"))
        .args([
            "advance",
            &server.address.port().to_string(),
            "clock-durable-denied",
            "100",
        ])
        .output()
        .unwrap();
    assert!(!denied.status.success());
    assert!(denied.stdout.is_empty());
    assert_eq!(
        std::str::from_utf8(&denied.stderr).unwrap().trim(),
        "HTTP 500: clock stopped after a storage failure; inspect the published checkpoint before restarting; request not retried",
    );

    // Restoring access is not permission for the old owner to continue.
    assert_eq!(fs::read(held.join("clock")).unwrap(), bytes);
    fs::rename(&held, &live).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(exit) = server.child.try_wait().unwrap() {
            assert!(!exit.success());
            break;
        }
        assert!(
            Instant::now() < deadline,
            "failed storage owner stayed alive"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        PersistentClock::open(&path)
            .unwrap()
            .counters()
            .unwrap()
            .ticks,
        1
    );
    let restarted = Server::start(&path);
    assert_eq!(restarted.request("/advance", Some(known)), reply);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(restarted.request("/advance", Some(failed)), reply);
    let advanced = fs::read(&path).unwrap();
    assert_ne!(advanced, bytes);
    assert!(
        restarted
            .request("/status", None)
            .1
            .contains(r#""ticks":2"#)
    );
    assert_eq!(restarted.request("/advance", Some(failed)), reply);
    assert_eq!(fs::read(&path).unwrap(), advanced);
}

#[test]
fn cooperating_loopback_owners_reload_and_preserve_every_receipt() {
    let dir = Scratch::new();
    let path = dir.0.join("clock");
    PersistentClock::create(&path, Config::default()).unwrap();
    let former = Server::start(&path);
    let latter = Server::start(&path);
    let old = fs::read(&path).unwrap();
    let lease = CheckpointWriter::acquire(&path).unwrap();

    let denied = Command::new(env!("CARGO_BIN_EXE_simumonde-clock-client"))
        .args([
            "advance",
            &former.address.port().to_string(),
            "lease-first-request",
            "100",
        ])
        .output()
        .unwrap();
    assert!(!denied.status.success());
    assert!(denied.stdout.is_empty());
    assert_eq!(
        std::str::from_utf8(&denied.stderr).unwrap().trim(),
        "HTTP 423: clock writer busy; no command applied; request not retried",
    );
    assert_eq!(
        latter.request("/pause", Some("lease-paused-request 900")),
        (423, r#"{"error":"clock_writer_busy"}"#.to_owned())
    );
    assert!(former.request("/status", None).1.contains(r#""ticks":0"#));
    assert_eq!(fs::read(&path).unwrap(), old);
    drop(lease);

    let batch = Some("lease-first-request 100");
    let other = Some("lease-other-request 100");
    let once = (200, r#"{"ticks":1}"#.to_owned());
    assert_eq!(former.request("/advance", batch), once);
    assert!(latter.request("/status", None).1.contains(r#""ticks":1"#));
    assert_eq!(latter.request("/advance", other), once);
    assert!(former.request("/status", None).1.contains(r#""ticks":2"#));
    let bytes = fs::read(&path).unwrap();
    assert_eq!(latter.request("/advance", batch), once);
    assert_eq!(former.request("/advance", other), once);
    assert_eq!(former.request("/pause", batch).0, 409);
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn http_reviewed_clock_refuses_wrong_snapshot_before_binding() {
    let dir = Scratch::new();
    let live = dir.0.join("live");
    let reviewed = dir.0.join("reviewed");
    PersistentClock::create(&live, Config::default()).unwrap();
    PersistentClock::backup(&live, &reviewed).unwrap();
    let mut writer = PersistentClock::open(&live).unwrap();
    writer
        .advance_paused("clock-review-before-bind", 0.0)
        .unwrap();
    let before = fs::read(&live).unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_simumonde-clock-http"))
        .arg(&live)
        .arg("0")
        .arg("--expect-publication")
        .arg(&reviewed)
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("cannot open reviewed clock"));
    assert_eq!(fs::read(&live).unwrap(), before);
}

#[test]
fn http_reviewed_clock_client_stops_without_retry_until_operator_reviews_new_bytes() {
    use simumonde_core::scheduler_checkpoint::LeasedPersistentClock;
    let dir = Scratch::new();
    let live = dir.0.join("live");
    let reviewed = dir.0.join("reviewed");
    let latest = dir.0.join("latest");
    PersistentClock::create(&live, Config::default()).unwrap();
    PersistentClock::backup(&live, &reviewed).unwrap();
    let mut server = Server::start_with_review(&live, Some(&reviewed));
    let known = "clock-reviewed-prime 100";
    let reply = server.request("/advance", Some(known));
    assert_eq!(reply, (200, r#"{"ticks":1}"#.to_owned()));
    let mut external = LeasedPersistentClock::open(&live).unwrap();
    external
        .advance_paused("clock-reviewed-external-command", 0.0)
        .unwrap();
    assert_eq!(server.request("/advance", Some(known)).0, 423);
    drop(external);
    let unchanged = fs::read(&live).unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_simumonde-clock-client"))
        .args([
            "advance",
            &server.address.port().to_string(),
            "clock-reviewed-prime",
            "100",
        ])
        .output()
        .unwrap();
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&rejected.stderr).trim(),
        "HTTP 409: reviewed clock publication changed; inspect it before restarting; request not retried"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(fs::read(&live).unwrap(), unchanged);
    PersistentClock::backup(&live, &latest).unwrap();
    let replacement = Server::start_with_review(&live, Some(&latest));
    assert_eq!(replacement.request("/advance", Some(known)), reply);
    assert_eq!(fs::read(&live).unwrap(), unchanged);
    assert!(
        replacement
            .request("/status", None)
            .1
            .contains(r#""ticks":1"#)
    );
}
