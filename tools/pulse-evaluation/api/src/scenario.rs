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

pub struct Scenario<'a> {
    request: SimulationRequest<'a>,
}

impl<'a> Scenario<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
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
        if lines.next() != Some(HEADER) {
            return Err(ScenarioError::BadSchema);
        }
        let profile = lines
            .next()
            .ok_or(ScenarioError::BadSchema)?
            .split('\t')
            .collect::<Vec<_>>();
        let request = lines
            .next()
            .ok_or(ScenarioError::BadSchema)?
            .split('\t')
            .collect::<Vec<_>>();
        if lines.next().is_some() {
            return Err(ScenarioError::BadSchema);
        }
        let ["profile", sex, age, height, weight] = profile.as_slice() else {
            return Err(ScenarioError::BadSchema);
        };
        let ["request", action, level, duration_ms] = request.as_slice() else {
            return Err(ScenarioError::BadSchema);
        };
        let real = |raw: &str| {
            let value = raw.parse::<f64>().map_err(|_| ScenarioError::BadValue)?;
            if value.is_finite() {
                Ok(value)
            } else {
                Err(ScenarioError::BadValue)
            }
        };
        let sex_model = match *sex {
            "male" => SexModel::Male,
            "female" => SexModel::Female,
            _ => return Err(ScenarioError::BadValue),
        };
        let duration_ms = duration_ms
            .parse::<u32>()
            .map_err(|_| ScenarioError::BadValue)?;
        let normalized_level = real(level)?;
        let age_years = real(age)?;
        let height_m = real(height)?;
        let weight_kg = real(weight)?;
        if action.is_empty()
            || action.len() > 64
            || !action
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || duration_ms == 0
            || !(0.0..=1.0).contains(&normalized_level)
            || age_years < 0.0
            || height_m <= 0.0
            || weight_kg <= 0.0
        {
            return Err(ScenarioError::BadValue);
        }
        Ok(Self {
            request: SimulationRequest {
                profile: SyntheticProfile {
                    sex_model,
                    age_years,
                    height_m,
                    weight_kg,
                },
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

#[cfg(test)]
mod tests {
    use super::*;
    const BASIC: &[u8] = b"simumonde-synthetic-scenario-v1\nprofile\tfemale\t53\t1.70\t66\nrequest\texercise\t0.15\t10000\n";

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
