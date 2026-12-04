//! Fixed-rate view of the latest committed observations, not the underlying
//! state. The view holds the last observation; it never invents measurements
//! between authored steps or reads from the future.

use core::fmt;

use crate::{
    authored_program::AuthoredProgramError,
    authored_restart::authored_boundaries,
    authored_runner::{AuthoredRunError, run_authored},
    synthetic_observation::{ObservationChannel, Reading, observe},
    synthetic_sampling::{SamplingError, sample_indices},
};

#[derive(Debug)]
pub enum AuthoredObserveError {
    Program(AuthoredProgramError),
    Run(AuthoredRunError),
    Sampling(SamplingError),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObservationFrame {
    pub sampled_ms: u64,
    pub reading: Option<Reading>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AuthoredObservationView {
    channel: ObservationChannel,
    period_ms: u64,
    pub frames: Vec<ObservationFrame>,
}

/// Execute a bounded fictional program and project only the requested channel
/// at causal sampling boundaries. Fail without exposing a partial trace.
pub fn observe_authored(
    program: &[u8],
    period_ms: u64,
    channel: ObservationChannel,
) -> Result<AuthoredObservationView, AuthoredObserveError> {
    let boundaries = authored_boundaries(program).map_err(AuthoredObserveError::Program)?;
    let run = run_authored(&boundaries).map_err(AuthoredObserveError::Run)?;
    let times = run
        .observations
        .iter()
        .map(|row| row.result.committed.elapsed.as_millis())
        .collect::<Vec<_>>();
    let grid = sample_indices(&times, period_ms).map_err(AuthoredObserveError::Sampling)?;
    let frames = grid
        .into_iter()
        .map(|sample| ObservationFrame {
            sampled_ms: sample.elapsed_ms,
            reading: sample
                .source_index
                .map(|index| observe(&run.observations[index].result.committed, channel)),
        })
        .collect();
    Ok(AuthoredObservationView {
        channel,
        period_ms,
        frames,
    })
}

impl fmt::Display for AuthoredObservationView {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "schema=1")?;
        writeln!(out, "fixture=authored-observation")?;
        writeln!(out, "intended_use=fictional-simulation")?;
        writeln!(out, "period_ms={}", self.period_ms)?;
        writeln!(out, "channel={}", self.channel.as_str())?;
        writeln!(out, "unit={}", self.channel.unit().as_str())?;
        writeln!(out, "sampled_ms\tsource_ms\tstatus\tvalue")?;
        for frame in &self.frames {
            if let Some(reading) = &frame.reading {
                let elapsed = reading.elapsed.as_millis();
                if let Some(value) = reading.value() {
                    writeln!(
                        out,
                        "{}\t{}\tavailable\t{}",
                        frame.sampled_ms, elapsed, value
                    )?;
                } else {
                    writeln!(out, "{}\t{}\tunavailable\t", frame.sampled_ms, elapsed)?;
                }
            } else {
                writeln!(out, "{}\t\tno-source\t", frame.sampled_ms)?;
            }
        }
        Ok(())
    }
}
