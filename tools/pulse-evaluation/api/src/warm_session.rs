//! Single-owner transport for a live synthetic native Pulse worker.
//! The caller owns a local process handle, not a network or clinical session.
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, Command},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use crate::{
    NativeAdapter, NativeProbeInfo, SimulationError,
    warm::{MAX_WARM_STEPS, WarmObservation, WarmStep, decode_step, valid_step},
};

const MAX_NATIVE_RECORD: u64 = 512;
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const STEP_TIMEOUT: Duration = Duration::from_secs(30);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

struct Pipe {
    child: Child,
    input: Option<ChildStdin>,
    output: Option<Receiver<Result<Option<String>, SimulationError>>>,
}

impl Pipe {
    fn open(command: &mut Command) -> Result<Self, SimulationError> {
        let child = command
            .spawn()
            .map_err(|_| SimulationError::ProviderUnavailable)?;
        let mut pipe = Self {
            child,
            input: None,
            output: None,
        };
        let input = pipe
            .child
            .stdin
            .take()
            .ok_or(SimulationError::ProviderUnavailable)?;
        let stdout = pipe
            .child
            .stdout
            .take()
            .ok_or(SimulationError::ProviderUnavailable)?;
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("simumonde-warm-stdout".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut raw = Vec::new();
                    // Read one bounded record, preserving buffered bytes for the next one.
                    let got =
                        Read::take(&mut reader, MAX_NATIVE_RECORD).read_until(b'\n', &mut raw);
                    let value = match got {
                        Ok(n) if n > 0 && raw.last() == Some(&b'\n') && raw.is_ascii() => {
                            String::from_utf8(raw)
                                .map(Some)
                                .map_err(|_| SimulationError::InvalidProviderOutput)
                        }
                        Ok(0) => Ok(None),
                        _ => Err(SimulationError::InvalidProviderOutput),
                    };
                    let failed = !matches!(value, Ok(Some(_)));
                    if sender.send(value).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|_| SimulationError::ProviderUnavailable)?;
        pipe.input = Some(input);
        pipe.output = Some(receiver);
        Ok(pipe)
    }

    fn record(&self, timeout: Duration) -> Result<Option<String>, SimulationError> {
        self.output
            .as_ref()
            .ok_or(SimulationError::ProviderUnavailable)?
            .recv_timeout(timeout)
            .map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => SimulationError::Timeout,
                mpsc::RecvTimeoutError::Disconnected => SimulationError::InvalidProviderOutput,
            })?
    }
    fn transmit(&mut self, command: String) -> Result<(), SimulationError> {
        let mut input = self
            .input
            .take()
            .ok_or(SimulationError::ProviderUnavailable)?;
        let (sender, receiver) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("simumonde-warm-stdin".into())
            .spawn(move || {
                let result = input
                    .write_all(command.as_bytes())
                    .and_then(|_| input.flush());
                let _ = sender.send((input, result));
            })
            .map_err(|_| SimulationError::ProviderUnavailable)?;
        let (input, result) = receiver.recv_timeout(WRITE_TIMEOUT).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => SimulationError::Timeout,
            mpsc::RecvTimeoutError::Disconnected => SimulationError::ProviderUnavailable,
        })?;
        result.map_err(|_| SimulationError::ProviderUnavailable)?;
        self.input = Some(input);
        Ok(())
    }

    fn finish(&mut self, count: usize, elapsed: u32) -> Result<(), SimulationError> {
        self.transmit("quit\n".into())?;
        self.input.take();
        let start = Instant::now();
        let record = self
            .record(CLOSE_TIMEOUT)?
            .ok_or(SimulationError::InvalidProviderOutput)?;
        let expected = format!("complete\t{count}\t{elapsed}");
        if record.trim_end_matches(['\r', '\n']) != expected
            || self
                .record(CLOSE_TIMEOUT.saturating_sub(start.elapsed()))?
                .is_some()
        {
            return Err(SimulationError::InvalidProviderOutput);
        }
        loop {
            if let Some(status) = self
                .child
                .try_wait()
                .map_err(|_| SimulationError::ProviderUnavailable)?
            {
                return if status.success() {
                    Ok(())
                } else {
                    Err(SimulationError::ProviderUnavailable)
                };
            }
            if start.elapsed() >= CLOSE_TIMEOUT {
                return Err(SimulationError::Timeout);
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.input.take();
        self.output.take();
        // Always reap. A failure to obtain or verify a receipt does not leave
        // a native worker active in the background.
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub struct WarmSession {
    pipe: Option<Pipe>,
    native_revision: String,
    starting_clock_seconds: f64,
    elapsed_ms: u32,
    accepted_steps: usize,
    last_clock_seconds: f64,
}

impl WarmSession {
    pub(crate) fn open(
        command: &mut Command,
        info: &NativeProbeInfo,
        timeout: Duration,
    ) -> Result<Self, SimulationError> {
        let pipe = Pipe::open(command)?;
        let ready = pipe
            .record(timeout)?
            .ok_or(SimulationError::InvalidProviderOutput)?;
        let start = ready_clock(&ready, info)?;
        Ok(Self {
            pipe: Some(pipe),
            native_revision: info.revision.clone(),
            starting_clock_seconds: start,
            elapsed_ms: 0,
            accepted_steps: 0,
            last_clock_seconds: start,
        })
    }

    pub fn starting_clock_seconds(&self) -> f64 {
        self.starting_clock_seconds
    }

    pub fn native_revision(&self) -> &str {
        &self.native_revision
    }

    /// Advances after a valid prior acknowledgment. If the write or receipt
    /// is uncertain, the worker is reaped and the same handle cannot retry.
    pub fn advance(&mut self, step: WarmStep) -> Result<WarmObservation, SimulationError> {
        if self.accepted_steps >= MAX_WARM_STEPS || !valid_step(self.elapsed_ms, step) {
            return Err(SimulationError::InvalidWarmPlan);
        }
        let pipe = self
            .pipe
            .as_mut()
            .ok_or(SimulationError::ProviderUnavailable)?;
        let result = pipe
            .transmit(format!(
                "step\t{}\t{}\n",
                step.end_ms, step.normalized_level
            ))
            .and_then(|_| pipe.record(STEP_TIMEOUT))
            .and_then(|line| line.ok_or(SimulationError::InvalidProviderOutput))
            .and_then(|line| {
                decode_step(
                    line.trim_end_matches(['\r', '\n']),
                    step,
                    self.starting_clock_seconds,
                    self.last_clock_seconds,
                )
            });
        match result {
            Ok(row) => {
                self.elapsed_ms = row.end_ms;
                self.last_clock_seconds = row.observation.simulation_seconds;
                self.accepted_steps += 1;
                Ok(row)
            }
            Err(error) => {
                self.pipe.take();
                Err(error)
            }
        }
    }

    pub fn finish(mut self) -> Result<(), SimulationError> {
        if self.accepted_steps == 0 {
            return Err(SimulationError::InvalidWarmPlan);
        }
        self.pipe
            .as_mut()
            .ok_or(SimulationError::ProviderUnavailable)?
            .finish(self.accepted_steps, self.elapsed_ms)
    }

    /// Abort explicitly; dropping the handle has the same reaping semantics.
    pub fn abort(mut self) {
        self.pipe.take();
    }
}

fn ready_clock(raw: &str, info: &NativeProbeInfo) -> Result<f64, SimulationError> {
    use SimulationError::{InvalidProviderOutput, UnexpectedProvider};
    let raw = raw.strip_suffix('\n').ok_or(InvalidProviderOutput)?;
    let fields = raw
        .strip_suffix('\r')
        .unwrap_or(raw)
        .split('\t')
        .collect::<Vec<_>>();
    let ["simumonde-native-warm-session-v1", version, revision, clock] = fields.as_slice() else {
        return Err(InvalidProviderOutput);
    };
    if info.provider != "pulse-4.4.0"
        || info.version != *version
        || info.revision != *revision
        || !NativeAdapter::Pulse.accepts_revision(revision)
    {
        return Err(UnexpectedProvider);
    }
    clock
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or(InvalidProviderOutput)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readiness_requires_exact_native_identity_and_a_finite_initial_clock() {
        let info = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "data-layout-checked",
        };
        let good = "simumonde-native-warm-session-v1\t4.4.0\t5e29e5b\t5\n";
        assert_eq!(ready_clock(good, &info).unwrap(), 5.0);
        for bad in [
            good.replace("5e29e5b", "5e29e5b1"),
            good.replace("\t5\n", "\tNaN\n"),
            good.trim().into(),
        ] {
            assert!(ready_clock(&bad, &info).is_err());
        }
    }
}
