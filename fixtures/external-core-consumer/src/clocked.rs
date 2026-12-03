use crate::{SEED, SPECS, accumulator, signal};
use simumonde_core::{
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ExtensionProcessor, ExtensionSnapshot,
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
            let tick = fixed_tick(view)?;
            let previous_sample = view
                .get(signal::SCHEMA)
                .and_then(signal::decode)
                .ok_or("signal")?;
            let (sum, count) = view
                .get(accumulator::SCHEMA)
                .and_then(accumulator::decode)
                .ok_or("accumulator")?;
            if count + 1 != tick as u64 {
                return Err("nonconsecutive shared clock");
            }
            output
                .extend(&accumulator::encode(
                    sum + i64::from(previous_sample + tick),
                    count + 1,
                ))
                .map_err(|_| "accumulator draft")
        },
    },
];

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
        "clock-init" | "clock-status" => {
            let clock = owner
                .clock_status()
                .map_err(|error| format!("{error:?}"))?
                .counters;
            let sample = owner
                .get(signal::SCHEMA)
                .and_then(signal::decode)
                .ok_or("signal")?;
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
            return Ok(());
        }
        _ => return Err("unknown clocked fixture command".into()),
    };
    for &command in commands {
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
    }
    Ok(())
}
