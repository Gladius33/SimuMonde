//! Offline read of two frozen published observations. This command never
//! opens a writable handle, issues a simulation command or serves a UI.
use simumonde_core::{
    observation_sample::{PositionSource, estimate_observed_position},
    render_frame::{ClockedObservation, FRAME_AGENT_LIMIT},
};
use std::{
    ffi::OsString,
    fs::{File, symlink_metadata},
    io::Read,
    path::Path,
};

const MAX_FRAME: usize = 8 + 4 + 8 + 28 + FRAME_AGENT_LIMIT * 13;

fn open_frame(path: &Path, phase: u32) -> Result<ClockedObservation, String> {
    let bad = "expected one bounded local observation file".to_owned();
    let before = symlink_metadata(path).map_err(|_| bad.clone())?;
    if !before.is_file() || before.len() > MAX_FRAME as u64 {
        return Err(bad);
    }
    let input = File::open(path).map_err(|_| bad.clone())?;
    let actual = input.metadata().map_err(|_| bad.clone())?;
    if !actual.is_file() || actual.len() != before.len() {
        return Err(bad);
    }
    let mut buffer = Vec::new();
    input
        .take((MAX_FRAME + 1) as u64)
        .read_to_end(&mut buffer)
        .map_err(|_| bad.clone())?;
    if buffer.len() != actual.len() as usize {
        return Err(bad);
    }
    ClockedObservation::read_exact_from(&buffer[..], phase)
        .map_err(|_| "invalid or unrelated clocked observation frame".to_owned())
}

fn positive(u: &OsString) -> Option<u32> {
    u.to_str()
        .filter(|s| !s.starts_with('0') && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit()))?
        .parse::<u32>()
        .ok()
        .filter(|n| *n != 0)
}

pub(super) fn run(args: &[OsString]) -> Result<String, String> {
    let [older, newer, phase, id, seconds] = args else {
        return Err(
            "sample-position requires older, newer, phase, resident ID and time".to_owned(),
        );
    };
    let phase = positive(phase).ok_or("invalid phase")?;
    let id = positive(id).ok_or("invalid resident ID")?;
    let time = seconds
        .to_str()
        .filter(|s| s.len() <= 32)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|t| t.is_finite())
        .ok_or("invalid observation time")?;
    let older = open_frame(Path::new(older), phase)?;
    let newer = open_frame(Path::new(newer), phase)?;
    let position = estimate_observed_position(&older, &newer, id, time)
        .map_err(|_| "invalid observation order".to_owned())?
        .ok_or("resident absent from newer observation")?;
    let source = match position.source {
        PositionSource::OlderEndpoint => "older-endpoint",
        PositionSource::NewerEndpoint => "newer-endpoint",
        PositionSource::Interpolated => "interpolated",
        PositionSource::NewerOnly => "newer-only",
        PositionSource::CoincidentNewer => "coincident-newer",
    };
    Ok(format!(
        "simumonde-position-estimate-v1\nphase\tolder_revision\tnewer_revision\tresident\trequested_seconds\tx\ty\tsource\n{phase}\t{}\t{}\t{id}\t{time}\t{}\t{}\t{source}\n",
        older.revision, newer.revision, position.xy[0], position.xy[1]
    ))
}
