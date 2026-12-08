//! Single-command cross-transport release acceptance, fixture date 2026-12-03.
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-release-{}-{}",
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

struct Tools {
    clock: PathBuf,
    server: PathBuf,
    client: PathBuf,
}

impl Tools {
    fn new() -> Self {
        let directory = std::env::var_os("SIMUMONDE_CLOCK_BIN_DIR");
        let binary = |name: &str, built: &str| {
            directory.as_ref().map_or_else(
                || PathBuf::from(built),
                |dir| PathBuf::from(dir).join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
            )
        };
        Self {
            clock: binary("simumonde-clock", env!("CARGO_BIN_EXE_simumonde-clock")),
            server: binary(
                "simumonde-clock-http",
                env!("CARGO_BIN_EXE_simumonde-clock-http"),
            ),
            client: binary(
                "simumonde-clock-client",
                env!("CARGO_BIN_EXE_simumonde-clock-client"),
            ),
        }
    }
}

struct Server {
    process: Child,
    port: String,
}

impl Server {
    fn start(binary: &Path, checkpoint: &Path) -> Self {
        let process = Command::new(binary)
            .arg(checkpoint)
            .arg("0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start loopback server");
        let mut server = Self {
            process,
            port: String::new(),
        };
        let stdout = server.process.stdout.take().unwrap();
        let (send, receive) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut line = String::new();
            if BufReader::new(stdout).read_line(&mut line).is_ok() {
                let _ = send.send(line);
            }
        });
        let address: SocketAddr = receive
            .recv_timeout(Duration::from_secs(8))
            .expect("server readiness deadline")
            .trim()
            .parse()
            .expect("loopback server address");
        assert_eq!(address.ip(), Ipv4Addr::LOCALHOST);
        server.port = address.port().to_string();
        server
    }

    fn client(&self, binary: &Path, action: &str, args: &[&str]) -> Output {
        Command::new(binary)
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

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn run_script(clock: &Path, checkpoint: &Path, script: &[u8]) -> Output {
    let mut pipe = Command::new(clock)
        .arg("script")
        .arg(checkpoint)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let wrote = pipe.stdin.take().unwrap().write_all(script);
    let output = pipe.wait_with_output().unwrap();
    wrote.expect("write clock scenario");
    output
}

#[test]
fn accepts_release_clock_across_cli_and_loopback() {
    const ADVANCE: &str = "2026-12-03-first1";
    const PAUSE: &str = "2026-12-03-pause1";
    const RESUME: &str = "2026-12-03-final1";
    let root = Scratch::new();
    let path = root.0.join("clock release state");
    let tools = Tools::new();

    let init = stdout(
        Command::new(&tools.clock)
            .arg("init")
            .arg(&path)
            .output()
            .unwrap(),
    );
    assert!(init.contains(r#""ticks":0"#));
    let input = format!("advance {ADVANCE} 650\npause {PAUSE} 30000\n");
    let local = stdout(run_script(&tools.clock, &path, input.as_bytes()));
    assert_eq!(
        local.lines().collect::<Vec<_>>(),
        [
            r#"{"line":1,"mode":"advance","outcome":"applied","ticks":4}"#,
            r#"{"line":2,"mode":"pause","outcome":"applied","ticks":0}"#,
        ]
    );

    let snap = fs::read(&path).unwrap();
    let resume_reply;
    {
        let server = Server::start(&tools.server, &path);
        let remote = stdout(server.client(&tools.client, "status", &[]));
        assert!(remote.contains(r#""ticks":4,"last_batch":0,"debt_ms":250"#));
        assert_eq!(
            stdout(server.client(&tools.client, "advance", &[ADVANCE, "650.00"])),
            r#"{"ticks":4}"#
        );
        assert_eq!(
            stdout(server.client(&tools.client, "pause", &[PAUSE, "3e4"])),
            r#"{"ticks":0}"#
        );
        assert_eq!(fs::read(&path).unwrap(), snap);
        resume_reply = stdout(server.client(&tools.client, "advance", &[RESUME, "50"]));
        assert_eq!(resume_reply, r#"{"ticks":3}"#);
    }
    let committed = fs::read(&path).unwrap();
    {
        let restarted = Server::start(&tools.server, &path);
        assert_eq!(
            stdout(restarted.client(&tools.client, "advance", &[RESUME, "50"])),
            resume_reply
        );
        let conflict = restarted.client(&tools.client, "pause", &[RESUME, "50"]);
        assert!(!conflict.status.success() && conflict.stdout.is_empty());
        assert!(
            String::from_utf8(conflict.stderr)
                .unwrap()
                .contains("HTTP 409")
        );
        assert_eq!(fs::read(&path).unwrap(), committed);
    }

    let read = stdout(
        Command::new(&tools.clock)
            .arg("status")
            .arg(&path)
            .output()
            .unwrap(),
    );
    assert!(read.contains(r#""ticks":7,"last_batch":3,"debt_ms":0,"dropped_ms":0"#));
    let replay = format!("{input}advance {RESUME} 50\n");
    let replay = stdout(run_script(&tools.clock, &path, replay.as_bytes()));
    assert_eq!(replay.matches(r#""outcome":"replayed""#).count(), 3);
    assert_eq!(fs::read(&path).unwrap(), committed);
    // The persistent lease file is not a second checkpoint or a staging file.
    let mut names: Vec<_> = fs::read_dir(&root.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, [".simumonde-writer-lock", "clock release state"]);
    let lease = fs::symlink_metadata(root.0.join(".simumonde-writer-lock")).unwrap();
    assert!(lease.is_file() && lease.len() == 0);
}
