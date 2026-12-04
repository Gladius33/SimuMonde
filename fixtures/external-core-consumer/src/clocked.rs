use crate::{SEED, SPECS, accumulator, signal};
use simumonde_core::{
    command_checkpoint::TypedRecoveryFile,
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionReceiptCheck,
        ClockedUpgradeDisposition, ExtensionConverter, ExtensionDraft, ExtensionProcessor,
        ExtensionSchema, ExtensionSnapshot, ExtensionSpec,
    },
    scheduler::Config,
};
use std::path::Path;

const PHASE: u32 = 2;
const TICK_MS: f64 = 100.0;
const PROCESSORS: [ExtensionProcessor<&'static str>; 2] = [
    ExtensionProcessor {
        schema: signal::SCHEMA,
        process: |view, output| {
            let tick = fixed_tick(view)?;
            output
                .extend(&(tick - 4).to_le_bytes())
                .map_err(|_| "signal draft")
        },
    },
    ExtensionProcessor {
        schema: accumulator::SCHEMA,
        process: |view, output| {
            let previous_sample = view
                .get(signal::SCHEMA)
                .and_then(signal::decode)
                .ok_or("signal")?;
            accumulate_at(view, previous_sample, output)
        },
    },
];

type Owner<'a> = ClockedExtensionCheckpoint<'a, &'static str>;

fn accumulate_at(
    view: ExtensionSnapshot<'_>,
    sample: i32,
    output: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    let tick = fixed_tick(view)?;
    let (sum, count) = view
        .get(accumulator::SCHEMA)
        .and_then(accumulator::decode)
        .ok_or("accumulator")?;
    if count + 1 != tick as u64 {
        return Err("nonconsecutive shared clock");
    }
    output
        .extend(&accumulator::encode(
            sum + i64::from(sample + tick),
            count + 1,
        ))
        .map_err(|_| "accumulator draft")
}

const NEW_PHASE: u32 = PHASE + 1;
const WIDE: ExtensionSchema = ExtensionSchema {
    version: signal::SCHEMA.version + 1,
    ..signal::SCHEMA
};

fn wide_signal(bytes: &[u8]) -> Option<i32> {
    let wide = i64::from_le_bytes(bytes.try_into().ok()?);
    let sample = i32::try_from(wide).ok()?;
    (-8..=8).contains(&sample).then_some(sample)
}

const WIDE_SPECS: [ExtensionSpec; 2] = [
    ExtensionSpec {
        schema: WIDE,
        max_payload: 8,
        validate: |bytes| wide_signal(bytes).is_some(),
    },
    accumulator::SPEC,
];
const WIDE_PROCESSORS: [ExtensionProcessor<&'static str>; 2] = [
    ExtensionProcessor {
        schema: WIDE,
        process: |view, output| {
            let tick = fixed_tick(view)?;
            output
                .extend(&i64::from(tick - 4).to_le_bytes())
                .map_err(|_| "wide draft")
        },
    },
    ExtensionProcessor {
        schema: accumulator::SCHEMA,
        process: |view, output| {
            let sample = view.get(WIDE).and_then(wide_signal).ok_or("wide signal")?;
            accumulate_at(view, sample, output)
        },
    },
];
const APPROVALS: [ExtensionConverter<&'static str>; 1] = [ExtensionConverter {
    from: signal::SCHEMA,
    to: WIDE,
    convert: |view, output| {
        if view.step().is_some() {
            return Err("conversion must not advance a tick");
        }
        let sample = view
            .get(signal::SCHEMA)
            .and_then(signal::decode)
            .ok_or("signal")?;
        output
            .extend(&i64::from(sample).to_le_bytes())
            .map_err(|_| "wide output")
    },
}];

pub(super) fn recover(committed: &Path, staging: &Path) -> Result<(), String> {
    fn status(value: TypedRecoveryFile) -> &'static str {
        match value {
            TypedRecoveryFile::ValidState => "valid-clocked-profile",
            TypedRecoveryFile::RejectedState => "incompatible-clocked-profile",
            TypedRecoveryFile::UnsupportedV1 => "unsupported-v1-envelope",
            TypedRecoveryFile::Missing => "missing",
            TypedRecoveryFile::InvalidEnvelope => "invalid-envelope",
            TypedRecoveryFile::NotRegularFile => "not-regular-file",
            TypedRecoveryFile::Unreadable => "unreadable",
        }
    }

    let report = Owner::inspect_recovery(committed, staging, &SPECS, PHASE, &PROCESSORS)
        .map_err(|error| format!("{error:?}"))?;
    println!(
        r#"{{"committed":"{}","staging":"{}","authority":"committed-path-only"}}"#,
        status(report.committed),
        status(report.staging)
    );
    Ok(())
}

pub(super) fn backup(source: &Path, destination: &Path) -> Result<(), String> {
    Owner::backup(source, destination, &SPECS, PHASE, &PROCESSORS)
        .map_err(|error| format!("{error:?}"))?;
    println!(r#"{{"backed_up":true}}"#);
    Ok(())
}

fn preview_upgrade(source: &Path) -> Result<(), String> {
    let owner =
        Owner::open(source, &SPECS, PHASE, &PROCESSORS).map_err(|error| format!("{error:?}"))?;
    let preview = owner
        .preview_upgrade(&WIDE_SPECS, NEW_PHASE, &WIDE_PROCESSORS, &APPROVALS)
        .map_err(|error| format!("{error:?}"))?;
    let sections = preview
        .sections
        .iter()
        .map(|section| {
            let disposition = match section.disposition {
                ClockedUpgradeDisposition::Kept => "kept",
                ClockedUpgradeDisposition::Converted => "converted",
            };
            format!(
                r#"{{"namespace":"{}","target_version":{},"disposition":"{disposition}"}}"#,
                section.schema.namespace, section.schema.version
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    println!(
        r#"{{"published":false,"phase":{},"next_revision":{},"ticks":{},"debt_ms":{},"sections":[{sections}]}}"#,
        preview.target_phase,
        preview.next_revision,
        preview.clock.counters.ticks,
        preview.clock.counters.debt_ms
    );
    Ok(())
}

pub(super) fn upgrade(source: &Path, destination: &Path) -> Result<(), String> {
    let old =
        Owner::open(source, &SPECS, PHASE, &PROCESSORS).map_err(|error| format!("{error:?}"))?;
    let migrated = old
        .upgrade_to(
            destination,
            &WIDE_SPECS,
            NEW_PHASE,
            &WIDE_PROCESSORS,
            &APPROVALS,
        )
        .map_err(|error| format!("{error:?}"))?;
    show(&migrated, WIDE, wide_signal)
}

fn show(
    owner: &Owner<'_>,
    schema: ExtensionSchema,
    decode: fn(&[u8]) -> Option<i32>,
) -> Result<(), String> {
    let clock = owner
        .clock_status()
        .map_err(|error| format!("{error:?}"))?
        .counters;
    let payload = owner.get(schema).ok_or("signal section")?;
    let sample = decode(payload).ok_or("signal")?;
    let (sum, observations) = owner
        .get(accumulator::SCHEMA)
        .and_then(accumulator::decode)
        .ok_or("accumulator")?;
    println!(
        r#"{{"revision":{},"ticks":{},"batch":{},"debt_ms":{},"sample":{sample},"sum":{sum},"observations":{observations}}}"#,
        owner.revision(),
        clock.ticks,
        clock.last_batch,
        clock.debt_ms
    );
    Ok(())
}

fn submit(owner: &mut Owner<'_>, command: ClockedExtensionCommand<'_>) -> Result<(), String> {
    let (receipt, replayed) = match owner
        .submit(command)
        .map_err(|error| format!("{error:?}"))?
    {
        CommandOutcome::Applied(receipt) => (receipt, false),
        CommandOutcome::Replayed(receipt) => (receipt, true),
    };
    println!(
        r#"{{"revision":{},"ticks":{},"batch":{},"replayed":{replayed}}}"#,
        receipt.revision, receipt.clock_ticks, receipt.batch
    );
    Ok(())
}

fn wide_action(action: &str, path: &Path) -> Result<(), String> {
    let mut owner = Owner::open(path, &WIDE_SPECS, NEW_PHASE, &WIDE_PROCESSORS)
        .map_err(|error| format!("{error:?}"))?;
    match action {
        "clock-wide-status" => show(&owner, WIDE, wide_signal),
        "clock-wide-old-command" => submit(&mut owner, COMMANDS[0]),
        "clock-wide-resume" => submit(
            &mut owner,
            ClockedExtensionCommand {
                phase_id: NEW_PHASE,
                elapsed_ms: 0.0,
                ..COMMANDS[0]
            },
        ),
        _ => Err("unknown migrated fixture command".into()),
    }
}

fn fixed_tick(view: ExtensionSnapshot<'_>) -> Result<i32, &'static str> {
    let step = view.step().ok_or("missing shared clock")?;
    if step.delta_seconds != TICK_MS / 1000.0 || !(1..=4).contains(&step.tick) {
        return Err("unexpected fixed step in bounded fixture");
    }
    i32::try_from(step.tick).map_err(|_| "step overflow")
}

const COMMANDS: [ClockedExtensionCommand<'static>; 3] = [
    ClockedExtensionCommand {
        key: "external-clocked-advance",
        phase_id: PHASE,
        expected_revision: 0,
        elapsed_ms: 650.0,
        paused: false,
    },
    ClockedExtensionCommand {
        key: "external-clocked-pause",
        phase_id: PHASE,
        expected_revision: 1,
        elapsed_ms: 777.0,
        paused: true,
    },
    ClockedExtensionCommand {
        key: "external-clocked-resume",
        phase_id: PHASE,
        expected_revision: 2,
        elapsed_ms: 0.0,
        paused: false,
    },
];

pub(super) fn run(action: &str, path: &Path) -> Result<(), String> {
    if action == "clock-first-receipt" {
        let outcome = Owner::check_receipt(path, &SPECS, PHASE, &PROCESSORS, COMMANDS[0])
            .map_err(|error| format!("{error:?}"))?;
        match outcome {
            ClockedExtensionReceiptCheck::Matched(receipt) => println!(
                r#"{{"outcome":"matched","revision":{},"ticks":{},"batch":{}}}"#,
                receipt.revision, receipt.clock_ticks, receipt.batch
            ),
            ClockedExtensionReceiptCheck::Conflict => println!(r#"{{"outcome":"conflict"}}"#),
            ClockedExtensionReceiptCheck::UnknownOrEvicted => {
                println!(r#"{{"outcome":"unknown-or-evicted"}}"#)
            }
        }
        return Ok(());
    }
    if action == "clock-preview-upgrade" {
        return preview_upgrade(path);
    }
    if action.starts_with("clock-wide-") {
        return wide_action(action, path);
    }
    let mut owner = if action == "clock-init" {
        ClockedExtensionCheckpoint::create(
            path,
            &SPECS,
            &SEED,
            PHASE,
            &PROCESSORS,
            Config {
                tick_ms: TICK_MS,
                max_catch_up: 2,
                ..Config::default()
            },
        )
    } else {
        ClockedExtensionCheckpoint::open(path, &SPECS, PHASE, &PROCESSORS)
    }
    .map_err(|error| format!("{error:?}"))?;

    let commands = match action {
        "clock-advance" => &COMMANDS[0..1],
        "clock-pause" => &COMMANDS[1..2],
        "clock-resume" => &COMMANDS[2..3],
        "clock-all" => &COMMANDS[..],
        "clock-init" | "clock-status" => return show(&owner, signal::SCHEMA, signal::decode),
        _ => return Err("unknown clocked fixture command".into()),
    };
    for &command in commands {
        submit(&mut owner, command)?;
    }
    Ok(())
}
