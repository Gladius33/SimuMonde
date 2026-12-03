#![forbid(unsafe_code)]

//! Isolated, neutral public-API consumer. The core does not know these components.
mod accumulator;
mod signal;

use simumonde_core::extension_checkpoint::{
    ExtensionCheckpoint, ExtensionProcessor, ExtensionSection,
};
use std::path::Path;

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [action, file] = args.as_slice() else {
        return Err(
            "Usage: external-signal-demo init|status|step|two|reject|wrong-schema FILE".into(),
        );
    };
    let path = Path::new(file);
    let mut specs = [signal::SPEC, accumulator::SPEC];
    if action == "wrong-schema" {
        specs[0].schema.version += 1;
    }
    let mut owner = if action == "init" {
        ExtensionCheckpoint::create(
            path,
            &specs,
            &[
                ExtensionSection {
                    schema: accumulator::SCHEMA,
                    payload: &accumulator::INITIAL,
                },
                ExtensionSection {
                    schema: signal::SCHEMA,
                    payload: &signal::INITIAL,
                },
            ],
        )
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
