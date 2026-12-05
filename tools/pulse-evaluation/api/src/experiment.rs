//! Bounded, model-neutral fictional input. This describes a request, never
//! support for a medical condition or an interpretation of its parameters.
use std::collections::BTreeMap;

use crate::scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile};

pub const SCHEMA: &str = "simumonde-fictional-experiment-v1";

pub struct Experiment<'a> {
    pub profile_row: &'a str,
    pub model: &'a str,
    pub parameters: BTreeMap<&'a str, &'a str>,
    pub samples_ms: Vec<&'a str>,
}

fn identifier(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.as_bytes()[0].is_ascii_lowercase()
        && value.as_bytes()[value.len() - 1].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !value.contains("--")
}

impl<'a> Experiment<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|s| {
                s.is_ascii()
                    && !s
                        .bytes()
                        .any(|b| b.is_ascii_control() && b != b'\t' && b != b'\n')
            })
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut lines = text.split('\n');
        if lines.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let profile_row = lines.next().ok_or(BadSchema)?;
        profile(profile_row)?;
        let model = lines
            .next()
            .and_then(|line| line.strip_prefix("model\t"))
            .ok_or(BadSchema)?;
        if !identifier(model) {
            return Err(BadValue);
        }
        let mut parameters = BTreeMap::new();
        let mut samples_ms = Vec::new();
        let mut last = None;
        for row in lines {
            let fields: Vec<_> = row.split('\t').collect();
            match fields.as_slice() {
                ["parameter", id, value] if samples_ms.is_empty() => {
                    if parameters.len() == 12
                        || !identifier(id)
                        || !value.parse::<f64>().is_ok_and(f64::is_finite)
                        || parameters.insert(*id, *value).is_some()
                    {
                        return Err(BadValue);
                    }
                }
                ["sample-ms", time] => {
                    if time.is_empty() || !time.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(BadValue);
                    }
                    let offset: u32 = time.parse().map_err(|_| BadValue)?;
                    if samples_ms.len() == 16
                        || last.is_some_and(|p| offset <= p)
                        || (last.is_none() && offset != 0)
                    {
                        return Err(BadValue);
                    }
                    samples_ms.push(*time);
                    last = Some(offset);
                }
                _ => return Err(BadSchema),
            }
        }
        if samples_ms.len() < 3 {
            return Err(BadValue);
        }
        Ok(Self {
            profile_row,
            model,
            parameters,
            samples_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tnew-model-v1\nparameter\tshape\t0.2\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\n";

    #[test]
    fn neutral_experiment_parses_named_inputs_without_claiming_model_support() {
        let parsed = Experiment::parse(BASE.as_bytes()).unwrap();
        assert_eq!(parsed.model, "new-model-v1");
        assert_eq!(parsed.parameters["shape"], "0.2");
        assert_eq!(parsed.samples_ms, ["0", "1000", "2000"]);
        for invalid in [
            BASE.replace("0.2", "NaN"),
            BASE.replace("0.2", "1e999"),
            BASE.replace("sample-ms\t0", "sample-ms\t1"),
            BASE.replace("2000", "01000"),
            BASE.replace("model\tnew", "model\tNew"),
            BASE.replace("sample-ms\t0", "parameter\tshape\t1\nsample-ms\t0"),
            BASE.replace("sample-ms\t1000", "parameter\tother\t1"),
        ] {
            assert!(Experiment::parse(invalid.as_bytes()).is_err());
        }
    }
}
