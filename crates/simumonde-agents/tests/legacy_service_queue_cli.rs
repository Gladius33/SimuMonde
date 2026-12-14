#![cfg(feature = "legacy-service-queue")]

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

static SCRATCH_ID: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        for _ in 0..128 {
            let seq = SCRATCH_ID.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("legacy-queue-{}-{seq}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create service test fixture: {e}"),
            }
        }
        panic!("no safe scratch directory for the service test")
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cli(verb: &str, path: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_simumonde-legacy-service-queue"))
        .arg(verb)
        .arg(path)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    cmd.stdin.take().unwrap().write_all(input).unwrap();
    cmd.wait_with_output().unwrap()
}

fn ok(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn advance(path: &Path, to: f64, tokens: usize, roster: &str) -> String {
    ok(cli(
        "advance",
        path,
        &[&to.to_string(), "0", &tokens.to_string()],
        roster.as_bytes(),
    ))
}

#[test]
fn archived_legacy_service_waits_dispenses_and_abandons_after_real_reopen() {
    const DATA: &str =
        include_str!("../../../fixtures/legacy-gameplay-service-queue-cut-v0.4.126.tsv");
    let scratch = Scratch::new();
    let mut active = 0;
    let mut frontier = 0.0;
    let mut path = scratch.0.join("no-initial-scenario");
    for values in DATA.lines().skip(1).map(|row| {
        row.split('\t')
            .map(|x| x.parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    }) {
        let [
            scenario,
            phase,
            previous,
            now,
            initial_stock,
            after_stock,
            count,
            served_wait,
            abandoned,
            abandoned_wait,
            waiting_count,
            mask,
            oldest,
            served @ ..,
        ] = values.as_slice()
        else {
            panic!("bad public fixture row")
        };
        let scenario = *scenario as usize;
        let capacity = if scenario == 3 { 20 } else { 3 };
        if active != scenario {
            active = scenario;
            frontier = *previous;
            path = scratch.0.join(format!("scenario-{scenario}.bin"));
            ok(cli(
                "init",
                &path,
                &[&capacity.to_string(), "28800", "0"],
                b"",
            ));
        }
        let mut roster = String::new();
        for slot in 0..capacity {
            if scenario == 1 && *phase > 0.0 && slot == 1 {
                continue;
            }
            let score = if scenario == 3 && slot != 19 { 10 } else { 40 };
            roster.push_str(&format!("{slot}\t{score}\n"));
        }
        if *previous > frontier {
            // The archive moved its clock to the comparison frontier before
            // reopening; with zero stock all current arrivals retain age.
            advance(&path, 28800.0 + previous, 0, &roster);
        }
        let emitted = advance(&path, 28800.0 + now, *initial_stock as usize, &roster);
        let mut lines = emitted.lines();
        assert_eq!(lines.next(), Some("scope\tlegacy-gameplay-service-queue"));
        let clock = format!("frontier\t{}\t0\t{capacity}", 28800.0 + now);
        assert_eq!(lines.next(), Some(clock.as_str()));
        let result =
            format!("result\t{after_stock}\t{count}\t{served_wait}\t{abandoned}\t{abandoned_wait}");
        assert_eq!(lines.next(), Some(result.as_str()));
        for slot in served.iter().filter(|n| **n >= 0.0) {
            assert_eq!(lines.next().unwrap(), format!("served\t{slot}"));
        }
        let mut remaining = 0;
        let mut seen_mask = 0u32;
        let mut first = f64::INFINITY;
        for wait in lines {
            let row = wait.split('\t').collect::<Vec<_>>();
            assert_eq!(row[0], "waiting");
            seen_mask |= 1 << row[1].parse::<u32>().unwrap();
            first = first.min(row[2].parse::<f64>().unwrap() - 28800.0);
            remaining += 1;
        }
        assert_eq!(
            (remaining, seen_mask, first),
            (*waiting_count as usize, *mask as u32, *oldest)
        );
        let frozen = fs::read(&path).unwrap();
        let recovered = ok(cli("status", &path, &[], b""));
        assert_eq!(fs::read(&path).unwrap(), frozen);
        assert_eq!(
            recovered
                .lines()
                .filter(|l| l.starts_with("waiting\t"))
                .count(),
            remaining
        );
        frontier = *now;
    }
}

#[test]
fn published_service_queue_refuses_regression_bad_roster_and_foreign_wire_unchanged() {
    let scratch = Scratch::new();
    let file = scratch.0.join("active.bin");
    ok(cli("init", &file, &["4", "10", "0"], b""));
    advance(&file, 10.0, 0, "0\t40\n1\t40\n");
    let previous = fs::read(&file).unwrap();
    for (time, input) in [
        ("9", b"1\t20\n".as_slice()),
        ("11", b"1\t40\n1\t40\n"),
        ("11", b"1\t30\n2\tbad\n"),
    ] {
        let failed = cli("advance", &file, &[time, "0", "1"], input);
        assert!(!failed.status.success() && failed.stdout.is_empty());
        assert_eq!(fs::read(&file).unwrap(), previous);
    }
    let stage = scratch.0.join(".simumonde-stage-17-1");
    fs::write(&stage, &previous).unwrap();
    let failed = cli("advance", &stage, &["11", "1", "1"], b"1\t40\n");
    assert!(!failed.status.success() && failed.stdout.is_empty());
    assert_eq!(fs::read(&stage).unwrap(), previous);
    let mut damaged = previous;
    *damaged.last_mut().unwrap() ^= 1;
    fs::write(&file, &damaged).unwrap();
    assert!(!cli("status", &file, &[], b"").status.success());
    assert_eq!(fs::read(&file).unwrap(), damaged);
}

#[test]
fn explicit_queue_projection_preserves_ages_and_never_partially_creates() {
    let temp = Scratch::new();
    let name = temp.0.join("valid-cut.bin");
    let refused = temp.0.join("refused.bin");
    let good = b"SM-LEGACY-GAME-QUEUE-V1\n4\t0.5\t7\n0\t0\n2\t2.5e-1\n";
    let tree = ok(cli("migrate-wait", &name, &[], good));
    assert_eq!(
        tree.lines().collect::<Vec<_>>(),
        [
            "scope\tlegacy-gameplay-service-queue",
            "frontier\t0.5\t7\t4",
            "waiting\t0\t0",
            "waiting\t2\t0.25",
        ]
    );
    let initial = fs::read(&name).unwrap();
    let foreign = b"{\"v\":3,\"serviceWaiting\":[]}";
    let mut oversized = good.to_vec();
    oversized.extend(std::iter::repeat_n(b' ', 160 * 1024));
    for malformed in [
        foreign.as_slice(),
        &good[..good.len() - 1],
        b"SM-LEGACY-GAME-QUEUE-V1\n4\t0.5\t7\n2\t0\n0\t0.25\n",
        b"SM-LEGACY-GAME-QUEUE-V1\n4\t0.5\t7\n0\t0\n0\t0.25\n",
        b"SM-LEGACY-GAME-QUEUE-V1\n4\t0.5\t7\n0\t0\n2\t0.75\n",
        oversized.as_slice(),
    ] {
        let reply = cli("migrate-wait", &refused, &[], malformed);
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert!(!refused.exists());
    }
    assert!(!cli("migrate-wait", &name, &[], good).status.success());
    assert_eq!(fs::read(&name).unwrap(), initial);
    let next = ok(cli("advance", &name, &["1", "8", "1"], b"2\t40\n0\t40\n"));
    assert!(next.contains("result\t0\t1\t1\t0\t0"));
    assert!(next.contains("served\t0"));
    assert!(next.contains("waiting\t2\t0.25"));
}

const SCRIPT_HEADER: &str = "SM-LEGACY-GAME-QUEUE-SCRIPT-V1\n";

#[test]
fn legacy_service_cli_publishes_one_complete_script_or_leaves_bytes_unchanged() {
    let scratch = Scratch::new();
    let script_path = scratch.0.join("script.bin");
    let single_path = scratch.0.join("single.bin");
    for path in [&script_path, &single_path] {
        ok(cli("init", path, &["4", "10", "0"], b""));
    }
    let before = fs::read(&script_path).unwrap();
    let good = format!(
        concat!(
            "{header}frame\t10\t0\t0\ncandidate\t0\t40\ncandidate\t1\t40\n",
            "frame\t11\t1\t1\ncandidate\t1\t40\n",
        ),
        header = SCRIPT_HEADER
    );
    let late_invalid = format!("{good}frame\t12\t2\t1\ncandidate\t1\t40\ncandidate\t1\t40\n");
    let orphan = format!("{SCRIPT_HEADER}candidate\t0\t40\n");
    let too_many = format!("{SCRIPT_HEADER}{}", "frame\t10\t0\t0\n".repeat(129));
    for malformed in [late_invalid, orphan, too_many] {
        let reply = cli("run-script", &script_path, &[], malformed.as_bytes());
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert_eq!(fs::read(&script_path).unwrap(), before);
    }
    let result = ok(cli("run-script", &script_path, &[], good.as_bytes()));
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "frame-result\t0\t0\t0\t0\t0\t0",
            "frame-result\t1\t0\t1\t1\t1\t1",
            "frame-served\t1\t1",
            "scope\tlegacy-gameplay-service-queue",
            "frontier\t11\t1\t4",
        ]
    );
    advance(&single_path, 10.0, 0, "0\t40\n1\t40\n");
    ok(cli("advance", &single_path, &["11", "1", "1"], b"1\t40\n"));
    assert_eq!(
        fs::read(&script_path).unwrap(),
        fs::read(&single_path).unwrap()
    );
}

#[test]
fn archived_backlog_case_270_matches_all_frames_and_both_native_cut_paths() {
    const CASE: &str =
        include_str!("../../../fixtures/legacy-gameplay-service-backlog-270-v0.4.126.tsv");
    let temp = Scratch::new();
    let direct = temp.0.join("single-frames.bin");
    let script_path = temp.0.join("complete-script.bin");
    let cut = temp.0.join("split-script.bin");
    for path in [&direct, &script_path, &cut] {
        ok(cli("init", path, &["60", "28800", "0"], b""));
    }

    let rows = CASE
        .lines()
        .skip(1)
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 41);
    let mut batch = String::from(SCRIPT_HEADER);
    let mut tail = String::from(SCRIPT_HEADER);
    let mut expected = Vec::new();
    let mut count_total = 0;
    for (number, row) in rows.iter().enumerate() {
        let [
            index,
            _,
            now,
            tick,
            stock,
            after,
            ordinary_mask,
            prior_mask,
            served_count,
            served_time,
            abandoned,
            abandoned_time,
            waiting_count,
            waiting_mask,
            oldest,
            served @ ..,
        ] = row.as_slice()
        else {
            panic!("unexpected numeric archive row");
        };
        assert_eq!(index.parse::<usize>().unwrap(), number);
        let fresh = ordinary_mask.parse::<u64>().unwrap();
        let prior = prior_mask.parse::<u64>().unwrap();
        assert_eq!(fresh & prior, 0);
        let mut current = format!("frame\t{now}\t{tick}\t{stock}\n");
        let mut roster = String::new();
        for slot in 0..60 {
            let bit = 1u64 << slot;
            let score = if fresh & bit != 0 {
                40
            } else if prior & bit != 0 {
                60
            } else {
                continue;
            };
            roster.push_str(&format!("{slot}\t{score}\n"));
            current.push_str(&format!("candidate\t{slot}\t{score}\n"));
        }
        batch.push_str(&current);
        if number == 16 {
            ok(cli("run-script", &cut, &[], batch.as_bytes()));
        } else if number > 16 {
            tail.push_str(&current);
        }
        let observed = ok(cli(
            "advance",
            &direct,
            &[now, tick, stock],
            roster.as_bytes(),
        ));
        let mut lines = observed.lines();
        assert_eq!(lines.next(), Some("scope\tlegacy-gameplay-service-queue"));
        let frontier = lines.next().unwrap().split('\t').collect::<Vec<_>>();
        assert_eq!(
            frontier[1].parse::<f64>().unwrap().to_bits(),
            now.parse::<f64>().unwrap().to_bits()
        );
        let reply = lines.next().unwrap().split('\t').collect::<Vec<_>>();
        assert_eq!(
            (reply[1], reply[2], reply[4]),
            (*after, *served_count, *abandoned)
        );
        for (got, reference) in [(reply[3], *served_time), (reply[5], *abandoned_time)] {
            assert!((got.parse::<f64>().unwrap() - reference.parse::<f64>().unwrap()).abs() < 1e-9);
        }
        expected.push(format!(
            "frame-result\t{number}\t{}\t{}\t{}\t{}\t{}",
            reply[1], reply[2], reply[3], reply[4], reply[5]
        ));
        for slot in served.iter().copied().filter(|id| *id != "-1") {
            assert_eq!(lines.next(), Some(format!("served\t{slot}").as_str()));
            expected.push(format!("frame-served\t{number}\t{slot}"));
            count_total += 1;
        }
        let mut mask = 0u64;
        let mut first = None::<f64>;
        let mut count = 0;
        for row in lines {
            let row = row.split('\t').collect::<Vec<_>>();
            assert_eq!(row[0], "waiting");
            mask |= 1 << row[1].parse::<u64>().unwrap();
            let at = row[2].parse::<f64>().unwrap();
            first = Some(first.map_or(at, |oldest| oldest.min(at)));
            count += 1;
        }
        assert_eq!(mask, waiting_mask.parse::<u64>().unwrap());
        assert_eq!(count, waiting_count.parse::<usize>().unwrap());
        assert_eq!(
            first.unwrap_or(-1.0).to_bits(),
            oldest.parse::<f64>().unwrap().to_bits()
        );
    }
    assert_eq!(count_total, 120);
    let source_before = fs::read(&script_path).unwrap();
    let preview = ok(cli("preview-script", &script_path, &[], batch.as_bytes()));
    assert_eq!(fs::read(&script_path).unwrap(), source_before);
    let fork = temp.0.join("archived-alternative.bin");
    let fork_name = fork.to_str().unwrap();
    let report = ok(cli(
        "fork-script",
        &script_path,
        &[fork_name],
        batch.as_bytes(),
    ));
    assert_eq!(fs::read(&script_path).unwrap(), source_before);
    assert_eq!(fs::read(&fork).unwrap(), fs::read(&direct).unwrap());
    let result = ok(cli("run-script", &script_path, &[], batch.as_bytes()));
    assert_eq!(preview, format!("publication\tpreview-only\n{result}"));
    assert_eq!(report, format!("publication\tnew-checkpoint\n{result}"));
    ok(cli("run-script", &cut, &[], tail.as_bytes()));
    let reported = result
        .lines()
        .take_while(|line| line.starts_with("frame-"))
        .collect::<Vec<_>>();
    assert_eq!(reported, expected);
    assert_eq!(fs::read(&script_path).unwrap(), fs::read(&direct).unwrap());
    assert_eq!(fs::read(&script_path).unwrap(), fs::read(&cut).unwrap());
}

#[test]
fn game_queue_alternatives_never_touch_source_or_existing_destination() {
    let scratch = Scratch::new();
    let source = scratch.0.join("source");
    let target = scratch.0.join("untouched");
    let fresh = scratch.0.join("must-not-exist");
    ok(cli("init", &source, &["4", "10", "0"], b""));
    fs::write(&target, b"independent data").unwrap();
    let initial = fs::read(&source).unwrap();
    let good = format!("{SCRIPT_HEADER}frame\t11\t1\t0\ncandidate\t1\t40\n");
    let late = format!("{good}frame\t12\t2\t1\ncandidate\t1\t40\ncandidate\t1\t40\n");
    let result = cli("preview-script", &source, &[], late.as_bytes());
    assert!(!result.status.success() && result.stdout.is_empty());
    let result = cli(
        "fork-script",
        &source,
        &[fresh.to_str().unwrap()],
        late.as_bytes(),
    );
    assert!(!result.status.success() && result.stdout.is_empty() && !fresh.exists());
    for destination in [&source, &target] {
        let reply = cli(
            "fork-script",
            &source,
            &[destination.to_str().unwrap()],
            good.as_bytes(),
        );
        assert!(!reply.status.success() && reply.stdout.is_empty());
    }
    assert_eq!(fs::read(&source).unwrap(), initial);
    assert_eq!(fs::read(&target).unwrap(), b"independent data");
}

#[test]
fn counted_game_queue_projection_rejects_complete_row_truncation_before_creation() {
    let scratch = Scratch::new();
    let v2 = scratch.0.join("counted.bin");
    let v1 = scratch.0.join("old-compatible.bin");
    let refused = scratch.0.join("no-output.bin");
    let counted = b"SM-LEGACY-GAME-QUEUE-V2\n3\t10\t1\t2\n0\t0\n2\t5\n";
    for bad in [
        b"SM-LEGACY-GAME-QUEUE-V2\n3\t10\t1\t2\n0\t0\n".as_slice(),
        b"SM-LEGACY-GAME-QUEUE-V2\n3\t10\t1\t1\n0\t0\n2\t5\n",
        b"SM-LEGACY-GAME-QUEUE-V2\n3\t10\t1\t4\n",
        b"SM-LEGACY-GAME-QUEUE-V2\n3\t10\t1\n0\t0\n2\t5\n",
    ] {
        let reply = cli("migrate-wait", &refused, &[], bad);
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert!(!refused.exists());
    }
    let old = b"SM-LEGACY-GAME-QUEUE-V1\n3\t10\t1\n0\t0\n2\t5\n";
    assert_eq!(
        ok(cli("migrate-wait", &v2, &[], counted)),
        ok(cli("migrate-wait", &v1, &[], old))
    );
    assert_eq!(fs::read(v2).unwrap(), fs::read(v1).unwrap());
    let empty = b"SM-LEGACY-GAME-QUEUE-V2\n3\t10\t1\t0\n";
    let out = ok(cli("migrate-wait", &refused, &[], empty));
    assert_eq!(out.lines().count(), 2);
}

#[test]
fn supply_comparison_holds_the_cut_clock_and_roster_fixed() {
    let scratch = Scratch::new();
    let source = scratch.0.join("source");
    let left = scratch.0.join("left.tsv");
    let right = scratch.0.join("right.tsv");
    ok(cli("init", &source, &["4", "10", "0"], b""));
    let initial = fs::read(&source).unwrap();
    let plan_a = format!(
        "{SCRIPT_HEADER}frame\t11\t1\t0\ncandidate\t1\t40\nframe\t12\t2\t1\ncandidate\t1\t40\n"
    );
    let plan_b = plan_a.replacen("frame\t11\t1\t0", "frame\t11\t1\t1", 1);
    fs::write(&left, &plan_a).unwrap();
    fs::write(&right, &plan_b).unwrap();
    let args = [left.to_str().unwrap(), right.to_str().unwrap()];
    let compared = ok(cli("compare-supply", &source, &args, b""));
    let left_expected = ok(cli("preview-script", &source, &[], plan_a.as_bytes()));
    let right_expected = ok(cli("preview-script", &source, &[], plan_b.as_bytes()));
    assert_ne!(left_expected, right_expected);
    assert_eq!(
        compared,
        format!(
            "publication\tcomparison-only\nalternative\tleft\n{}alternative\tright\n{}",
            left_expected.split_once('\n').unwrap().1,
            right_expected.split_once('\n').unwrap().1,
        )
    );
    for bad in [
        plan_b.replace("frame\t12\t2", "frame\t13\t2"),
        plan_b.replace("candidate\t1\t40", "candidate\t1\t41"),
        format!("{plan_b}candidate\t1\t40\n"),
        plan_b.replace("frame\t12\t2\t1", "frame\t12\t2\t1000001"),
    ] {
        fs::write(&right, bad).unwrap();
        let reply = cli("compare-supply", &source, &args, b"");
        assert!(!reply.status.success() && reply.stdout.is_empty());
    }
    assert_eq!(fs::read(&source).unwrap(), initial);
    assert_eq!(fs::read_to_string(&left).unwrap(), plan_a);
}

#[test]
fn game_queue_writes_share_the_lease_but_comparisons_stay_read_only() {
    use simumonde_core::command_checkpoint::CheckpointWriter;

    let scratch = Scratch::new();
    let source = scratch.0.join("source");
    let sibling = scratch.0.join("sibling");
    let left = scratch.0.join("left.tsv");
    let right = scratch.0.join("right.tsv");
    for path in [&source, &sibling] {
        ok(cli("init", path, &["4", "10", "0"], b""));
    }
    let initial = fs::read(&source).unwrap();
    let a = format!("{SCRIPT_HEADER}frame\t11\t1\t1\ncandidate\t1\t40\n");
    let b = a.replacen("frame\t11\t1\t1", "frame\t11\t1\t0", 1);
    fs::write(&left, &a).unwrap();
    fs::write(&right, &b).unwrap();
    let lease = CheckpointWriter::acquire(&sibling).unwrap();
    for reply in [
        cli("advance", &source, &["11", "1", "1"], b"1\t40\n"),
        cli("run-script", &source, &[], a.as_bytes()),
    ] {
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert!(String::from_utf8_lossy(&reply.stderr).contains("WriterBusy"));
    }
    let compared = ok(cli(
        "compare-supply",
        &source,
        &[left.to_str().unwrap(), right.to_str().unwrap()],
        b"",
    ));
    assert!(compared.starts_with("publication\tcomparison-only\n"));
    assert_eq!(fs::read(&source).unwrap(), initial);
    assert_eq!(fs::read(&sibling).unwrap(), initial);
    drop(lease);
    let ok_body = ok(cli("run-script", &source, &[], a.as_bytes()));
    assert!(ok_body.contains("frame-served\t0\t1"));
    let committed = fs::read(&source).unwrap();
    assert_ne!(committed, initial);
    assert_eq!(fs::read(&sibling).unwrap(), initial);
    assert!(ok(cli("status", &source, &[], b"")).contains("frontier\t11\t1\t4"));
}
