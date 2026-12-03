#![cfg(all(
    feature = "economy",
    feature = "navigation",
    feature = "behavior",
    feature = "social"
))]

use simumonde_agents::food_queue::regional_supply::PairedMarketFile;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::{
    ffi::OsStr,
    path::PathBuf,
    process::{Command, Output},
};

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-416-paired-cli-{}-{name}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn invoke(args: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-paired-market"))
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
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn actual_operator_demo_matches_archive_prefix_then_pays_and_restarts_byte_identically() {
    let dir = Temp::new("demo");
    let split = dir.0.join("split");
    let direct = dir.0.join("continuous");
    let output = successful(invoke(&[OsStr::new("demo"), split.as_os_str()]));
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 6);

    // Independent historical observations for the closure/handoff prefix;
    // new booked claims are left untouched until after those retail frames.
    let reference = include_str!("../../../fixtures/paired-market-lifecycle-v0.4.126.tsv");
    for (line, historic) in [lines[1], lines[2], lines[4]]
        .into_iter()
        .zip(reference.lines().skip(1))
    {
        let stage: Vec<&str> = line.split('\t').collect();
        let historic: Vec<&str> = historic.split('\t').collect();
        assert_eq!(&stage[3..9], &historic[1..7]);
        let wallets: u64 = historic[7..11]
            .iter()
            .map(|value| value.parse::<u64>().unwrap())
            .sum();
        assert_eq!(stage[11].parse::<u64>().unwrap(), wallets);
        assert_eq!(
            stage[12].parse::<usize>().unwrap(),
            historic[15].split(',').count()
        );
    }
    assert_eq!(
        lines[2].split_once('\t').unwrap().1,
        lines[3].split_once('\t').unwrap().1
    );
    let economic = lines[5].split_once('\t').unwrap().1;
    assert_eq!(economic, "6\t29100\t1\t1\t0\t3\t0\t5\t3\t5\t77\t1\t1\t2\t0");

    let before = std::fs::read(&split).unwrap();
    let direct_trace = successful(invoke(&[
        OsStr::new("demo"),
        direct.as_os_str(),
        OsStr::new("--uninterrupted"),
    ]));
    assert!(
        !direct_trace
            .lines()
            .any(|line| line.starts_with("resumed\t"))
    );
    assert_eq!(std::fs::read(&direct).unwrap(), before);
    let inspected = successful(invoke(&[OsStr::new("inspect"), split.as_os_str()]));
    assert_eq!(
        inspected.lines().nth(1).unwrap(),
        format!("inspect\t{economic}")
    );
    assert_eq!(std::fs::read(&split).unwrap(), before);

    let checked = PairedMarketFile::open(&split).unwrap();
    let state = checked.snapshot();
    assert_eq!(state.payroll.wallets, [22, 20, 18, 17]);
    assert!(state.payroll.claims.is_empty());
    assert_eq!(
        state
            .payroll
            .accounts
            .iter()
            .map(|debtor| debtor.account.wages_paid)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(
        checked
            .customers()
            .unwrap()
            .waiting()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [0]
    );

    let second = invoke(&[OsStr::new("demo"), split.as_os_str()]);
    assert!(!second.status.success());
    assert!(second.stdout.is_empty());
    assert_eq!(std::fs::read(&split).unwrap(), before);
}

#[test]
fn inspector_refuses_foreign_and_unpublished_records_and_does_not_change_them() {
    let dir = Temp::new("invalid");
    let foreign = dir.0.join("foreign");
    std::fs::write(&foreign, b"not remotely an economy").unwrap();
    for command in ["inspect", "demo"] {
        let output = invoke(&[OsStr::new(command), foreign.as_os_str()]);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(std::fs::read(&foreign).unwrap(), b"not remotely an economy");
    }
    let source = dir.0.join("valid");
    successful(invoke(&[OsStr::new("demo"), source.as_os_str()]));
    let body = command_checkpoint::load(&source).unwrap().state;
    let orphan = dir.0.join(".SimuMonde-stage-abandoned");
    command_checkpoint::save(&orphan, &body, &CommandReceipts::default()).unwrap();
    let bytes = std::fs::read(&orphan).unwrap();
    assert!(
        !invoke(&[OsStr::new("inspect"), orphan.as_os_str()])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&orphan).unwrap(), bytes);
}

#[test]
fn actual_walkthrough_detours_moves_to_both_outlets_and_replays_economy_without_nav_restart() {
    use simumonde_agents::mobility::geography::HistoricalLayout;
    let dir = Temp::new("travel");
    let path = dir.0.join("travel.state");
    let output = invoke(&[OsStr::new("travel"), path.as_os_str()]);
    let trace = String::from_utf8(output.stderr.clone()).unwrap();
    let rows = successful(output);

    // Check route observations from the archived layout, not merely the
    // displayed financial outcome. The accepted arrivals also have finished
    // native route cursors and actual coordinates within the correct lots.
    let route_rows = include_str!("../../../fixtures/historical-place-dispatch-v0.4.126.tsv");
    for (archived, emitted) in [
        ("central", "central-open"),
        ("east", "east-open"),
        ("east-detour", "east-detour"),
        ("reopened-east", "east-reopened-detour"),
    ] {
        let line = route_rows
            .lines()
            .find(|line| line.starts_with(&format!("{archived}\t")))
            .unwrap();
        let nodes = line.split('\t').nth(3).unwrap();
        assert!(
            trace
                .lines()
                .any(|line| line == format!("route\t{emitted}\t{nodes}"))
        );
    }
    assert!(
        trace
            .lines()
            .any(|line| line == "dispatch-refused\teast-isolated")
    );
    for (label, lot) in [("central", "market"), ("east", "market-east")] {
        let line = trace
            .lines()
            .find(|line| line.starts_with(&format!("arrival\t{label}\t")))
            .unwrap();
        let values: Vec<&str> = line.split('\t').collect();
        let at = [
            values[2].parse::<f64>().unwrap(),
            values[3].parse::<f64>().unwrap(),
        ];
        let place = HistoricalLayout::EastMarket
            .places()
            .iter()
            .find(|place| place.id == lot)
            .unwrap();
        assert!(place.rectangle.contains(at), "{label} arrived at {at:?}");
        assert_eq!(values[4], values[5]);
        assert!(values[5].parse::<u8>().unwrap() > 0);
    }

    let isolated = rows
        .lines()
        .find(|line| line.starts_with("isolated-harvest\t"))
        .unwrap();
    let resumed = rows
        .lines()
        .find(|line| line.starts_with("resumed-economy\t"))
        .unwrap();
    assert_eq!(
        isolated.split_once('\t').unwrap().1,
        resumed.split_once('\t').unwrap().1
    );
    let reopened: Vec<&str> = rows
        .lines()
        .find(|line| line.starts_with("reopened-freight\t"))
        .unwrap()
        .split('\t')
        .collect();
    assert_eq!(
        &reopened[3..],
        [
            "1", "1", "0", "2", "8", "2", "4", "0", "40", "0", "0", "0", "0"
        ]
    );

    let result = PairedMarketFile::open(&path).unwrap();
    let saved = result.snapshot();
    assert_eq!(saved.phase.last_period, 29_400);
    assert_eq!(saved.payroll.wallets, [16, 16]);
    assert_eq!(
        saved.markets.map(|m| (m.cash, m.sales, m.stock)),
        [(4, 1, 1), (12, 1, 1)]
    );
    assert_eq!(saved.farm.cash, 4);
    assert_eq!(result.farm_production().unwrap().total_produced, 4);
    assert_eq!(result.customers().unwrap().hunger(), &[48, 48]);
    assert_eq!(saved.closures.closed_edges, [(1, 2)]);

    let bytes = std::fs::read(&path).unwrap();
    let direct = dir.0.join("direct");
    let alternative = successful(invoke(&[
        OsStr::new("travel"),
        direct.as_os_str(),
        OsStr::new("--uninterrupted"),
    ]));
    assert!(
        !alternative
            .lines()
            .any(|line| line.starts_with("resumed-economy\t"))
    );
    assert_eq!(std::fs::read(&direct).unwrap(), bytes);
    let inspected = successful(invoke(&[OsStr::new("inspect"), path.as_os_str()]));
    let completion = rows
        .lines()
        .find(|line| line.starts_with("arrivals-complete\t"))
        .unwrap();
    assert_eq!(
        inspected
            .lines()
            .nth(1)
            .unwrap()
            .split_once('\t')
            .unwrap()
            .1,
        completion.split_once('\t').unwrap().1,
    );
    let refused = invoke(&[OsStr::new("travel"), path.as_os_str()]);
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn same_file_joint_food_travel_restores_actual_movement_and_charges_each_sale_once() {
    use simumonde_agents::{
        decision::Activity, food_queue::regional_supply::PairedCustomerFrame,
        mobility::geography::HistoricalLayout,
    };

    let dir = Temp::new("joint");
    let path = dir.0.join("joint");
    let command = OsStr::new("travel-joint");
    let reopened = invoke(&[command, path.as_os_str()]);
    let trace = String::from_utf8(reopened.stderr.clone()).unwrap();
    let restarted = successful(reopened);
    let checkpoint = command_checkpoint::load(&path).unwrap().state;
    assert!(
        restarted
            .lines()
            .any(|line| line.starts_with("resumed-in-transit\t"))
    );
    assert_eq!(&checkpoint[..8], b"SMPAIR06");
    assert_eq!(&checkpoint[13..21], b"SMNAVD01");
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    let isolated = restarted
        .lines()
        .find(|line| line.starts_with("isolated-harvest\t"))
        .unwrap();
    let resumed = restarted
        .lines()
        .find(|line| line.starts_with("resumed-joint\t"))
        .unwrap();
    assert_eq!(
        isolated.split_once('\t').unwrap().1,
        resumed.split_once('\t').unwrap().1
    );
    assert!(
        trace
            .lines()
            .any(|line| line == "route\teast-reopened-detour\t10,1,6,7,2,3")
    );
    assert!(
        trace
            .lines()
            .any(|line| line == "arrival\tcentral\t925\t910\t4\t4")
    );
    assert!(
        trace
            .lines()
            .any(|line| line == "arrival\teast\t1895\t840\t6\t6")
    );

    let direct = dir.0.join("uninterrupted");
    let output = invoke(&[command, direct.as_os_str(), OsStr::new("--uninterrupted")]);
    assert_eq!(String::from_utf8(output.stderr.clone()).unwrap(), trace);
    let uninterrupted = successful(output);
    assert!(
        !uninterrupted
            .lines()
            .any(|line| line.starts_with("resumed-"))
    );
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(std::fs::read(&direct).unwrap(), bytes);

    let mut authority = PairedMarketFile::open(&path).unwrap();
    assert!(
        authority
            .resume_historical_travel(HistoricalLayout::Base)
            .is_err()
    );
    let restored = authority
        .resume_historical_travel(HistoricalLayout::EastMarket)
        .unwrap();
    let travelers = restored.mobility().population();
    assert_eq!(travelers.x(), &[925.0, 1895.0]);
    assert_eq!(travelers.y(), &[910.0, 840.0]);
    assert_eq!(travelers.activity(), &[Activity::Food as u8; 2]);
    assert_eq!(restored.tick(), authority.customers().unwrap().tick());
    assert_eq!(
        restored.road_closure_checkpoint(),
        authority.snapshot().closures
    );
    assert_eq!(authority.snapshot().payroll.wallets, [16, 16]);
    assert_eq!(authority.snapshot().markets.map(|m| m.sales), [1, 1]);
    let default = HistoricalLayout::EastMarket.create_world(2, 1).unwrap();
    assert_eq!(travelers.wallet(), default.mobility().population().wallet()); // not restored money
    assert!(
        authority
            .synchronize_historical_market_frame(&restored)
            .is_err()
    );
    assert!(
        authority
            .serve_customers(PairedCustomerFrame {
                tick: restored.tick() + 1,
                now: restored.time() + 0.16,
                central_arrivals: &[0],
                east_arrivals: &[1],
            })
            .is_err()
    );
    assert!(authority.set_route_closed(1, 10, true).is_err());
    assert!(!invoke(&[command, path.as_os_str()]).status.success());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn malformed_joint_layout_clock_and_receipt_frames_are_refused_in_place() {
    let dir = Temp::new("joint-invalid");
    let path = dir.0.join("joint");
    successful(invoke(&[OsStr::new("travel-joint"), path.as_os_str()]));
    let checkpoint = command_checkpoint::load(&path).unwrap().state;
    let invalid = dir.0.join("mismatch");
    for corrupt in [
        {
            let mut bytes = checkpoint.clone();
            bytes[8] = 1; // Base tag on verified East geometry and books.
            bytes
        },
        {
            let mut bytes = checkpoint.clone();
            // V6 magic/layout/length (13), navigation magic/version (10), then clock.
            let old = f64::from_le_bytes(bytes[23..31].try_into().unwrap());
            bytes[23..31].copy_from_slice(&(old + 1.0).to_le_bytes());
            bytes
        },
    ] {
        command_checkpoint::save(&invalid, &corrupt, &CommandReceipts::default()).unwrap();
        let before = std::fs::read(&invalid).unwrap();
        let rejected = invoke(&[OsStr::new("inspect"), invalid.as_os_str()]);
        assert!(!rejected.status.success());
        assert_eq!(std::fs::read(&invalid).unwrap(), before);
    }
    let mut receipts = CommandReceipts::default();
    receipts
        .record_success("foreign-command-receipt", [7; 32], vec![1])
        .unwrap();
    command_checkpoint::save(&invalid, &checkpoint, &receipts).unwrap();
    let before = std::fs::read(&invalid).unwrap();
    assert!(
        !invoke(&[OsStr::new("inspect"), invalid.as_os_str()])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&invalid).unwrap(), before);
}

fn joint_status(path: &std::path::Path) -> (String, String, String) {
    let output = successful(invoke(&[OsStr::new("joint-status"), path.as_os_str()]));
    let fields: Vec<&str> = output.trim_end().split('\t').collect();
    assert_eq!(fields.len(), 4);
    assert_eq!(fields[0], "joint");
    (fields[1].into(), fields[2].into(), fields[3].into())
}

fn resume(
    from: &std::path::Path,
    into: &std::path::Path,
    tick: &str,
    revision: &str,
    steps: &str,
    unpause: bool,
) -> Output {
    let mut args = vec![
        OsStr::new("resume-joint"),
        from.as_os_str(),
        into.as_os_str(),
        OsStr::new(tick),
        OsStr::new(revision),
        OsStr::new(steps),
    ];
    if unpause {
        args.push(OsStr::new("--unpause"));
    }
    invoke(&args)
}

#[test]
fn guarded_paused_travel_can_continue_across_processes_without_replacing_either_authority() {
    use simumonde_agents::mobility::geography::HistoricalLayout;
    let dir = Temp::new("fork");
    let source = dir.0.join("paused");
    let midpoint = dir.0.join("midpoint");
    let split = dir.0.join("split");
    let continuous = dir.0.join("continuous");
    let output = invoke(&[
        OsStr::new("travel-joint"),
        source.as_os_str(),
        OsStr::new("--pause-in-transit"),
    ]);
    let trace = String::from_utf8_lossy(&output.stderr);
    let route = include_str!("../../../fixtures/historical-place-dispatch-v0.4.126.tsv")
        .lines()
        .find(|line| line.starts_with("reopened-east\t"))
        .unwrap()
        .split('\t')
        .nth(3)
        .unwrap();
    assert!(
        trace
            .lines()
            .any(|line| line == format!("route\teast-reopened-detour\t{route}"))
    );
    assert!(
        successful(output)
            .lines()
            .any(|line| line.starts_with("paused-in-transit\t"))
    );
    let bytes = std::fs::read(&source).unwrap();
    let (tick, revision, phase) = joint_status(&source);
    assert_eq!(phase, "paused");
    assert!(
        !resume(&source, &midpoint, &tick, &revision, "50", false)
            .status
            .success()
    );
    assert!(!midpoint.exists());
    successful(resume(&source, &midpoint, &tick, &revision, "50", true));
    let intermediate = std::fs::read(&midpoint).unwrap();
    let (mid_tick, mid_rev, phase) = joint_status(&midpoint);
    assert_eq!(phase, "running");
    assert_eq!(
        mid_tick.parse::<u64>().unwrap(),
        tick.parse::<u64>().unwrap() + 50
    );
    successful(resume(&midpoint, &split, &mid_tick, &mid_rev, "50", false));
    successful(resume(&source, &continuous, &tick, &revision, "100", true));

    let expected = std::fs::read(&split).unwrap();
    assert_eq!(std::fs::read(&continuous).unwrap(), expected);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(std::fs::read(&midpoint).unwrap(), intermediate);
    let (end_tick, _, _) = joint_status(&split);
    assert_eq!(
        end_tick.parse::<u64>().unwrap(),
        tick.parse::<u64>().unwrap() + 100
    );
    let end = PairedMarketFile::open(&split).unwrap();
    let movement = end
        .resume_historical_travel(HistoricalLayout::EastMarket)
        .unwrap();
    assert_eq!(movement.mobility().population().x(), &[925.0, 1895.0]);
    assert_eq!(movement.mobility().population().route_cursor(), &[4, 6]);
    assert_eq!(end.snapshot().markets.map(|m| m.sales), [1, 1]);
    assert_eq!(end.snapshot().payroll.wallets, [16, 16]);
    assert_eq!(end.snapshot().farm.cash, 20);
    assert_eq!(end.farm_production().unwrap().total_produced, 46);
    assert_eq!(end.snapshot().phase.last_period, 35_700);
    let retry = resume(&source, &continuous, &tick, &revision, "100", true);
    assert!(!retry.status.success() && retry.stdout.is_empty());
    assert_eq!(std::fs::read(&continuous).unwrap(), expected);
}

#[test]
fn wrong_tick_same_tick_foreign_edit_and_late_posting_failure_publish_no_fork() {
    use simumonde_agents::food_queue::fiscal::FiscalLedger;
    let dir = Temp::new("fork-rejected");
    let source = dir.0.join("paused");
    let target = dir.0.join("target");
    successful(invoke(&[
        OsStr::new("travel-joint"),
        source.as_os_str(),
        OsStr::new("--pause-in-transit"),
    ]));
    let baseline = std::fs::read(&source).unwrap();
    let (tick, revision, _) = joint_status(&source);
    assert!(
        !resume(&source, &target, "0", &revision, "1", true)
            .status
            .success()
    );
    assert!(
        !resume(&source, &target, &tick, &revision, "257", true)
            .status
            .success()
    );
    assert_eq!(std::fs::read(&source).unwrap(), baseline);
    assert!(!target.exists());

    // A real authorized edit can leave the movement tick unchanged. The
    // old fingerprint still refuses to fork the edited shared record.
    let mut changed = PairedMarketFile::open(&source).unwrap();
    let mut policy = changed.snapshot().policy;
    policy.farm_open = false;
    changed.set_policy(policy).unwrap();
    let (same_tick, new_revision, _) = joint_status(&source);
    assert_eq!(same_tick, tick);
    assert_ne!(new_revision, revision);
    let after_edit = std::fs::read(&source).unwrap();
    assert!(
        !resume(&source, &target, &tick, &revision, "1", true)
            .status
            .success()
    );
    assert_eq!(std::fs::read(&source).unwrap(), after_edit);
    assert!(!target.exists());

    // The true native purchase later tries to increment the attached global
    // sequence beyond MAX_SAFE. Earlier staged movement (many real ticks)
    // is not published to either path when that late posting fails.
    let term = changed.snapshot().phase.last_period;
    changed
        .attach_public_food_aid(
            FiscalLedger::from_legacy_without_tax(120, 9_007_199_254_740_991, term).unwrap(),
            None,
            0,
        )
        .unwrap();
    let before_fork = std::fs::read(&source).unwrap();
    let (_, current_rev, _) = joint_status(&source);
    let failed = resume(&source, &target, &tick, &current_rev, "100", true);
    assert!(!failed.status.success() && failed.stdout.is_empty());
    assert_eq!(std::fs::read(&source).unwrap(), before_fork);
    assert!(!target.exists());
}

fn base_status(path: &std::path::Path) -> (String, String, String) {
    let output = successful(invoke(&[OsStr::new("joint-status"), path.as_os_str()]));
    let fields: Vec<&str> = output.trim_end().split('\t').collect();
    assert_eq!(fields.len(), 4);
    assert_eq!(fields[0], "joint-base");
    (fields[1].into(), fields[2].into(), fields[3].into())
}

#[test]
fn base_without_east_exact_archive_detour_and_public_joint_resume() {
    use simumonde_agents::mobility::geography::HistoricalLayout;
    let dir = Temp::new("base");
    let source = dir.0.join("paused-base");
    let partial = dir.0.join("midway-base");
    let resumed = dir.0.join("resumed-base");
    let direct = dir.0.join("direct-base");
    let output = invoke(&[OsStr::new("travel-base"), source.as_os_str()]);
    let routes = String::from_utf8(output.stderr.clone()).unwrap();
    let rows = successful(output);
    assert!(!rows.lines().next().unwrap().contains("east"));
    assert!(!routes.contains("east"));
    let reference = include_str!("../../../fixtures/base-market-travel-v0.4.126.tsv");
    for archived in reference.lines().skip(1) {
        let archived: Vec<_> = archived.split('\t').collect();
        let label = archived[0];
        let row: Vec<_> = rows
            .lines()
            .find(|line| line.starts_with(&format!("Base\t{label}\t")))
            .unwrap()
            .split('\t')
            .collect();
        assert_eq!(archived[1], "0");
        assert_eq!(&row[4..], &archived[3..], "{label}");
        if archived[2] == "-" {
            assert!(
                routes
                    .lines()
                    .any(|line| line == format!("dispatch-refused\t{label}"))
            );
        } else {
            assert!(
                routes
                    .lines()
                    .any(|line| line == format!("route\t{label}\t{}", archived[2]))
            );
        }
    }

    let before = std::fs::read(&source).unwrap();
    let initial = PairedMarketFile::open(&source).unwrap();
    assert!(
        initial
            .resume_historical_travel(HistoricalLayout::EastMarket)
            .is_err()
    );
    let initial_world = initial
        .resume_historical_travel(HistoricalLayout::Base)
        .unwrap();
    assert_eq!(initial_world.mobility().occupancy().counts().count(), 5);
    assert!(initial_world.paused());
    assert_eq!(
        initial_world.road_closure_checkpoint().closed_edges,
        [(1, 6)]
    );
    let (tick, rev, phase) = base_status(&source);
    assert_eq!(phase, "paused");
    successful(resume(&source, &partial, &tick, &rev, "30", true));
    let (next_tick, next_rev, _) = base_status(&partial);
    successful(resume(
        &partial, &resumed, &next_tick, &next_rev, "45", false,
    ));
    let output = successful(resume(&source, &direct, &tick, &rev, "75", true));
    assert!(
        output
            .lines()
            .any(|line| line.starts_with("Base\tcontinued\t"))
    );
    assert!(!output.contains("east"));
    let direct_bytes = std::fs::read(&direct).unwrap();
    assert_eq!(std::fs::read(&resumed).unwrap(), direct_bytes);
    assert_eq!(std::fs::read(&source).unwrap(), before);

    let result = PairedMarketFile::open(&resumed).unwrap();
    let snap = result.snapshot();
    let movement = result
        .resume_historical_travel(HistoricalLayout::Base)
        .unwrap();
    assert_eq!(movement.mobility().population().x(), &[925.0]);
    assert_eq!(movement.mobility().population().route_cursor(), &[4]);
    assert_eq!(snap.markets[0].sales, 1);
    assert_eq!(snap.payroll.wallets, [16]);
    assert_eq!(
        snap.farm.cash + snap.markets[0].cash + u64::from(snap.payroll.wallets[0]),
        26
    );
    assert_eq!(snap.markets[1].cash, 0);
    assert_eq!(snap.markets[1].stock, 0);
    assert_eq!(snap.markets[1].sales, 0);
    assert_eq!(snap.markets[1].ledger_seq, 0);
    assert_eq!(snap.payroll.accounts[1].account.wages_paid, 0);
    assert!(!snap.policy.east_open);
    assert!(snap.payroll.claims.is_empty());

    let inspect = successful(invoke(&[OsStr::new("inspect"), resumed.as_os_str()]));
    assert!(
        inspect
            .lines()
            .any(|line| line.starts_with("Base\tinspect\t"))
    );
    assert!(!inspect.contains("east"));
    assert!(
        !invoke(&[OsStr::new("travel-base"), source.as_os_str()])
            .status
            .success()
    );
    assert!(
        !resume(&source, &direct, &tick, &rev, "75", true)
            .status
            .success()
    );
    assert_eq!(std::fs::read(&direct).unwrap(), direct_bytes);
    assert_eq!(std::fs::read(&source).unwrap(), before);
}

#[test]
fn joined_operator_fifo_preserves_both_ages_and_moves_a_real_traveler_after_restart() {
    use simumonde_agents::{
        food_queue::regional_supply::HistoricalFoodWaits, mobility::geography::HistoricalLayout,
        wage::Firm,
    };
    let dir = Temp::new("joined-fifo");
    let source = dir.0.join("source");
    let first = dir.0.join("first");
    let finish = dir.0.join("finish");
    let direct = dir.0.join("direct");
    let invalid = dir.0.join("invalid");
    let start = invoke(&[OsStr::new("travel-fifo"), source.as_os_str()]);
    assert_eq!(
        String::from_utf8_lossy(&start.stderr),
        "route\tfifo-traveler\t1,6,7\n"
    );
    assert!(
        successful(start)
            .contains("fifo-joined\t3\t28800\t1\t1\t0\t1\t0\t1\t0\t0\t100\t4\t0\t0\t5")
    );

    let before = std::fs::read(&source).unwrap();
    let owner = PairedMarketFile::open(&source).unwrap();
    let world = owner
        .resume_historical_travel(HistoricalLayout::EastMarket)
        .unwrap();
    assert_eq!(
        owner
            .customers()
            .unwrap()
            .waiting()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(0, 28802.0), (1, 28801.0), (2, 28802.0), (3, 28801.0)]
    );
    assert_eq!(world.mobility().population().x()[4], 700.0);
    // Last-stage composition validation fails after valid economy/FIFO
    // staging. There must not be a partially initialized file on disk.
    assert!(
        PairedMarketFile::create_historical_travel_waiting(
            &invalid,
            owner.snapshot().clone(),
            &world,
            HistoricalLayout::Base,
            &[90; 5],
            HistoricalFoodWaits {
                tick: world.tick(),
                time: world.time(),
                central: &[],
                east: &[]
            },
        )
        .is_err()
    );
    assert!(!invalid.exists());

    let (tick, rev, phase) = joint_status(&source);
    assert_eq!(phase, "running");
    successful(resume(&source, &first, &tick, &rev, "1", false));
    let after_one = PairedMarketFile::open(&first).unwrap();
    let snap = after_one.snapshot();
    // Independently measured archived v3 save/reopen, then one stock per
    // branch: both older waits buy, irrespective of branch's rotating scan.
    assert_eq!(
        snap.markets.map(|m| (m.cash, m.stock, m.sales)),
        [(2, 0, 1), (3, 0, 1)]
    );
    assert_eq!(snap.payroll.wallets, [20, 18, 20, 17, 20]);
    assert_eq!(
        snap.payroll
            .claims
            .iter()
            .map(|c| c.firm)
            .collect::<Vec<_>>(),
        [Firm::Market, Firm::EastMarket]
    );
    assert_eq!(
        after_one.customers().unwrap().hunger(),
        &[90, 48, 90, 48, 90]
    );
    assert_eq!(
        after_one
            .customers()
            .unwrap()
            .waiting()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(0, 28802.0), (2, 28802.0)]
    );
    let midway = after_one
        .resume_historical_travel(HistoricalLayout::EastMarket)
        .unwrap();
    assert_ne!(midway.mobility().population().y()[4], 680.0);
    let first_bytes = std::fs::read(&first).unwrap();

    let (next_tick, next_rev, _) = joint_status(&first);
    successful(resume(&first, &finish, &next_tick, &next_rev, "80", false));
    successful(resume(&source, &direct, &tick, &rev, "81", false));
    assert_eq!(
        std::fs::read(&finish).unwrap(),
        std::fs::read(&direct).unwrap()
    );
    assert!(
        !resume(&source, &first, &tick, &rev, "1", false)
            .status
            .success()
    );
    assert!(
        !invoke(&[OsStr::new("travel-fifo"), source.as_os_str()])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&source).unwrap(), before);
    assert_eq!(std::fs::read(&first).unwrap(), first_bytes);

    let result = PairedMarketFile::open(&finish).unwrap();
    let arrived = result
        .resume_historical_travel(HistoricalLayout::EastMarket)
        .unwrap();
    assert_eq!(arrived.mobility().population().x()[4], 925.0);
    assert_eq!(arrived.mobility().population().y()[4], 910.0);
    let snapshot = result.snapshot();
    assert_eq!(snapshot.markets.map(|m| m.sales), [1, 1]);
    assert_eq!(
        snapshot
            .payroll
            .accounts
            .iter()
            .map(|p| p.account.wages_paid)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(snapshot.payroll.wallets, [22, 18, 23, 17, 20]);
    assert!(snapshot.payroll.claims.is_empty());
    assert_eq!(
        snapshot
            .payroll
            .wallets
            .iter()
            .map(|&v| u64::from(v))
            .sum::<u64>(),
        100
    );
    assert!(result.customers().unwrap().waiting().contains_key(&4));
}

#[test]
fn paired_recovery_check_is_typed_for_commit_and_never_promotes_a_named_stage() {
    let dir = Temp::new("recovery-check");
    let source = dir.0.join("source");
    let stage = dir.0.join(".simumonde-stage-123-0");
    let absent = dir.0.join("absent");
    let wrong = dir.0.join("wrong-owner");
    successful(invoke(&[OsStr::new("travel-fifo"), source.as_os_str()]));
    let before = std::fs::read(&source).unwrap();
    std::fs::write(&stage, &before).unwrap();
    let check = |committed: &std::path::Path, staging: &std::path::Path| {
        invoke(&[
            OsStr::new("recovery-check"),
            committed.as_os_str(),
            staging.as_os_str(),
        ])
    };
    assert_eq!(
        successful(check(&source, &stage)),
        "committed\tvalid-paired\nstaging\tvalid-envelope\tnot-authoritative\n"
    );
    assert_eq!(
        successful(check(&absent, &stage)),
        "committed\tmissing\nstaging\tvalid-envelope\tnot-authoritative\n"
    );
    assert!(!absent.exists());
    assert!(!check(&source, &absent).status.success());
    assert!(
        !check(
            &source,
            &dir.0.join("nested").join(stage.file_name().unwrap())
        )
        .status
        .success()
    );

    command_checkpoint::save(&wrong, b"not paired state", &CommandReceipts::default()).unwrap();
    let before_wrong = std::fs::read(&wrong).unwrap();
    assert_eq!(
        successful(check(&wrong, &stage)),
        "committed\tinvalid-paired-state\nstaging\tvalid-envelope\tnot-authoritative\n"
    );
    assert!(
        !invoke(&[OsStr::new("joint-status"), stage.as_os_str()])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&wrong).unwrap(), before_wrong);
    assert_eq!(std::fs::read(&source).unwrap(), before);
    assert_eq!(std::fs::read(&stage).unwrap(), before);
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn killed_real_paired_fork_writer_leaves_only_the_old_checkpoint_authoritative() {
    use std::{
        process::Child,
        time::{Duration, Instant},
    };
    struct UncleanChild(Child);
    impl Drop for UncleanChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let dir = Temp::new("killed-paired");
    let directory = dir.0.canonicalize().unwrap();
    let seam_source = directory.join("paired-stage-stop.c");
    let seam = directory.join("paired-stage-stop.so");
    std::fs::write(&seam_source, include_bytes!("support/paired_stage_stop.c")).unwrap();
    let compiled = Command::new("cc")
        .args([
            "-std=c11", "-Wall", "-Wextra", "-Werror", "-fPIC", "-shared", "-o",
        ])
        .arg(&seam)
        .arg(seam_source)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let source = directory.join("source");
    successful(invoke(&[OsStr::new("travel-fifo"), source.as_os_str()]));
    let before = std::fs::read(&source).unwrap();
    let (tick, rev, phase) = joint_status(&source);
    assert_eq!(phase, "running");

    let baseline = directory.join("uninterrupted-fork");
    successful(resume(&source, &baseline, &tick, &rev, "1", false));
    let expected = std::fs::read(&baseline).unwrap();

    for phase in ["header", "synced"] {
        let target = directory.join(format!("interrupted-{phase}"));
        let marker = directory.join(format!("ready-{phase}"));
        let mut writer = UncleanChild(
            Command::new(env!("CARGO_BIN_EXE_simumonde-paired-market"))
                .arg("resume-joint")
                .arg(&source)
                .arg(&target)
                .args([&tick, &rev, "1"])
                .env("LD_PRELOAD", &seam)
                .env("SIMUMONDE_TEST_STAGE_PHASE", phase)
                .env("SIMUMONDE_TEST_STAGE_DIR", &directory)
                .env("SIMUMONDE_TEST_STAGE_MARKER", &marker)
                .spawn()
                .unwrap(),
        );
        let stage = directory.join(format!(".simumonde-stage-{}-0", writer.0.id()));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !marker.is_file() {
            assert!(
                writer.0.try_wait().unwrap().is_none(),
                "{phase} writer exited before stopping"
            );
            assert!(
                Instant::now() < deadline,
                "{phase} writer did not reach boundary"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        writer.0.kill().unwrap();
        assert!(!writer.0.wait().unwrap().success());
        let orphan = std::fs::read(&stage).unwrap();
        let kind = if phase == "synced" {
            assert_eq!(orphan, expected);
            "valid-envelope"
        } else {
            assert_eq!(orphan, expected[..12]);
            "invalid-envelope"
        };
        let report = successful(invoke(&[
            OsStr::new("recovery-check"),
            source.as_os_str(),
            stage.as_os_str(),
        ]));
        assert_eq!(
            report,
            format!("committed\tvalid-paired\nstaging\t{kind}\tnot-authoritative\n")
        );
        assert!(!target.exists());
        assert_eq!(std::fs::read(&source).unwrap(), before);
        assert!(PairedMarketFile::open(&stage).is_err());
        assert_eq!(
            PairedMarketFile::open(&source)
                .unwrap()
                .snapshot()
                .markets
                .map(|m| m.sales),
            [0, 0]
        );

        // Rerun the same guarded command from the old published authority;
        // it must post one real oldest-first purchase per original branch.
        successful(resume(&source, &target, &tick, &rev, "1", false));
        assert_eq!(std::fs::read(&target).unwrap(), expected);
        let reopened = PairedMarketFile::open(&target).unwrap();
        assert_eq!(reopened.snapshot().markets.map(|m| m.sales), [1, 1]);
        assert_eq!(reopened.snapshot().payroll.wallets, [20, 18, 20, 17, 20]);
        assert_eq!(std::fs::read(&stage).unwrap(), orphan);
        assert_eq!(std::fs::read(&source).unwrap(), before);
    }
}

#[test]
fn sealed_paired_waits_bind_to_a_separately_published_native_navigation_file() {
    use simumonde_agents::{
        food_queue::regional_supply::{
            HistoricalFoodWait, HistoricalFoodWaits, WaitingTravelFrontier,
        },
        mobility::geography::HistoricalLayout,
    };
    let dir = Temp::new("waiting-bind");
    let fixture = dir.0.join("fixture");
    let economic = dir.0.join("economic");
    let unsealed = dir.0.join("old-economic");
    let nav = dir.0.join("native-nav");
    let wrong = dir.0.join("wrong-nav");
    let joined = dir.0.join("joined");
    let served = dir.0.join("served");
    successful(invoke(&[OsStr::new("travel-fifo"), fixture.as_os_str()]));
    let layout = HistoricalLayout::EastMarket;
    let original = PairedMarketFile::open(&fixture).unwrap();
    let mut world = original.resume_historical_travel(layout).unwrap();
    world.save_navigation_file(&nav).unwrap();
    let mut economy = PairedMarketFile::create(&economic, original.snapshot().clone()).unwrap();
    let row = |resident_id, since| HistoricalFoodWait { resident_id, since };
    economy
        .attach_historical_waiting(
            &world,
            &[90; 5],
            HistoricalFoodWaits {
                tick: world.tick(),
                time: world.time(),
                central: &[row(1, 28802.0), row(2, 28801.0)],
                east: &[row(3, 28802.0), row(4, 28801.0)],
            },
        )
        .unwrap();
    // Auxiliary financial state can still be attached without rewriting the
    // observation/ages, as the archive-based household seed does.
    economy.attach_household_funding(&[0, 0]).unwrap();
    drop(economy);
    let economy = PairedMarketFile::open(&economic).unwrap();
    let economic_bytes = std::fs::read(&economic).unwrap();
    let navigation_bytes = std::fs::read(&nav).unwrap();
    let frontier = economy.waiting_travel_frontier(&nav, layout).unwrap();
    assert_eq!(frontier.tick, 3);

    let wrapped = command_checkpoint::load(&economic).unwrap().state;
    assert_eq!(&wrapped[..8], b"SMPAIR07");
    // Previously emitted checkpoints had no witnessed source branch. They
    // still load and retain ages, but can't silently assert old geometry.
    let old = &wrapped[11 + 4 * 19..];
    command_checkpoint::save(&unsealed, old, &CommandReceipts::default()).unwrap();
    let old = PairedMarketFile::open(&unsealed).unwrap();
    assert_eq!(
        old.customers().unwrap().waiting(),
        economy.customers().unwrap().waiting()
    );
    assert!(old.waiting_travel_frontier(&nav, layout).is_err());

    let original_nav = world.household_visit_checkpoint();
    let mut disconnected = original_nav.clone();
    disconnected.navigation.agents[4].route_nodes[1] = 4;
    world
        .restore_household_visit_checkpoint(&disconnected)
        .unwrap();
    world.save_navigation_file(&wrong).unwrap();
    assert!(economy.waiting_travel_frontier(&wrong, layout).is_err());
    world
        .restore_household_visit_checkpoint(&original_nav)
        .unwrap();
    let mut moved = original_nav.clone();
    moved.navigation.agents[0].position[0] += 1.0; // same outlet, wrong witnessed position
    world.restore_household_visit_checkpoint(&moved).unwrap();
    world.save_navigation_file(&wrong).unwrap();
    assert!(economy.waiting_travel_frontier(&wrong, layout).is_err());
    world
        .restore_household_visit_checkpoint(&original_nav)
        .unwrap();
    layout.dispatch_to_place(&mut world, 5, "depot").unwrap();
    world.save_navigation_file(&wrong).unwrap();
    assert!(economy.waiting_travel_frontier(&wrong, layout).is_err());
    world
        .restore_household_visit_checkpoint(&original_nav)
        .unwrap();
    world.step(0.5, 8.0).unwrap();
    world.save_navigation_file(&wrong).unwrap();
    assert!(economy.waiting_travel_frontier(&wrong, layout).is_err());
    assert!(
        economy
            .waiting_travel_frontier(&nav, HistoricalLayout::Base)
            .is_err()
    );
    for stale in [
        WaitingTravelFrontier {
            tick: 2,
            ..frontier
        },
        WaitingTravelFrontier {
            economy_revision: frontier.economy_revision ^ 1,
            ..frontier
        },
        WaitingTravelFrontier {
            navigation_revision: frontier.navigation_revision ^ 1,
            ..frontier
        },
    ] {
        assert!(
            economy
                .fork_waiting_historical_travel(&nav, layout, stale, &joined)
                .is_err()
        );
    }
    assert!(
        economy
            .fork_waiting_historical_travel(&wrong, layout, frontier, &joined)
            .is_err()
    );
    assert!(!joined.exists());

    economy
        .fork_waiting_historical_travel(&nav, layout, frontier, &joined)
        .unwrap();
    let published = std::fs::read(&joined).unwrap();
    assert!(
        economy
            .fork_waiting_historical_travel(&nav, layout, frontier, &joined)
            .is_err()
    );
    assert!(
        economy
            .fork_waiting_historical_travel(&nav, layout, frontier, &economic)
            .is_err()
    );
    assert!(
        economy
            .fork_waiting_historical_travel(&nav, layout, frontier, &nav)
            .is_err()
    );
    assert_eq!(std::fs::read(&joined).unwrap(), published);
    let rebound = PairedMarketFile::open(&joined).unwrap();
    assert_eq!(rebound.snapshot(), economy.snapshot());
    assert_eq!(
        rebound.customers().unwrap().waiting(),
        economy.customers().unwrap().waiting()
    );
    assert_eq!(
        rebound.customers().unwrap().household_trust(),
        Some(&[0, 0][..])
    );
    let (tick, rev, phase) = joint_status(&joined);
    assert_eq!(phase, "running");
    successful(resume(&joined, &served, &tick, &rev, "1", false));
    let paid = PairedMarketFile::open(&served).unwrap();
    assert_eq!(
        paid.snapshot().markets.map(|m| (m.cash, m.sales)),
        [(2, 1), (3, 1)]
    );
    assert_eq!(paid.snapshot().payroll.wallets, [20, 18, 20, 17, 20]);
    assert_eq!(
        paid.customers()
            .unwrap()
            .waiting()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(0, 28802.0), (2, 28802.0)]
    );
    let continued = paid.resume_historical_travel(layout).unwrap();
    assert_ne!(continued.mobility().population().y()[4], 680.0);
    assert_eq!(std::fs::read(&economic).unwrap(), economic_bytes);
    assert_eq!(std::fs::read(&nav).unwrap(), navigation_bytes);
}

#[test]
fn guarded_admin_cli_closes_transferred_east_work_then_settles_after_separate_restart() {
    use simumonde_agents::{
        food_queue::{
            FoodMarket, WholesaleSupplier,
            regional_supply::{
                PairedCustomerFrame, PairedMarketPhase, PairedMarketPolicy, PairedMarketSnapshot,
            },
        },
        road::RoadNetwork,
        wage::{
            ArrearsAccount, Firm,
            claim_index::{ClaimIndex, PayrollSettlement},
            payroll_checkpoint::{PayrollCheckpoint, PayrollWorkCheckpoint, PayrollWorkColumns},
        },
    };
    let dir = Temp::new("operator-east-work");
    let file = dir.0.join("owner");
    let retired_source = dir.0.join("audit-only");
    let standalone_source = dir.0.join("standalone-work");
    let ordinary_pair = dir.0.join("ordinary-pair");
    let markets = [0, 7].map(|cash| FoodMarket {
        cash,
        stock: 2,
        price: 4,
        ledger_seq: 0,
        sales: 0,
    });
    let mut claims = ClaimIndex::new(6).unwrap();
    claims.set(Firm::EastMarket, 5, 3).unwrap();
    let debtors = [Firm::Market, Firm::EastMarket].map(|firm| PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash: if firm == Firm::EastMarket { 7 } else { 0 },
            cursor: 0,
            wages_paid: 0,
            ledger_seq: 0,
        },
    });
    let wallets = [20, 20, 8, 20, 20, 20];
    let snapshot = PairedMarketSnapshot {
        phase: PairedMarketPhase {
            last_period: 28_800,
            observed_through: 28_800,
            blocked_periods: 0,
        },
        policy: PairedMarketPolicy {
            farm_open: true,
            central_open: true,
            east_open: true,
        },
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock: 8 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &debtors, &wallets).unwrap(),
        assignments: vec![None, None, None, None, None, Some(Firm::EastMarket)],
    };

    PayrollWorkCheckpoint::close_and_save(
        &standalone_source,
        &mut claims,
        &debtors,
        &wallets,
        PayrollWorkColumns {
            firm: Firm::EastMarket,
            credits: &mut [0.0, 0.0, 0.0, 0.0, 0.0, 400.0],
            remainders: &mut [0.0; 6],
        },
        &[],
    )
    .unwrap();
    let work = PayrollWorkCheckpoint::load_file(&standalone_source).unwrap();
    std::fs::rename(&standalone_source, &retired_source).unwrap();
    let original_work = std::fs::read(&retired_source).unwrap();
    let mut perms = std::fs::metadata(&retired_source).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&retired_source, perms).unwrap();
    drop(PairedMarketFile::create(&ordinary_pair, snapshot.clone()).unwrap());
    drop(PairedMarketFile::create_with_east_work(&file, snapshot, work).unwrap());

    let status =
        |path: &std::path::Path| invoke(&[OsStr::new("east-work-status"), path.as_os_str()]);
    let operate = |command: &str, frontier: &[&str]| {
        invoke(&[
            OsStr::new(command),
            file.as_os_str(),
            OsStr::new(frontier[0]),
            OsStr::new(frontier[1]),
            OsStr::new(frontier[2]),
        ])
    };
    let original = std::fs::read(&file).unwrap();
    assert!(!status(&ordinary_pair).status.success());
    assert!(!status(&retired_source).status.success());
    let mut open = successful(status(&file));
    let current: Vec<_> = open.trim_end().split('\t').collect();
    assert_eq!(&current[..4], ["east-work", "open", "28800", "28800"]);
    assert!(
        !operate("settle-closed-east", &current[2..])
            .status
            .success()
    );
    assert!(
        !operate("close-east-work", &["28801", current[3], current[4]])
            .status
            .success()
    );
    assert!(
        !operate("close-east-work", &[current[2], "28801", current[4]])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&file).unwrap(), original);

    // Independent native attachment changes bytes without moving the clock.
    let mut owner = PairedMarketFile::open(&file).unwrap();
    owner.attach_customers(0, 28_800.0, &[90; 6]).unwrap();
    drop(owner);
    let same_tick_new = std::fs::read(&file).unwrap();
    assert!(!operate("close-east-work", &current[2..]).status.success());
    assert_eq!(std::fs::read(&file).unwrap(), same_tick_new);
    open = successful(status(&file));
    let frontier: Vec<_> = open.trim_end().split('\t').collect();
    assert_eq!(
        successful(operate("close-east-work", &frontier[2..])),
        "closed-east-work\t1\t1\n"
    );

    let committed = std::fs::read(&file).unwrap();
    let closed = successful(status(&file));
    let frontier: Vec<_> = closed.trim_end().split('\t').collect();
    assert_eq!(&frontier[..4], ["east-work", "closed", "28800", "28800"]);
    assert!(!operate("close-east-work", &frontier[2..]).status.success());
    assert_eq!(std::fs::read(&file).unwrap(), committed);

    let mut owner = PairedMarketFile::open(&file).unwrap();
    assert_eq!(owner.snapshot().payroll.claims[0].due, 4);
    assert_eq!(owner.snapshot().payroll.claims[0].firm, Firm::EastMarket);
    assert_eq!(owner.east_work_columns().unwrap().0[5], 0.0);
    assert!(
        owner
            .serve_customers(PairedCustomerFrame {
                tick: 1,
                now: 28_801.0,
                central_arrivals: &[],
                east_arrivals: &[2],
            })
            .unwrap()
            .east_served
            .is_empty()
    );
    drop(owner);
    let already_closed = successful(status(&file));
    let frontier: Vec<_> = already_closed.trim_end().split('\t').collect();
    assert_eq!(
        successful(operate("settle-closed-east", &frontier[2..])),
        "closed-east-period\t29100\t4\t0\n"
    );
    let final_bytes = std::fs::read(&file).unwrap();
    assert!(
        !operate("settle-closed-east", &frontier[2..])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&file).unwrap(), final_bytes);
    let restarted = PairedMarketFile::open(&file).unwrap();
    let result = restarted.snapshot();
    assert_eq!(result.markets[1].cash, 3);
    assert_eq!(result.markets[1].stock, 2);
    assert_eq!(result.markets[1].sales, 0);
    assert_eq!(result.payroll.wallets, [20, 20, 8, 20, 20, 24]);
    assert!(result.payroll.claims.is_empty());
    assert!(!standalone_source.exists());
    assert_eq!(std::fs::read(&retired_source).unwrap(), original_work);
    assert!(
        std::fs::metadata(&retired_source)
            .unwrap()
            .permissions()
            .readonly()
    );
    // Windows will not delete the fixture while marked read only.
    #[cfg(windows)]
    {
        let mut permissions = std::fs::metadata(&retired_source).unwrap().permissions();
        permissions.set_readonly(false);
        std::fs::set_permissions(&retired_source, permissions).unwrap();
    }
}
