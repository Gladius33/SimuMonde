#![cfg(all(feature = "navigation", feature = "economy"))]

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
                "simumonde-navigation-market-http-{}-{}",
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
        Self::launch(path, false)
    }

    fn launch(path: &Path, acceptance_page: bool) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-market-http"));
        command.arg(path).arg("0");
        if acceptance_page {
            command.arg("--acceptance-page");
        }
        let process = command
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

    fn call(&self, command: Option<&str>) -> (u16, String) {
        self.call_origin(command, &format!("http://{}", self.address))
    }

    fn call_origin(&self, command: Option<&str>, origin: &str) -> (u16, String) {
        self.request("/advance", command, origin)
    }

    fn request(&self, target: &str, command: Option<&str>, origin: &str) -> (u16, String) {
        let address = self.address;
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(3)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        if let Some(body) = command {
            write!(stream, "POST {target} HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: application/vnd.simumonde.navigation-market-command\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        } else {
            write!(stream, "GET /status HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
        }
        let (header, body) = Self::response(stream);
        assert!(
            header
                .lines()
                .any(|line| line == "Content-Type: application/json")
        );
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, body)
    }

    fn get_path(&self, path: &str) -> (String, String) {
        let address = self.address;
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(3)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
        Self::response(stream)
    }

    fn response(mut stream: TcpStream) -> (String, String) {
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
        (header.to_owned(), String::from_utf8(body.to_vec()).unwrap())
    }

    fn state(&self) -> String {
        let (code, body) = self.call(None);
        assert_eq!(code, 200);
        body
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn x(json: &str) -> f32 {
    json.split_once(r#""agent":{"id":1,"x":"#)
        .unwrap()
        .1
        .split(',')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn orderly_restart_replays_the_old_paid_boundary_without_repeating_motion_or_payroll() {
    const FIRST: &str = "joined-http-test-01 29100";
    let tmp = Scratch::new();
    let path = tmp.0.join("joined");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-market"))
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
        let initial = server.state();
        assert!(initial.contains(r#""simulation_second":29099,"tick":0"#));
        applied = server.call(Some(FIRST));
        assert_eq!(applied.0, 200);
        assert_eq!(
            applied.1,
            r#"{"advanced":true,"simulation_second":29100,"navigation_tick":1,"payroll_wages":7,"procurement_quantity":17}"#
        );
        let first = server.state();
        assert!(x(&first) > x(&initial));
        assert!(first.contains(r#""wallets":[0, 7, 0],"wages_paid":7"#));
        let next = server.call(Some("joined-http-test-02 29101"));
        assert_eq!(next.0, 200);
        assert!(next.1.contains(r#""payroll_wages":null"#));
        advanced = server.state();
        assert!(x(&advanced) > x(&first));
    }

    let committed = fs::read(&path).unwrap();
    let restarted = Server::start(&path);
    assert_eq!(restarted.call(Some(FIRST)), applied);
    assert_eq!(restarted.call(Some("joined-http-test-01 29101")).0, 409);
    assert_eq!(
        restarted
            .call_origin(Some("joined-http-test-03 29102"), "http://127.0.0.1")
            .0,
        400
    );
    assert_eq!(restarted.state(), advanced);
    assert_eq!(fs::read(&path).unwrap(), committed);
    let next = restarted.call(Some("joined-http-test-03 29102"));
    assert_eq!(next.0, 200);
    assert!(
        next.1
            .contains(r#""simulation_second":29102,"navigation_tick":3,"payroll_wages":null"#)
    );
    assert!(x(&restarted.state()) > x(&advanced));
}

#[test]
fn same_origin_acceptance_fixture_is_off_by_default_and_read_only_when_enabled() {
    let tmp = Scratch::new();
    let path = tmp.0.join("joined");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-market"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success());
    let saved = fs::read(&path).unwrap();
    {
        let default = Server::start(&path);
        assert!(
            default
                .get_path("/acceptance")
                .0
                .starts_with("HTTP/1.1 404")
        );
    }
    let opt_in = Server::launch(&path, true);
    for route in ["/acceptance", "/acceptance?replay"] {
        let (headers, page) = opt_in.get_path(route);
        assert!(headers.starts_with("HTTP/1.1 200"));
        assert!(
            headers
                .lines()
                .any(|line| line == "Content-Type: text/html; charset=utf-8")
        );
        assert!(page.contains(r#"fetch("/advance""#));
        assert!(page.contains(r#"fetch("/status""#));
    }
    assert!(
        opt_in
            .get_path("/acceptance?other")
            .0
            .starts_with("HTTP/1.1 404")
    );
    assert_eq!(fs::read(path).unwrap(), saved);
}

#[test]
fn pause_before_payroll_survives_restart_and_old_pause_does_not_refreeze() {
    use simumonde_core::command_checkpoint;
    let tmp = Scratch::new();
    let path = tmp.0.join("joined");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-market"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success());
    let pause;
    let start;
    {
        let server = Server::start(&path);
        start = server.state();
        let host = format!("http://{}", server.address);
        pause = server.request("/pause", Some("joined-pause-http-01"), &host);
        assert_eq!(
            pause,
            (
                200,
                r#"{"paused":true,"changed":true,"simulation_second":29099,"navigation_tick":0}"#
                    .to_owned()
            )
        );
    }
    let paused = fs::read(&path).unwrap();
    let server = Server::start(&path);
    let host = format!("http://{}", server.address);
    let state = server.state();
    assert!(state.contains(r#""paused":true"#));
    assert_eq!(x(&state), x(&start));
    assert!(state.contains(r#""wallets":[0, 0, 0],"wages_paid":0"#));
    assert_eq!(
        server.request("/pause", Some("joined-pause-http-01"), &host),
        pause
    );
    assert_eq!(
        server.call(Some("joined-advance-http-01 29100")),
        (409, r#"{"error":"world is paused"}"#.to_owned())
    );
    assert_eq!(
        server
            .request("/resume", Some("joined-pause-http-01"), &host)
            .0,
        409
    );
    assert_eq!(fs::read(&path).unwrap(), paused);
    assert_eq!(command_checkpoint::load(&path).unwrap().receipts.len(), 1);

    assert_eq!(
        server
            .request("/resume", Some("joined-resume-http-01"), &host)
            .0,
        200
    );
    let actual = server.call(Some("joined-advance-http-01 29100"));
    assert_eq!(actual.0, 200);
    assert!(actual.1.contains(r#""payroll_wages":7"#));
    let now = server.state();
    assert!(now.contains(r#""paused":false"#));
    assert!(x(&now) > x(&start));
    assert!(now.contains(r#""wallets":[0, 7, 0],"wages_paid":7"#));
    let committed = fs::read(&path).unwrap();
    assert_eq!(
        server.request("/pause", Some("joined-pause-http-01"), &host),
        pause
    );
    assert_eq!(server.state(), now);
    assert_eq!(fs::read(&path).unwrap(), committed);
}
