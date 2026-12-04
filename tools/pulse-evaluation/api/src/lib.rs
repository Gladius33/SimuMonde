//! Technical boundary rehearsal. The adapter does not generate any physiology.
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SexModel {
    Male,
    Female,
}

#[derive(Debug, Clone, Copy)]
pub struct SyntheticProfile {
    pub sex_model: SexModel,
    pub age_years: f64,
    pub height_m: f64,
    pub weight_kg: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Action<'a> {
    pub id: &'a str,
    pub normalized_level: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct SimulationRequest<'a> {
    pub profile: SyntheticProfile,
    pub action: Action<'a>,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Observation {
    pub simulation_seconds: f64,
    pub heart_rate_per_min: f64,
    pub breaths_per_min: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trace {
    pub before: Observation,
    pub after: Observation,
    pub resumed_within_probe_tolerance: bool,
}

#[derive(Debug)]
pub enum SimulationError {
    BadProfile,
    UnsupportedAction,
    BadActionLevel,
    BadDuration,
    ProviderUnavailable,
    Timeout,
    UnexpectedProvider,
    InvalidProviderOutput,
}

pub trait SimulationProvider {
    fn supported_actions(&self) -> &'static [&'static str];
    fn simulate(&self, request: SimulationRequest<'_>) -> Result<Trace, SimulationError>;
}

const PULSE_ACTIONS: &[&str] = &["none", "exercise", "acute-stress"];
const RUN_TIMEOUT: Duration = Duration::from_secs(60);
const OUTPUT_CAP: u64 = 512;

#[derive(Debug)]
pub struct Pulse440 {
    executable: PathBuf,
    data_root: PathBuf,
}

impl Pulse440 {
    pub fn from_local_install(
        executable: &Path,
        data_root: &Path,
    ) -> Result<Self, SimulationError> {
        let missing = |_| SimulationError::ProviderUnavailable;
        let executable = executable.canonicalize().map_err(missing)?;
        let data_root = data_root.canonicalize().map_err(missing)?;
        if !executable.is_file() || !data_root.join("substances").is_dir() {
            return Err(SimulationError::ProviderUnavailable);
        }
        Ok(Self {
            executable,
            data_root,
        })
    }
}

impl SimulationProvider for Pulse440 {
    fn supported_actions(&self) -> &'static [&'static str] {
        PULSE_ACTIONS
    }

    fn simulate(&self, request: SimulationRequest<'_>) -> Result<Trace, SimulationError> {
        validate(request, self.supported_actions())?;
        let p = request.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(request.action.id)
            .arg(request.action.normalized_level.to_string())
            .arg((f64::from(request.duration_ms) / 1000.0).to_string())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .env("LC_ALL", "C");
        let raw = run_bounded(command, RUN_TIMEOUT)?;
        decode(&raw)
    }
}

fn run_bounded(mut command: Command, limit: Duration) -> Result<Vec<u8>, SimulationError> {
    let mut child = command
        .spawn()
        .map_err(|_| SimulationError::ProviderUnavailable)?;
    let stdout = child
        .stdout
        .take()
        .ok_or(SimulationError::ProviderUnavailable)?;
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let r = stdout
            .take(OUTPUT_CAP + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = tx.send(r);
    });
    let started = Instant::now();
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|_| SimulationError::ProviderUnavailable)?
        {
            if !status.success() {
                return Err(SimulationError::ProviderUnavailable);
            }
            let bytes = rx
                .recv_timeout(limit.saturating_sub(started.elapsed()))
                .map_err(|_| SimulationError::Timeout)?
                .map_err(|_| SimulationError::InvalidProviderOutput)?;
            if bytes.len() as u64 > OUTPUT_CAP {
                return Err(SimulationError::InvalidProviderOutput);
            }
            return Ok(bytes);
        }
        if started.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SimulationError::Timeout);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn validate(request: SimulationRequest<'_>, allow: &[&str]) -> Result<(), SimulationError> {
    let p = request.profile;
    // These are boundary limits of this candidate probe, not medical eligibility.
    if !(18.0..=65.0).contains(&p.age_years)
        || !(1.0..=2.5).contains(&p.height_m)
        || !(30.0..=200.0).contains(&p.weight_kg)
    {
        return Err(SimulationError::BadProfile);
    }
    if !allow.contains(&request.action.id) {
        return Err(SimulationError::UnsupportedAction);
    }
    if !(0.0..=0.3).contains(&request.action.normalized_level)
        || (request.action.id == "none" && request.action.normalized_level != 0.0)
    {
        return Err(SimulationError::BadActionLevel);
    }
    if !(100..=10_000).contains(&request.duration_ms) {
        return Err(SimulationError::BadDuration);
    }
    Ok(())
}

fn decode(bytes: &[u8]) -> Result<Trace, SimulationError> {
    use SimulationError::{InvalidProviderOutput, UnexpectedProvider};
    let text = std::str::from_utf8(bytes).map_err(|_| InvalidProviderOutput)?;
    let line = text.strip_suffix('\n').ok_or(InvalidProviderOutput)?;
    let fields = line.split('\t').collect::<Vec<_>>();
    if fields.len() != 10 {
        return Err(InvalidProviderOutput);
    }
    const PIN: &str = "5e29e5b13710a08cec90874be7d36ecb192ebcda";
    if fields[0] != "pulse-candidate-v1"
        || fields[1] != "4.4.0"
        || !(7..=PIN.len()).contains(&fields[2].len())
        || !PIN.starts_with(fields[2])
    {
        return Err(UnexpectedProvider);
    }
    if fields[9] != "replay-within-probe-tolerance" {
        return Err(InvalidProviderOutput);
    }
    let floats = fields[3..9]
        .iter()
        .map(|x| {
            let v = x.parse::<f64>().map_err(|_| InvalidProviderOutput)?;
            if !v.is_finite() {
                return Err(InvalidProviderOutput);
            }
            Ok(v)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if floats[0] < 0.0
        || floats[3] <= floats[0]
        || floats[1] <= 0.0
        || floats[2] <= 0.0
        || floats[4] <= 0.0
        || floats[5] <= 0.0
    {
        return Err(InvalidProviderOutput);
    }
    let observation = |i| Observation {
        simulation_seconds: floats[i],
        heart_rate_per_min: floats[i + 1],
        breaths_per_min: floats[i + 2],
    };
    Ok(Trace {
        before: observation(0),
        after: observation(3),
        resumed_within_probe_tolerance: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_caller_or_wrong_provider_without_fallback() {
        let x = SimulationRequest {
            profile: SyntheticProfile {
                sex_model: SexModel::Female,
                age_years: 30.0,
                height_m: 1.65,
                weight_kg: 62.0,
            },
            action: Action {
                id: "unavailable-model",
                normalized_level: 0.0,
            },
            duration_ms: 1000,
        };
        assert!(matches!(
            validate(x, PULSE_ACTIONS),
            Err(SimulationError::UnsupportedAction)
        ));
        assert!(matches!(decode(b"pulse-candidate-v1\t4.4.1\t6c0843d\t0\t67\t14\t1\t68\t14\treplay-within-probe-tolerance\n"),
            Err(SimulationError::UnexpectedProvider)));
    }

    #[test]
    fn accepts_only_one_finite_progressing_provider_record() {
        let raw = b"pulse-candidate-v1\t4.4.0\t5e29e5b\t0\t67\t14\t1\t68\t14\treplay-within-probe-tolerance\n";
        assert_eq!(decode(raw).unwrap().after.simulation_seconds, 1.0);
        let mut twice = raw.to_vec();
        twice.extend_from_slice(raw);
        assert!(decode(&twice).is_err());
        assert!(decode(&raw[..raw.len() - 1]).is_err());
    }
}
