//! Single-owner transport for a live synthetic native Pulse worker.
//! The caller owns a local process handle, not a network or clinical session.
use std::{
    io::{BufRead, BufReader, Read},
    process::{Child, ChildStdin, Command},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

use crate::{NativeAdapter, NativeProbeInfo, SimulationError};

const MAX_NATIVE_RECORD: u64 = 512;

struct Pipe {
    child: Child,
    input: Option<ChildStdin>,
    output: Option<Receiver<Result<String, SimulationError>>>,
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
                                .map_err(|_| SimulationError::InvalidProviderOutput)
                        }
                        _ => Err(SimulationError::InvalidProviderOutput),
                    };
                    let failed = value.is_err();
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

    fn record(&self, timeout: Duration) -> Result<String, SimulationError> {
        self.output
            .as_ref()
            .ok_or(SimulationError::ProviderUnavailable)?
            .recv_timeout(timeout)
            .map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => SimulationError::Timeout,
                mpsc::RecvTimeoutError::Disconnected => SimulationError::InvalidProviderOutput,
            })?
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
}

impl WarmSession {
    pub(crate) fn open(
        command: &mut Command,
        info: &NativeProbeInfo,
        timeout: Duration,
    ) -> Result<Self, SimulationError> {
        let pipe = Pipe::open(command)?;
        let ready = pipe.record(timeout)?;
        let start = ready_clock(&ready, info)?;
        Ok(Self {
            pipe: Some(pipe),
            native_revision: info.revision.clone(),
            starting_clock_seconds: start,
        })
    }

    pub fn starting_clock_seconds(&self) -> f64 {
        self.starting_clock_seconds
    }

    pub fn native_revision(&self) -> &str {
        &self.native_revision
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
