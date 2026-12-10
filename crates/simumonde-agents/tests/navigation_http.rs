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

// These loopback tests also run under parallel loaded runners. The
// transport semantics are asserted independently of the test I/O deadline.
const TEST_IO_TIMEOUT: Duration = Duration::from_secs(12);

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
        Self::start_with(path, &[])
    }

    fn start_with(path: &Path, options: &[&str]) -> Self {
        let process = Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-http"))
            .arg(path)
            .arg("0")
            .args(options)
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
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        if let Some(body) = command {
            write!(stream, "POST /advance HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/vnd.simumonde.navigation-command\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        } else {
            write!(stream, "GET /frame HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
        }
        let (header, body) = Self::response(stream);
        if command.is_none() {
            assert!(header.lines().any(|line| line == "Content-Type: application/vnd.simumonde.observation-frame"));
        }
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, body)
    }

    fn road(&self, route: &str, body: Option<&str>, origin: &str) -> (u16, String) {
        let address = self.address;
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        if let Some(body) = body {
            let media = match route {
                "/speed" => "speed",
                "/weather" => "weather",
                "/observer" => "observer",
                "/save" => "save",
                "/pause" | "/resume" => "pause",
                _ => "road",
            };
            write!(stream, "POST {route} HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: application/vnd.simumonde.{media}-command\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        } else {
            write!(
                stream,
                "GET {route} HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\n\r\n"
            )
            .unwrap();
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
        (code, String::from_utf8(body).unwrap())
    }

    fn response(mut stream: TcpStream) -> (String, Vec<u8>) {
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
        (header.to_owned(), body.to_owned())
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

#[test]
fn historical_road_edge_detours_and_reopens_through_native_http_across_restart() {
    const KEY: &str = "navigation-http-road-01";
    let tmp = Scratch::new();
    let path = tmp.0.join("world");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success());
    let opened = (
        200,
        r#"{"world_tick":0,"closed_edges":[],"route":[1, 2]}"#.to_owned(),
    );
    let detour = (
        200,
        r#"{"world_tick":0,"closed_edges":[[1,2]],"route":[1, 6, 7, 2]}"#.to_owned(),
    );
    let initial = fs::read(&path).unwrap();
    let receipt;
    {
        let server = Server::start(&path);
        let origin = format!("http://{}", server.address);
        assert_eq!(server.road("/route/1/2", None, &origin), opened);
        let body = format!("{KEY} 1 2 close");
        assert_eq!(server.road("/road", Some(&body), "http://127.0.0.1").0, 400);
        assert_eq!(fs::read(&path).unwrap(), initial);
        assert_eq!(
            server
                .road("/road", Some(&format!("{KEY} 0 9 close")), &origin)
                .0,
            400
        );
        assert_eq!(fs::read(&path).unwrap(), initial);
        receipt = server.road("/road", Some(&body), &origin);
        assert_eq!(
            receipt,
            (
                200,
                r#"{"edge":[1,2],"closed":true,"changed":true,"replanned":1,"world_tick":0}"#
                    .to_owned()
            )
        );
        assert_eq!(server.road("/route/1/2", None, &origin), detour);
    }
    let closed = fs::read(&path).unwrap();
    let server = Server::start(&path);
    let origin = format!("http://{}", server.address);
    assert_eq!(server.road("/route/1/2", None, &origin), detour);
    assert_eq!(
        server.road("/road", Some(&format!("{KEY} 2 1 close")), &origin),
        receipt
    );
    assert_eq!(
        server
            .road("/road", Some(&format!("{KEY} 1 2 open")), &origin)
            .0,
        409
    );
    assert_eq!(fs::read(&path).unwrap(), closed);

    let reopen = server.road("/road", Some("navigation-http-road-02 1 2 open"), &origin);
    assert_eq!(reopen.0, 200);
    assert!(reopen.1.contains(r#""closed":false,"changed":true"#));
    let reopened = fs::read(&path).unwrap();
    assert_eq!(
        server.road("/road", Some(&format!("{KEY} 1 2 close")), &origin),
        receipt
    );
    assert_eq!(server.road("/route/1/2", None, &origin), opened);
    assert_eq!(fs::read(&path).unwrap(), reopened);
}

#[test]
fn separate_native_sessions_have_250_and_1000_stable_ids_and_reject_wrong_population() {
    let dir = Scratch::new();
    for count in [250_u32, 1000] {
        let population = count.to_string();
        let other = if count == 250 { "1000" } else { "250" };
        let path = dir.0.join(population.as_str());
        let cli = |operation: &str, count: &str| {
            Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
                .arg(operation)
                .arg(&path)
                .args(["--population", count])
                .output()
                .unwrap()
        };
        for bad in ["0", "1025", "+250", "2e2"] {
            assert!(!cli("session-init", bad).status.success());
            assert!(!path.exists());
        }
        let initial = cli("session-init", &population);
        assert!(initial.status.success(), "{initial:?}");
        let bytes = fs::read(&path).unwrap();
        assert!(!cli("session-init", other).status.success());
        assert!(!cli("session-status", other).status.success());
        let wrong_server = Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-http"))
            .arg(&path)
            .args(["0", "--population", other])
            .output()
            .unwrap();
        assert!(!wrong_server.status.success());
        assert!(wrong_server.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        {
            let server = Server::start_with(&path, &["--population", &population]);
            let (code, data) = server.call(None);
            assert_eq!(code, 200);
            let frame = ObservationFrame::read_from(&mut data.as_slice())
                .unwrap()
                .unwrap();
            assert_eq!(frame.tick, 0);
            assert!(frame.agents.iter().map(|agent| agent.id).eq(1..=count));
            assert_eq!(
                server.call(Some("navigation-population-advance 100")).0,
                200
            );
        }
        let persisted = fs::read(&path).unwrap();
        let server = Server::start_with(&path, &["--population", &population]);
        let (code, data) = server.call(None);
        assert_eq!(code, 200);
        let frame = ObservationFrame::read_from(&mut data.as_slice())
            .unwrap()
            .unwrap();
        assert_eq!(frame.tick, 1);
        assert!(frame.agents.iter().map(|agent| agent.id).eq(1..=count));
        assert_eq!(
            server.call(Some("navigation-population-advance 100")).0,
            200
        );
        assert_eq!(fs::read(&path).unwrap(), persisted);
    }
}

#[test]
fn agent_pages_are_bounded_read_only_and_follow_stable_ids_with_live_tick() {
    let dir = Scratch::new();
    let path = dir.0.join("agents-pages");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .args(["--population", "250"])
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    let server = Server::start_with(&path, &["--population", "250"]);
    let origin = format!("http://{}", server.address);
    let initial = fs::read(&path).unwrap();
    for invalid in [
        "/agents/0/1",
        "/agents/251/1",
        "/agents/1/65",
        "/agents/1/1/1",
    ] {
        assert_eq!(server.road(invalid, None, &origin).0, 400);
    }
    assert_eq!(server.road("/agents/1/1", None, "http://127.0.0.1").0, 400);
    let (code, first) = server.road("/agents/1/2", None, &origin);
    assert_eq!(code, 200);
    assert!(
        first
            .starts_with(r#"{"world_tick":0,"population":250,"first_id":1,"next_id":3,"agents":["#)
    );
    assert!(!first.contains(r#""id":3,"x""#));
    let (code, last) = server.road("/agents/249/64", None, &origin);
    assert_eq!(code, 200);
    assert!(last.starts_with(
        r#"{"world_tick":0,"population":250,"first_id":249,"next_id":null,"agents":["#
    ));
    assert!(last.contains(r#""id":249,"x""#));
    assert!(last.contains(r#""id":250,"x""#));
    assert_eq!(fs::read(&path).unwrap(), initial);
    assert_eq!(
        server.call(Some("navigation-agent-page-advance 100")).0,
        200
    );
    let saved = fs::read(&path).unwrap();
    let (code, moved) = server.road("/agents/1/2", None, &origin);
    assert_eq!(code, 200);
    assert!(
        moved
            .starts_with(r#"{"world_tick":1,"population":250,"first_id":1,"next_id":3,"agents":["#)
    );
    assert_ne!(
        moved.split_once("\"agents\":").unwrap().1,
        first.split_once("\"agents\":").unwrap().1
    );
    assert_eq!(fs::read(&path).unwrap(), saved);
}

#[test]
fn live_speed_api_rejects_foreign_origin_and_replays_original_rate_after_restart() {
    let dir = Scratch::new();
    let path = dir.0.join("speed-control");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    let command = "http-native-speed-01 8";
    let receipt;
    {
        let server = Server::start(&path);
        let origin = format!("http://{}", server.address);
        let initial = fs::read(&path).unwrap();
        assert_eq!(
            server.road("/speed", None, &origin),
            (
                200,
                r#"{"speed":1,"world_tick":0,"sim_time_s":28800}"#.into()
            )
        );
        assert_eq!(
            server.road("/speed", Some(command), "http://127.0.0.1").0,
            400
        );
        assert_eq!(
            server
                .road("/speed", Some("http-native-speed-01 3"), &origin)
                .0,
            400
        );
        assert_eq!(fs::read(&path).unwrap(), initial);
        receipt = server.road("/speed", Some(command), &origin);
        assert_eq!(receipt, (200, r#"{"speed":8}"#.into()));
        assert_eq!(server.call(Some("http-native-speed-tick-01 100")).0, 200);
    }
    let server = Server::start(&path);
    let origin = format!("http://{}", server.address);
    let saved = fs::read(&path).unwrap();
    assert_eq!(
        server.road("/speed", None, &origin),
        (
            200,
            r#"{"speed":8,"world_tick":1,"sim_time_s":28809.6}"#.into()
        )
    );
    assert_eq!(server.road("/speed", Some(command), &origin), receipt);
    assert_eq!(
        server
            .road("/speed", Some("http-native-speed-01 2"), &origin)
            .0,
        409
    );
    assert_eq!(fs::read(&path).unwrap(), saved);
}

#[test]
fn headless_slow_speed_controls_restart_without_reapplying_old_receipts() {
    let dir = Scratch::new();
    let path = dir.0.join("slow-rate-control");
    let status = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
    const QUARTER: &str = "http-native-slow-speed-01 0.25";
    const HALF: &str = "http-native-slow-speed-02 0.5";
    let quarter_receipt = (200, r#"{"speed":0.25}"#.to_owned());
    let half_receipt = (200, r#"{"speed":0.5}"#.to_owned());
    {
        let server = Server::start(&path);
        let origin = format!("http://{}", server.address);
        assert_eq!(
            server.road("/speed", Some(QUARTER), &origin),
            quarter_receipt
        );
        assert_eq!(server.call(Some("http-native-slow-tick-01 100")).0, 200);
        assert!((server.frame().time_seconds - 28_800.3).abs() < 1e-8);
        let saved = fs::read(&path).unwrap();
        for unsupported in ["0.75", ".5", "5e-1", "9", "NaN"] {
            let body = format!("http-native-slow-speed-02 {unsupported}");
            assert_eq!(server.road("/speed", Some(&body), &origin).0, 400);
        }
        assert_eq!(fs::read(&path).unwrap(), saved);
        assert_eq!(server.road("/speed", Some(HALF), &origin), half_receipt);
        assert_eq!(server.call(Some("http-native-slow-tick-02 100")).0, 200);
    }
    let published = fs::read(&path).unwrap();
    let restarted = Server::start(&path);
    let origin = format!("http://{}", restarted.address);
    assert_eq!(
        restarted.road("/speed", Some(QUARTER), &origin),
        quarter_receipt
    );
    let (status, speed) = restarted.road("/speed", None, &origin);
    assert_eq!(status, 200);
    assert!(speed.starts_with(r#"{"speed":0.5,"world_tick":2,"sim_time_s":"#));
    assert!((restarted.frame().time_seconds - 28_800.9).abs() < 1e-8);
    assert_eq!(fs::read(path).unwrap(), published);
}

#[test]
fn authoritative_pause_keeps_speed_debt_and_roads_across_restart_and_old_replay() {
    let dir = Scratch::new();
    let path = dir.0.join("navigation-pause");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    const PAUSE: &str = "navigation-pause-control-01";
    let frozen;
    {
        let server = Server::start(&path);
        let origin = format!("http://{}", server.address);
        let initial = fs::read(&path).unwrap();
        assert_eq!(
            server.road("/pause", Some(PAUSE), "http://127.0.0.1").0,
            400
        );
        assert_eq!(fs::read(&path).unwrap(), initial);
        assert_eq!(
            server
                .road("/speed", Some("navigation-pause-speed-01 2"), &origin)
                .0,
            200
        );
        assert_eq!(server.call(Some("navigation-pause-backlog-01 650")).0, 200);
        assert_eq!(
            server.road("/pause", Some(PAUSE), &origin),
            (200, r#"{"paused":true}"#.into())
        );
        assert_eq!(
            server
                .road("/road", Some("navigation-pause-road-01 1 2 close"), &origin)
                .0,
            200
        );
        frozen = server.call(None);
        assert_eq!(
            server.call(Some("navigation-pause-no-tick-01 1000")),
            (200, br#"{"ticks":0,"world_tick":4}"#.to_vec())
        );
        assert_eq!(server.call(None), frozen);
    }
    let server = Server::start(&path);
    let origin = format!("http://{}", server.address);
    let before = fs::read(&path).unwrap();
    assert_eq!(server.call(None), frozen);
    let (code, snapshot) = server.road("/pause", None, &origin);
    assert_eq!(code, 200);
    assert!(snapshot.starts_with(r#"{"paused":true,"speed":2,"world_tick":4,"sim_time_s":"#));
    assert!(snapshot.ends_with(r#","debt_ms":250}"#));
    assert_eq!(server.road("/resume", Some(PAUSE), &origin).0, 409);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(
        server.road("/resume", Some("navigation-resume-control-01"), &origin),
        (200, r#"{"paused":false}"#.into())
    );
    let resumed = fs::read(&path).unwrap();
    assert_eq!(
        server.road("/pause", Some(PAUSE), &origin),
        (200, r#"{"paused":true}"#.into())
    );
    assert_eq!(
        server.call(Some("navigation-pause-no-tick-01 1000")),
        (200, br#"{"ticks":0,"world_tick":4}"#.to_vec())
    );
    assert_eq!(fs::read(&path).unwrap(), resumed);
    assert_eq!(
        server.call(Some("navigation-resume-backlog-01 0")),
        (200, br#"{"ticks":2,"world_tick":6}"#.to_vec())
    );
    let (code, route) = server.road("/route/1/2", None, &origin);
    assert_eq!(code, 200);
    assert_eq!(
        route,
        r#"{"world_tick":6,"closed_edges":[[1,2]],"route":[1, 6, 7, 2]}"#
    );
}

#[test]
fn authoritative_descriptive_weather_restarts_and_old_rain_receipt_never_reapplies() {
    let dir = Scratch::new();
    let path = dir.0.join("navigation-weather");
    let dry_path = dir.0.join("navigation-dry");
    for checkpoint in [&path, &dry_path] {
        assert!(
            Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
                .arg("session-init")
                .arg(checkpoint)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let dry = Server::start(&dry_path);
    let rain = "navigation-weather-rain-01 pluie";
    let initial_frame = dry.call(None);
    let dry_origin = format!("http://{}", dry.address);
    let initial_clock = dry.road("/pause", None, &dry_origin);
    {
        let server = Server::start(&path);
        let origin = format!("http://{}", server.address);
        let initial = fs::read(&path).unwrap();
        assert_eq!(
            server.road("/weather", None, &origin),
            (200, r#"{"weather":"clair"}"#.into())
        );
        assert_eq!(
            server.road("/weather", Some(rain), "http://127.0.0.1").0,
            400
        );
        assert_eq!(
            server
                .road(
                    "/weather",
                    Some("navigation-weather-rain-01 neige"),
                    &origin
                )
                .0,
            400
        );
        assert_eq!(fs::read(&path).unwrap(), initial);
        assert_eq!(
            server.road("/weather", Some(rain), &origin),
            (200, r#"{"weather":"pluie"}"#.into())
        );
        assert_eq!(server.call(None), initial_frame);
        assert_eq!(server.road("/pause", None, &origin), initial_clock);
    }
    let server = Server::start(&path);
    let origin = format!("http://{}", server.address);
    assert_eq!(
        server.road("/weather", None, &origin),
        (200, r#"{"weather":"pluie"}"#.into())
    );
    assert_eq!(
        server.call(Some("navigation-weather-tick-01 100")),
        dry.call(Some("navigation-weather-tick-01 100"))
    );
    assert_eq!(server.call(None), dry.call(None));
    let frame = server.call(None);
    let before = fs::read(&path).unwrap();
    assert_eq!(
        server
            .road(
                "/weather",
                Some("navigation-weather-rain-01 clair"),
                &origin
            )
            .0,
        409
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(
        server.road(
            "/weather",
            Some("navigation-weather-next-01 nuageux"),
            &origin
        ),
        (200, r#"{"weather":"nuageux"}"#.into())
    );
    assert_eq!(
        server.road(
            "/weather",
            Some("navigation-weather-clear-01 clair"),
            &origin
        ),
        (200, r#"{"weather":"clair"}"#.into())
    );
    let cleared = fs::read(&path).unwrap();
    assert_eq!(
        server.road("/weather", Some(rain), &origin),
        (200, r#"{"weather":"pluie"}"#.into())
    );
    assert_eq!(
        server.road("/weather", None, &origin),
        (200, r#"{"weather":"clair"}"#.into())
    );
    assert_eq!(server.call(None), frame);
    assert_eq!(fs::read(&path).unwrap(), cleared);
}

#[test]
fn engine_timing_measures_committed_steps_not_replays_or_paused_commands() {
    const EMPTY: &str = r#"{"sample_count":0,"sample_limit":128,"p95_ms":null,"p99_ms":null}"#;
    let tmp = Scratch::new();
    let path = tmp.0.join("timing");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
            .arg("session-init")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let server = Server::start(&path);
    let same_origin = format!("http://{}", server.address);
    let timing = || server.road("/timing", None, &same_origin);
    assert_eq!(timing(), (200, EMPTY.into()));
    assert_eq!(
        server.road("/timing", None, "http://example.invalid").0,
        400
    );
    let applied = server.call(Some("navigation-timing-01 450"));
    assert_eq!(applied, (200, br#"{"ticks":4,"world_tick":4}"#.to_vec()));
    let (code, reported) = timing();
    assert_eq!(code, 200);
    assert!(reported.starts_with(r#"{"sample_count":4,"sample_limit":128"#));
    let state = fs::read(&path).unwrap();
    assert_eq!(server.call(Some("navigation-timing-01 450")), applied);
    assert_eq!(server.call(Some("navigation-timing-01 460")).0, 409);
    assert_eq!(timing(), (200, reported.clone()));
    assert_eq!(fs::read(&path).unwrap(), state);
    assert_eq!(
        server
            .road("/pause", Some("navigation-timing-pause-01"), &same_origin)
            .0,
        200
    );
    assert_eq!(
        server.call(Some("navigation-timing-02 100")),
        (200, br#"{"ticks":0,"world_tick":4}"#.to_vec())
    );
    assert_eq!(timing(), (200, reported));
    let state = fs::read(&path).unwrap();
    drop(server);
    let restarted = Server::start(&path);
    let origin = format!("http://{}", restarted.address);
    assert_eq!(
        restarted.road("/timing", None, &origin),
        (200, EMPTY.into())
    );
    assert_eq!(restarted.call(Some("navigation-timing-01 450")), applied);
    assert_eq!(
        restarted.road("/timing", None, &origin),
        (200, EMPTY.into())
    );
    assert_eq!(fs::read(path).unwrap(), state);
}

#[test]
fn road_graph_readback_is_canonical_origin_bounded_and_read_only() {
    use simumonde_agents::road::{ROAD_EDGES, ROAD_NODES};
    let tmp = Scratch::new();
    let path = tmp.0.join("graph");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    let before = fs::read(&path).unwrap();
    let server = Server::start(&path);
    let same_origin = format!("http://{}", server.address);
    let nodes = ROAD_NODES.map(|[x, y]| format!("[{x},{y}]")).join(",");
    let edges = ROAD_EDGES.map(|(a, b)| format!("[{a},{b}]")).join(",");
    assert_eq!(
        server.road("/road-graph", None, &same_origin),
        (200, format!(r#"{{"nodes":[{nodes}],"edges":[{edges}]}}"#))
    );
    assert_eq!(
        server.road("/road-graph", None, "http://example.invalid").0,
        400
    );
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn operator_observer_moves_durably_and_affects_real_lod_without_stepping() {
    let tmp = Scratch::new();
    let path = tmp.0.join("observer");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    let baseline = fs::read(&path).unwrap();
    let command = "navigation-observer-01 east";
    {
        let non_console = Server::start(&path);
        let origin = format!("http://{}", non_console.address);
        assert_eq!(non_console.road("/observer", Some(command), &origin).0, 400);
    }
    assert_eq!(fs::read(&path).unwrap(), baseline);

    let server = Server::start_with(&path, &["--operator-console"]);
    let origin = format!("http://{}", server.address);
    let initial = server.frame();
    let [x, y] = [initial.agents[0].x, initial.agents[0].y].map(f64::from);
    let vanilla = format!(r#"{{"world_tick":0,"x":{x},"y":{y}}}"#);
    assert_eq!(server.road("/observer", None, &origin), (200, vanilla));
    for (body, reject_origin) in [
        (command, "http://example.invalid"),
        ("navigation-observer-01 10000", origin.as_str()),
        ("navigation-observer-01 east extra", origin.as_str()),
    ] {
        assert_eq!(server.road("/observer", Some(body), reject_origin).0, 400);
        assert_eq!(fs::read(&path).unwrap(), baseline);
    }
    let first = server.road("/observer", Some(command), &origin);
    assert_eq!(
        first,
        (
            200,
            format!(r#"{{"world_tick":0,"x":{},"y":{y}}}"#, x + 32.0)
        )
    );
    for index in 2..=9 {
        let command = format!("navigation-observer-{index:02} east");
        assert_eq!(server.road("/observer", Some(&command), &origin).0, 200);
    }
    assert_eq!(server.frame(), initial);
    let saved = fs::read(&path).unwrap();
    assert_eq!(server.road("/observer", Some(command), &origin), first);
    assert_eq!(
        server
            .road("/observer", Some("navigation-observer-01 west"), &origin)
            .0,
        409
    );
    assert_eq!(fs::read(&path).unwrap(), saved);
    drop(server);
    let resumed = Server::start_with(&path, &["--operator-console"]);
    let origin = format!("http://{}", resumed.address);
    assert_eq!(
        resumed.road("/observer", None, &origin),
        (
            200,
            format!(r#"{{"world_tick":0,"x":{},"y":{y}}}"#, x + 288.0)
        )
    );
    assert_eq!(resumed.road("/observer", Some(command), &origin), first);
    assert_eq!(fs::read(&path).unwrap(), saved);
    // 288 units puts slot 0 beyond 260 (near) but inside 800 (medium),
    // where it advances at tick 5 rather than tick 1.
    assert_eq!(resumed.call(Some("navigation-lod-tick-01 100")).0, 200);
    assert_eq!(resumed.frame().tick, 1);
    assert_eq!(resumed.frame().agents[0], initial.agents[0]);
    assert_eq!(resumed.call(Some("navigation-lod-tick-05 400")).0, 200);
    let final_frame = resumed.frame();
    assert_eq!(final_frame.tick, 5);
    assert!(final_frame.agents[0].x > initial.agents[0].x);
}

#[test]
fn explicit_console_save_publishes_only_a_receipt_and_reports_write_failure() {
    use simumonde_core::command_checkpoint;
    let tmp = Scratch::new();
    let path = tmp.0.join("checkpoint");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    const KEY: &str = "navigation-save-point-01";
    {
        let server = Server::start(&path);
        let origin = format!("http://{}", server.address);
        assert_eq!(server.road("/save", Some(KEY), &origin).0, 400);
    }
    let server = Server::start_with(&path, &["--operator-console"]);
    let origin = format!("http://{}", server.address);
    assert_eq!(server.call(Some("navigation-save-advance-01 100")).0, 200);
    let frame = server.frame();
    let before = fs::read(&path).unwrap();
    let before_checkpoint = command_checkpoint::load(&path).unwrap();
    for (body, supplied_origin) in [
        (KEY, "http://example.invalid"),
        ("navigation-save-point-01 some-other-path", origin.as_str()),
    ] {
        assert_eq!(server.road("/save", Some(body), supplied_origin).0, 400);
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    // Make atomic publication fail without modifying the original data.
    let moved = tmp.0.join("original");
    fs::rename(&path, &moved).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(server.road("/save", Some(KEY), &origin).0, 500);
    assert_eq!(server.frame(), frame);
    fs::remove_dir(&path).unwrap();
    fs::rename(moved, &path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), before);

    let result = (
        200,
        r#"{"checkpoint_saved":true,"world_tick":1}"#.to_owned(),
    );
    assert_eq!(server.road("/save", Some(KEY), &origin), result);
    let saved = fs::read(&path).unwrap();
    let saved_checkpoint = command_checkpoint::load(&path).unwrap();
    assert_eq!(before_checkpoint.state, saved_checkpoint.state);
    assert_eq!(
        before_checkpoint.receipts.len() + 1,
        saved_checkpoint.receipts.len()
    );
    assert_eq!(server.frame(), frame);
    drop(server);
    let restarted = Server::start_with(&path, &["--operator-console"]);
    let origin = format!("http://{}", restarted.address);
    assert_eq!(restarted.road("/save", Some(KEY), &origin), result);
    assert_eq!(restarted.call(Some("navigation-save-point-01 100")).0, 409);
    assert_eq!(fs::read(path).unwrap(), saved);
    assert_eq!(restarted.frame(), frame);
}

#[test]
fn explicit_console_export_returns_only_the_matching_published_checkpoint() {
    fn request(
        server: &Server,
        route: &str,
        origin: Option<&str>,
        media: &str,
        fetch_site: &str,
        payload: &str,
    ) -> (u16, String, Vec<u8>) {
        let address = server.address;
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let origin_header = origin.map_or_else(String::new, |value| format!("Origin: {value}\r\n"));
        let wire = format!(
            "POST {route} HTTP/1.1\r\nHost: {address}\r\n{origin_header}Content-Type: {media}\r\nSec-Fetch-Site: {fetch_site}\r\nContent-Length: {}\r\n\r\n{payload}",
            payload.len()
        );
        stream.write_all(wire.as_bytes()).unwrap();
        let (header, bytes) = Server::response(stream);
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, header, bytes)
    }
    const ROUTE: &str = "/checkpoint-export";
    const MEDIA: &str = "application/vnd.simumonde.checkpoint-export";
    let tmp = Scratch::new();
    let path = tmp.0.join("private-checkpoint-filename");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    let initialized_bytes = fs::read(&path).unwrap();
    {
        let server = Server::start(&path);
        let origin = format!("http://{}", server.address);
        assert_eq!(
            request(
                &server,
                ROUTE,
                Some(&origin),
                MEDIA,
                "same-origin",
                "published"
            )
            .0,
            404
        );
    }
    let server = Server::start_with(&path, &["--operator-console"]);
    let origin = format!("http://{}", server.address);
    let export = || {
        request(
            &server,
            ROUTE,
            Some(&origin),
            MEDIA,
            "same-origin",
            "published",
        )
    };
    const ADVANCE: &str = "navigation-export-advance-01 100";
    assert_eq!(server.call(Some(ADVANCE)).0, 200);
    let older_receipts = fs::read(&path).unwrap();
    assert_eq!(
        server
            .road("/save", Some("navigation-export-save-01"), &origin)
            .0,
        200
    );
    let published = fs::read(&path).unwrap();
    let frame = server.frame();
    assert_ne!(older_receipts, published);

    for (route, supplied_origin, media, site, payload) in [
        (ROUTE, None, MEDIA, "same-origin", "published"),
        (
            ROUTE,
            Some("http://example.invalid"),
            MEDIA,
            "same-origin",
            "published",
        ),
        (
            ROUTE,
            Some(origin.as_str()),
            MEDIA,
            "cross-site",
            "published",
        ),
        (
            ROUTE,
            Some(origin.as_str()),
            "text/plain",
            "same-origin",
            "published",
        ),
        (
            ROUTE,
            Some(origin.as_str()),
            MEDIA,
            "same-origin",
            "../secret",
        ),
        (
            "/checkpoint-export?path=secret",
            Some(origin.as_str()),
            MEDIA,
            "same-origin",
            "published",
        ),
    ] {
        let (code, header, bytes) = request(&server, route, supplied_origin, media, site, payload);
        assert!(matches!(code, 400 | 404));
        assert!(header.contains("Content-Type: application/json"));
        assert!(!header.contains("Content-Disposition"));
        assert!(!bytes.starts_with(b"SMCMIT02"));
    }
    assert_eq!(fs::read(&path).unwrap(), published);
    let (code, header, data) = export();
    assert_eq!(code, 200);
    assert!(header.contains("Content-Type: application/vnd.simumonde.navigation-checkpoint"));
    assert!(
        header.contains("Content-Disposition: attachment; filename=\"simumonde-navigation.bin\"")
    );
    assert!(header.contains("Cache-Control: no-store"));
    assert!(header.contains("Cross-Origin-Resource-Policy: same-origin"));
    assert!(!header.contains("private-checkpoint-filename"));
    assert_eq!(data, published);
    assert_eq!(fs::read(&path).unwrap(), published);
    assert_eq!(server.frame(), frame);

    // Bytes with the same model but a stale receipt window are not current.
    let mut corrupt = published.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0x80;
    for replacement in [older_receipts, initialized_bytes, corrupt] {
        fs::write(&path, &replacement).unwrap();
        let (code, header, data) = export();
        assert_eq!(code, 500);
        assert!(!header.contains("Content-Disposition"));
        assert!(!data.starts_with(b"SMCMIT02"));
        assert_eq!(fs::read(&path).unwrap(), replacement);
        assert_eq!(server.frame(), frame);
    }
    fs::remove_file(&path).unwrap();
    assert_eq!(export().0, 500);
    fs::create_dir(&path).unwrap();
    assert_eq!(export().0, 500);
    fs::remove_dir(&path).unwrap();
    fs::write(&path, &published).unwrap();

    let copy = tmp.0.join("exported.bin");
    fs::write(&copy, export().2).unwrap();
    let resumed = Server::start_with(&copy, &["--operator-console"]);
    assert_eq!(resumed.frame(), frame);
    assert_eq!(resumed.call(Some(ADVANCE)).0, 200);
    assert_eq!(
        fs::read(&copy).unwrap(),
        published,
        "copied receipt must replay, not advance"
    );
    assert_eq!(
        resumed.call(Some("navigation-export-advance-02 100")).0,
        200
    );
    assert_eq!(resumed.frame().tick, frame.tick + 1);
    assert_eq!(
        fs::read(&path).unwrap(),
        published,
        "only the copied session ran"
    );
}

#[test]
fn console_candidate_preview_checks_live_setup_and_receipts_without_restoring() {
    use simumonde_agents::{
        LegacyPopulation,
        navigation_session::{MAX_PREVIEW_BYTES, NavigationSession, NavigationSetup},
        occupancy::Rectangle,
    };
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};

    fn request(server: &Server, local_origin: bool, bytes: &[u8], length: usize) -> (u16, String) {
        let address = server.address;
        let origin = if local_origin {
            format!("http://{address}")
        } else {
            "http://example.invalid".to_owned()
        };
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let header = format!(
            "POST /checkpoint-preview HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: application/vnd.simumonde.checkpoint-preview\r\nSec-Fetch-Site: same-origin\r\nContent-Length: {length}\r\n\r\n"
        );
        let mut wire = header.into_bytes();
        wire.extend_from_slice(bytes);
        stream.write_all(&wire).unwrap();
        let (header, bytes) = Server::response(stream);
        assert!(header.contains("Content-Type: application/json"));
        assert!(header.contains("Cache-Control: no-store"));
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, String::from_utf8(bytes).unwrap())
    }

    let tmp = Scratch::new();
    let path = tmp.0.join("published.bin");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    let initialized_bytes = fs::read(&path).unwrap();
    {
        let disabled = Server::start(&path);
        assert_eq!(
            request(&disabled, true, &initialized_bytes, initialized_bytes.len()).0,
            404
        );
    }
    let server = Server::start_with(&path, &["--operator-console"]);
    assert_eq!(
        server.call(Some("navigation-preview-advance-01 100")).0,
        200
    );
    let same_state_older_receipts = fs::read(&path).unwrap();
    let origin = format!("http://{}", server.address);
    assert_eq!(
        server
            .road("/save", Some("navigation-preview-save-01"), &origin)
            .0,
        200
    );
    let published = fs::read(&path).unwrap();
    let frame = server.frame();
    let preview = |bytes: &[u8]| request(&server, true, bytes, bytes.len());

    let (code, current) = preview(&published);
    assert_eq!(code, 200);
    assert!(current.contains(r#""matches_current":true"#));
    assert!(current.contains(r#""world_tick":1"#));
    assert!(current.contains(r#""population":4"#));
    assert!(!current.contains("navigation-preview-save-01"));
    assert!(!current.contains("published.bin"));
    let (code, older) = preview(&same_state_older_receipts);
    assert_eq!(code, 200);
    assert!(older.contains(r#""matches_current":false"#));
    assert!(older.contains(r#""world_tick":1"#));
    assert_eq!(preview(&initialized_bytes).0, 200);
    assert_eq!(request(&server, false, &published, published.len()).0, 400);
    assert_eq!(request(&server, true, &[], MAX_PREVIEW_BYTES + 1).0, 413);

    let mut corrupt = published.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0x80;
    assert_eq!(
        preview(&corrupt),
        (422, r#"{"error":"invalid_envelope"}"#.into())
    );
    assert_eq!(
        preview(b"../../backup.bin"),
        (422, r#"{"error":"invalid_envelope"}"#.into())
    );

    // Same population and seed, but a different actual configured rectangle.
    let p = LegacyPopulation::new(4, 1).unwrap();
    let [x, y] = [f64::from(p.x()[0]), f64::from(p.y()[0])];
    let alien = tmp.0.join("other-layout.bin");
    NavigationSession::create(
        &alien,
        NavigationSetup {
            population: 4,
            seed: 1,
            places: vec![(
                Rectangle {
                    x: x - 1.0,
                    y: y - 1.0,
                    width: 3.0,
                    height: 2.0,
                },
                3,
            )],
        },
        [x, y],
        &[],
    )
    .unwrap();
    assert_eq!(
        preview(&fs::read(alien).unwrap()),
        (422, r#"{"error":"incompatible_state"}"#.into())
    );

    // A perfectly CRC-valid container is not sufficient with a bad native
    // receipt. This claims a saved tick later than the candidate model.
    let mut bad_receipts = CommandReceipts::default();
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(b"SMNSAV01");
    bad_receipts
        .record_success(
            "navigation-preview-bad-01",
            digest,
            2_u64.to_le_bytes().to_vec(),
        )
        .unwrap();
    let bad_path = tmp.0.join("bad-receipt.bin");
    let current_state = command_checkpoint::load(&path).unwrap().state;
    command_checkpoint::save(&bad_path, &current_state, &bad_receipts).unwrap();
    assert_eq!(
        preview(&fs::read(bad_path).unwrap()),
        (422, r#"{"error":"invalid_receipts"}"#.into())
    );
    assert_eq!(fs::read(path).unwrap(), published);
    assert_eq!(server.frame(), frame);
    assert_eq!(preview(&published).1, current);
}

#[test]
fn operator_new_native_sessions_are_bounded_isolated_and_never_clobber() {
    fn client(address: SocketAddr, route: &str, body: Option<(&str, &str, &str)>) -> (u16, String) {
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let request = if let Some((origin, media, payload)) = body {
            format!(
                "POST {route} HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: {media}\r\nContent-Length: {}\r\n\r\n{payload}",
                payload.len()
            )
        } else {
            format!("GET {route} HTTP/1.1\r\nHost: {address}\r\n\r\n")
        };
        stream.write_all(request.as_bytes()).unwrap();
        let (header, bytes) = Server::response(stream);
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, String::from_utf8(bytes).unwrap())
    }

    fn child_address(reply: &str, population: u16) -> SocketAddr {
        let prefix = format!(r#"{{"population":{population},"console_url":"http://"#);
        let address: SocketAddr = reply
            .strip_prefix(&prefix)
            .unwrap()
            .strip_suffix(r#"/console"}"#)
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(address.ip(), Ipv4Addr::LOCALHOST);
        address
    }

    const OPTIONS: &[&str] = &["--operator-console", "--allow-new-sessions"];
    const ROUTE: &str = "/new-session";
    const MEDIA: &str = "application/vnd.simumonde.new-navigation-session";
    let tmp = Scratch::new();
    let path = tmp.0.join("authority.bin");
    let small_path = tmp.0.join("simumonde-new-250.bin");
    let large_path = tmp.0.join("simumonde-new-1000.bin");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .args(["session-init"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    {
        let no_permission = Server::start_with(&path, &["--operator-console"]);
        let origin = format!("http://{}", no_permission.address);
        assert_eq!(
            client(no_permission.address, ROUTE, None),
            (200, r#"{"enabled":false}"#.into())
        );
        assert_eq!(
            client(no_permission.address, ROUTE, Some((&origin, MEDIA, "250"))).0,
            404
        );
    }
    let operator = Server::start_with(&path, OPTIONS);
    let origin = format!("http://{}", operator.address);
    let spawn = |payload| client(operator.address, ROUTE, Some((&origin, MEDIA, payload)));
    assert_eq!(operator.call(Some("navigation-new-original-01 100")).0, 200);
    let original_frame = operator.frame();
    let original = fs::read(&path).unwrap();
    assert_eq!(
        client(operator.address, ROUTE, None),
        (200, r#"{"enabled":true}"#.into())
    );
    assert_eq!(spawn("999").0, 400);
    assert_eq!(spawn("../x").0, 400);
    assert_eq!(
        client(
            operator.address,
            ROUTE,
            Some(("http://example.invalid", MEDIA, "250"))
        )
        .0,
        400
    );
    assert!(!small_path.exists() && !large_path.exists());

    // A real preexisting slot is neither overwritten nor opened implicitly.
    let sentinel = b"a private preexisting file";
    fs::write(&small_path, sentinel).unwrap();
    assert_eq!(spawn("250").0, 409);
    assert_eq!(fs::read(&small_path).unwrap(), sentinel);
    assert_eq!(operator.frame(), original_frame);
    fs::remove_file(&small_path).unwrap();

    let (code, small_reply) = spawn("250");
    assert_eq!(code, 200);
    let small = child_address(&small_reply, 250);
    let (code, large_reply) = spawn("1000");
    assert_eq!(code, 200);
    let large = child_address(&large_reply, 1000);
    assert_ne!(small, large);
    assert_ne!(small, operator.address);
    assert_ne!(large, operator.address);
    assert_eq!(spawn("250"), (200, small_reply));
    assert_eq!(spawn("1000"), (200, large_reply));
    for (address, count) in [(small, 250), (large, 1000)] {
        assert_eq!(
            client(address, ROUTE, None),
            (200, r#"{"enabled":false}"#.into())
        );
        let local = format!("http://{address}");
        assert_eq!(client(address, ROUTE, Some((&local, MEDIA, "250"))).0, 404);
        let (_, live) = client(address, "/agents/1/1", None);
        assert!(live.contains(&format!(r#""population":{count}"#)));
        assert!(live.contains(r#""world_tick":0"#));
    }
    let small_bytes = fs::read(&small_path).unwrap();
    let large_bytes = fs::read(&large_path).unwrap();
    assert_ne!(small_bytes, large_bytes);
    let child_origin = format!("http://{large}");
    assert_eq!(
        client(
            large,
            "/advance",
            Some((
                &child_origin,
                "application/vnd.simumonde.navigation-command",
                "navigation-new-child-01 100"
            ))
        )
        .0,
        200
    );
    assert_eq!(fs::read(&small_path).unwrap(), small_bytes);
    assert_ne!(fs::read(&large_path).unwrap(), large_bytes);
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(operator.frame(), original_frame);

    drop(operator);
    for address in [small, large] {
        assert!(TcpStream::connect_timeout(&address, Duration::from_millis(100)).is_err());
    }
    let reopened_original = Server::start_with(&path, OPTIONS);
    let origin = format!("http://{}", reopened_original.address);
    assert_eq!(
        client(
            reopened_original.address,
            ROUTE,
            Some((&origin, MEDIA, "250"))
        )
        .0,
        409
    );
    assert_eq!(fs::read(&small_path).unwrap(), small_bytes);
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn explicit_checkpoint_fork_preserves_exact_candidate_and_never_switches_authority() {
    fn request(server: &Server, bytes: &[u8], local: bool) -> (u16, String) {
        let address = server.address;
        let origin = if local {
            format!("http://{address}")
        } else {
            "http://example.invalid".to_owned()
        };
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let mut wire = format!(
            "POST /checkpoint-fork HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: application/vnd.simumonde.checkpoint-fork\r\nContent-Length: {}\r\n\r\n",
            bytes.len()
        ).into_bytes();
        wire.extend_from_slice(bytes);
        stream.write_all(&wire).unwrap();
        let (header, bytes) = Server::response(stream);
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, String::from_utf8(bytes).unwrap())
    }

    fn observe(address: SocketAddr, route: &str, advance: Option<&str>) -> (u16, String) {
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let wire = if let Some(body) = advance {
            format!(
                "POST {route} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nContent-Type: application/vnd.simumonde.navigation-command\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        } else {
            format!("GET {route} HTTP/1.1\r\nHost: {address}\r\n\r\n")
        };
        stream.write_all(wire.as_bytes()).unwrap();
        let (header, bytes) = Server::response(stream);
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, String::from_utf8(bytes).unwrap())
    }

    let tmp = Scratch::new();
    let original = tmp.0.join("original.bin");
    let source = tmp.0.join("candidate.bin");
    let restored = tmp.0.join("simumonde-restored-session.bin");
    let out = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&original)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let initialized = fs::read(&original).unwrap();
    fs::write(&source, &initialized).unwrap();
    let candidate = Server::start_with(&source, &["--operator-console"]);
    let candidate_origin = format!("http://{}", candidate.address);
    const ADVANCE: &str = "checkpoint-fork-source-advance-01 200";
    assert_eq!(candidate.call(Some(ADVANCE)).0, 200);
    assert_eq!(
        candidate
            .road(
                "/road",
                Some("checkpoint-fork-road-close-01 1 2 close"),
                &candidate_origin
            )
            .0,
        200
    );
    assert_eq!(
        candidate
            .road(
                "/pause",
                Some("checkpoint-fork-source-pause-01"),
                &candidate_origin
            )
            .0,
        200
    );
    let source_bytes = fs::read(&source).unwrap();
    let candidate_clock = observe(candidate.address, "/pause", None);
    let candidate_road = observe(candidate.address, "/route/1/2", None);
    {
        let disabled = Server::start_with(&original, &["--operator-console"]);
        assert_eq!(request(&disabled, &source_bytes, true).0, 404);
    }
    let operator = Server::start_with(&original, &["--operator-console", "--allow-new-sessions"]);
    assert_eq!(
        operator
            .call(Some("checkpoint-fork-original-advance-01 100"))
            .0,
        200
    );
    let live_bytes = fs::read(&original).unwrap();
    let live_status = operator.frame();
    let mut corrupt = source_bytes.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0x80;
    assert_eq!(request(&operator, &corrupt, true).0, 422);
    assert_eq!(request(&operator, &source_bytes, false).0, 400);
    assert!(!restored.exists());
    fs::write(&restored, b"existing independent save").unwrap();
    assert_eq!(request(&operator, &source_bytes, true).0, 409);
    assert_eq!(fs::read(&restored).unwrap(), b"existing independent save");
    fs::remove_file(&restored).unwrap();

    let (code, reply) = request(&operator, &source_bytes, true);
    assert_eq!(code, 200);
    let prefix = r#"{"population":4,"console_url":"http://"#;
    let child: SocketAddr = reply
        .strip_prefix(prefix)
        .unwrap()
        .strip_suffix(r#"/console"}"#)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(child.ip(), Ipv4Addr::LOCALHOST);
    assert_ne!(child, operator.address);
    assert_eq!(fs::read(&restored).unwrap(), source_bytes);
    assert_eq!(request(&operator, &source_bytes, true), (200, reply));
    assert_eq!(request(&operator, &initialized, true).0, 409);
    assert_eq!(observe(child, "/pause", None), candidate_clock);
    assert_eq!(observe(child, "/route/1/2", None), candidate_road);
    // Exact receipt replay on the child has no extra publication while the
    // old wall-clock, pause flag and road closure remain in force.
    assert_eq!(observe(child, "/advance", Some(ADVANCE)).0, 200);
    assert_eq!(fs::read(&restored).unwrap(), source_bytes);
    assert_eq!(observe(child, "/pause", None), candidate_clock);
    assert_eq!(fs::read(&original).unwrap(), live_bytes);
    assert_eq!(operator.frame(), live_status);
    drop(operator);
    assert!(TcpStream::connect_timeout(&child, Duration::from_millis(100)).is_err());

    let restarted = Server::start_with(&original, &["--operator-console", "--allow-new-sessions"]);
    assert_eq!(request(&restarted, &source_bytes, true).0, 409);
    assert_eq!(fs::read(restored).unwrap(), source_bytes);
    assert_eq!(fs::read(original).unwrap(), live_bytes);
}

#[cfg(not(all(feature = "economy", feature = "behavior", feature = "social")))]
#[test]
fn navigation_only_does_not_enable_the_optional_paired_market_reader() {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-http"))
        .args([
            "not-opened-navigation.bin",
            "0",
            "--operator-console",
            "--observe-paired-market",
            "not-opened-paired.bin",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("paired observation requires economy,navigation,behavior,social")
    );
}

#[cfg(all(feature = "economy", feature = "behavior", feature = "social"))]
#[test]
fn observed_paired_markets_use_the_published_owner_and_hide_unavailable_data() {
    use simumonde_agents::food_queue::regional_supply::PairedMarketFile;

    fn read(server: &Server, route: &str, body: Option<(&str, &str)>) -> (u16, String) {
        let address = server.address;
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let request = if let Some((origin, payload)) = body {
            format!(
                "POST {route} HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: application/vnd.simumonde.paired-market-observe\r\nContent-Length: {}\r\n\r\n{payload}",
                payload.len()
            )
        } else {
            format!("GET {route} HTTP/1.1\r\nHost: {address}\r\n\r\n")
        };
        stream.write_all(request.as_bytes()).unwrap();
        let (header, bytes) = Server::response(stream);
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, String::from_utf8(bytes).unwrap())
    }

    let tmp = Scratch::new();
    let nav = tmp.0.join("authority.bin");
    let market = tmp.0.join("private-owner-name.bin");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&nav)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-paired-market"))
        .arg("demo")
        .arg(&market)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    const CAPABILITY: &str = "/paired-market-capability";
    const OBSERVE: &str = "/paired-market-observe";
    {
        let disabled = Server::start_with(&nav, &["--operator-console"]);
        let origin = format!("http://{}", disabled.address);
        assert_eq!(
            read(&disabled, CAPABILITY, None),
            (200, r#"{"enabled":false}"#.into())
        );
        assert_eq!(
            read(&disabled, OBSERVE, Some((&origin, "published"))).0,
            404
        );
    }
    let enabled = Server::start_with(
        &nav,
        &[
            "--operator-console",
            "--observe-paired-market",
            market.to_str().unwrap(),
        ],
    );
    let origin = format!("http://{}", enabled.address);
    let status = || read(&enabled, OBSERVE, Some((&origin, "published")));
    let navigation_bytes = fs::read(&nav).unwrap();
    let market_bytes = fs::read(&market).unwrap();
    let navigation_frame = enabled.frame();
    let owner = PairedMarketFile::open(&market).unwrap();
    let paired = owner.snapshot();
    let [central, east] = paired.markets;
    assert_eq!([central.stock, east.stock], [3, 5]);
    assert_eq!([central.sales, east.sales], [1, 2]);
    assert!(central.ledger_seq > 0 && east.ledger_seq > 0);
    let expected = format!(
        r#"{{"source":"published_snapshot","last_period":"{}","observed_through":"{}","central":{{"open":{},"stock":"3","sales":"1","ledger_seq":"{}"}},"east":{{"open":{},"stock":"5","sales":"2","ledger_seq":"{}"}}}}"#,
        paired.phase.last_period,
        paired.phase.observed_through,
        paired.policy.central_open,
        central.ledger_seq,
        paired.policy.east_open,
        east.ledger_seq
    );
    assert_eq!(
        read(&enabled, CAPABILITY, None),
        (200, r#"{"enabled":true}"#.into())
    );
    assert_eq!(status(), (200, expected.clone()));
    assert!(!expected.contains("private-owner-name"));
    assert!(!expected.contains("wallet"));
    assert!(!expected.contains("receipt"));
    assert_eq!(
        read(
            &enabled,
            OBSERVE,
            Some(("http://example.invalid", "published"))
        )
        .0,
        400
    );
    assert_eq!(read(&enabled, OBSERVE, Some((&origin, "../secret"))).0, 400);
    assert_ne!(
        read(
            &enabled,
            "/paired-market-observe?file=authority.bin",
            Some((&origin, "published"))
        )
        .0,
        200
    );
    assert_eq!(fs::read(&market).unwrap(), market_bytes);

    let unavailable = (503, r#"{"error":"paired snapshot unavailable"}"#.to_owned());
    let mut broken = market_bytes.clone();
    let last = broken.len() - 1;
    broken[last] ^= 0x80;
    for replacement in [broken, navigation_bytes.clone()] {
        fs::write(&market, &replacement).unwrap();
        assert_eq!(status(), unavailable);
        assert_eq!(fs::read(&market).unwrap(), replacement);
    }
    fs::remove_file(&market).unwrap();
    assert_eq!(status(), unavailable);
    fs::write(&market, &market_bytes).unwrap();
    assert_eq!(status(), (200, expected));
    assert_eq!(fs::read(market).unwrap(), market_bytes);
    assert_eq!(fs::read(nav).unwrap(), navigation_bytes);
    assert_eq!(enabled.frame(), navigation_frame);
}

#[test]
fn municipal_maintenance_is_real_durable_same_clock_and_not_reapplied() {
    fn request(server: &Server, body: Option<(&str, &str)>) -> (u16, String) {
        let address = server.address;
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let request = if let Some((origin, payload)) = body {
            format!(
                "POST /maintenance HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: application/vnd.simumonde.maintenance-command\r\nContent-Length: {}\r\n\r\n{payload}",
                payload.len()
            )
        } else {
            format!("GET /maintenance HTTP/1.1\r\nHost: {address}\r\n\r\n")
        };
        stream.write_all(request.as_bytes()).unwrap();
        let (header, bytes) = Server::response(stream);
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, String::from_utf8(bytes).unwrap())
    }

    let tmp = Scratch::new();
    let path = tmp.0.join("municipal-maintenance.bin");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    const CLOSE: &str = "municipal-maintenance-close-01 close";
    const REOPEN: &str = "municipal-maintenance-reopen-01 reopen";
    {
        let disabled = Server::start_with(&path, &[]);
        let origin = format!("http://{}", disabled.address);
        assert_eq!(request(&disabled, Some((&origin, CLOSE))).0, 404);
    }
    let operator = Server::start_with(&path, &["--operator-console"]);
    let origin = format!("http://{}", operator.address);
    assert_eq!(
        operator.call(Some("maintenance-advance-before-01 100")).0,
        200
    );
    let frame = operator.frame();
    let before = fs::read(&path).unwrap();
    assert_eq!(
        request(&operator, None),
        (
            200,
            r#"{"active":false,"changed":false,"capacity":3,"world_tick":1}"#.into()
        )
    );
    assert_eq!(
        request(&operator, Some(("http://example.invalid", CLOSE))).0,
        400
    );
    assert_eq!(
        request(
            &operator,
            Some((&origin, "municipal-maintenance-close-01 close ../anything"))
        )
        .0,
        400
    );
    assert_eq!(fs::read(&path).unwrap(), before);

    let held = tmp.0.join("held.bin");
    fs::rename(&path, &held).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(request(&operator, Some((&origin, CLOSE))).0, 500);
    assert_eq!(
        request(&operator, None),
        (
            200,
            r#"{"active":false,"changed":false,"capacity":3,"world_tick":1}"#.into()
        )
    );
    fs::remove_dir(&path).unwrap();
    fs::rename(&held, &path).unwrap();
    let closed = (
        200,
        r#"{"active":true,"changed":true,"capacity":0,"world_tick":1}"#.into(),
    );
    assert_eq!(request(&operator, Some((&origin, CLOSE))), closed);
    assert_eq!(operator.frame(), frame);
    let closed_bytes = fs::read(&path).unwrap();
    assert_ne!(closed_bytes, before);
    assert_eq!(request(&operator, Some((&origin, CLOSE))), closed);
    assert_eq!(fs::read(&path).unwrap(), closed_bytes);

    drop(operator);
    let restarted = Server::start_with(&path, &["--operator-console"]);
    let origin = format!("http://{}", restarted.address);
    assert_eq!(
        request(&restarted, None),
        (
            200,
            r#"{"active":true,"changed":false,"capacity":0,"world_tick":1}"#.into()
        )
    );
    assert_eq!(
        request(&restarted, Some((&origin, REOPEN))),
        (
            200,
            r#"{"active":false,"changed":true,"capacity":3,"world_tick":1}"#.into()
        )
    );
    let final_bytes = fs::read(&path).unwrap();
    // An old closure receipt never closes again after reopening.
    assert_eq!(request(&restarted, Some((&origin, CLOSE))), closed);
    assert_eq!(
        request(
            &restarted,
            Some((&origin, "municipal-maintenance-close-01 reopen"))
        )
        .0,
        409
    );
    assert_eq!(
        request(&restarted, None),
        (
            200,
            r#"{"active":false,"changed":false,"capacity":3,"world_tick":1}"#.into()
        )
    );
    assert_eq!(fs::read(path).unwrap(), final_bytes);
    assert_eq!(restarted.frame(), frame);
}

#[test]
fn guarded_exact_steps_respect_rate_pause_debt_restart_and_receipt_replay() {
    fn native_step(server: &Server, body: &str, local: bool) -> (u16, String) {
        let address = server.address;
        let origin = if local {
            format!("http://{address}")
        } else {
            "http://example.invalid".to_owned()
        };
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let request = format!(
            "POST /exact-step HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: application/vnd.simumonde.exact-step-command\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).unwrap();
        let (header, bytes) = Server::response(stream);
        let code = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (code, String::from_utf8(bytes).unwrap())
    }

    let tmp = Scratch::new();
    let path = tmp.0.join("exact-steps.bin");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success(), "{initialized:?}");
    const FIRST: &str = "navigation-exact-first-01 0 8";
    {
        let disabled = Server::start_with(&path, &[]);
        assert_eq!(native_step(&disabled, FIRST, true).0, 404);
    }
    let operator = Server::start_with(&path, &["--operator-console"]);
    let origin = format!("http://{}", operator.address);
    assert_eq!(
        operator
            .road("/speed", Some("navigation-exact-speed-01 8"), &origin)
            .0,
        200
    );
    assert_eq!(native_step(&operator, FIRST, false).0, 400);
    let first = (200, r#"{"ticks":1,"world_tick":1}"#.to_owned());
    assert_eq!(native_step(&operator, FIRST, true), first);
    assert_eq!(operator.frame().tick, 1);
    assert!((operator.frame().time_seconds - 28_809.6).abs() < 1e-8);
    let checkpoint = fs::read(&path).unwrap();
    assert_eq!(native_step(&operator, FIRST, true), first);
    assert_eq!(
        native_step(&operator, "navigation-exact-first-01 0 1", true).0,
        409
    );
    assert_eq!(
        native_step(&operator, "navigation-exact-stale-01 0 8", true).0,
        409
    );
    assert_eq!(
        native_step(&operator, "navigation-exact-stale-02 1 4", true).0,
        409
    );
    assert_eq!(fs::read(&path).unwrap(), checkpoint);

    assert_eq!(
        operator
            .road("/pause", Some("navigation-exact-pause-01"), &origin)
            .0,
        200
    );
    let paused = fs::read(&path).unwrap();
    assert_eq!(
        native_step(&operator, "navigation-exact-paused-01 1 8", true).0,
        409
    );
    assert_eq!(native_step(&operator, FIRST, true), first);
    assert_eq!(fs::read(&path).unwrap(), paused);
    assert_eq!(
        operator
            .road("/resume", Some("navigation-exact-resume-01"), &origin)
            .0,
        200
    );

    assert_eq!(
        operator.call(Some("navigation-exact-create-debt 450")).0,
        200
    );
    assert_eq!(operator.frame().tick, 5);
    assert!(
        operator
            .road("/pause", None, &origin)
            .1
            .contains(r#""debt_ms":50"#)
    );
    let debt = fs::read(&path).unwrap();
    assert_eq!(
        native_step(&operator, "navigation-exact-debt-01 5 8", true).0,
        409
    );
    assert_eq!(fs::read(&path).unwrap(), debt);
    assert_eq!(
        operator.call(Some("navigation-exact-settle-debt 50")).0,
        200
    );
    assert_eq!(operator.frame().tick, 6);
    assert_eq!(
        native_step(&operator, "navigation-exact-after-debt-01 6 8", true),
        (200, r#"{"ticks":1,"world_tick":7}"#.into())
    );
    let final_frame = operator.frame();
    assert!((final_frame.time_seconds - (28_800.0 + 7.0 * 9.6)).abs() < 1e-8);
    let final_bytes = fs::read(&path).unwrap();
    drop(operator);

    let restarted = Server::start_with(&path, &["--operator-console"]);
    assert_eq!(native_step(&restarted, FIRST, true), first);
    assert_eq!(restarted.frame(), final_frame);
    assert_eq!(fs::read(path).unwrap(), final_bytes);
}

#[test]
fn visible_frame_endpoint_is_bounded_read_only_and_survives_restart() {
    let tmp = Scratch::new();
    let path = tmp.0.join("visible");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .args(["session-init", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(initialized.status.success());
    let saved = fs::read(&path).unwrap();

    let get = |server: &Server, suffix: &str, body: &str, origin: Option<&str>| {
        let address = server.address;
        let mut connection = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        connection.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        let origin = origin.map_or_else(String::new, |value| format!("Origin: {value}\r\n"));
        write!(connection,
            "GET /visible-frame/{suffix} HTTP/1.1\r\nHost: {address}\r\n{origin}Content-Length: {}\r\n\r\n{body}",
            body.len()).unwrap();
        let (header, bytes) = Server::response(connection);
        let status: u16 = header
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (status, header, bytes)
    };

    let published;
    {
        let server = Server::start(&path);
        let full = server.frame();
        let (status, header, bytes) = get(
            &server,
            "2",
            "",
            Some(&format!("http://{}", server.address)),
        );
        assert_eq!(status, 200);
        assert!(header.contains("Content-Type: application/vnd.simumonde.observation-frame"));
        let mut binary = bytes.as_slice();
        let frame = ObservationFrame::read_from(&mut binary).unwrap().unwrap();
        assert!(binary.is_empty());
        assert_eq!(
            (frame.tick, frame.time_seconds),
            (full.tick, full.time_seconds)
        );
        assert_eq!(frame.agents.len(), 2);
        let positions = frame
            .agents
            .iter()
            .map(|agent| agent.id)
            .collect::<Vec<_>>();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(frame.agents.iter().all(|agent| full.agents.contains(agent)));
        assert_eq!(get(&server, "2", "", None).2, bytes);
        published = bytes;
        for invalid in ["", "0", "501", "1/2", "2?limit=1", "+2"] {
            assert_eq!(get(&server, invalid, "", None).0, 400, "{invalid:?}");
        }
        assert_eq!(get(&server, "2", "x", None).0, 400);
        assert_eq!(
            get(&server, "2", "", Some("https://example.invalid")).0,
            400
        );
        assert_eq!(server.frame(), full);
        assert_eq!(fs::read(&path).unwrap(), saved);
    }
    let restarted = Server::start(&path);
    let response = get(&restarted, "2", "", None);
    assert_eq!((response.0, response.2), (200, published));
    assert_eq!(fs::read(&path).unwrap(), saved);
}

#[test]
fn visible_stream_rejects_bad_requests_and_resynchronizes_without_checkpoint_writes() {
    let tmp = Scratch::new();
    let path = tmp.0.join("stream");
    let initialized = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(initialized.status.success());
    let saved = fs::read(&path).unwrap();
    let server = Server::start(&path);
    let origin = format!("http://{}", server.address);
    let (status, full) = server.road("/visible-stream/500", None, &origin);
    assert_eq!(status, 200);
    assert!(full.contains(r#""revision":1"#));
    assert!(full.contains(r#""agents":["#));
    let epoch = full
        .split(r#""epoch":""#)
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(epoch.len(), 32);
    let (status, packet) = server.road(&format!("/visible-stream/500/{epoch}/1"), None, &origin);
    assert_eq!(status, 200);
    // Tiny frames are allowed to use a full packet when it encodes smaller.
    assert!(packet.contains(r#""revision":2"#));
    for route in [
        "/visible-stream/0",
        "/visible-stream/501",
        "/visible-stream/050",
        "/visible-stream/100/xyz/1",
        "/visible-stream/100/00000000000000000000000000000000/9007199254740992",
        "/visible-stream/100/00000000000000000000000000000000/1/extra",
    ] {
        assert_eq!(server.road(route, None, &origin).0, 400);
    }
    assert_eq!(
        server
            .road("/visible-stream/500", None, "http://example.invalid")
            .0,
        400
    );
    let (status, unknown) = server.road(&format!("/visible-stream/499/{epoch}/1"), None, &origin);
    assert_eq!(status, 200);
    assert!(unknown.contains(r#""revision":3"#));
    assert!(unknown.contains(r#""agents":["#));
    assert_eq!(fs::read(path).unwrap(), saved);
}

#[test]
fn renderer_observer_page_is_explicit_and_does_not_replace_operator_console() {
    let tmp = Scratch::new();
    let path = tmp.0.join("renderer");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
            .arg("session-init")
            .arg(&path)
            .output()
            .unwrap()
            .status
            .success()
    );
    let saved = fs::read(&path).unwrap();
    let html = |server: &Server, route: &str| {
        let address = server.address;
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        write!(stream, "GET {route} HTTP/1.1\r\nHost: {address}\r\n\r\n").unwrap();
        let (headers, body) = Server::response(stream);
        let status: u16 = headers
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (status, headers, String::from_utf8(body).unwrap())
    };
    {
        let server = Server::start(&path);
        assert_eq!(html(&server, "/renderer-observer").0, 404);
    }
    {
        let server = Server::start_with(&path, &["--renderer-observer"]);
        let (status, headers, panel) = html(&server, "/renderer-observer");
        assert_eq!(status, 200);
        assert!(headers.contains("Content-Type: text/html; charset=utf-8"));
        assert!(headers.contains("Cache-Control: no-store"));
        assert!(panel.contains("SIMUMONDE · LECTURE SEULE"));
        assert!(panel.contains("'/visible-stream/'"));
        assert!(!panel.contains("setInterval"));
        assert!(!panel.contains("<form"));
        assert_eq!(html(&server, "/console").0, 404);
    }
    {
        let server = Server::start_with(&path, &["--operator-console"]);
        let (code, _, console) = html(&server, "/console");
        assert_eq!(code, 200);
        assert!(console.contains(r#"id="road-map""#));
        assert_eq!(html(&server, "/renderer-observer").0, 200);
    }
    assert_eq!(fs::read(path).unwrap(), saved);
}

#[test]
fn exact_step_receipt_confirms_published_original_after_restart_without_executing() {
    fn send(server: &Server, lookup: bool, body: &str, same_origin: bool) -> (u16, Vec<u8>) {
        let address = server.address;
        let origin = if same_origin {
            format!("http://{address}")
        } else {
            "http://example.invalid".to_owned()
        };
        let (route, media) = if lookup {
            ("exact-step-receipt", "exact-step-receipt")
        } else {
            ("exact-step", "exact-step-command")
        };
        let mut stream = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        stream.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        write!(stream, "POST /{route} HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nContent-Type: application/vnd.simumonde.{media}\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let (head, bytes) = Server::response(stream);
        (
            head.split_ascii_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap(),
            bytes,
        )
    }

    let tmp = Scratch::new();
    let path = tmp.0.join("receipt-checkpoint");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
            .arg("session-init")
            .arg(&path)
            .output()
            .unwrap()
            .status
            .success()
    );
    let initial = fs::read(&path).unwrap();
    let step = "native-verified-receipt-01 0 1";
    let original;
    {
        let server = Server::start_with(&path, &["--operator-console"]);
        assert_eq!(send(&server, true, step, true).0, 404);
        assert_eq!(fs::read(&path).unwrap(), initial);
        assert_eq!(server.frame().tick, 0);
        original = send(&server, false, step, true);
        assert_eq!(original, (200, br#"{"ticks":1,"world_tick":1}"#.to_vec()));
        assert_eq!(send(&server, true, step, true), original);
    }
    let published = fs::read(&path).unwrap();
    let restarted = Server::start_with(&path, &["--operator-console"]);
    assert_eq!(send(&restarted, true, step, false).0, 400);
    assert_eq!(
        send(&restarted, true, "native-verified-receipt-01 0 2", true).0,
        409
    );
    assert_eq!(
        send(&restarted, true, "native-verified-unknown-01 1 1", true).0,
        404
    );
    assert_eq!(send(&restarted, true, step, true), original);
    assert_eq!(restarted.frame().tick, 1);
    assert_eq!(fs::read(&path).unwrap(), published);
    fs::write(&path, b"not a published checkpoint").unwrap();
    assert_eq!(send(&restarted, true, step, true).0, 500);
    assert_eq!(fs::read(path).unwrap(), b"not a published checkpoint");
}

#[test]
fn guarded_slow_step_receipt_remains_read_only_after_live_rate_changes() {
    fn request(server: &Server, lookup: bool, body: &str) -> (u16, Vec<u8>) {
        let address = server.address;
        let (route, media) = if lookup {
            ("exact-step-receipt", "exact-step-receipt")
        } else {
            ("exact-step", "exact-step-command")
        };
        let mut io = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        io.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        write!(io, "POST /{route} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nContent-Type: application/vnd.simumonde.{media}\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let (head, bytes) = Server::response(io);
        (
            head.split_ascii_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap(),
            bytes,
        )
    }

    let tmp = Scratch::new();
    let path = tmp.0.join("slow-published-step");
    let status = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
    const STEP: &str = "native-slow-step-01 0 0.25";
    let original;
    {
        let server = Server::start_with(&path, &["--operator-console"]);
        let origin = format!("http://{}", server.address);
        assert_eq!(
            server
                .road("/speed", Some("native-slow-setting-01 0.25"), &origin)
                .0,
            200
        );
        let before = fs::read(&path).unwrap();
        assert_eq!(request(&server, false, "native-slow-step-01 0 0.5").0, 409);
        assert_eq!(request(&server, true, STEP).0, 404);
        assert_eq!(fs::read(&path).unwrap(), before);
        original = request(&server, false, STEP);
        assert_eq!(original, (200, br#"{"ticks":1,"world_tick":1}"#.to_vec()));
        assert!((server.frame().time_seconds - 28_800.3).abs() < 1e-8);
        assert_eq!(
            server
                .road("/speed", Some("native-slow-setting-02 0.5"), &origin)
                .0,
            200
        );
    }
    let published = fs::read(&path).unwrap();
    let restarted = Server::start_with(&path, &["--operator-console"]);
    assert_eq!(request(&restarted, true, STEP), original);
    assert_eq!(
        request(&restarted, true, "native-slow-step-01 0 0.5").0,
        409
    );
    assert_eq!(restarted.frame().tick, 1);
    assert_eq!(fs::read(path).unwrap(), published);
}

#[test]
fn bounded_headless_commands_reject_oversized_declarations_before_reading() {
    fn post(server: &Server, route: &str, media: &str, n: usize, body: &str) -> (u16, Vec<u8>) {
        let address = server.address;
        let mut io = TcpStream::connect_timeout(&address, TEST_IO_TIMEOUT).unwrap();
        io.set_read_timeout(Some(TEST_IO_TIMEOUT)).unwrap();
        write!(io, "POST /{route} HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\nContent-Type: application/vnd.simumonde.{media}\r\nContent-Length: {n}\r\n\r\n{body}").unwrap();
        let (head, bytes) = Server::response(io);
        (
            head.split_ascii_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap(),
            bytes,
        )
    }

    let tmp = Scratch::new();
    let path = tmp.0.join("bounded-commands");
    let status = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("session-init")
        .arg(&path)
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
    let server = Server::start_with(&path, &["--operator-console"]);
    let initial = fs::read(&path).unwrap();
    for (route, media) in [
        ("speed", "speed-command"),
        ("exact-step", "exact-step-command"),
        ("exact-step-receipt", "exact-step-receipt"),
    ] {
        assert_eq!(
            post(&server, route, media, 257, ""),
            (413, br#"{"error":"too_large"}"#.to_vec())
        );
        assert_eq!(post(&server, route, media, 0, "").0, 400);
    }
    assert_eq!(fs::read(&path).unwrap(), initial);
    let command = format!("{:<256}", "bounded-speed-01 0.25");
    assert_eq!(command.len(), 256);
    assert_eq!(
        post(&server, "speed", "speed-command", 256, &command),
        (200, br#"{"speed":0.25}"#.to_vec())
    );
    assert_eq!(server.frame().tick, 0);
}

#[cfg(feature = "economy")]
#[test]
fn farm_mod_preview_uses_native_population_without_installing_or_writing() {
    let tmp = Scratch::new();
    let path = tmp.0.join("farm-mod-preview");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
            .arg("session-init")
            .arg(&path)
            .args(["--population", "250"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let initial = fs::read(&path).unwrap();
    {
        let server = Server::start_with(&path, &["--population", "250"]);
        let origin = format!("http://{}", server.address);
        assert_eq!(server.road("/farm-yield-preview/1.5", None, &origin).0, 404);
    }
    let server = Server::start_with(&path, &["--population", "250", "--farm-mod-preview"]);
    let local = format!("http://{}", server.address);
    let response = server.road("/farm-yield-preview/1.5", None, &local);
    assert_eq!(response, (
        200,
        r#"{"mode":"detached-periodic-preview","population":250,"world_tick":0,"farmers":71,"factor":1.5,"baseline":2,"preview":3}"#.to_owned()
    ));
    for rejected in [
        "0.49",
        "2.1",
        "1.5/2",
        "NaN",
        "1.5?factor=2",
        "1.00.1",
        "00.5",
        "2.",
    ] {
        assert_eq!(
            server
                .road(&format!("/farm-yield-preview/{rejected}"), None, &local)
                .0,
            400
        );
    }
    assert_eq!(
        server
            .road("/farm-yield-preview/1.5", None, "http://example.invalid")
            .0,
        400
    );
    assert_eq!(server.frame().tick, 0);
    assert_eq!(fs::read(path).unwrap(), initial);
}

#[test]
fn navigation_rejects_busy_and_stale_writes_then_replays_after_reopen() {
    use simumonde_core::command_checkpoint::CheckpointWriter;
    let dir = Scratch::new();
    let path = dir.0.join("coordinated-navigation");
    let run = |operation: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
            .arg(operation)
            .arg(&path)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(run("session-init", &[]).status.success());
    let server = Server::start(&path);
    let origin = format!("http://{}", server.address);
    let original = fs::read(&path).unwrap();
    let lease = CheckpointWriter::acquire(&path).unwrap();
    let first = server.road("/speed", Some("busy-attempt-01 4"), &origin);
    assert_eq!(first, (409, r#"{"error":"checkpoint writer busy"}"#.into()));
    assert_eq!(fs::read(&path).unwrap(), original);
    drop(lease);

    let out = run("session-speed", &["other-receipt-01", "2"]);
    assert!(out.status.success(), "{out:?}");
    let committed = fs::read(&path).unwrap();
    assert_ne!(original, committed);
    let stale = server.road("/speed", Some("stale-attempt-01 8"), &origin);
    assert_eq!(
        stale,
        (
            409,
            r#"{"error":"checkpoint changed; reopen before writing"}"#.into()
        )
    );
    assert_eq!(fs::read(&path).unwrap(), committed);
    drop(server);

    let server = Server::start(&path);
    let origin = format!("http://{}", server.address);
    assert_eq!(
        server.road("/speed", Some("other-receipt-01 2"), &origin),
        (200, r#"{"speed":2}"#.into())
    );
    assert_eq!(fs::read(&path).unwrap(), committed);
    assert_eq!(
        server.road("/speed", Some("stale-attempt-01 8"), &origin),
        (200, r#"{"speed":8}"#.into())
    );
}
