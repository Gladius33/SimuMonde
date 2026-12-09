use simumonde_core::observation_history::ObservationReplica;
use simumonde_core::render_frame::{ObservationFrame, ObservedAgent};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-observer"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn seed(dir: &Path, path: &str, x: f32) {
    let frame = ObservationFrame {
        tick: 40,
        time_seconds: 10.0,
        agents: (1..=4)
            .map(|id| ObservedAgent {
                id,
                x: if id == 2 { x } else { id as f32 },
                y: 1.0,
                moving: false,
                at_goal: false,
            })
            .collect(),
    };
    frame
        .write_to(fs::File::create(dir.join(path)).unwrap())
        .unwrap();
}

#[test]
fn separate_observer_processes_resume_without_touching_source_files() {
    let d = std::env::temp_dir().join(format!(
        "simumonde-observer-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&d).unwrap();
    let test = std::panic::catch_unwind(|| {
        for (name, x) in [("before", 2.), ("after", 96.), ("other", 85.)] {
            seed(&d, name, x);
        }
        for (source, archive, tail) in [
            ("before", "start", false),
            ("before", "updates", true),
            ("other", "fork", true),
        ] {
            let mut args = vec!["archive", "9", "4", "2", "30", source];
            if tail {
                args.extend(["42", "after"]);
            }
            let o = run(&d, &args);
            assert!(o.status.success(), "{:?}", o.stderr);
            fs::write(d.join(archive), o.stdout).unwrap();
        }
        let o = run(&d, &["resume", "start"]);
        assert!(o.status.success());
        fs::write(d.join("replica"), &o.stdout).unwrap();
        let initial_receiver = o.stdout;
        let initial_history = fs::read(d.join("updates")).unwrap();
        let o = run(&d, &["resume", "updates", "replica"]);
        assert!(o.status.success());
        assert_eq!(String::from_utf8_lossy(&o.stderr).trim(), "Sparse");
        let replica = ObservationReplica::read_snapshot(o.stdout.as_slice()).unwrap();
        let (cursor, frame) = replica.current().unwrap();
        assert_eq!(
            (cursor.revision, frame.tick, frame.agents[1].x),
            (42, 40, 96.)
        );
        assert_eq!(o.stdout, run(&d, &["resume", "updates"]).stdout);
        let rejected = run(&d, &["resume", "fork", "replica"]);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("BadBase"));
        let checked = run(&d, &["check-resume", "updates", "replica"]);
        assert!(checked.status.success());
        assert_eq!(
            String::from_utf8_lossy(&checked.stdout).trim(),
            "simumonde-observer-retained-v1 Sparse epoch=9 revision=42 tick=40",
        );
        let expired = run(&d, &["archive", "9", "4", "1", "42", "after"]);
        assert!(expired.status.success());
        fs::write(d.join("expired"), &expired.stdout).unwrap();
        let fallback = run(&d, &["resume", "expired", "replica"]);
        assert!(fallback.status.success());
        let denied = run(&d, &["check-resume", "expired", "replica"]);
        assert!(!denied.status.success());
        assert!(denied.stdout.is_empty());
        assert!(String::from_utf8_lossy(&denied.stderr).contains("UnretainedBase"));
        let installed = run(&d, &["resume-new", "updates", "replica", "replacement"]);
        assert!(installed.status.success());
        assert!(installed.stdout.is_empty());
        assert_eq!(fs::read(d.join("replacement")).unwrap(), o.stdout);
        for destination in ["updates", "replica", "replacement"] {
            let denied = run(&d, &["resume-new", "updates", "replica", destination]);
            assert!(!denied.status.success());
            assert!(denied.stdout.is_empty());
        }
        let denied = run(&d, &["resume-new", "expired", "replica", "absent"]);
        assert!(!denied.status.success());
        assert!(!d.join("absent").exists());
        assert!(fs::read_dir(&d).unwrap().all(|e| {
            !e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".simumonde-stage-")
        }));
        assert_eq!(initial_receiver, fs::read(d.join("replica")).unwrap());
        assert_eq!(initial_history, fs::read(d.join("updates")).unwrap());
    });
    let _ = fs::remove_dir_all(&d);
    if let Err(failure) = test {
        std::panic::resume_unwind(failure);
    }
}

#[test]
fn append_clocked_observer_batch_refuses_mixed_or_repeated_revisions_without_output() {
    use simumonde_core::render_frame::ClockedObservation;
    let d = std::env::temp_dir().join(format!(
        "simumonde-clocked-observer-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&d).unwrap();
    let test = std::panic::catch_unwind(|| {
        for (name, phase_id, revision) in [("initial", 18, 0), ("next", 18, 1), ("other", 19, 2)] {
            ClockedObservation {
                phase_id,
                revision,
                frame: ObservationFrame {
                    tick: 1,
                    time_seconds: 1.0,
                    agents: Vec::new(),
                },
            }
            .write_to(fs::File::create(d.join(name)).unwrap())
            .unwrap();
        }
        let start = run(&d, &["archive-clocked", "4", "18", "5", "2", "initial"]);
        assert!(start.status.success());
        fs::write(d.join("archive"), &start.stdout).unwrap();
        let appended = run(&d, &["append-clocked", "4", "18", "archive", "next"]);
        assert!(appended.status.success());
        let complete = run(
            &d,
            &["archive-clocked", "4", "18", "5", "2", "initial", "next"],
        );
        assert_eq!(appended.stdout, complete.stdout);
        for args in [
            vec!["append-clocked", "4", "18", "archive", "next", "other"],
            vec!["append-clocked", "4", "18", "archive", "next", "initial"],
            vec!["append-clocked", "5", "18", "archive", "next"],
        ] {
            let rejected = run(&d, &args);
            assert!(!rejected.status.success());
            assert!(rejected.stdout.is_empty());
        }
        assert_eq!(fs::read(d.join("archive")).unwrap(), start.stdout);
    });
    let _ = fs::remove_dir_all(&d);
    if let Err(failure) = test {
        std::panic::resume_unwind(failure);
    }
}

#[test]
fn verify_retained_observer_rejects_different_same_cursor_frames_and_trailing_bytes() {
    let dir = std::env::temp_dir().join(format!(
        "simumonde-verify-observer-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let test = std::panic::catch_unwind(|| {
        for (f, x) in [("initial", 2.), ("expected", 10.), ("different", 11.)] {
            seed(&dir, f, x);
        }
        let base = run(&dir, &["archive", "9", "4", "2", "30", "initial"]);
        assert!(base.status.success());
        fs::write(dir.join("started"), base.stdout).unwrap();
        let receiver = run(&dir, &["resume", "started"]);
        assert!(receiver.status.success());
        fs::write(dir.join("baseline"), receiver.stdout).unwrap();
        for (tail, archive, candidate) in [
            ("expected", "authority", "good"),
            ("different", "other", "bad"),
        ] {
            let a = run(
                &dir,
                &["archive", "9", "4", "2", "30", "initial", "42", tail],
            );
            assert!(a.status.success());
            fs::write(dir.join(archive), a.stdout).unwrap();
            assert!(
                run(&dir, &["resume-new", archive, "baseline", candidate])
                    .status
                    .success()
            );
        }
        let verified = run(&dir, &["verify-resume", "authority", "baseline", "good"]);
        assert!(verified.status.success());
        assert_eq!(
            String::from_utf8_lossy(&verified.stdout).trim(),
            "simumonde-observer-retained-v1 exact"
        );
        let mut trailing = fs::read(dir.join("good")).unwrap();
        trailing.push(0);
        fs::write(dir.join("trailing"), &trailing).unwrap();
        let old = fs::read(dir.join("bad")).unwrap();
        for suspect in ["bad", "trailing", "baseline"] {
            let denied = run(&dir, &["verify-resume", "authority", "baseline", suspect]);
            assert!(!denied.status.success());
            assert!(denied.stdout.is_empty());
            assert!(String::from_utf8_lossy(&denied.stderr).contains("candidate bytes differ"));
        }
        assert_eq!(fs::read(dir.join("bad")).unwrap(), old);
        assert_eq!(fs::read(dir.join("trailing")).unwrap(), trailing);
    });
    let _ = fs::remove_dir_all(&dir);
    if let Err(failure) = test {
        std::panic::resume_unwind(failure);
    }
}
