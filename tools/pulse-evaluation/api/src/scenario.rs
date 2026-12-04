//! Compact and versioned input for fictional requests; operator configuration
//! and native executable paths are deliberately absent from the document.
use crate::{Action, SexModel, SimulationRequest, SyntheticProfile};

pub const MAX_SCENARIO_BYTES: usize = 4096;
const HEADER: &str = "simumonde-synthetic-scenario-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenarioError {
    TooLarge,
    BadEncoding,
    BadSchema,
    BadValue,
}

fn lines<'a>(bytes: &'a [u8], header: &str) -> Result<std::str::Lines<'a>, ScenarioError> {
    if bytes.len() > MAX_SCENARIO_BYTES {
        return Err(ScenarioError::TooLarge);
    }
    if !bytes.is_ascii() {
        return Err(ScenarioError::BadEncoding);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ScenarioError::BadEncoding)?;
    if !text.ends_with('\n') {
        return Err(ScenarioError::BadSchema);
    }
    let mut lines = text.lines();
    if lines.next() != Some(header) {
        return Err(ScenarioError::BadSchema);
    }
    Ok(lines)
}

fn real(raw: &str) -> Result<f64, ScenarioError> {
    let value = raw.parse::<f64>().map_err(|_| ScenarioError::BadValue)?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(ScenarioError::BadValue)
    }
}

fn duration(raw: &str) -> Result<u32, ScenarioError> {
    let value = raw.parse::<u32>().map_err(|_| ScenarioError::BadValue)?;
    if value > 0 {
        Ok(value)
    } else {
        Err(ScenarioError::BadValue)
    }
}

fn profile(line: &str) -> Result<SyntheticProfile, ScenarioError> {
    let fields = line.split('\t').collect::<Vec<_>>();
    let ["profile", sex, age, height, weight] = fields.as_slice() else {
        return Err(ScenarioError::BadSchema);
    };
    let sex_model = match *sex {
        "male" => SexModel::Male,
        "female" => SexModel::Female,
        _ => return Err(ScenarioError::BadValue),
    };
    let (age_years, height_m, weight_kg) = (real(age)?, real(height)?, real(weight)?);
    if age_years < 0.0 || height_m <= 0.0 || weight_kg <= 0.0 {
        return Err(ScenarioError::BadValue);
    }
    Ok(SyntheticProfile {
        sex_model,
        age_years,
        height_m,
        weight_kg,
    })
}

pub struct Scenario<'a> {
    request: SimulationRequest<'a>,
}

impl<'a> Scenario<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        let mut lines = lines(bytes, HEADER)?;
        let profile = profile(lines.next().ok_or(ScenarioError::BadSchema)?)?;
        let request = lines
            .next()
            .ok_or(ScenarioError::BadSchema)?
            .split('\t')
            .collect::<Vec<_>>();
        let ["request", action, level, duration_ms] = request.as_slice() else {
            return Err(ScenarioError::BadSchema);
        };
        if lines.next().is_some() {
            return Err(ScenarioError::BadSchema);
        }
        let duration_ms = duration(duration_ms)?;
        let normalized_level = real(level)?;
        if action.is_empty()
            || action.len() > 64
            || !action
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || !(0.0..=1.0).contains(&normalized_level)
        {
            return Err(ScenarioError::BadValue);
        }
        Ok(Self {
            request: SimulationRequest {
                profile,
                action: Action {
                    id: action,
                    normalized_level,
                },
                duration_ms,
            },
        })
    }

    pub fn request(&self) -> SimulationRequest<'a> {
        self.request
    }
}

pub struct ConditionScenario {
    request: crate::conditions::BaselineRequest,
}

impl ConditionScenario {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use crate::conditions::{BaselineRequest, ConditionKind, InitialCondition};
        let mut lines = lines(bytes, "simumonde-synthetic-condition-scenario-v1")?;
        let profile = profile(lines.next().ok_or(ScenarioError::BadSchema)?)?;
        let initial = lines
            .next()
            .ok_or(ScenarioError::BadSchema)?
            .split('\t')
            .collect::<Vec<_>>();
        let baseline = lines
            .next()
            .ok_or(ScenarioError::BadSchema)?
            .split('\t')
            .collect::<Vec<_>>();
        let ["condition", id, value] = initial.as_slice() else {
            return Err(ScenarioError::BadSchema);
        };
        let ["baseline", horizon] = baseline.as_slice() else {
            return Err(ScenarioError::BadSchema);
        };
        if lines.next().is_some() {
            return Err(ScenarioError::BadSchema);
        }
        let model_parameter = real(value)?;
        let condition = match *id {
            "none" if model_parameter == 0.0 => None,
            "none" => return Err(ScenarioError::BadValue),
            _ => Some(InitialCondition {
                kind: ConditionKind::from_id(id).ok_or(ScenarioError::BadValue)?,
                model_parameter,
            }),
        };
        if !(0.0..=1.0).contains(&model_parameter) {
            return Err(ScenarioError::BadValue);
        }
        Ok(Self {
            request: BaselineRequest {
                profile,
                condition,
                duration_ms: duration(horizon)?,
            },
        })
    }

    pub fn request(&self) -> crate::conditions::BaselineRequest {
        self.request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASIC: &[u8] = b"simumonde-synthetic-scenario-v1\nprofile\tfemale\t53\t1.70\t66\nrequest\texercise\t0.15\t10000\n";

    #[test]
    fn condition_scenarios_refuse_extra_payloads_and_preserve_explicit_model_input() {
        let raw = "simumonde-synthetic-condition-scenario-v1\nprofile\tfemale\t53\t1.70\t66\ncondition\tchronic-anemia\t0.15\nbaseline\t10000\n";
        let result = ConditionScenario::parse(raw.as_bytes()).unwrap();
        assert_eq!(result.request().condition.unwrap().model_parameter, 0.15);
        assert!(
            ConditionScenario::parse(raw.replace("chronic-anemia\t0.15", "none\t0").as_bytes())
                .unwrap()
                .request()
                .condition
                .is_none()
        );
        assert!(matches!(
            ConditionScenario::parse(raw.replace("chronic-anemia", "unavailable").as_bytes()),
            Err(ScenarioError::BadValue)
        ));
        assert!(matches!(
            ConditionScenario::parse(format!("{raw}program\tunknown\n").as_bytes()),
            Err(ScenarioError::BadSchema)
        ));
        assert!(Scenario::parse(raw.as_bytes()).is_err());
    }

    #[test]
    fn scenario_file_contains_no_native_paths_and_rejects_malformed_input() {
        let request = Scenario::parse(BASIC).unwrap().request();
        assert_eq!(request.profile.age_years, 53.0);
        assert_eq!(request.action.id, "exercise");
        assert_eq!(request.duration_ms, 10_000);
        let schema = std::str::from_utf8(BASIC).unwrap();
        assert!(Scenario::parse(schema.replace('\n', "\r\n").as_bytes()).is_ok());
        assert!(matches!(
            Scenario::parse(&BASIC[..BASIC.len() - 1]),
            Err(ScenarioError::BadSchema)
        ));
        assert!(matches!(
            Scenario::parse(format!("{schema}binary\t/tmp/probe\n").as_bytes()),
            Err(ScenarioError::BadSchema)
        ));
        assert!(matches!(
            Scenario::parse(schema.replace("0.15", "NaN").as_bytes()),
            Err(ScenarioError::BadValue)
        ));
        assert!(matches!(
            Scenario::parse(schema.replace("10000", "0").as_bytes()),
            Err(ScenarioError::BadValue)
        ));
        assert!(matches!(
            Scenario::parse(schema.replace("exercise", "../foo").as_bytes()),
            Err(ScenarioError::BadValue)
        ));
        assert!(matches!(
            Scenario::parse(schema.replace("female", "á").as_bytes()),
            Err(ScenarioError::BadEncoding)
        ));
        assert!(matches!(
            Scenario::parse(&[0; MAX_SCENARIO_BYTES + 1]),
            Err(ScenarioError::TooLarge)
        ));
    }
}
