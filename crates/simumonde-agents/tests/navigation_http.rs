#![cfg(feature = "navigation")]

use simumonde_core::render_frame::ObservationFrame;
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
                "simumonde-navigation-http-{}-{}",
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
    address: SocketAddr,
}

impl Server {
    fn start(path: &Path) -> Self {
        let process = Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-http"))
            .arg(path)
            .arg("0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut server = Self {
            process,
            address: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        };
        let stdout = server.process.stdout.take().unwrap();
        let (send, ready) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut line = String::new();
            if BufReader::new(stdout).read_line(&mut line).is_ok() {
                let _ = send.send(line);
            }
        });
        server.address = ready
            .recv_timeout(Duration::from_secs(8))
            .expect("server readiness")
            .trim()
            .parse()
            .expect("server loopback address");
        assert_eq!(server.address.ip(), Ipv4Addr::LOCALHOST);
        server
    }

    fn call(&self, command: Option<&str>) -> (u16, Vec<u8>) {
        let address = self.address;
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(3)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        if let Some(body) = command {
            write!(stream, "POST /advance HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/vnd.simumonde.navigation-command\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        } else {
            write!(stream, "GET /frame HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
        }
        let mut wire = Vec::new();
        stream.read_to_end(&mut wire).unwrap();
        let split = wire
            .windows(4)
            .position(|bytes| bytes == b"\r\n\r\n")
            .unwrap();
        let header = std::str::from_utf8(&wire[..split]).unwrap();
        let body = &wire[split + 4..];
        assert!(
            header
                .lines()
                .any(|line| line == format!("Content-Length: {}", body.len()))
        );
        if command.is_none() {
            assert!(header.lines().any(|line| line == "Content-Type: application/vnd.simumonde.observation-frame"));
        }
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, body.to_owned())
    }

    fn frame(&self) -> ObservationFrame {
        let (code, body) = self.call(None);
        assert_eq!(code, 200);
        let mut source = body.as_slice();
        let frame = ObservationFrame::read_from(&mut source).unwrap().unwrap();
        assert!(source.is_empty());
        frame
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
fn actual_navigation_server_restarts_and_does_not_move_twice_for_one_key() {
    const FIRST: &str = "navigation-tick-01 650";
    let tmp = Scratch::new();
    let path = tmp.0.join("world");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        initialized.status.success(),
        "{}",
        String::from_utf8_lossy(&initialized.stderr)
    );

    let applied;
    let advanced;
    {
        let server = Server::start(&path);
        let initial = server.frame();
        assert_eq!(initial.tick, 0);
        applied = server.call(Some(FIRST));
        assert_eq!(applied, (200, br#"{"ticks":4,"world_tick":4}"#.to_vec()));
        advanced = server.frame();
        assert_eq!(advanced.tick, 4);
        assert!(advanced.agents[0].x > initial.agents[0].x);
        assert_eq!(advanced.agents[0].id, initial.agents[0].id);
    }

    let committed = fs::read(&path).unwrap();
    let restarted = Server::start(&path);
    assert_eq!(restarted.call(Some(FIRST)), applied);
    assert_eq!(restarted.call(Some("navigation-tick-01 651")).0, 409);
    assert_eq!(restarted.frame(), advanced);
    assert_eq!(fs::read(&path).unwrap(), committed);
    let next = restarted.call(Some("navigation-tick-02 50"));
    assert_eq!(next, (200, br#"{"ticks":3,"world_tick":7}"#.to_vec()));
    let final_frame = restarted.frame();
    assert_eq!(final_frame.tick, 7);
    assert!(final_frame.agents[0].x > advanced.agents[0].x);
}
