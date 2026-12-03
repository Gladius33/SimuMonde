#![cfg(feature = "navigation")]

use std::process::{Command, Output};

fn demo(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .args(args)
        .output()
        .unwrap()
}

fn successful(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn executable_trajectory_moves_an_agent_out_of_home_and_restores_mid_trip() {
    let output = successful(demo(&["run", "24"]));
    assert_eq!(output, successful(demo(&["resume", "24", "8"])));
    let mut lines = output.lines();
    assert_eq!(
        lines.next().unwrap(),
        "tick\tsim_time_s\tagent_0_x\tagent_0_y\tmoving\tat_goal\thome_occupants"
    );
    let rows: Vec<_> = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect();
    assert_eq!(rows.len(), 25);
    for (tick, fields) in rows.iter().enumerate() {
        assert_eq!(fields.len(), 7);
        assert_eq!(fields[0].parse::<usize>().unwrap(), tick);
        assert_eq!(
            fields[1].parse::<f64>().unwrap(),
            28_800.0 + tick as f64 * 1.5
        );
    }
    let initial = rows[0][2].parse::<f32>().unwrap();
    let middle = rows[8][2].parse::<f32>().unwrap();
    let final_x = rows[24][2].parse::<f32>().unwrap();
    assert_eq!(rows[0][6], "1");
    assert_eq!(&rows[8][4..], ["true", "false", "0"]);
    assert_eq!(&rows[24][4..], ["false", "true", "0"]);
    assert!(initial < middle && middle < final_x);
    assert!((final_x - initial - 30.0).abs() < 0.001);
    assert_eq!(rows[0][3], rows[24][3]);
}

#[test]
fn invalid_split_or_tick_bound_never_emit_a_partial_trajectory() {
    for args in [
        vec!["run", "0"],
        vec!["run", "1001"],
        vec!["resume", "24", "24"],
    ] {
        let output = demo(&args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-mobility-cli-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn saved_and_restarted_processes_emit_the_same_joined_trace_as_an_uninterrupted_run() {
    let dir = Scratch::new();
    let path = dir.0.join("mid trip.nav");
    let path = path.to_str().unwrap();
    let first = successful(demo(&["save", path, "8"]));
    let checkpoint = std::fs::read(path).unwrap();
    let second = successful(demo(&["resume-file", path, "16"]));
    assert!(second.starts_with("9\t"));
    assert_eq!(format!("{first}{second}"), successful(demo(&["run", "24"])));
    assert_eq!(std::fs::read(path).unwrap(), checkpoint);
}

#[test]
fn invalid_checkpoints_and_failed_save_report_errors_without_trajectory() {
    let dir = Scratch::new();
    let path = dir.0.join("invalid.nav");
    let path = path.to_str().unwrap();
    for existing in [false, true] {
        if existing {
            std::fs::write(path, b"not navigation").unwrap();
        }
        let output = demo(&["resume-file", path, "16"]);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("cannot resume navigation checkpoint")
        );
    }
    assert_eq!(std::fs::read(path).unwrap(), b"not navigation");
    let failed = demo(&["save", dir.0.to_str().unwrap(), "8"]);
    assert!(!failed.status.success());
    assert!(failed.stdout.is_empty());
    assert!(
        String::from_utf8(failed.stderr)
            .unwrap()
            .contains("cannot save navigation checkpoint")
    );
}

fn session_first_x(status: &str) -> f32 {
    status
        .split_once(r#""agents":[{"id":1,"x":"#)
        .unwrap()
        .1
        .split(',')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn separate_session_commands_move_the_world_once_and_preserve_replay_receipts() {
    const KEY: &str = "navigation-tick-01";
    let dir = Scratch::new();
    let path = dir.0.join("transactional navigation");
    let path = path.to_str().unwrap();
    let before = successful(demo(&["session-init", path]));
    assert!(before.contains(r#"{"tick":0,"sim_time_s":28800,"debt_ms":0,"agents":["#));
    let x = session_first_x(&before);
    let advance = successful(demo(&["session-advance", path, KEY, "650"]));
    assert_eq!(
        advance.trim_end(),
        r#"{"outcome":"applied","ticks":4,"world_tick":4}"#
    );
    let committed = std::fs::read(path).unwrap();
    let moved = successful(demo(&["session-status", path]));
    assert!(moved.contains(r#"{"tick":4,"sim_time_s":"#));
    assert!(moved.contains(r#""debt_ms":250,"#));
    assert!(session_first_x(&moved) > x);

    let replay = successful(demo(&["session-advance", path, KEY, "0650"]));
    assert_eq!(
        replay.trim_end(),
        r#"{"outcome":"replayed","ticks":4,"world_tick":4}"#
    );
    let conflict = demo(&["session-advance", path, KEY, "651"]);
    assert!(!conflict.status.success() && conflict.stdout.is_empty());
    assert!(
        String::from_utf8(conflict.stderr)
            .unwrap()
            .contains("ConflictingPayload")
    );
    let invalid = demo(&["session-advance", path, "navigation-tick-02", "1001"]);
    assert!(!invalid.status.success() && invalid.stdout.is_empty());
    let duplicate_init = demo(&["session-init", path]);
    assert!(!duplicate_init.status.success() && duplicate_init.stdout.is_empty());
    assert_eq!(successful(demo(&["session-status", path])), moved);
    assert_eq!(std::fs::read(path).unwrap(), committed);

    let second = successful(demo(&["session-advance", path, "navigation-tick-02", "50"]));
    assert_eq!(
        second.trim_end(),
        r#"{"outcome":"applied","ticks":3,"world_tick":7}"#
    );
    let final_state = successful(demo(&["session-status", path]));
    assert!(final_state.contains(r#"{"tick":7,"sim_time_s":"#));
    assert!(final_state.contains(r#""debt_ms":0,"#));
    assert!(session_first_x(&final_state) > session_first_x(&moved));
}
