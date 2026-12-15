#![cfg(feature = "navigation")]

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

static UNIQUE: AtomicU64 = AtomicU64::new(0);
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        for _ in 0..128 {
            let seq = UNIQUE.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-neutral-admission-map-{}-{seq}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("could not create fixture directory: {e}"),
            }
        }
        panic!("no available fixture directory");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cli(verb: &str, file: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-admission-map"))
        .arg(verb)
        .arg(file)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn run(verb: &str, file: &Path, args: &[&str], input: &[u8]) -> String {
    let output = cli(verb, file, args, input);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn seed(file: &Path, now: u32, appended_waiting: &str) -> String {
    let input = format!(
        "SM-NEUTRAL-ADMISSION-MAP-V1\ntime\t{now}\nplace\t0\t10\t10\t10\t10\t1\t1\nplace\t1\t40\t10\t10\t10\t1\t1\nresident\t0\t15\t15\nresident\t1\t0\t15\nresident\t2\t30\t15\nresident\t3\t0\t25\nresident\t4\t45\t15\n{appended_waiting}"
    );
    run("seed", file, &[], input.as_bytes())
}

fn row(label: &str, output: &str) -> String {
    let mut queued = Vec::new();
    let mut waits = Vec::new();
    let mut previous = None;
    let mut allowed = "-";
    for line in output.lines() {
        if let Some(flag) = line.strip_prefix("movement\t") {
            allowed = flag;
        }
        if let Some(rest) = line.strip_prefix("wait\t") {
            let place = rest.split_once('\t').unwrap().0;
            if previous != Some(place) {
                queued.push(place);
                previous = Some(place);
            }
            waits.push(rest.replace('\t', ":"));
        }
    }
    let join = |xs: &[&str]| {
        if xs.is_empty() {
            "-".to_owned()
        } else {
            xs.join(",")
        }
    };
    format!(
        "{label}\t{}\t{}\t{allowed}\n",
        join(&queued),
        join(&waits.iter().map(String::as_str).collect::<Vec<_>>())
    )
}

#[test]
fn neutral_map_and_clocked_owner_refuse_busy_shared_directory_before_publication() {
    use simumonde_core::command_checkpoint::CheckpointWriter;
    let scratch = Scratch::new();
    let bare = scratch.0.join("admission.bin");
    let clocked = scratch.0.join("clocked.bin");
    seed(&bare, 1, "");
    run(
        "clock-seed",
        &bare,
        &[clocked.to_str().unwrap(), "1000"],
        b"",
    );
    let original = fs::read(&bare).unwrap();
    let original_clock = fs::read(&clocked).unwrap();
    let lease = CheckpointWriter::acquire(&bare).unwrap();
    let command = ["guard-map-command-01", "0", "1000", "running"];
    for (verb, path, args) in [
        ("set-limit", &bare, &["0", "0"][..]),
        ("attempt", &bare, &["1", "10", "15", "1"][..]),
        ("cancel", &bare, &["1", "1"][..]),
        ("prune", &bare, &["1", "5"][..]),
        ("clock-advance", &clocked, &command[..]),
    ] {
        let denied = cli(verb, path, args, b"");
        assert!(
            !denied.status.success() && denied.stdout.is_empty(),
            "{verb}"
        );
        assert!(
            String::from_utf8_lossy(&denied.stderr).contains("WriterBusy"),
            "{verb}: {:?}",
            denied.stderr
        );
    }
    assert!(run("status", &bare, &[], b"").contains("load\t0\t1\t1\t0"));
    assert!(run("clock-status", &clocked, &[], b"").contains("clock\t0\t0\t0"));
    assert_eq!(fs::read(&bare).unwrap(), original);
    assert_eq!(fs::read(&clocked).unwrap(), original_clock);
    drop(lease);

    assert!(run("set-limit", &bare, &["0", "0"], b"").contains("load\t0\t0\t1\t1"));
    let closed = fs::read(&bare).unwrap();
    assert_ne!(closed, original);
    let response = run("clock-advance", &clocked, &command, b"");
    assert!(response.contains("load\t0\t1\t1\t0"));
    let advanced = fs::read(&clocked).unwrap();
    assert_ne!(advanced, original_clock);
    assert!(run("clock-advance", &clocked, &command, b"").contains("replayed"));
    assert_eq!(fs::read(&clocked).unwrap(), advanced);
    assert_eq!(fs::read(&bare).unwrap(), closed);
}

#[test]
fn archived_case_175_multivenue_index_and_expiry_match_across_processes() {
    let work = Scratch::new();
    let first = work.0.join("first.bin");
    let restored = work.0.join("restored.bin");
    seed(&first, 0, "");
    let first_wait = run("attempt", &first, &["1", "15", "15", "1"], b"");
    assert!(first_wait.contains("movement\t0\n"));
    let second_wait = run("attempt", &first, &["2", "45", "15", "2"], b"");
    let mut observed = "event\tqueued_places\twait_rows\tallowed\n".to_owned();
    observed.push_str(&row("two-waits", &second_wait));
    let after_expiry = run("prune", &first, &["3602", "3600"], b"");
    assert!(after_expiry.contains("expired\t0\t1\n"));
    observed.push_str(&row("expired-first", &after_expiry));

    seed(&restored, 3602, "wait\t0\t3\t2\t2\nwait\t1\t2\t2\t2\n");
    let before = fs::read(&restored).unwrap();
    let opened = run("status", &restored, &[], b"");
    assert_eq!(fs::read(&restored).unwrap(), before);
    observed.push_str(&row("restored", &opened));
    let refused = cli("set-limit", &restored, &["2", "0"], b"");
    assert!(!refused.status.success() && refused.stdout.is_empty());
    assert_eq!(fs::read(&restored).unwrap(), before);
    let after_close = run("set-limit", &restored, &["0", "0"], b"");
    assert!(after_close.contains("load\t0\t0\t1\t1\t0\n"));
    observed.push_str(&row("closed-first", &after_close));
    let after_exit = run("attempt", &restored, &["4", "60", "15", "3602"], b"");
    observed.push_str(&row("last-occupant-left", &after_exit));
    let after_admission = run("attempt", &restored, &["2", "45", "15", "3602"], b"");
    assert!(after_admission.contains("resident\t2\t45\t15\n"));
    observed.push_str(&row("last-request-admitted", &after_admission));
    assert_eq!(
        observed,
        include_str!("../../../fixtures/legacy-neutral-admission-case-175-v0.4.126.tsv")
    );

    let before = fs::read(&restored).unwrap();
    assert!(!cli("seed", &restored, &[], b"invalid").status.success());
    assert_eq!(fs::read(&restored).unwrap(), before);
    let mut corrupt = before;
    corrupt[21] ^= 0x40;
    let bad = work.0.join("corrupt.bin");
    fs::write(&bad, &corrupt).unwrap();
    let refused = cli("cancel", &bad, &["2", "3602"], b"");
    assert!(!refused.status.success() && refused.stdout.is_empty());
    assert_eq!(fs::read(&bad).unwrap(), corrupt);
}

#[test]
fn neutral_map_typed_recovery_and_backup_do_not_promote_or_clobber() {
    let dir = Scratch::new();
    let source = dir.0.join("source");
    let other = dir.0.join("other");
    let stage = dir.0.join(".simumonde-stage-171-0");
    let missing = dir.0.join("missing");
    let absent = dir.0.join(".simumonde-stage-172-0");
    seed(&source, 1, "wait\t0\t1\t1\t1\nwait\t1\t2\t1\t1\n");
    let raw = fs::read(&source).unwrap();

    let check = |path: &Path, candidate: &Path| {
        run("recovery-check", path, &[candidate.to_str().unwrap()], b"")
    };
    fs::write(&stage, &raw[..12]).unwrap();
    assert!(
        check(&source, &stage).ends_with("committed\tvalid-state\nstaging\tinvalid-envelope\n")
    );
    assert_eq!(fs::read(&stage).unwrap(), &raw[..12]);
    fs::write(&stage, &raw).unwrap();
    assert!(check(&missing, &stage).ends_with("committed\tmissing\nstaging\tvalid-state\n"));
    assert!(!missing.exists());
    assert_eq!(fs::read(&stage).unwrap(), raw);
    assert!(check(&source, &absent).ends_with("committed\tvalid-state\nstaging\tmissing\n"));

    simumonde_core::command_checkpoint::save(
        &stage,
        b"foreign payload in a valid CRC envelope",
        &simumonde_core::command_receipts::CommandReceipts::default(),
    )
    .unwrap();
    let foreign = fs::read(&stage).unwrap();
    assert!(check(&source, &stage).ends_with("committed\tvalid-state\nstaging\trejected-state\n"));
    assert_eq!(fs::read(&stage).unwrap(), foreign);
    assert!(
        !cli("backup", &stage, &[missing.to_str().unwrap()], b"")
            .status
            .success()
    );
    assert!(!missing.exists());
    assert!(
        !cli("recovery-check", &source, &[other.to_str().unwrap()], b"")
            .status
            .success()
    );

    let copied = run("backup", &source, &[other.to_str().unwrap()], b"");
    assert!(copied.ends_with("copied\t1\n"));
    assert_eq!(fs::read(&other).unwrap(), raw);
    assert!(
        !cli("backup", &source, &[other.to_str().unwrap()], b"")
            .status
            .success()
    );
    assert!(run("compare", &source, &[other.to_str().unwrap()], b"").ends_with("exact\t1\n"));
    run("set-limit", &other, &["0", "0"], b"");
    assert!(run("compare", &source, &[other.to_str().unwrap()], b"").ends_with("exact\t0\n"));
    assert_eq!(fs::read(&source).unwrap(), raw);
}

#[test]
fn clock_and_two_admission_queues_expire_together_across_native_reopens() {
    let dir = Scratch::new();
    let source = dir.0.join("source");
    let left = dir.0.join("left");
    let right = dir.0.join("right");
    seed(&source, 3, "wait\t0\t1\t2\t2\nwait\t1\t2\t3\t3\n");
    let raw_source = fs::read(&source).unwrap();
    for target in [&left, &right] {
        let start = run("clock-seed", &source, &[target.to_str().unwrap(), "2"], b"");
        assert!(start.contains("clock\t0\t0\t0\t2\n"));
        assert!(start.contains("wait\t0\t1\t2\t2\n"));
        assert!(start.contains("wait\t1\t2\t3\t3\n"));
    }
    assert_eq!(fs::read(&left).unwrap(), fs::read(&right).unwrap());
    assert_eq!(fs::read(&source).unwrap(), raw_source);
    let begun = fs::read(&left).unwrap();
    assert!(
        !cli("clock-seed", &source, &[left.to_str().unwrap(), "2"], b"")
            .status
            .success()
    );
    assert_eq!(fs::read(&left).unwrap(), begun);

    let apply = |file: &Path, key, revision, interval, mode| {
        run("clock-advance", file, &[key, revision, interval, mode], b"")
    };
    let first = apply(&left, "neutral-clock-001", "0", "1500", "running");
    assert!(first.contains("receipt\tapplied\t1\t1\t1\n"));
    assert!(first.contains("clock\t1\t1\t500\t2\n"));
    assert!(first.contains("wait\t0\t1\t2\t2\n")); // Exactly its TTL.
    let paused = apply(&left, "neutral-clock-002", "1", "4000", "paused");
    assert!(paused.contains("receipt\tapplied\t2\t1\t0\n"));
    assert!(paused.contains("clock\t2\t1\t500\t2\n"));
    let immutable = fs::read(&left).unwrap();
    let replayed = apply(&left, "neutral-clock-001", "0", "1500", "running");
    assert!(replayed.contains("receipt\treplayed\t1\t1\t1\n"));
    assert!(replayed.contains("clock\t2\t1\t500\t2\n"));
    for invalid in [
        ["neutral-clock-001", "0", "1501", "running"],
        ["neutral-clock-003", "1", "500", "running"],
        ["neutral-clock-003", "2", "4001", "running"],
    ] {
        let reply = cli("clock-advance", &left, &invalid, b"");
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert_eq!(fs::read(&left).unwrap(), immutable);
    }
    let one = apply(&left, "neutral-clock-003", "2", "500", "running");
    assert!(one.contains("clock\t3\t2\t0\t2\n"));
    assert!(!one.contains("wait\t0\t"));
    assert!(one.contains("wait\t1\t2\t3\t3\n"));
    let two = apply(&left, "neutral-clock-004", "3", "1000", "running");
    assert!(two.contains("clock\t4\t3\t0\t2\n"));
    assert!(!two.contains("wait\t"));
    assert!(two.contains("time\t6\n"));
    for (key, rev, interval, mode) in [
        ("neutral-clock-001", "0", "1500", "running"),
        ("neutral-clock-002", "1", "4000", "paused"),
        ("neutral-clock-003", "2", "500", "running"),
        ("neutral-clock-004", "3", "1000", "running"),
    ] {
        apply(&right, key, rev, interval, mode);
    }
    assert_eq!(fs::read(&left).unwrap(), fs::read(&right).unwrap());
    assert_eq!(fs::read(&source).unwrap(), raw_source);
    assert!(!cli("status", &left, &[], b"").status.success());
    assert!(!cli("clock-status", &source, &[], b"").status.success());
}

#[test]
fn fractional_origin_survives_clock_restart_and_expires_at_the_exact_boundary() {
    let dir = Scratch::new();
    let raw = dir.0.join("map");
    let timed = dir.0.join("timed");
    let other = dir.0.join("other");
    seed(&raw, 28801, "wait\t0\t1\t28800.5\t28800.5\n");
    run("attempt", &raw, &["4", "60", "15", "28801.5"], b"");
    let unchanged = fs::read(&raw).unwrap();
    let threshold = "2";
    for destination in [&timed, &other] {
        let start = run(
            "clock-seed",
            &raw,
            &[destination.to_str().unwrap(), threshold],
            b"",
        );
        assert!(start.contains("time\t28801.5\n"));
        assert!(start.contains("wait\t0\t1\t28800.5\t28800.5\n"));
    }
    let one = run(
        "clock-advance",
        &timed,
        &["fraction-clock-001", "0", "1000", "running"],
        b"",
    );
    assert!(one.contains("time\t28802.5\n"));
    assert!(one.contains("wait\t0\t1\t28800.5\t28800.5\n"));
    let two = run(
        "clock-advance",
        &timed,
        &["fraction-clock-002", "1", "1000", "running"],
        b"",
    );
    assert!(two.contains("time\t28803.5\n"));
    assert!(!two.contains("wait\t0\t1\t"));
    let before = fs::read(&timed).unwrap();
    let observed = run("clock-origin", &timed, &[], b"");
    assert!(observed.contains(&format!(
        r#""origin_seconds_f64_be":"{:016x}""#,
        28801.5_f64.to_bits()
    )));
    assert!(observed.contains(&format!(
        r#""committed_seconds_f64_be":"{:016x}""#,
        28803.5_f64.to_bits()
    )));
    assert!(observed.contains(r#""native_ticks":2,"revision":2"#));
    assert_eq!(fs::read(&timed).unwrap(), before);
    for (key, rev) in [("fraction-clock-001", "0"), ("fraction-clock-002", "1")] {
        run("clock-advance", &other, &[key, rev, "1000", "running"], b"");
    }
    assert_eq!(fs::read(timed).unwrap(), fs::read(other).unwrap());
    assert_eq!(fs::read(raw).unwrap(), unchanged);
}

#[test]
fn clocked_map_backup_replays_only_independent_published_state() {
    let dir = Scratch::new();
    let raw = dir.0.join("raw");
    let timed = dir.0.join("timed");
    let copy = dir.0.join("copy");
    let stage = dir.0.join(".simumonde-stage-19-4");
    let absent = dir.0.join("absent");
    seed(&raw, 1, "wait\t0\t1\t1\t1\nwait\t1\t2\t1\t1\n");
    run("clock-seed", &raw, &[timed.to_str().unwrap(), "1"], b"");
    run(
        "clock-advance",
        &timed,
        &["neutral-clock-001", "0", "1000", "running"],
        b"",
    );
    let source = fs::read(&timed).unwrap();
    let check = |file: &Path| {
        run(
            "clock-recovery-check",
            file,
            &[stage.to_str().unwrap()],
            b"",
        )
    };
    fs::write(&stage, &source).unwrap();
    let observed = check(&absent);
    assert!(observed.ends_with("committed\tmissing\nstaging\tvalid-state\n"));
    assert!(!absent.exists());
    assert_eq!(fs::read(&stage).unwrap(), source);
    fs::copy(&raw, &stage).unwrap();
    assert!(check(&timed).ends_with("committed\tvalid-state\nstaging\trejected-state\n"));
    assert!(
        !cli("clock-backup", &raw, &[copy.to_str().unwrap()], b"")
            .status
            .success()
    );
    assert!(!copy.exists());
    assert!(run("clock-backup", &timed, &[copy.to_str().unwrap()], b"").ends_with("copied\t1\n"));
    assert_eq!(fs::read(&copy).unwrap(), source);
    assert!(
        !cli("clock-backup", &timed, &[copy.to_str().unwrap()], b"")
            .status
            .success()
    );
    let old = run(
        "clock-advance",
        &copy,
        &["neutral-clock-001", "0", "1000", "running"],
        b"",
    );
    assert!(old.contains("receipt\treplayed\t1\t1\t1\n"));
    assert_eq!(fs::read(&copy).unwrap(), source);
    let next = run(
        "clock-advance",
        &copy,
        &["neutral-clock-002", "1", "1000", "running"],
        b"",
    );
    assert!(!next.contains("wait\t"));
    assert!(run("clock-status", &timed, &[], b"").contains("wait\t0\t1\t1\t1\n"));
    assert_eq!(fs::read(&timed).unwrap(), source);
}

#[test]
fn waiting_report_is_read_only_on_both_published_frontiers() {
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let timed = dir.0.join("timed");
    seed(&map, 100, "wait\t0\t1\t0\t90\nwait\t1\t2\t100\t100\n");
    let before = fs::read(&map).unwrap();
    let report = run("report", &map, &["50"], b"");
    assert_eq!(
        report,
        "scope\tneutral-admission-waiting-report\nwaiting\t0\t1\t100\t100\t1\t0\nwaiting\t1\t1\t0\t0\t0\t0\n"
    );
    assert_eq!(run("age", &map, &["1", "2"], b""), "age\t0\n");
    assert_eq!(run("age", &map, &["1", "1"], b""), "age\tabsent\n");
    let invalid = cli("report", &map, &["NaN"], b"");
    assert!(!invalid.status.success() && invalid.stdout.is_empty());
    assert_eq!(fs::read(&map).unwrap(), before);
    run("clock-seed", &map, &[timed.to_str().unwrap(), "100"], b"");
    let clocked_before = fs::read(&timed).unwrap();
    assert_eq!(run("clock-report", &timed, &["50"], b""), report);
    assert_eq!(fs::read(&timed).unwrap(), clocked_before);
    let incompatible = cli("report", &timed, &["50"], b"");
    assert!(!incompatible.status.success() && incompatible.stdout.is_empty());
    assert_eq!(fs::read(&timed).unwrap(), clocked_before);
}

#[test]
fn clock_preview_predicts_expiry_without_reserving_an_operation() {
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let timed = dir.0.join("timed");
    seed(&map, 10, "wait\t0\t1\t10\t10\nwait\t1\t2\t10\t10\n");
    run("clock-seed", &map, &[timed.to_str().unwrap(), "1"], b"");
    let before = fs::read(&timed).unwrap();
    let first = ["neutral-clock-001", "0", "2000", "running"];
    let draft = run("clock-preview", &timed, &first, b"");
    assert!(draft.starts_with("preview\tfresh\t1\t2\t2\n"));
    assert!(!draft.contains("wait\t"));
    assert_eq!(fs::read(&timed).unwrap(), before);
    assert!(run("clock-status", &timed, &[], b"").contains("wait\t0\t1\t10\t10\n"));
    // The preview did not even reserve its key: another payload with it
    // remains a fresh preview until the actual command commits.
    let other = run(
        "clock-preview",
        &timed,
        &["neutral-clock-001", "0", "1000", "running"],
        b"",
    );
    assert!(other.starts_with("preview\tfresh\t1\t1\t1\n"));
    assert!(other.contains("wait\t0\t1\t10\t10\n"));
    assert_eq!(fs::read(&timed).unwrap(), before);
    let committed = run("clock-advance", &timed, &first, b"");
    assert_eq!(
        committed.split_once('\n').unwrap().1,
        draft.split_once('\n').unwrap().1
    );
    let after = fs::read(&timed).unwrap();
    let retained = run("clock-preview", &timed, &first, b"");
    assert!(retained.starts_with("preview\tretained\t1\t2\t2\n"));
    let conflict = cli(
        "clock-preview",
        &timed,
        &["neutral-clock-001", "0", "1000", "running"],
        b"",
    );
    assert!(!conflict.status.success() && conflict.stdout.is_empty());
    assert_eq!(fs::read(&timed).unwrap(), after);
}

#[test]
fn native_catalogue_reads_exact_closed_place_geometry_without_writing() {
    let scratch = Scratch::new();
    let bare = scratch.0.join("catalogue.map");
    let clocked = scratch.0.join("clocked.map");
    seed(&bare, 1, "");
    run("set-limit", &bare, &["0", "0"], b"");
    let closed = fs::read(&bare).unwrap();
    let expected = concat!(
        "schema\tSM-NEUTRAL-PLACE-CATALOGUE-V1\n",
        "columns\tid\tx\ty\twidth\theight\tdefault-limit\tactive-limit\n",
        "place\t0\t10\t10\t10\t10\t1\t0\n",
        "place\t1\t40\t10\t10\t10\t1\t1\n",
    );
    assert_eq!(run("catalogue", &bare, &[], b""), expected);
    assert_eq!(fs::read(&bare).unwrap(), closed);

    run(
        "clock-seed",
        &bare,
        &[clocked.to_str().unwrap(), "1000"],
        b"",
    );
    let initial_clocked = fs::read(&clocked).unwrap();
    let replace = |revision: u64| expected.replacen("\n", &format!("\nrevision\t{revision}\n"), 1);
    assert_eq!(run("clock-catalogue", &clocked, &[], b""), replace(0));
    assert_eq!(fs::read(&clocked).unwrap(), initial_clocked);
    run(
        "clock-advance",
        &clocked,
        &["catalogue-command-01", "0", "100", "running"],
        b"",
    );
    let advanced = fs::read(&clocked).unwrap();
    assert_ne!(advanced, initial_clocked);
    assert_eq!(run("clock-catalogue", &clocked, &[], b""), replace(1));
    assert_eq!(fs::read(&clocked).unwrap(), advanced);
    assert_eq!(fs::read(&bare).unwrap(), closed);

    let invalid = scratch.0.join("invalid.map");
    fs::write(&invalid, &closed[..closed.len() / 2]).unwrap();
    let failed = cli("catalogue", &invalid, &[], b"");
    assert!(!failed.status.success() && failed.stdout.is_empty());
    assert_eq!(fs::read(&invalid).unwrap(), closed[..closed.len() / 2]);
}

#[test]
fn reviewed_neutral_limits_preview_and_commit_bind_the_entire_checkpoint() {
    let scratch = Scratch::new();
    let live = scratch.0.join("live.map");
    let frozen = scratch.0.join("frozen.map");
    let stale = scratch.0.join("stale.map");
    seed(&live, 1, "");
    run("set-limit", &live, &["1", "0"], b"");
    for destination in [&frozen, &stale] {
        run("backup", &live, &[destination.to_str().unwrap()], b"");
    }
    let before = fs::read(&live).unwrap();
    let plan = b"SM-NEUTRAL-LIMIT-PLAN-V1\n0\t0\n1\treset\n";
    let view = run("preview-limits", &frozen, &[], plan);
    assert!(view.starts_with("mode\tpreview-not-written\n"));
    assert!(view.contains("place\t0\t10\t10\t10\t10\t1\t0\n"));
    assert!(view.contains("place\t1\t40\t10\t10\t10\t1\t1\n"));
    assert_eq!(fs::read(&frozen).unwrap(), before);
    assert_eq!(fs::read(&live).unwrap(), before);

    // Diverge positions/time but not capacity or geometry: just checking
    // the visible catalogue would incorrectly accept this reviewed plan.
    run("attempt", &stale, &["1", "2", "15", "2"], b"");
    assert_eq!(
        run("catalogue", &stale, &[], b""),
        run("catalogue", &frozen, &[], b"")
    );
    let diverged = fs::read(&stale).unwrap();
    assert_ne!(diverged, before);
    let args = [frozen.to_str().unwrap()];
    let denied = cli("apply-limits", &stale, &args, plan);
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("StalePublication"));
    assert_eq!(fs::read(&stale).unwrap(), diverged);

    for bad in [
        &b"SM-NEUTRAL-LIMIT-PLAN-V1\n0\t0\n0\treset\n"[..],
        &b"SM-NEUTRAL-LIMIT-PLAN-V1\n0\t0\n15\t1\n"[..],
        &b"SM-NEUTRAL-LIMIT-PLAN-V1\n0\t0\n1\t+1\n"[..],
    ] {
        let denied = cli("apply-limits", &live, &args, bad);
        assert!(!denied.status.success() && denied.stdout.is_empty());
        assert_eq!(fs::read(&live).unwrap(), before);
    }
    let same_path = cli("apply-limits", &live, &[live.to_str().unwrap()], plan);
    assert!(!same_path.status.success() && same_path.stdout.is_empty());

    let applied = run("apply-limits", &live, &args, plan);
    assert!(applied.starts_with("mode\tapplied-or-unchanged\n"));
    assert_eq!(
        view.split_once('\n').unwrap().1,
        applied.split_once('\n').unwrap().1
    );
    assert_eq!(
        run("catalogue", &live, &[], b""),
        applied.split_once('\n').unwrap().1
    );
    let after = fs::read(&live).unwrap();
    assert_ne!(after, before);
    assert_eq!(fs::read(&frozen).unwrap(), before);
    let retry = cli("apply-limits", &live, &args, plan);
    assert!(!retry.status.success() && retry.stdout.is_empty());
    assert_eq!(fs::read(&live).unwrap(), after);
}

#[test]
fn clock_receipt_batch_uses_one_frontier_without_mutating_or_replaying() {
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let timed = dir.0.join("timed");
    seed(&map, 10, "wait\t0\t1\t10\t10\n");
    run("clock-seed", &map, &[timed.to_str().unwrap(), "1"], b"");
    run(
        "clock-advance",
        &timed,
        &["neutral-clock-001", "0", "1000", "running"],
        b"",
    );
    run(
        "clock-advance",
        &timed,
        &["neutral-clock-002", "1", "300", "paused"],
        b"",
    );
    let before = fs::read(&timed).unwrap();
    let probes = b"SM-NEUTRAL-CLOCK-RECEIPT-QUERY-V1\nneutral-clock-001\t0\t1000\trunning\nneutral-clock-001\t0\t1001\trunning\nneutral-missing-0\t2\t0\trunning\nneutral-clock-002\t1\t300\tpaused\n";
    assert_eq!(
        run("clock-receipts", &timed, &[], probes),
        "SM-NEUTRAL-CLOCK-RECEIPTS-V1\t2\t1\nreceipt\t0\tmatched\t1\t1\t1\nreceipt\t1\tconflict\nreceipt\t2\tunknown-or-evicted\nreceipt\t3\tmatched\t2\t1\t0\n"
    );
    let invalid = [
        b"SM-NEUTRAL-CLOCK-RECEIPT-QUERY-V1\nneutral-clock-001\t0\t1000\trunning\nshort\t0\t0\tpaused\n".as_slice(),
        b"SM-NEUTRAL-CLOCK-RECEIPT-QUERY-V1\nneutral-clock-002\t1\t0401\tpaused\n".as_slice(),
        b"SM-NEUTRAL-CLOCK-RECEIPT-QUERY-V1\n".as_slice(),
    ];
    for payload in invalid {
        let denied = cli("clock-receipts", &timed, &[], payload);
        assert!(!denied.status.success() && denied.stdout.is_empty());
    }
    let foreign = cli("clock-receipts", &map, &[], probes);
    assert!(!foreign.status.success() && foreign.stdout.is_empty());
    assert_eq!(fs::read(&timed).unwrap(), before);
}

#[test]
fn clocked_map_comparison_separates_bytes_execution_and_public_catalogue() {
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let left = dir.0.join("left");
    let right = dir.0.join("right");
    let alternate = dir.0.join("alternate");
    seed(&map, 10, "wait\t0\t1\t10\t10\n");
    run("clock-seed", &map, &[left.to_str().unwrap(), "1"], b"");
    run("clock-backup", &left, &[right.to_str().unwrap()], b"");
    let exact = run("clock-compare", &left, &[right.to_str().unwrap()], b"");
    assert!(
        exact.contains("left\t0\t0\nright\t0\t0\npublication-bytes\tsame\nexecution-state\tsame\n")
    );
    run(
        "clock-advance",
        &left,
        &["compare-left-001", "0", "1000", "running"],
        b"",
    );
    run(
        "clock-advance",
        &right,
        &["compare-right-01", "0", "1000", "running"],
        b"",
    );
    let a = fs::read(&left).unwrap();
    let b = fs::read(&right).unwrap();
    assert_ne!(a, b);
    let same = run("clock-compare", &left, &[right.to_str().unwrap()], b"");
    assert!(same.contains(
        "left\t1\t1\nright\t1\t1\npublication-bytes\tdifferent\nexecution-state\tsame\n"
    ));
    assert!(same.ends_with("clock-frontier\tsame\nclock-diagnostics\tsame\nmap-section\tsame\ncatalogue\tsame\nttl\tsame\n"));
    assert_eq!(fs::read(&left).unwrap(), a);
    assert_eq!(fs::read(&right).unwrap(), b);
    run("clock-seed", &map, &[alternate.to_str().unwrap(), "2"], b"");
    run(
        "clock-advance",
        &alternate,
        &["compare-alt-0001", "0", "1000", "running"],
        b"",
    );
    let different = run("clock-compare", &left, &[alternate.to_str().unwrap()], b"");
    assert!(different.contains("execution-state\tdifferent\nclock-frontier\tsame\n"));
    assert!(different.ends_with("map-section\tdifferent\ncatalogue\tsame\nttl\tdifferent\n"));
    let invalid = cli("clock-compare", &left, &[map.to_str().unwrap()], b"");
    assert!(!invalid.status.success() && invalid.stdout.is_empty());
}

#[test]
fn persisted_registry_keeps_unmetered_rows_and_binds_all_admitted_geometry() {
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let registry = dir.0.join("registry");
    seed(&map, 25, "");
    let source = concat!(
        "SM-NEUTRAL-PLACE-REGISTRY-V1\nbounds\t100\t100\n",
        "place\tupper-gate\taccess\t10\t10\t10\t10\tmetered\t0\t1\n",
        "place\tviewpoint\tlandmark\t75\t25\t5\t5\tunmetered\n",
        "place\twest-gate\taccess\t40\t10\t10\t10\tmetered\t1\t1\n",
    );
    let invalid = [
        source.replace("\tmetered\t1\t1", "\tmetered\t0\t1"),
        source.replace("\t40\t10\t10\t10", "\t41\t10\t10\t10"),
        source.replace("\tviewpoint\tlandmark\t75", "\tviewpoint\tlandmark\t98"),
        source.replace("west-gate", "upper-gate"),
        source.replace("\tmetered\t1\t1", "\tunmetered"),
    ];
    let record = registry.to_str().unwrap();
    let state = map.to_str().unwrap();
    for config in invalid {
        let out = cli("registry-create", &map, &[record], config.as_bytes());
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(!registry.exists());
    }
    assert!(run("registry-create", &map, &[record], source.as_bytes()).is_empty());
    let committed = fs::read(&registry).unwrap();
    for wrong_destination in [record, state] {
        let out = cli(
            "registry-create",
            &map,
            &[wrong_destination],
            source.as_bytes(),
        );
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    run("set-limit", &map, &["0", "0"], b"");
    let snapshot = fs::read(&map).unwrap();
    assert_eq!(
        run("registry-catalogue", &registry, &[state], b""),
        concat!(
            "SM-NEUTRAL-PLACE-REGISTRY-CATALOGUE-V1\n",
            "place\tupper-gate\taccess\t10\t10\t10\t10\t0\n",
            "place\tviewpoint\tlandmark\t75\t25\t5\t5\tnone\n",
            "place\twest-gate\taccess\t40\t10\t10\t10\t1\n"
        )
    );
    let access = run("registry-catalogue", &registry, &[state, "access"], b"");
    assert_eq!(access.lines().count(), 3);
    assert!(!access.contains("viewpoint"));
    let different = dir.0.join("different-map");
    run("seed", &different, &[], b"SM-NEUTRAL-ADMISSION-MAP-V1\ntime\t25\nplace\t0\t10\t10\t10\t10\t1\t1\nplace\t1\t41\t10\t10\t10\t1\t1\nresident\t0\t15\t15\n");
    let failed = cli(
        "registry-catalogue",
        &registry,
        &[different.to_str().unwrap(), "landmark"],
        b"",
    );
    assert!(!failed.status.success());
    assert!(
        failed.stdout.is_empty(),
        "filter must not bypass full binding"
    );
    let corrupt = dir.0.join("corrupt");
    let mut broken = committed.clone();
    *broken.last_mut().unwrap() ^= 1;
    fs::write(&corrupt, broken).unwrap();
    let failed = cli("registry-catalogue", &corrupt, &[state], b"");
    assert!(!failed.status.success());
    assert!(failed.stdout.is_empty());
    assert_eq!(fs::read(&registry).unwrap(), committed);
    assert_eq!(fs::read(&map).unwrap(), snapshot);
}

#[test]
fn registry_composes_two_neutral_providers_without_overrides_or_source_changes() {
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let left = dir.0.join("left");
    let right = dir.0.join("right");
    let one = dir.0.join("one");
    let two = dir.0.join("two");
    let refused = dir.0.join("refused");
    seed(&map, 25, "");
    let before = fs::read(&map).unwrap();
    let a = concat!(
        "SM-NEUTRAL-PLACE-REGISTRY-V1\nbounds\t100\t100\n",
        "place\tupper-gate\taccess\t10\t10\t10\t10\tmetered\t0\t1\n",
        "place\tviewpoint\tlandmark\t75\t25\t5\t5\tunmetered\n",
    );
    let b = concat!(
        "SM-NEUTRAL-PLACE-REGISTRY-V1\nbounds\t100\t100\n",
        "place\twest-gate\taccess\t40\t10\t10\t10\tmetered\t1\t1\n",
    );
    fs::write(&left, a).unwrap();
    for invalid in [
        b.replace("west-gate", "upper-gate"),
        b.replace("metered\t1\t1", "metered\t0\t1"),
        b.replace("metered\t1\t1", "unmetered"),
        b.replace("\t40\t10", "\t99\t10"),
        b.replace("\t40\t10", "\t41\t10"),
        b.replace("bounds\t100\t100", "bounds\t101\t100"),
    ] {
        fs::write(&right, invalid).unwrap();
        let out = cli(
            "registry-compose",
            &map,
            &[
                refused.to_str().unwrap(),
                left.to_str().unwrap(),
                right.to_str().unwrap(),
            ],
            b"",
        );
        assert!(!out.status.success() && out.stdout.is_empty() && !refused.exists());
    }
    fs::write(&right, b).unwrap();
    for (out, x, y) in [(&one, &left, &right), (&two, &right, &left)] {
        assert!(
            run(
                "registry-compose",
                &map,
                &[
                    out.to_str().unwrap(),
                    x.to_str().unwrap(),
                    y.to_str().unwrap()
                ],
                b""
            )
            .is_empty()
        );
    }
    let bound = |p| {
        run(
            "registry-catalogue",
            p,
            &[map.to_str().unwrap(), "access"],
            b"",
        )
    };
    let expected = concat!(
        "SM-NEUTRAL-PLACE-REGISTRY-CATALOGUE-V1\n",
        "place\tupper-gate\taccess\t10\t10\t10\t10\t1\n",
        "place\twest-gate\taccess\t40\t10\t10\t10\t1\n",
    );
    assert_eq!(bound(&one), expected);
    assert_eq!(bound(&two), expected);
    assert_eq!(fs::read(&one).unwrap(), fs::read(&two).unwrap());
    assert_eq!(fs::read(&map).unwrap(), before);
    assert_eq!(fs::read(&left).unwrap(), a.as_bytes());
    assert_eq!(fs::read(&right).unwrap(), b.as_bytes());
}

#[test]
fn clocked_registry_observation_requires_the_exact_frontier_and_never_replays() {
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let clocked = dir.0.join("clocked");
    let restored = dir.0.join("restored");
    let registry = dir.0.join("registry");
    seed(&map, 25, "");
    run("set-limit", &map, &["0", "0"], b"");
    run(
        "registry-create",
        &map,
        &[registry.to_str().unwrap()],
        concat!(
            "SM-NEUTRAL-PLACE-REGISTRY-V1\nbounds\t100\t100\n",
            "place\tupper-gate\taccess\t10\t10\t10\t10\tmetered\t0\t1\n",
            "place\tviewpoint\tlandmark\t75\t25\t5\t5\tunmetered\n",
            "place\twest-gate\taccess\t40\t10\t10\t10\tmetered\t1\t1\n",
        )
        .as_bytes(),
    );
    let clock = clocked.to_str().unwrap();
    let backup = restored.to_str().unwrap();
    run("clock-seed", &map, &[clock, "2"], b"");
    let observe = |file, rev, kind: Option<&str>| {
        let mut args = vec![file, rev];
        args.extend(kind);
        cli("clock-registry-catalogue", &registry, &args, b"")
    };
    let initial = String::from_utf8(observe(clock, "0", None).stdout).unwrap();
    assert!(initial.starts_with("SM-NEUTRAL-CLOCKED-REGISTRY-CATALOGUE-V1\nfrontier\t0\t0\n"));
    assert!(initial.contains("place\tupper-gate\taccess\t10\t10\t10\t10\t0\n"));
    assert!(initial.contains("place\tviewpoint\tlandmark\t75\t25\t5\t5\tnone\n"));
    run(
        "clock-advance",
        &clocked,
        &["neutral-registry-clock-001", "0", "1000", "running"],
        b"",
    );
    run(
        "clock-advance",
        &clocked,
        &["neutral-registry-clock-002", "1", "1000", "paused"],
        b"",
    );
    let persisted = fs::read(&clocked).unwrap();
    let frozen = fs::read(&registry).unwrap();
    let current = observe(clock, "2", Some("access"));
    assert!(current.status.success());
    assert_eq!(
        String::from_utf8(current.stdout.clone()).unwrap(),
        concat!(
            "SM-NEUTRAL-CLOCKED-REGISTRY-CATALOGUE-V1\nfrontier\t2\t1\n",
            "place\tupper-gate\taccess\t10\t10\t10\t10\t0\n",
            "place\twest-gate\taccess\t40\t10\t10\t10\t1\n",
        )
    );
    for revision in ["0", "1", "3"] {
        let declined = observe(clock, revision, Some("landmark"));
        assert!(!declined.status.success() && declined.stdout.is_empty());
    }
    let declined = observe(map.to_str().unwrap(), "0", None);
    assert!(!declined.status.success() && declined.stdout.is_empty());
    run("clock-backup", &clocked, &[backup], b"");
    assert_eq!(observe(backup, "2", Some("access")).stdout, current.stdout);
    assert_eq!(fs::read(&clocked).unwrap(), persisted);
    assert_eq!(fs::read(&registry).unwrap(), frozen);
}

#[test]
fn registry_backup_preserves_catalogue_clock_and_receipts_without_original_files() {
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let clock = dir.0.join("clock");
    let registry = dir.0.join("registry");
    let bundle = dir.0.join("bundle");
    let corrupt = dir.0.join("corrupt");
    let restored = dir.0.join("restored");
    let unavailable = dir.0.join("unavailable");
    seed(&map, 25, "");
    run("set-limit", &map, &["0", "0"], b"");
    run(
        "registry-create",
        &map,
        &[registry.to_str().unwrap()],
        concat!(
            "SM-NEUTRAL-PLACE-REGISTRY-V1\nbounds\t100\t100\n",
            "place\tupper-gate\taccess\t10\t10\t10\t10\tmetered\t0\t1\n",
            "place\tviewpoint\tlandmark\t75\t25\t5\t5\tunmetered\n",
            "place\twest-gate\taccess\t40\t10\t10\t10\tmetered\t1\t1\n",
        )
        .as_bytes(),
    );
    run("clock-seed", &map, &[clock.to_str().unwrap(), "2"], b"");
    let applied = ["neutral-bundled-clock-01", "0", "1000", "running"];
    run("clock-advance", &clock, &applied, b"");
    let path = |p: &Path| p.to_str().unwrap().to_owned();
    let expected = run(
        "clock-registry-catalogue",
        &registry,
        &[&path(&clock), "1"],
        b"",
    );
    let checkpoint = fs::read(&clock).unwrap();
    let wrong = cli(
        "registry-backup",
        &registry,
        &[&path(&clock), "0", &path(&bundle)],
        b"",
    );
    assert!(!wrong.status.success() && wrong.stdout.is_empty() && !bundle.exists());
    run(
        "registry-backup",
        &registry,
        &[&path(&clock), "1", &path(&bundle)],
        b"",
    );
    fs::remove_file(&map).unwrap();
    fs::remove_file(&registry).unwrap();
    fs::remove_file(&clock).unwrap();
    assert_eq!(run("bundle-catalogue", &bundle, &[], b""), expected);
    run("bundle-restore-clock", &bundle, &[&path(&restored)], b"");
    assert_eq!(fs::read(&restored).unwrap(), checkpoint);
    assert!(
        run("clock-advance", &restored, &applied, b"").starts_with("receipt\treplayed\t1\t1\t1\n")
    );
    assert_eq!(fs::read(&restored).unwrap(), checkpoint);
    let no_clobber = cli("bundle-restore-clock", &bundle, &[&path(&restored)], b"");
    assert!(!no_clobber.status.success() && no_clobber.stdout.is_empty());
    let mut broken = fs::read(&bundle).unwrap();
    *broken.last_mut().unwrap() ^= 1;
    fs::write(&corrupt, broken).unwrap();
    let denied = cli(
        "bundle-restore-clock",
        &corrupt,
        &[&path(&unavailable)],
        b"",
    );
    assert!(!denied.status.success() && denied.stdout.is_empty() && !unavailable.exists());
}

#[test]
fn loopback_place_api_serves_exact_immutable_json_without_legacy_display_fields() {
    use std::io::{BufRead, BufReader, Read};
    use std::net::{SocketAddr, TcpStream};
    use std::process::Child;
    use std::time::Duration;
    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let dir = Scratch::new();
    let map = dir.0.join("map");
    let clock = dir.0.join("clock");
    let registry = dir.0.join("registry");
    let bundle = dir.0.join("bundle");
    seed(&map, 25, "");
    run("set-limit", &map, &["0", "0"], b"");
    run(
        "registry-create",
        &map,
        &[registry.to_str().unwrap()],
        concat!(
            "SM-NEUTRAL-PLACE-REGISTRY-V1\nbounds\t100\t100\n",
            "place\tupper-gate\taccess\t10\t10\t10\t10\tmetered\t0\t1\n",
            "place\tviewpoint\tlandmark\t75\t25\t5\t5\tunmetered\n",
            "place\twest-gate\taccess\t40\t10\t10\t10\tmetered\t1\t1\n",
        )
        .as_bytes(),
    );
    run("clock-seed", &map, &[clock.to_str().unwrap(), "2"], b"");
    run(
        "registry-backup",
        &registry,
        &[clock.to_str().unwrap(), "0", bundle.to_str().unwrap()],
        b"",
    );
    let raw = fs::read(&bundle).unwrap();
    let json = run("bundle-catalogue-json", &bundle, &[], b"");
    assert!(json.contains("\"capacity\":0}"));
    assert!(json.contains("\"capacity\":null}"));
    assert!(!json.contains("\"receipts\"") && !json.contains("\"label\""));
    let child = Command::new(env!("CARGO_BIN_EXE_simumonde-admission-map"))
        .arg("bundle-catalogue-http")
        .arg(&bundle)
        .arg("0")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut server = Server(child);
    let mut address = String::new();
    BufReader::new(server.0.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let address: SocketAddr = address
        .trim()
        .parse()
        .expect("server must select a loopback port");
    assert!(address.ip().is_loopback());
    let req = |verb: &str, path: &str| {
        let mut conn = TcpStream::connect_timeout(&address, Duration::from_secs(3)).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(
            conn,
            "{verb} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        conn.read_to_string(&mut response).unwrap();
        response
    };
    for _ in 0..2 {
        let response = req("GET", "/api/v1/places");
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("HTTP/1.1 200 OK"));
        assert!(head.contains("\r\nContent-Type: application/json"));
        assert_eq!(body, json);
    }
    assert!(req("GET", "/api/v1/clock").starts_with("HTTP/1.1 404"));
    assert!(req("POST", "/api/v1/places").starts_with("HTTP/1.1 405"));
    assert_eq!(fs::read(&bundle).unwrap(), raw);
}

#[test]
fn clocked_positions_export_and_sample_without_mutating_sources() {
    use simumonde_core::render_frame::ClockedObservation;

    let dir = Scratch::new();
    let map = dir.0.join("map");
    let timed = dir.0.join("timed");
    seed(&map, 25, "");
    run("clock-seed", &map, &[timed.to_str().unwrap(), "2"], b"");
    let before = fs::read(&timed).unwrap();
    let frame0 = cli("clock-observation", &timed, &["2"], b"");
    assert!(frame0.status.success(), "{:?}", frame0.stderr);
    assert_eq!(fs::read(&timed).unwrap(), before);
    run(
        "clock-advance",
        &timed,
        &["aaaaaaaaaaaaaaaa", "0", "1000", "running"],
        b"",
    );
    let advanced = fs::read(&timed).unwrap();
    let frame1 = cli("clock-observation", &timed, &["2"], b"");
    assert!(frame1.status.success(), "{:?}", frame1.stderr);
    assert_eq!(fs::read(&timed).unwrap(), advanced);
    let decode = |buffer: &[u8]| ClockedObservation::read_exact_from(buffer, 7411).unwrap();
    let (a, b) = (decode(&frame0.stdout), decode(&frame1.stdout));
    assert_eq!(
        (a.revision, a.frame.tick, a.frame.time_seconds),
        (0, 0, 0.0)
    );
    assert_eq!(
        (b.revision, b.frame.tick, b.frame.time_seconds),
        (1, 1, 1.0)
    );
    assert_eq!(a.frame.agents, b.frame.agents);
    assert_eq!(
        b.frame
            .agents
            .iter()
            .map(|p| (p.id, p.x, p.y))
            .collect::<Vec<_>>(),
        vec![(1, 15.0, 15.0), (2, 0.0, 15.0)]
    );
    for limit in ["0", "501"] {
        let wrong = cli("clock-observation", &timed, &[limit], b"");
        assert!(!wrong.status.success() && wrong.stdout.is_empty());
    }
    let corrupt = dir.0.join("corrupt");
    fs::write(&corrupt, &advanced[..advanced.len() - 1]).unwrap();
    let wrong = cli("clock-observation", &corrupt, &["2"], b"");
    assert!(!wrong.status.success() && wrong.stdout.is_empty());
    let left = dir.0.join("left.smcfrm");
    let right = dir.0.join("right.smcfrm");
    fs::write(&left, &frame0.stdout).unwrap();
    fs::write(&right, &frame1.stdout).unwrap();
    fs::remove_file(&timed).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-mobility"))
        .arg("sample-position")
        .arg(&left)
        .arg(&right)
        .args(["7411", "1", "0.5"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(
        String::from_utf8_lossy(&output.stdout)
            .contains("7411\t0\t1\t1\t0.5\t15\t15\tinterpolated")
    );
    assert_eq!(fs::read(&left).unwrap(), frame0.stdout);
    assert_eq!(fs::read(&right).unwrap(), frame1.stdout);
}

#[test]
fn native_clock_limit_replays_after_reset_without_reclosing_or_moving_residents() {
    let dir = Scratch::new();
    let bare = dir.0.join("original.bin");
    let timed = dir.0.join("native.bin");
    seed(&bare, 10, "wait\t0\t1\t10\t10\nwait\t1\t1\t10\t10\n");
    let original = fs::read(&bare).unwrap();
    run("clock-seed", &bare, &[timed.to_str().unwrap(), "30"], b"");
    run(
        "clock-advance",
        &timed,
        &["native-clock-first-tick", "0", "1250", "running"],
        b"",
    );
    let close = ["native-clock-close-venue", "1", "0", "0"];
    let result = run("clock-limit", &timed, &close, b"");
    assert_eq!(result, "limit-receipt\tapplied\t2\t1\n");
    let snapshot = run("clock-status", &timed, &[], b"");
    assert!(snapshot.contains("clock\t2\t1\t250\t30\n"));
    assert!(snapshot.contains("load\t0\t0\t1\t1\t0\n"));
    assert!(snapshot.contains("wait\t1\t1\t10\t10\n"));
    assert!(!snapshot.contains("wait\t0\t"));
    assert!(snapshot.contains("resident\t0\t15\t15\n"));
    run(
        "clock-limit",
        &timed,
        &["native-clock-reset-venue", "2", "0", "reset"],
        b"",
    );
    let reopened = fs::read(&timed).unwrap();
    assert_eq!(
        run("clock-limit", &timed, &close, b""),
        "limit-receipt\treplayed\t2\t1\n"
    );
    let conflict = cli(
        "clock-limit",
        &timed,
        &["native-clock-close-venue", "1", "0", "reset"],
        b"",
    );
    assert!(!conflict.status.success() && conflict.stdout.is_empty());
    assert_eq!(fs::read(&timed).unwrap(), reopened);
    assert_eq!(fs::read(&bare).unwrap(), original);
    let status = run("clock-status", &timed, &[], b"");
    assert!(status.contains("clock\t3\t1\t250\t30\n"));
    assert!(status.contains("load\t0\t1\t1\t0\t0\n"));
    assert!(status.contains("wait\t1\t1\t10\t10\n"));
}

#[test]
fn native_clock_cancel_and_receipt_lookup_keep_other_residents_and_never_repeat_the_edit() {
    let dir = Scratch::new();
    let bare = dir.0.join("original.bin");
    let timed = dir.0.join("native.bin");
    seed(
        &bare,
        10,
        "wait\t0\t1\t10\t10\nwait\t0\t3\t10\t10\nwait\t1\t1\t10\t10\n",
    );
    run("clock-seed", &bare, &[timed.to_str().unwrap(), "30"], b"");
    run(
        "clock-advance",
        &timed,
        &["native-clock-cancel-prime", "0", "1250", "running"],
        b"",
    );
    let baseline = fs::read(&timed).unwrap();
    let identifier = "native-clock-cancel-one";
    let args = [identifier, "1", "1"];
    let unknown = run("clock-cancel-receipt", &timed, &args, b"");
    assert!(unknown.ends_with("unknown-or-evicted\n"));
    assert_eq!(fs::read(&timed).unwrap(), baseline);
    assert_eq!(
        run("clock-cancel", &timed, &args, b""),
        "cancel-receipt\tapplied\t2\t1\n"
    );
    let status = run("clock-status", &timed, &[], b"");
    assert!(status.contains("clock\t2\t1\t250\t30\n"));
    assert!(status.contains("wait\t0\t3\t10\t10\n"));
    assert!(!status.contains("wait\t0\t1\t10\t10\n"));
    assert!(!status.contains("wait\t1\t1\t10\t10\n"));
    let committed = fs::read(&timed).unwrap();
    assert_eq!(
        run("clock-cancel-receipt", &timed, &args, b""),
        "SM-NEUTRAL-CLOCK-EDIT-RECEIPT-V1\t2\t1\nmatched\t2\t1\n"
    );
    assert!(
        run(
            "clock-limit-receipt",
            &timed,
            &[identifier, "1", "0", "reset"],
            b""
        )
        .ends_with("conflict\n")
    );
    assert_eq!(
        run("clock-cancel", &timed, &args, b""),
        "cancel-receipt\treplayed\t2\t1\n"
    );
    assert_eq!(fs::read(&timed).unwrap(), committed);
}

#[test]
fn same_clock_admission_attempt_is_fifo_and_never_uses_an_old_receipt_to_move_again() {
    let dir = Scratch::new();
    let bare = dir.0.join("original.bin");
    let timed = dir.0.join("native.bin");
    seed(&bare, 10, "");
    run("clock-seed", &bare, &[timed.to_str().unwrap(), "30"], b"");
    run(
        "clock-advance",
        &timed,
        &["native-attempt-clock-prime", "0", "1250", "running"],
        b"",
    );
    let first = ["native-clock-attempt-first", "1", "1", "15.125", "15"];
    let rejected = ["native-clock-attempt-first", "1", "1", "15.126", "15"];
    let original = fs::read(&timed).unwrap();
    let invalid = cli("clock-attempt", &timed, &rejected, b"");
    assert!(!invalid.status.success() && invalid.stdout.is_empty());
    assert_eq!(fs::read(&timed).unwrap(), original);
    assert_eq!(
        run("clock-attempt", &timed, &first, b""),
        "attempt-receipt\tapplied\t2\t1\n"
    );
    let wait = run("clock-status", &timed, &[], b"");
    assert!(wait.contains("wait\t0\t1\t11\t11\n"));
    assert!(wait.contains("resident\t1\t0\t15\n"));
    run(
        "clock-limit",
        &timed,
        &["native-attempt-capacity", "2", "0", "2"],
        b"",
    );
    run(
        "clock-attempt",
        &timed,
        &["native-attempt-second-other", "3", "3", "15.125", "15"],
        b"",
    );
    let waiting = run("clock-status", &timed, &[], b"");
    assert!(waiting.contains("resident\t3\t0\t25\n"));
    run(
        "clock-attempt",
        &timed,
        &["native-attempt-new-first", "4", "1", "15.125", "15"],
        b"",
    );
    let snapshot = run("clock-status", &timed, &[], b"");
    assert!(snapshot.contains("clock\t5\t1\t250\t30\n"));
    assert!(snapshot.contains("resident\t1\t15.125\t15\n"));
    assert!(snapshot.contains("wait\t0\t3\t11\t11\n"));
    let committed = fs::read(&timed).unwrap();
    assert!(run("clock-attempt-receipt", &timed, &first, b"").ends_with("matched\t2\t1\n"));
    assert!(
        run(
            "clock-attempt-receipt",
            &timed,
            &["native-clock-attempt-first", "1", "1", "15.25", "15"],
            b""
        )
        .ends_with("conflict\n")
    );
    assert_eq!(
        run("clock-attempt", &timed, &first, b""),
        "attempt-receipt\treplayed\t2\t1\n"
    );
    assert_eq!(fs::read(&timed).unwrap(), committed);
}

#[test]
fn immutable_registry_bundle_fork_matches_the_regular_clock_and_keeps_source() {
    use simumonde_agents::place_registry::ClockedRegistryBundle;
    use simumonde_core::command_transaction::CommandOutcome;
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let clock = dir.0.join("clock");
    let registry = dir.0.join("registry");
    let bundle = dir.0.join("bundle");
    let successor = dir.0.join("successor");
    let refused = dir.0.join("refused");
    let restored = dir.0.join("restored");
    let p = |path: &Path| path.to_str().unwrap().to_owned();
    seed(&map, 25, "wait\t0\t1\t25\t25\n");
    run(
        "registry-create",
        &map,
        &[&p(&registry)],
        concat!(
            "SM-NEUTRAL-PLACE-REGISTRY-V1\nbounds\t100\t100\n",
            "place\tupper-gate\taccess\t10\t10\t10\t10\tmetered\t0\t1\n",
            "place\tviewpoint\tlandmark\t75\t25\t5\t5\tunmetered\n",
            "place\twest-gate\taccess\t40\t10\t10\t10\tmetered\t1\t1\n",
        )
        .as_bytes(),
    );
    run("clock-seed", &map, &[&p(&clock), "1"], b"");
    run(
        "registry-backup",
        &registry,
        &[&p(&clock), "0", &p(&bundle)],
        b"",
    );
    let source = fs::read(&bundle).unwrap();
    let key = "immutable-bundle-key-01";
    let open = |path: &Path| ClockedRegistryBundle::open(path).unwrap();
    assert!(
        open(&bundle)
            .fork_advance(&refused, key, 1, 2000, false)
            .is_err()
    );
    assert!(!refused.exists());
    let preview = run(
        "bundle-preview-advance",
        &bundle,
        &[key, "0", "2000", "running"],
        b"",
    );
    assert!(preview.contains(r#""outcome":"would-apply","published":false"#));
    assert!(preview.contains(r#""source_revision":0,"receipt_revision":1"#));
    assert_eq!(fs::read(&bundle).unwrap(), source);
    assert!(!successor.exists());
    let applied = open(&bundle)
        .fork_advance(&successor, key, 0, 2000, false)
        .unwrap();
    assert!(matches!(applied, CommandOutcome::Applied(_)));
    assert!(
        open(&bundle)
            .fork_advance(&successor, key, 0, 2000, false)
            .is_err()
    );
    let replayed = open(&successor)
        .fork_advance(&refused, key, 0, 2000, false)
        .unwrap();
    assert!(matches!(replayed, CommandOutcome::Replayed(_)));
    assert!(!refused.exists());
    assert_eq!(fs::read(&bundle).unwrap(), source);
    open(&successor).restore_clock(&restored).unwrap();
    run("clock-advance", &clock, &[key, "0", "2000", "running"], b"");
    assert_eq!(fs::read(&restored).unwrap(), fs::read(&clock).unwrap());
    let cli_copy = dir.0.join("cli-successor");
    let got = run(
        "bundle-fork-advance",
        &bundle,
        &[&p(&cli_copy), key, "0", "2000", "running"],
        b"",
    );
    assert!(got.contains(r#""outcome":"applied","published":true"#));
    assert_eq!(fs::read(&successor).unwrap(), fs::read(&cli_copy).unwrap());
    let again = run(
        "bundle-fork-advance",
        &cli_copy,
        &[&p(&refused), key, "0", "2000", "running"],
        b"",
    );
    assert!(again.contains(r#""outcome":"replayed","published":false"#));
    assert!(!refused.exists());
    let catalogue = open(&successor).catalogue().unwrap().to_json().unwrap();
    assert!(preview.contains(&format!(r#""catalogue":{}"#, catalogue.trim_end())));
    let replay_preview = run(
        "bundle-preview-advance",
        &successor,
        &[key, "0", "2000", "running"],
        b"",
    );
    assert!(replay_preview.contains(r#""outcome":"replayed","published":false"#));
    assert!(replay_preview.contains(r#""source_revision":1,"receipt_revision":1"#));
    assert_eq!(open(&successor).catalogue().unwrap().ticks, 2);
    assert!(
        open(&successor)
            .catalogue()
            .unwrap()
            .to_json()
            .unwrap()
            .contains("viewpoint")
    );
}

#[test]
fn immutable_named_limit_fork_preserves_clock_and_the_other_venue() {
    use simumonde_agents::place_registry::ClockedRegistryBundle;
    let dir = Scratch::new();
    let map = dir.0.join("map");
    let clock = dir.0.join("clock");
    let registry = dir.0.join("registry");
    let bundle = dir.0.join("bundle");
    let target = dir.0.join("target");
    let refused = dir.0.join("refused");
    let nested = dir.0.join("nested");
    let path = |p: &Path| p.to_str().unwrap().to_owned();
    seed(&map, 25, "wait\t0\t1\t25\t25\n");
    run(
        "registry-create",
        &map,
        &[&path(&registry)],
        concat!(
            "SM-NEUTRAL-PLACE-REGISTRY-V1\nbounds\t100\t100\n",
            "place\tupper-gate\taccess\t10\t10\t10\t10\tmetered\t0\t1\n",
            "place\tviewpoint\tlandmark\t75\t25\t5\t5\tunmetered\n",
            "place\twest-gate\taccess\t40\t10\t10\t10\tmetered\t1\t1\n",
        )
        .as_bytes(),
    );
    run("clock-seed", &map, &[&path(&clock), "1"], b"");
    run(
        "registry-backup",
        &registry,
        &[&path(&clock), "0", &path(&bundle)],
        b"",
    );
    let source = fs::read(&bundle).unwrap();
    let open = |p: &Path| ClockedRegistryBundle::open(p).unwrap();
    let key = "named-bundle-fixed-limit";
    for (revision, name) in [(0, "missing"), (0, "viewpoint"), (1, "upper-gate")] {
        assert!(
            open(&bundle)
                .fork_named_limit(&refused, key, revision, name, 0)
                .is_err()
        );
    }
    assert!(!refused.exists());
    let applied = run(
        "bundle-fork-limit",
        &bundle,
        &[&path(&target), key, "0", "upper-gate", "0"],
        b"",
    );
    assert!(applied.contains(
        r#""outcome":"applied","published":true,"receipt_revision":1,"receipt_ticks":0"#
    ));
    let after = open(&target);
    let status = after.catalogue().unwrap();
    assert_eq!((status.revision, status.ticks), (1, 0));
    assert_eq!(
        status
            .rows
            .iter()
            .map(|(row, limit)| (row.id.as_str(), *limit))
            .collect::<Vec<_>>(),
        [
            ("upper-gate", Some(0)),
            ("viewpoint", None),
            ("west-gate", Some(1))
        ]
    );
    assert!(
        open(&bundle)
            .fork_named_limit(&target, key, 0, "upper-gate", 0)
            .is_err()
    );
    assert!(
        open(&target)
            .fork_named_limit(&refused, key, 0, "west-gate", 0)
            .is_err()
    );
    let again = run(
        "bundle-fork-limit",
        &target,
        &[&path(&refused), key, "0", "upper-gate", "0"],
        b"",
    );
    assert!(again.contains(r#""outcome":"replayed","published":false"#));
    assert!(!refused.exists());
    after.restore_clock(&nested).unwrap();
    run("clock-limit", &clock, &[key, "0", "0", "0"], b"");
    assert_eq!(fs::read(&nested).unwrap(), fs::read(&clock).unwrap());
    assert_eq!(fs::read(&bundle).unwrap(), source);
}
