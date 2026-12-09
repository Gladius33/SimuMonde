//! Offline producer archive and receiver resume. Inputs are never rewritten.
use simumonde_core::observation_history::{
    MAX_RETAINED_FRAMES, ObservationHistory, ObservationReplica, ResumeOutcome, View,
};
use simumonde_core::render_frame::{ClockedObservation, ObservationFrame};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufReader, Read};

const USAGE: &str = "simumonde-observer archive EPOCH LIMIT RETAIN REVISION FRAME [REVISION FRAME ...]\nsimumonde-observer archive-clocked GENERATION PHASE LIMIT RETAIN FRAME [FRAME ...]\nsimumonde-observer append-clocked GENERATION PHASE ARCHIVE FRAME [FRAME ...]\nsimumonde-observer resume ARCHIVE [BASELINE]\nsimumonde-observer check-resume ARCHIVE BASELINE\nsimumonde-observer resume-new ARCHIVE BASELINE DESTINATION\nsimumonde-observer verify-resume ARCHIVE BASELINE CANDIDATE\nsimumonde-observer frame BASELINE";

fn number<T: std::str::FromStr>(arg: &OsStr) -> Result<T, String> {
    arg.to_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "invalid number".into())
}

fn input(path: &OsStr) -> Result<BufReader<File>, String> {
    File::open(path)
        .map(BufReader::new)
        .map_err(|error| error.to_string())
}

fn accept_clocked(
    mut history: ObservationHistory,
    generation: u32,
    phase: u32,
    files: &[std::ffi::OsString],
) -> Result<(), String> {
    for file in files {
        let observation = ClockedObservation::read_exact_from(input(file)?, phase)
            .map_err(|error| format!("{error:?}"))?;
        history
            .publish_clocked(generation, observation)
            .map_err(|error| format!("{error:?}"))?;
    }
    history
        .write_archive(io::stdout().lock())
        .map_err(|error| format!("{error:?}"))
}

fn prepare_retained(
    archive: &OsStr,
    baseline: &OsStr,
) -> Result<(ObservationReplica, ResumeOutcome), String> {
    let history =
        ObservationHistory::read_archive(input(archive)?).map_err(|error| format!("{error:?}"))?;
    let mut replica = ObservationReplica::read_snapshot(input(baseline)?)
        .map_err(|error| format!("{error:?}"))?;
    let outcome = replica
        .resume_retained(&history)
        .map_err(|error| format!("{error:?}"))?;
    Ok((replica, outcome))
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .take(2 * MAX_RETAINED_FRAMES + 5)
        .collect();
    match args.first().and_then(|arg| arg.to_str()) {
        Some("archive")
            if (6..=2 * MAX_RETAINED_FRAMES + 4).contains(&args.len()) && args.len() % 2 == 0 =>
        {
            let view = View {
                epoch: number(&args[1])?,
                agent_limit: number(&args[2])?,
            };
            let mut history = ObservationHistory::new(view, number(&args[3])?)
                .map_err(|error| format!("{error:?}"))?;
            for pair in args[4..].as_chunks::<2>().0 {
                let mut file = input(&pair[1])?;
                let frame = ObservationFrame::read_from(&mut file)
                    .map_err(|error| format!("{error:?}"))?
                    .ok_or("missing frame")?;
                if file.read(&mut [0]).map_err(|error| error.to_string())? != 0 {
                    return Err("trailing frame data".into());
                }
                history
                    .publish(number(&pair[0])?, frame)
                    .map_err(|error| format!("{error:?}"))?;
            }
            history
                .write_archive(io::stdout().lock())
                .map_err(|error| format!("{error:?}"))
        }
        Some("archive-clocked") if (6..=5 + MAX_RETAINED_FRAMES).contains(&args.len()) => {
            let generation = number(&args[1])?;
            let phase = number(&args[2])?;
            let view = View::clocked(generation, phase, number(&args[3])?)
                .map_err(|error| format!("{error:?}"))?;
            let history = ObservationHistory::new(view, number(&args[4])?)
                .map_err(|error| format!("{error:?}"))?;
            accept_clocked(history, generation, phase, &args[5..])
        }
        Some("append-clocked") if (5..=4 + MAX_RETAINED_FRAMES).contains(&args.len()) => {
            let history = ObservationHistory::read_archive(input(&args[3])?)
                .map_err(|error| format!("{error:?}"))?;
            accept_clocked(history, number(&args[1])?, number(&args[2])?, &args[4..])
        }
        Some("resume") if (2..=3).contains(&args.len()) => {
            let history = ObservationHistory::read_archive(input(&args[1])?)
                .map_err(|error| format!("{error:?}"))?;
            let mut replica = if let Some(baseline) = args.get(2) {
                ObservationReplica::read_snapshot(input(baseline)?)
                    .map_err(|error| format!("{error:?}"))?
            } else {
                ObservationReplica::default()
            };
            let outcome = replica
                .resume_from(&history)
                .map_err(|error| format!("{error:?}"))?;
            if outcome == ResumeOutcome::Empty {
                return Err("empty observation archive".into());
            }
            replica
                .write_snapshot(io::stdout().lock())
                .map_err(|error| format!("{error:?}"))?;
            eprintln!("{outcome:?}");
            Ok(())
        }
        Some("check-resume") if args.len() == 3 => {
            let (replica, outcome) = prepare_retained(&args[1], &args[2])?;
            let (cursor, frame) = replica.current().ok_or("missing receiver frame")?;
            println!(
                "simumonde-observer-retained-v1 {:?} epoch={} revision={} tick={}",
                outcome, cursor.view.epoch, cursor.revision, frame.tick,
            );
            Ok(())
        }
        Some("resume-new") if args.len() == 4 => {
            let (replica, outcome) = prepare_retained(&args[1], &args[2])?;
            replica
                .publish_snapshot(std::path::Path::new(&args[3]))
                .map_err(|error| format!("{error:?}"))?;
            eprintln!("{outcome:?}");
            Ok(())
        }
        Some("verify-resume") if args.len() == 4 => {
            let (replica, _) = prepare_retained(&args[1], &args[2])?;
            let mut expected = Vec::new();
            replica
                .write_snapshot(&mut expected)
                .map_err(|error| format!("{error:?}"))?;
            let mut observed = Vec::new();
            input(&args[3])?
                .take(expected.len() as u64 + 1)
                .read_to_end(&mut observed)
                .map_err(|error| error.to_string())?;
            if observed != expected {
                return Err(
                    "candidate bytes differ from the exact retained observation resume".into(),
                );
            }
            println!("simumonde-observer-retained-v1 exact");
            Ok(())
        }
        Some("frame") if args.len() == 2 => {
            let observer = ObservationReplica::read_snapshot(input(&args[1])?)
                .map_err(|error| format!("{error:?}"))?;
            let (_, frame) = observer.current().ok_or("missing receiver frame")?;
            frame
                .write_to(io::stdout().lock())
                .map_err(|error| format!("{error:?}"))
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
