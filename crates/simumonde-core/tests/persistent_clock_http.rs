use simumonde_core::scheduler::Config;
use simumonde_core::scheduler_checkpoint::PersistentClock;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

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
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-clock-http"))
            .arg(path)
            .arg("0")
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
