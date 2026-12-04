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
            let dir = std::env::temp_dir()
                .join(format!("neutral-admission-{}-{seq}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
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
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_simumonde-admission-venue"))
        .arg(verb)
        .arg(file)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    cmd.stdin.take().unwrap().write_all(input).unwrap();
    cmd.wait_with_output().unwrap()
}

fn good(reply: Output) -> String {
    assert!(
        reply.status.success(),
        "{}",
        String::from_utf8_lossy(&reply.stderr)
    );
    String::from_utf8(reply.stdout).unwrap()
}

fn seed(file: &Path, limit: u32, occupied: bool) -> String {
    seed_at(file, limit, occupied, 28800.0)
}

fn seed_at(file: &Path, limit: u32, occupied: bool, now: f64) -> String {
    let x = if occupied { 15 } else { 0 };
    let projection = format!(
        "SM-NEUTRAL-ADMISSION-V1\nvenue\t10\t10\t10\t10\t{limit}\t{limit}\t{now}\nresident\t0\t{x}\t15\nresident\t1\t0\t15\nresident\t2\t0\t14\nresident\t3\t0\t13\n"
    );
    good(cli("seed", file, &[], projection.as_bytes()))
}

fn check(snapshot: &str, row: &[&str], separate_decision: Option<&str>) {
    let decision = snapshot
        .lines()
        .find_map(|line| line.strip_prefix("movement\t"));
    assert_eq!(separate_decision.or(decision).unwrap_or("-1"), row[5]);
    assert!(snapshot.contains(&format!(
        "load\t{}\t{}\t{}\t{}\n",
        row[2], row[3], row[4], row[6]
    )));
    let waits = snapshot
        .lines()
        .filter_map(|line| line.strip_prefix("wait\t"))
        .map(|line| line.split('\t').take(2).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let expected = [[row[7], row[8]], [row[9], row[10]]]
        .into_iter()
        .filter(|r| r[0] != "-1")
        .map(Vec::from)
        .collect::<Vec<_>>();
    assert_eq!(waits, expected);
}

#[test]
fn archived_zero_capacity_and_fifo_clear_match_scoped_native_admission() {
    const DATA: &str =
        include_str!("../../../fixtures/legacy-neutral-admission-cases-168-173-v0.4.126.tsv");
    let rows = DATA
        .lines()
        .skip(1)
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 11);
    let work = Scratch::new();
    let closed = work.0.join("closed.bin");
    let inside = work.0.join("inside.bin");
    let venue = work.0.join("venue.bin");
    let neighbor = work.0.join("neighbor.bin");
    let omitted = work.0.join("no-wait.bin");

    seed(&closed, 0, false);
    check(
        &good(cli("attempt", &closed, &["0", "15", "15", "28800"], b"")),
        &rows[0],
        None,
    );
    let before = seed(&inside, 0, true);
    let leaving = good(cli("attempt", &inside, &["0", "0", "15", "28800"], b""));
    check(
        &before,
        &rows[1],
        leaving
            .lines()
            .find_map(|line| line.strip_prefix("movement\t")),
    );
    check(
        &good(cli("attempt", &inside, &["0", "15", "15", "28800"], b"")),
        &rows[2],
        None,
    );
    let immutable = fs::read(&inside).unwrap();
    let mut invalid = 0;
    for limit in ["-1", "1.5", "NaN", "inf", "4294967296"] {
        let reply = cli("set-limit", &inside, &[limit], b"");
        assert!(!reply.status.success() && reply.stdout.is_empty());
        invalid += 1;
        assert_eq!(fs::read(&inside).unwrap(), immutable);
    }
    assert_eq!(invalid.to_string(), rows[3][11]);
    check(&good(cli("status", &inside, &[], b"")), &rows[3], None);

    seed(&venue, 1, true);
    check(
        &good(cli("attempt", &venue, &["3", "15", "15", "28800"], b"")),
        &rows[4],
        None,
    );
    check(
        &good(cli("attempt", &venue, &["1", "15", "15", "28800"], b"")),
        &rows[5],
        None,
    );
    check(&good(cli("status", &venue, &[], b"")), &rows[6], None);
    let unchanged = fs::read(&venue).unwrap();
    seed(&neighbor, 1, true);
    good(cli("set-limit", &neighbor, &["0"], b""));
    assert_eq!(fs::read(&venue).unwrap(), unchanged);
    check(&good(cli("status", &venue, &[], b"")), &rows[7], None);
    check(&good(cli("set-limit", &venue, &["2"], b"")), &rows[8], None);
    check(&good(cli("set-limit", &venue, &["0"], b"")), &rows[9], None);
    check(&seed(&omitted, 1, true), &rows[10], None);
}

#[test]
fn neutral_venue_rejects_malformed_seed_regressed_time_and_staging_targets() {
    let work = Scratch::new();
    let published = work.0.join("published.bin");
    let new = work.0.join("fresh.bin");
    let stage = work.0.join(".simumonde-stage-17-1");
    seed(&published, 1, true);
    let original = fs::read(&published).unwrap();
    let cases = [
        "SM-NEUTRAL-ADMISSION-V1\nvenue\t10\t10\t10\t10\t1\t0\t0\nresident\t0\t0\t0\nwait\t0\t0\t0\n",
        "SM-NEUTRAL-ADMISSION-V1\nvenue\t10\t10\t10\t10\t1\t1\t0\nresident\t1\t0\t0\n",
        "SM-NEUTRAL-ADMISSION-V1\nvenue\t10\t10\t10\t10\t1\t1\t0\nresident\t0\tinf\t0\n",
    ];
    for bad in cases {
        let refused = cli("seed", &new, &[], bad.as_bytes());
        assert!(!refused.status.success() && refused.stdout.is_empty());
        assert!(!new.exists());
    }
    fs::write(&stage, &original).unwrap();
    for reply in [
        cli("attempt", &published, &["0", "0", "15", "28799"], b""),
        cli("attempt", &published, &["99", "0", "15", "28800"], b""),
        cli("set-limit", &stage, &["2"], b""),
    ] {
        assert!(!reply.status.success() && reply.stdout.is_empty());
    }
    assert_eq!(fs::read(&published).unwrap(), original);
    assert_eq!(fs::read(&stage).unwrap(), original);
}

#[test]
fn archived_wait_cancel_and_expiry_replay_across_native_venue_publications() {
    const DATA: &str =
        include_str!("../../../fixtures/legacy-neutral-admission-cases-172-175-v0.4.126.tsv");
    let rows = DATA
        .lines()
        .skip(1)
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let row = |case, phase, venue| {
        rows.iter()
            .find(|r| r[0] == case && r[1] == phase && r[3] == venue)
            .unwrap()
    };
    let observe = |status: &str, values: &[&str]| {
        assert!(status.contains(&format!("time\t{}\n", values[2])));
        let over = values[7]
            .parse::<u32>()
            .unwrap()
            .saturating_sub(values[6].parse().unwrap());
        assert!(status.contains(&format!(
            "load\t{}\t{}\t{over}\t{}\n",
            values[6], values[7], values[8]
        )));
        let movement = status
            .lines()
            .find_map(|line| line.strip_prefix("movement\t"))
            .unwrap_or("-1");
        assert_eq!(movement, values[5]);
        let waits = status
            .lines()
            .filter_map(|line| line.strip_prefix("wait\t"))
            .map(|line| line.split('\t').take(2).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        let target = [[values[9], values[10]], [values[11], values[12]]]
            .into_iter()
            .filter(|pair| pair[0] != "-1")
            .map(Vec::from)
            .collect::<Vec<_>>();
        assert_eq!(waits, target);
    };
    let work = Scratch::new();
    let open = work.0.join("open.bin");
    let closed = work.0.join("closed.bin");
    let boundary = work.0.join("boundary.bin");
    seed_at(&open, 1, true, 0.0);
    seed_at(&closed, 0, false, 0.0);
    seed_at(&boundary, 1, true, 0.0);
    for (phase, verb, args) in [
        ("0", "attempt", &["1", "15", "15", "1"][..]),
        ("1", "attempt", &["2", "15", "15", "2"][..]),
        ("2", "cancel", &["1", "2"][..]),
        ("3", "prune", &["3603", "3600"][..]),
        ("4", "attempt", &["0", "0", "15", "3603"][..]),
        ("5", "attempt", &["3", "15", "15", "3603"][..]),
    ] {
        let response = good(cli(verb, &open, args, b""));
        observe(&response, row("172", phase, "0"));
        if verb == "cancel" {
            assert!(response.starts_with("cancelled\t1\n"));
        }
        if verb == "prune" {
            assert!(response.starts_with("pruned\t1\nexpired\t2\n"));
        }
        let status = good(cli("status", &open, &[], b""));
        for line in response
            .lines()
            .filter(|l| l.starts_with("load\t") || l.starts_with("wait\t"))
        {
            assert!(status.lines().any(|entry| entry == line));
        }
    }
    let refused = good(cli("attempt", &closed, &["1", "15", "15", "1"], b""));
    observe(&refused, row("172", "6", "0"));
    let first = good(cli("attempt", &boundary, &["2", "15", "15", "2"], b""));
    assert!(first.contains("wait\t2\t2\t2\n"));
    let exact = good(cli("prune", &boundary, &["3602", "3600"], b""));
    observe(&exact, row("175", "1", "1"));
    assert!(exact.starts_with("pruned\t0\n"));
    let original = fs::read(&boundary).unwrap();
    for reply in [
        cli("prune", &boundary, &["3601", "3600"], b""),
        cli("prune", &boundary, &["3603", "-1"], b""),
        cli("cancel", &boundary, &["99", "3602"], b""),
    ] {
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert_eq!(fs::read(&boundary).unwrap(), original);
    }
    let expired = good(cli("prune", &boundary, &["3603", "3600"], b""));
    observe(&expired, row("175", "5", "1"));
    assert!(expired.starts_with("pruned\t1\nexpired\t2\n"));
}
