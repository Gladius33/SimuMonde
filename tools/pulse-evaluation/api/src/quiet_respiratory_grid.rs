//! Quiet provider model snapshots, not a reproducible experimental protocol.
use crate::{
    Action, BioGears820, NativeAdapter, ProbeWorkDir, Pulse440, RUN_TIMEOUT, SexModel,
    SimulationError, SimulationRequest, SyntheticProfile, run_bounded_with_cap, validate,
};
use std::process::{Command, Stdio};

pub const POSTURE: &str = "unspecified";
pub const MAX_OFFSET_MS: u32 = 120_000;
pub const MAX_SAMPLES: usize = 13;
pub const STEP_MS: u32 = 20;
pub const MAX_DOCUMENT: usize = 1024;
pub const QUIET_GRID_SCHEMA: &str = "simumonde-synthetic-quiet-respiratory-grid-v1";
const DRIVER: &str = "--respiratory-quiet-grid";

#[derive(Debug, Eq, PartialEq)]
pub enum QuietInputError {
    Document,
    UnsupportedPosture,
    Profile,
    Grid,
}

#[derive(Clone, Debug)]
pub struct QuietRequest {
    profile: SyntheticProfile,
    samples: Vec<u32>,
}

impl QuietRequest {
    pub fn parse(raw: &[u8]) -> Result<Self, QuietInputError> {
        use QuietInputError as E;
        if raw.len() > MAX_DOCUMENT || !raw.is_ascii() {
            return Err(E::Document);
        }
        let text = std::str::from_utf8(raw)
            .ok()
            .and_then(|s| s.strip_suffix('\n'))
            .ok_or(E::Document)?;
        let mut lines = text.split('\n');
        if lines.next() != Some(QUIET_GRID_SCHEMA) {
            return Err(E::Document);
        }
        let profile =
            crate::scenario::profile(lines.next().ok_or(E::Profile)?).map_err(|_| E::Profile)?;
        validate(
            SimulationRequest {
                profile,
                action: Action {
                    id: "none",
                    normalized_level: 0.0,
                },
                duration_ms: 100,
            },
            Pulse440::declared_capabilities(),
        )
        .map_err(|_| E::Profile)?;
        let posture = lines
            .next()
            .and_then(|s| s.strip_prefix("posture\t"))
            .ok_or(E::Document)?;
        if posture != POSTURE {
            return Err(E::UnsupportedPosture);
        }
        let mut samples = Vec::new();
        for row in lines {
            let at = row
                .strip_prefix("sample-ms\t")
                .and_then(|value| {
                    let parsed = value.parse::<u32>().ok()?;
                    (parsed.to_string() == value).then_some(parsed)
                })
                .ok_or(E::Grid)?;
            if samples.len() == MAX_SAMPLES
                || at > MAX_OFFSET_MS
                || !at.is_multiple_of(STEP_MS)
                || samples.last().map_or_else(|| at != 0, |p| at <= *p)
            {
                return Err(E::Grid);
            }
            samples.push(at);
        }
        if samples.len() < 3 {
            return Err(E::Grid);
        }
        Ok(Self { profile, samples })
    }

    pub fn sample_offsets(&self) -> &[u32] {
        &self.samples
    }
}

#[derive(Clone, Debug)]
pub struct QuietTrace {
    pub native_revision: String,
    pub samples: Vec<[f64; 4]>,
}

fn read_native(
    raw: &[u8],
    plan: &QuietRequest,
    revision: &str,
    adapter: NativeAdapter,
) -> Result<QuietTrace, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let mut rows = std::str::from_utf8(raw)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?
        .split('\n');
    let header = rows.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
    let [
        "simumonde-native-quiet-respiratory-grid-v1",
        provider,
        version,
        observed,
        "posture-unspecified",
        "native-derived-ventilation",
        count,
    ] = header.as_slice()
    else {
        return Err(Invalid);
    };
    let (expected, expected_version, _, _) = adapter.identity();
    if *provider != expected
        || *version != expected_version
        || *observed != revision
        || count.parse::<usize>() != Ok(plan.samples.len())
    {
        return Err(Invalid);
    }
    let mut samples = Vec::<[f64; 4]>::with_capacity(plan.samples.len());
    for at in &plan.samples {
        let row = rows.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
        let ["observation", claimed, time, rate, volume, ventilation] = row.as_slice() else {
            return Err(Invalid);
        };
        if claimed.parse::<u32>() != Ok(*at) {
            return Err(Invalid);
        }
        let mut values = [0.0; 4];
        for (result, s) in values.iter_mut().zip([time, rate, volume, ventilation]) {
            *result = s
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .ok_or(Invalid)?;
        }
        let [time, rate, volume, ventilation] = values;
        let epoch = samples.first().map_or(time, |r| r[0]);
        if ((time - epoch) - f64::from(*at) / 1000.0).abs() > 1e-8
            || (rate * (volume / 1000.0) - ventilation).abs() > 1e-10
        {
            return Err(Invalid);
        }
        samples.push(values);
    }
    let expected = format!("complete\t{}", plan.samples.last().ok_or(Invalid)?);
    if rows.next() != Some(expected.as_str()) || rows.next().is_some() {
        return Err(Invalid);
    }
    Ok(QuietTrace {
        native_revision: revision.into(),
        samples,
    })
}

fn inspect_driver(mut command: Command, adapter: NativeAdapter) -> Result<String, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    command
        .arg("--respiratory-quiet-contract")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("LC_ALL", "C");
    let bytes = run_bounded_with_cap(command, std::time::Duration::from_secs(5), 512)?;
    let fields = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?
        .split('\t')
        .collect::<Vec<_>>();
    let [
        "simumonde-native-quiet-respiratory-contract-v1",
        provider,
        version,
        revision,
        "posture-unspecified",
        "120000",
        "13",
        "20",
    ] = fields.as_slice()
    else {
        return Err(Invalid);
    };
    let (expected, expected_version, _, _) = adapter.identity();
    if *provider != expected || *version != expected_version || !adapter.accepts_revision(revision)
    {
        return Err(SimulationError::UnexpectedProvider);
    }
    Ok((*revision).into())
}

fn run_driver(
    mut command: Command,
    plan: &QuietRequest,
    revision: &str,
    adapter: NativeAdapter,
) -> Result<QuietTrace, SimulationError> {
    let p = plan.profile;
    let sex = if matches!(p.sex_model, SexModel::Male) {
        "male"
    } else {
        "female"
    };
    command
        .arg(sex)
        .args([
            p.age_years.to_string(),
            p.height_m.to_string(),
            p.weight_kg.to_string(),
        ])
        .arg(POSTURE)
        .args(plan.samples.iter().map(u32::to_string))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("LC_ALL", "C");
    read_native(
        &run_bounded_with_cap(command, RUN_TIMEOUT, 4096)?,
        plan,
        revision,
        adapter,
    )
}

impl Pulse440 {
    /// Confirm only the available native driver and declared bounds.
    pub fn inspect_quiet_respiratory_grid(&self) -> Result<String, SimulationError> {
        let mut command = Command::new(&self.executable);
        command.current_dir(&self.data_root);
        inspect_driver(command, NativeAdapter::Pulse)
    }

    pub fn run_quiet_respiratory_grid(
        &self,
        plan: &QuietRequest,
    ) -> Result<QuietTrace, SimulationError> {
        let revision = self.inspect_quiet_respiratory_grid()?;
        let mut command = Command::new(&self.executable);
        command
            .arg(DRIVER)
            .arg(&self.data_root)
            .current_dir(&self.data_root);
        run_driver(command, plan, &revision, NativeAdapter::Pulse)
    }
}

impl BioGears820 {
    /// Known optional driver; absence does not select a different provider.
    pub fn inspect_quiet_respiratory_grid(&self) -> Result<String, SimulationError> {
        let work = ProbeWorkDir::new(&self.work_root)?;
        let mut command = Command::new(&self.executable);
        command.current_dir(&work.0);
        inspect_driver(command, NativeAdapter::BioGears)
    }

    pub fn run_quiet_respiratory_grid(
        &self,
        plan: &QuietRequest,
    ) -> Result<QuietTrace, SimulationError> {
        let revision = self.inspect_quiet_respiratory_grid()?;
        let work = ProbeWorkDir::new(&self.work_root)?;
        let mut command = Command::new(&self.executable);
        command.arg(DRIVER).current_dir(&work.0);
        run_driver(command, plan, &revision, NativeAdapter::BioGears)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CASE: &str = "simumonde-synthetic-quiet-respiratory-grid-v1\nprofile\tfemale\t21\t1.65\t66\nposture\tunspecified\nsample-ms\t0\nsample-ms\t10000\nsample-ms\t120000\n";
    const TRACE: &str = "simumonde-native-quiet-respiratory-grid-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tposture-unspecified\tnative-derived-ventilation\t3\nobservation\t0\t1\t12\t500\t6\nobservation\t10000\t11\t12\t500\t6\nobservation\t120000\t121\t12\t500\t6\ncomplete\t120000\n";

    #[test]
    fn quiet_grid_requires_explicit_unspecified_posture_before_any_engine() {
        assert_eq!(
            QuietRequest::parse(CASE.as_bytes())
                .unwrap()
                .sample_offsets(),
            &[0, 10000, 120000]
        );
        assert_eq!(
            QuietRequest::parse(CASE.replace("unspecified", "seated").as_bytes()).unwrap_err(),
            QuietInputError::UnsupportedPosture
        );
        for bad in ["120020", "0120000", "10000", "119999"] {
            assert_eq!(
                QuietRequest::parse(CASE.replace("120000", bad).as_bytes()).unwrap_err(),
                QuietInputError::Grid
            );
        }
    }

    #[test]
    fn quiet_grid_refuses_incomplete_native_rows_changing_derived_values_or_clock() {
        let req = QuietRequest::parse(CASE.as_bytes()).unwrap();
        assert_eq!(
            read_native(TRACE.as_bytes(), &req, "5e29e5b", NativeAdapter::Pulse)
                .unwrap()
                .samples
                .len(),
            3
        );
        for bad in [
            TRACE.replace("complete\t120000\n", ""),
            TRACE.replace("\t121\t", "\t120\t"),
            TRACE.replace("\t500\t6\n", "\t500\tNaN\n"),
            TRACE.replace("\t500\t6\n", "\t500\t7\n"),
            TRACE.replace("posture-unspecified", "seated-verified"),
            TRACE.replace("observation\t10000", "observation\t10500"),
        ] {
            assert!(read_native(bad.as_bytes(), &req, "5e29e5b", NativeAdapter::Pulse).is_err());
        }
    }
    #[test]
    fn quiet_grid_binds_actual_rows_to_selected_native_provider_and_revision() {
        let req = QuietRequest::parse(CASE.as_bytes()).unwrap();
        let bio = TRACE.replace(
            "pulse-4.4.0\t4.4.0\t5e29e5b",
            "biogears-8.2.0\t8.2.0+1\t4195c28b",
        );
        assert!(read_native(bio.as_bytes(), &req, "4195c28b", NativeAdapter::BioGears).is_ok());
        assert!(read_native(bio.as_bytes(), &req, "4195c28b", NativeAdapter::Pulse).is_err());
        assert!(read_native(TRACE.as_bytes(), &req, "5e29e5b", NativeAdapter::BioGears).is_err());
        assert!(read_native(bio.as_bytes(), &req, "4195c28c", NativeAdapter::BioGears).is_err());
    }
}
