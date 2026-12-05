//! A separate supported initial model, not clinical parameter translation.
use std::process::{Command, Stdio};

use crate::{
    Action, NativeAdapter, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationRequest,
    SyntheticProfile, run_bounded_with_cap, validate,
};

pub const RESPIRATORY_MODEL: &str = "chronic-obstructive-pulmonary-disease";
pub const RESPIRATORY_PARAMETERS: [&str; 3] = ["bronchitis", "left-emphysema", "right-emphysema"];
pub const MODEL_PARAMETER_LIMITS: (f64, f64) = (0.0, 0.35);
pub const RESPIRATORY_OUTPUTS: [(&str, &str); 4] = [
    ("native-clock", "s"),
    ("respiration-rate", "1/min"),
    ("tidal-volume", "mL"),
    ("pulmonary-ventilation", "L/min"),
];

#[derive(Clone, Copy, Debug)]
pub struct RespiratoryShape {
    pub bronchitis: f64,
    pub left_emphysema: f64,
    pub right_emphysema: f64,
}

impl RespiratoryShape {
    pub fn values(self) -> [f64; 3] {
        [self.bronchitis, self.left_emphysema, self.right_emphysema]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RespiratoryBaselineRequest {
    pub profile: SyntheticProfile,
    pub condition: Option<RespiratoryShape>,
    pub duration_ms: u32,
}

impl RespiratoryBaselineRequest {
    pub fn validate(self) -> Result<(), SimulationError> {
        if !(100..=10_000).contains(&self.duration_ms) || !self.duration_ms.is_multiple_of(20) {
            return Err(SimulationError::BadDuration);
        }
        validate(
            SimulationRequest {
                profile: self.profile,
                action: Action {
                    id: "none",
                    normalized_level: 0.0,
                },
                duration_ms: self.duration_ms,
            },
            Pulse440::declared_capabilities(),
        )?;
        if let Some(condition) = self.condition {
            let values = condition.values();
            let (low, high) = MODEL_PARAMETER_LIMITS;
            if !values.into_iter().all(|v| (low..=high).contains(&v))
                || !values.into_iter().any(|v| v > 0.0)
            {
                return Err(SimulationError::BadConditionParameter);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RespiratorySample {
    pub clock_seconds: f64,
    pub respiration_per_min: f64,
    pub tidal_volume_ml: f64,
    pub pulmonary_ventilation_l_per_min: f64,
}

#[derive(Debug)]
pub struct RespiratoryBaseline {
    pub native_revision: String,
    pub before: RespiratorySample,
    pub after: RespiratorySample,
}

#[derive(Debug)]
pub enum RespiratoryDocumentError {
    InvalidDocument,
    UndeclaredModel,
    InvalidParameter,
    Request(SimulationError),
}

/// Parse one bounded fictional profile and one explicitly named optional
/// starting condition. No implicit defaults or multi-condition composition.
pub fn parse_respiratory_document(
    bytes: &[u8],
) -> Result<RespiratoryBaselineRequest, RespiratoryDocumentError> {
    use RespiratoryDocumentError::{InvalidDocument, InvalidParameter, UndeclaredModel};
    if bytes.len() > 1024 || !bytes.is_ascii() {
        return Err(InvalidDocument);
    }
    let text = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(InvalidDocument)?;
    let mut rows = text.split('\n');
    if rows.next() != Some("simumonde-synthetic-respiratory-baseline-v1") {
        return Err(InvalidDocument);
    }
    let profile = crate::scenario::profile(rows.next().ok_or(InvalidDocument)?)
        .map_err(|_| InvalidDocument)?;
    let duration_ms = rows
        .next()
        .and_then(|row| row.strip_prefix("duration-ms\t"))
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or(InvalidDocument)?;
    let condition = match rows.next() {
        None => None,
        Some(row) => {
            let model = row.strip_prefix("condition\t").ok_or(InvalidDocument)?;
            if model != RESPIRATORY_MODEL {
                return Err(UndeclaredModel);
            }
            let mut fields = [None; 3];
            for row in rows {
                let (id, value) = row
                    .strip_prefix("parameter\t")
                    .and_then(|s| s.split_once('\t'))
                    .ok_or(InvalidParameter)?;
                let idx = RESPIRATORY_PARAMETERS
                    .iter()
                    .position(|&n| n == id)
                    .ok_or(InvalidParameter)?;
                if fields[idx].is_some() {
                    return Err(InvalidParameter);
                }
                fields[idx] = Some(value.parse::<f64>().map_err(|_| InvalidParameter)?);
            }
            let [
                Some(bronchitis),
                Some(left_emphysema),
                Some(right_emphysema),
            ] = fields
            else {
                return Err(InvalidParameter);
            };
            Some(RespiratoryShape {
                bronchitis,
                left_emphysema,
                right_emphysema,
            })
        }
    };
    let request = RespiratoryBaselineRequest {
        profile,
        condition,
        duration_ms,
    };
    request
        .validate()
        .map_err(RespiratoryDocumentError::Request)?;
    Ok(request)
}

fn read_contract(payload: &[u8]) -> Result<String, SimulationError> {
    let line = std::str::from_utf8(payload)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(SimulationError::InvalidProviderOutput)?;
    let fields = line.split('\t').collect::<Vec<_>>();
    let [
        "simumonde-native-respiratory-contract-v1",
        "pulse-4.4.0",
        "4.4.0",
        revision,
        RESPIRATORY_MODEL,
        names,
    ] = fields.as_slice()
    else {
        return Err(SimulationError::InvalidProviderOutput);
    };
    if !NativeAdapter::Pulse.accepts_revision(revision)
        || names.split(',').ne(RESPIRATORY_PARAMETERS)
    {
        return Err(SimulationError::UnexpectedProvider);
    }
    Ok((*revision).into())
}

fn decode(
    payload: &[u8],
    request: RespiratoryBaselineRequest,
    declared_revision: &str,
) -> Result<RespiratoryBaseline, SimulationError> {
    use SimulationError::{InvalidProviderOutput as Invalid, UnexpectedProvider};
    let text = std::str::from_utf8(payload)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut rows = text.split('\n');
    let header = rows.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
    let [
        "simumonde-native-respiratory-baseline-v1",
        "pulse-4.4.0",
        "4.4.0",
        revision,
        mode,
        duration,
        params @ ..,
    ] = header.as_slice()
    else {
        return Err(Invalid);
    };
    if *revision != declared_revision || !NativeAdapter::Pulse.accepts_revision(revision) {
        return Err(UnexpectedProvider);
    }
    let finite = |s: &str| {
        s.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .ok_or(Invalid)
    };
    let matching = match request.condition {
        None => *mode == "plain" && params.is_empty(),
        Some(condition) => {
            *mode == RESPIRATORY_MODEL
                && params.len() == 3
                && params
                    .iter()
                    .zip(condition.values())
                    .all(|(got, expected)| {
                        finite(got).is_ok_and(|v| v.to_bits() == expected.to_bits())
                    })
        }
    };
    if !matching || duration.parse::<u32>() != Ok(request.duration_ms) {
        return Err(Invalid);
    }
    let sample = |row: &str, label: &str| {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [got, clock, rate, volume, ventilation] = fields.as_slice() else {
            return Err(Invalid);
        };
        if *got != label {
            return Err(Invalid);
        }
        Ok(RespiratorySample {
            clock_seconds: finite(clock)?,
            respiration_per_min: finite(rate)?,
            tidal_volume_ml: finite(volume)?,
            pulmonary_ventilation_l_per_min: finite(ventilation)?,
        })
    };
    let before = sample(rows.next().ok_or(Invalid)?, "before")?;
    let after = sample(rows.next().ok_or(Invalid)?, "after")?;
    if rows.next().is_some()
        || after.clock_seconds <= before.clock_seconds
        || ((after.clock_seconds - before.clock_seconds) - f64::from(request.duration_ms) / 1000.0)
            .abs()
            > 1e-8
    {
        return Err(Invalid);
    }
    Ok(RespiratoryBaseline {
        native_revision: (*revision).into(),
        before,
        after,
    })
}

impl Pulse440 {
    /// Confirm the optional probe contract without running the native model.
    pub fn inspect_respiratory_condition(&self) -> Result<String, SimulationError> {
        let mut command = Command::new(&self.executable);
        command
            .arg("--respiratory-contract")
            .current_dir(&self.data_root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, std::time::Duration::from_secs(5), 512)?;
        read_contract(&raw)
    }

    /// Run one explicit model or a plain reference. No outcome is inferred
    /// for unmodeled clinical features or intervention effects.
    pub fn run_respiratory_baseline(
        &self,
        request: RespiratoryBaselineRequest,
    ) -> Result<RespiratoryBaseline, SimulationError> {
        request.validate()?;
        let revision = self.inspect_respiratory_condition()?;
        let profile = request.profile;
        let sex = match profile.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--respiratory-baseline")
            .arg(&self.data_root)
            .arg(sex)
            .arg(profile.age_years.to_string())
            .arg(profile.height_m.to_string())
            .arg(profile.weight_kg.to_string())
            .arg(if request.condition.is_some() {
                RESPIRATORY_MODEL
            } else {
                "plain"
            })
            .arg(request.duration_ms.to_string());
        if let Some(condition) = request.condition {
            command.args(condition.values().map(|x| x.to_string()));
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        decode(
            &run_bounded_with_cap(command, RUN_TIMEOUT, 768)?,
            request,
            &revision,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> RespiratoryBaselineRequest {
        RespiratoryBaselineRequest {
            profile: SyntheticProfile {
                sex_model: SexModel::Female,
                age_years: 42.0,
                height_m: 1.67,
                weight_kg: 68.0,
            },
            condition: Some(RespiratoryShape {
                bronchitis: 0.2,
                left_emphysema: 0.1,
                right_emphysema: 0.3,
            }),
            duration_ms: 2000,
        }
    }

    #[test]
    fn respiratory_request_bounds_precede_native_measurement() {
        let mut r = request();
        assert!(r.validate().is_ok());
        r.duration_ms = 2001;
        assert!(matches!(r.validate(), Err(SimulationError::BadDuration)));
        r.duration_ms = 2000;
        r.condition.as_mut().unwrap().right_emphysema = f64::NAN;
        assert!(matches!(
            r.validate(),
            Err(SimulationError::BadConditionParameter)
        ));
        r.condition = Some(RespiratoryShape {
            bronchitis: 0.0,
            left_emphysema: 0.0,
            right_emphysema: 0.0,
        });
        assert!(r.validate().is_err());
    }

    #[test]
    fn respiratory_parameters_are_named_and_never_merged_or_guessed() {
        let header = "simumonde-synthetic-respiratory-baseline-v1\nprofile\tfemale\t42\t1.67\t68\nduration-ms\t2000\n";
        let selected = format!(
            "{header}condition\t{RESPIRATORY_MODEL}\nparameter\tright-emphysema\t0.3\nparameter\tbronchitis\t0.2\nparameter\tleft-emphysema\t0.1\n"
        );
        assert_eq!(
            parse_respiratory_document(selected.as_bytes())
                .unwrap()
                .condition
                .unwrap()
                .values(),
            [0.2, 0.1, 0.3]
        );
        assert!(
            parse_respiratory_document(header.as_bytes())
                .unwrap()
                .condition
                .is_none()
        );
        for bad in [
            selected.replace("left-emphysema", "right-emphysema"),
            selected.replace("left-emphysema", "unknown"),
            selected.replace(RESPIRATORY_MODEL, "unmodeled-condition"),
            selected.replace("parameter\tbronchitis\t0.2\n", ""),
            format!("{selected}action\tanything\n"),
        ] {
            assert!(parse_respiratory_document(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn trace_requires_the_specific_native_shape_and_progressing_clock() {
        let good = "simumonde-native-respiratory-baseline-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tchronic-obstructive-pulmonary-disease\t2000\t0.2\t0.1\t0.3\nbefore\t78\t15\t450\t6.75\nafter\t80\t15\t460\t6.9\n";
        assert_eq!(
            decode(good.as_bytes(), request(), "5e29e5b")
                .unwrap()
                .after
                .tidal_volume_ml,
            460.0
        );
        for bad in [
            good.replace("0.1\t0.3", "0.3\t0.1"),
            good.replace("after\t80", "after\t81"),
            good.replace("6.9", "NaN"),
            good.replace("6.9", "-1"),
        ] {
            assert!(decode(bad.as_bytes(), request(), "5e29e5b").is_err());
        }
        assert!(decode(good.as_bytes(), request(), "5e29e5b1").is_err());
        let contract=b"simumonde-native-respiratory-contract-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tchronic-obstructive-pulmonary-disease\tbronchitis,left-emphysema,right-emphysema\n";
        assert_eq!(read_contract(contract).unwrap(), "5e29e5b");
    }
}
