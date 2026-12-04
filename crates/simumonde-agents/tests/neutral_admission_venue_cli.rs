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
    let x = if occupied { 15 } else { 0 };
    let projection = format!(
        "SM-NEUTRAL-ADMISSION-V1\nvenue\t10\t10\t10\t10\t{limit}\t{limit}\t28800\nresident\t0\t{x}\t15\nresident\t1\t0\t15\nresident\t2\t0\t14\nresident\t3\t0\t13\n"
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
