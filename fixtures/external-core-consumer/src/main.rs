#![forbid(unsafe_code)]

//! Isolated, neutral public-API consumer. The core does not know these components.
mod accumulator;
mod clocked;
mod signal;

use simumonde_core::{
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ExtensionCheckpoint, ExtensionPhaseCommand, ExtensionProcessor, ExtensionSection,
        ReceiptedExtensionCheckpoint,
    },
};
use std::path::Path;

const PHASE_ID: u32 = 1;
const SPECS: [simumonde_core::extension_checkpoint::ExtensionSpec; 2] =
    [signal::SPEC, accumulator::SPEC];
const SEED: [ExtensionSection<'static>; 2] = [
    ExtensionSection {
        schema: accumulator::SCHEMA,
        payload: &accumulator::INITIAL,
    },
    ExtensionSection {
        schema: signal::SCHEMA,
        payload: &signal::INITIAL,
    },
];
const PROCESSORS: [ExtensionProcessor<&'static str>; 2] =
    [signal::PROCESSOR, accumulator::PROCESSOR];

fn receipted(action: &str, path: &Path) -> Result<(), String> {
    let mut owner = if action == "receipt-init" {
        ReceiptedExtensionCheckpoint::create(path, &SPECS, &SEED, PHASE_ID, &PROCESSORS)
    } else {
        ReceiptedExtensionCheckpoint::open(path, &SPECS, PHASE_ID, &PROCESSORS)
    }
    .map_err(|error| format!("{error:?}"))?;
    let mut submit = |key, expected_revision| {
        let (receipt, replayed) = match owner
            .submit(ExtensionPhaseCommand {
                key,
                phase_id: PHASE_ID,
                expected_revision,
            })
            .map_err(|error| format!("{error:?}"))?
        {
            CommandOutcome::Applied(receipt) => (receipt, false),
            CommandOutcome::Replayed(receipt) => (receipt, true),
        };
        println!(
            r#"{{"revision":{},"changed":{},"replayed":{replayed}}}"#,
            receipt.revision, receipt.changed
        );
        Ok(())
    };
    match action {
        "receipt-first" => return submit("external-phase-first", 0),
        "receipt-second" => return submit("external-phase-second", 1),
        "receipt-two" => {
            submit("external-phase-first", 0)?;
            return submit("external-phase-second", 1);
        }
        "receipt-conflict" => return submit("external-phase-first", 1),
        "receipt-stale" => return submit("external-phase-other", 0),
        "receipt-init" | "receipt-status" => {}
        _ => return Err("unknown receipted fixture command".into()),
    }
    let sample = owner
        .get(signal::SCHEMA)
        .and_then(signal::decode)
        .ok_or("missing signal")?;
    let (sum, count) = owner
        .get(accumulator::SCHEMA)
        .and_then(accumulator::decode)
        .ok_or("missing accumulator")?;
    println!(
        r#"{{"revision":{},"sample":{sample},"sum":{sum},"observations":{count}}}"#,
        owner.revision()
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(action @ ("clock-upgrade" | "clock-backup" | "clock-recovery")) =
        args.first().and_then(|action| action.to_str())
    {
        let [_, first, second] = args.as_slice() else {
            return Err(format!("Usage: external-signal-demo {action} FIRST SECOND"));
        };
        let (first, second) = (Path::new(first), Path::new(second));
        return match action {
            "clock-upgrade" => clocked::upgrade(first, second),
            "clock-backup" => clocked::backup(first, second),
            "clock-recovery" => clocked::recover(first, second),
            _ => unreachable!("matched two-path clocked operation"),
        };
    }
    let [action, file] = args.as_slice() else {
        return Err(
            "Usage: external-signal-demo init|status|step|two|reject|wrong-schema|receipt-{init,status,first,second,two,conflict,stale}|clock-{init,status,preview-upgrade,first-receipt,advance,pause,resume,all,wide-status,wide-resume,wide-old-command} FILE | clock-{upgrade,backup} SOURCE DESTINATION | clock-recovery COMMITTED STAGE".into(),
        );
    };
    let path = Path::new(file);
    if let Some(action) = action
        .to_str()
        .filter(|action| action.starts_with("receipt-"))
    {
        return receipted(action, path);
    }
    if let Some(action) = action
        .to_str()
        .filter(|action| action.starts_with("clock-"))
    {
        return clocked::run(action, path);
    }
    let mut specs = SPECS;
    if action == "wrong-schema" {
        specs[0].schema.version += 1;
    }
    let mut owner = if action == "init" {
        ExtensionCheckpoint::create(path, &specs, &SEED)
    } else {
        ExtensionCheckpoint::open(path, &specs)
    }
    .map_err(|error| format!("{error:?}"))?;

    match action.to_str() {
        Some("init" | "status" | "wrong-schema") => {}
        Some("step") => {
            owner
                .process(&[signal::PROCESSOR, accumulator::PROCESSOR])
                .map_err(|error| format!("{error:?}"))?;
        }
        Some("two") => {
            for _ in 0..2 {
                owner
                    .process(&[accumulator::PROCESSOR, signal::PROCESSOR])
                    .map_err(|error| format!("{error:?}"))?;
            }
        }
        Some("reject") => {
            owner
                .process(&[
                    accumulator::PROCESSOR,
                    ExtensionProcessor {
                        schema: signal::SCHEMA,
                        process: |_, draft| {
                            draft
                                .extend(&100i32.to_le_bytes())
                                .map_err(|_| "signal draft")?;
                            Ok(())
                        },
                    },
                ])
                .map_err(|error| format!("{error:?}"))?;
        }
        _ => return Err("unknown fixture command".into()),
    }
    let sample = owner
        .get(signal::SCHEMA)
        .and_then(signal::decode)
        .ok_or("missing signal")?;
    let (sum, count) = owner
        .get(accumulator::SCHEMA)
        .and_then(accumulator::decode)
        .ok_or("missing accumulator")?;
    println!(r#"{{"sample":{sample},"sum":{sum},"observations":{count}}}"#);
    Ok(())
}

fn main() -> std::process::ExitCode {
    if let Err(error) = run() {
        eprintln!("{error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
