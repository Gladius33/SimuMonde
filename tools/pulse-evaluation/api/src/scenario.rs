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
    UnsupportedPosture,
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

pub(crate) fn profile(line: &str) -> Result<SyntheticProfile, ScenarioError> {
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

fn basic_request<'a>(
    profile: SyntheticProfile,
    line: &'a str,
) -> Result<SimulationRequest<'a>, ScenarioError> {
    let fields = line.split('\t').collect::<Vec<_>>();
    let ["request", action, level, duration_ms] = fields.as_slice() else {
        return Err(ScenarioError::BadSchema);
    };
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
    Ok(SimulationRequest {
        profile,
        action: Action {
            id: action,
            normalized_level,
        },
        duration_ms,
    })
}

pub struct Scenario<'a> {
    request: SimulationRequest<'a>,
}

impl<'a> Scenario<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        let mut lines = lines(bytes, HEADER)?;
        let profile = profile(lines.next().ok_or(ScenarioError::BadSchema)?)?;
        let document = Self {
            request: basic_request(profile, lines.next().ok_or(ScenarioError::BadSchema)?)?,
        };
        if lines.next().is_some() {
            return Err(ScenarioError::BadSchema);
        }
        Ok(document)
    }

    pub fn request(&self) -> SimulationRequest<'a> {
        self.request
    }
}

pub struct ObservationScenario<'a> {
    request: SimulationRequest<'a>,
    signals: Vec<crate::signals::Signal>,
}

impl<'a> ObservationScenario<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        use crate::signals::{SHARED_SIGNALS, Signal, SignalSelection};
        let mut rows = lines(bytes, "simumonde-synthetic-observations-v1")?;
        let input = profile(rows.next().ok_or(ScenarioError::BadSchema)?)?;
        let request = basic_request(input, rows.next().ok_or(ScenarioError::BadSchema)?)?;
        let mut signals = Vec::with_capacity(SHARED_SIGNALS.len());
        for row in rows {
            if signals.len() == SHARED_SIGNALS.len() {
                return Err(ScenarioError::BadSchema);
            }
            let id = row
                .strip_prefix("observe\t")
                .ok_or(ScenarioError::BadSchema)?;
            signals.push(Signal::from_id(id).ok_or(ScenarioError::BadValue)?);
        }
        SignalSelection::new(&signals).map_err(|_| ScenarioError::BadValue)?;
        Ok(Self { request, signals })
    }

    pub fn request(&self) -> SimulationRequest<'a> {
        self.request
    }

    pub fn selection(&self) -> crate::signals::SignalSelection<'_> {
        crate::signals::SignalSelection::new(&self.signals)
            .expect("validated immutable observation selection")
    }
}

/// Initial profile only; interactive controls are supplied after verified readiness.
pub fn warm_session_profile(bytes: &[u8]) -> Result<SyntheticProfile, ScenarioError> {
    let mut rows = lines(bytes, "simumonde-synthetic-warm-session-v1")?;
    let result = profile(rows.next().ok_or(ScenarioError::BadSchema)?)?;
    if rows.next().is_some() {
        return Err(ScenarioError::BadSchema);
    }
    Ok(result)
}

pub struct WarmSessionOpen {
    pub profile: SyntheticProfile,
    pub condition: Option<crate::conditions::InitialCondition>,
}

pub fn warm_session_open(bytes: &[u8]) -> Result<WarmSessionOpen, ScenarioError> {
    use crate::conditions::{ConditionKind, InitialCondition};
    if bytes.starts_with(b"simumonde-synthetic-warm-session-v1\n")
        || bytes.starts_with(b"simumonde-synthetic-warm-session-v1\r\n")
    {
        return Ok(WarmSessionOpen {
            profile: warm_session_profile(bytes)?,
            condition: None,
        });
    }
    let mut rows = lines(bytes, "simumonde-synthetic-conditioned-warm-session-v1")?;
    let profile = profile(rows.next().ok_or(ScenarioError::BadSchema)?)?;
    let fields = rows
        .next()
        .ok_or(ScenarioError::BadSchema)?
        .split('\t')
        .collect::<Vec<_>>();
    let ["condition", id, value] = fields.as_slice() else {
        return Err(ScenarioError::BadSchema);
    };
    if rows.next().is_some() {
        return Err(ScenarioError::BadSchema);
    }
    let kind = ConditionKind::from_id(id).ok_or(ScenarioError::BadValue)?;
    let model_parameter = real(value)?;
    Ok(WarmSessionOpen {
        profile,
        condition: Some(InitialCondition {
            kind,
            model_parameter,
        }),
    })
}

pub struct WarmScenario(crate::warm::WarmPlan);

impl WarmScenario {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        let mut rows = lines(bytes, "simumonde-synthetic-warm-plan-v1")?;
        let patient = profile(rows.next().ok_or(ScenarioError::BadSchema)?)?;
        let mut steps = Vec::new();
        for row in rows {
            let fields = row.split('\t').collect::<Vec<_>>();
            let ["step", end, level] = fields.as_slice() else {
                return Err(ScenarioError::BadSchema);
            };
            if steps.len() == crate::warm::MAX_WARM_STEPS {
                return Err(ScenarioError::BadValue);
            }
            steps.push(crate::warm::WarmStep {
                end_ms: duration(end)?,
                normalized_level: real(level)?,
            });
        }
        crate::warm::WarmPlan::new(patient, steps)
            .map(Self)
            .map_err(|_| ScenarioError::BadValue)
    }

    pub fn plan(&self) -> &crate::warm::WarmPlan {
        &self.0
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

fn initial_control<'a>(
    lines: &mut std::str::Lines<'a>,
) -> Result<(crate::conditions::InitialCondition, &'a str), ScenarioError> {
    let condition = lines
        .next()
        .ok_or(ScenarioError::BadSchema)?
        .split('\t')
        .collect::<Vec<_>>();
    let control = lines
        .next()
        .ok_or(ScenarioError::BadSchema)?
        .split('\t')
        .collect::<Vec<_>>();
    let ["condition", kind, parameter] = condition.as_slice() else {
        return Err(ScenarioError::BadSchema);
    };
    let ["control", channel] = control.as_slice() else {
        return Err(ScenarioError::BadSchema);
    };
    if channel.is_empty()
        || channel.len() > 64
        || !channel
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(ScenarioError::BadValue);
    }
    let model_parameter = real(parameter)?;
    if !(0.0..=1.0).contains(&model_parameter) {
        return Err(ScenarioError::BadValue);
    }
    let initial = crate::conditions::InitialCondition {
        kind: crate::conditions::ConditionKind::from_id(kind).ok_or(ScenarioError::BadValue)?,
        model_parameter,
    };
    Ok((initial, channel))
}

/// A single versioned data file describing an initial native condition and
/// a bounded fictional control timeline. No provider or executable selection
/// is carried in this schema.
pub struct ConditionedScenario<'a> {
    profile: SyntheticProfile,
    initial: crate::conditions::InitialCondition,
    channel: &'a str,
    changes: Vec<crate::program::ControlChange>,
    offsets: Vec<u32>,
}

impl<'a> ConditionedScenario<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        Self::parse_as(bytes, "simumonde-synthetic-conditioned-program-v1")
    }

    pub fn parse_audit(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        Self::parse_as(bytes, "simumonde-synthetic-conditioned-audit-v1")
    }

    fn parse_as(bytes: &'a [u8], header: &str) -> Result<Self, ScenarioError> {
        use crate::{
            program::{ControlChange, MAX_CONTROL_CHANGES},
            series::MAX_SAMPLE_OFFSETS,
        };
        let mut lines = lines(bytes, header)?;
        let profile = profile(lines.next().ok_or(ScenarioError::BadSchema)?)?;
        let (initial, channel) = initial_control(&mut lines)?;
        let mut changes = Vec::new();
        let mut offsets = Vec::new();
        for row in lines {
            let fields = row.split('\t').collect::<Vec<_>>();
            match fields.as_slice() {
                ["event", offset, level]
                    if offsets.is_empty() && changes.len() < MAX_CONTROL_CHANGES =>
                {
                    let offset_ms = offset.parse::<u32>().map_err(|_| ScenarioError::BadValue)?;
                    let normalized_level = real(level)?;
                    if !(0.0..=1.0).contains(&normalized_level) {
                        return Err(ScenarioError::BadValue);
                    }
                    changes.push(ControlChange {
                        offset_ms,
                        normalized_level,
                    });
                }
                ["sample", offset] if offsets.len() < MAX_SAMPLE_OFFSETS => {
                    offsets.push(duration(offset)?)
                }
                _ => return Err(ScenarioError::BadSchema),
            }
        }
        let decoded = Self {
            profile,
            initial,
            channel,
            changes,
            offsets,
        };
        decoded.request()?;
        Ok(decoded)
    }

    pub fn request(&self) -> Result<crate::conditions::ConditionedProgram<'_>, ScenarioError> {
        use crate::{conditions::ConditionedProgram, program::ControlProgram, series::SampleGrid};
        let samples = SampleGrid::new(&self.offsets).map_err(|_| ScenarioError::BadValue)?;
        let program = ControlProgram::new(self.profile, self.channel, &self.changes, samples)
            .map_err(|_| ScenarioError::BadValue)?;
        Ok(ConditionedProgram {
            initial_condition: self.initial,
            program,
        })
    }
}

/// One common initial model, two explicit control schedules and one clock grid.
pub struct ComparisonScenario<'a> {
    profile: SyntheticProfile,
    initial: crate::conditions::InitialCondition,
    channel: &'a str,
    reference: Vec<crate::program::ControlChange>,
    alternate: Vec<crate::program::ControlChange>,
    offsets: Vec<u32>,
}

impl<'a> ComparisonScenario<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        use crate::{
            program::{ControlChange, MAX_CONTROL_CHANGES},
            series::MAX_SAMPLE_OFFSETS,
        };
        let mut lines = lines(bytes, "simumonde-synthetic-conditioned-comparison-v1")?;
        let profile = profile(lines.next().ok_or(ScenarioError::BadSchema)?)?;
        let (initial, channel) = initial_control(&mut lines)?;
        let mut reference = Vec::new();
        let mut alternate = Vec::new();
        let mut offsets = Vec::new();
        let control = |offset: &str, level: &str| {
            let offset_ms = offset.parse().map_err(|_| ScenarioError::BadValue)?;
            let normalized_level = real(level)?;
            if !(0.0..=1.0).contains(&normalized_level) {
                return Err(ScenarioError::BadValue);
            }
            Ok(ControlChange {
                offset_ms,
                normalized_level,
            })
        };
        for row in lines {
            let fields = row.split('\t').collect::<Vec<_>>();
            match fields.as_slice() {
                ["reference", time, level]
                    if alternate.is_empty()
                        && offsets.is_empty()
                        && reference.len() < MAX_CONTROL_CHANGES =>
                {
                    reference.push(control(time, level)?);
                }
                ["alternate", time, level]
                    if !reference.is_empty()
                        && offsets.is_empty()
                        && alternate.len() < MAX_CONTROL_CHANGES =>
                {
                    alternate.push(control(time, level)?);
                }
                ["sample", time] if !alternate.is_empty() && offsets.len() < MAX_SAMPLE_OFFSETS => {
                    offsets.push(duration(time)?);
                }
                _ => return Err(ScenarioError::BadSchema),
            }
        }
        let doc = Self {
            profile,
            initial,
            channel,
            reference,
            alternate,
            offsets,
        };
        doc.requests()?;
        Ok(doc)
    }

    pub fn requests(
        &self,
    ) -> Result<[crate::conditions::ConditionedProgram<'_>; 2], ScenarioError> {
        use crate::{conditions::ConditionedProgram, program::ControlProgram, series::SampleGrid};
        let grid = SampleGrid::new(&self.offsets).map_err(|_| ScenarioError::BadValue)?;
        let reference = ControlProgram::new(self.profile, self.channel, &self.reference, grid)
            .map_err(|_| ScenarioError::BadValue)?;
        let alternate = ControlProgram::new(self.profile, self.channel, &self.alternate, grid)
            .map_err(|_| ScenarioError::BadValue)?;
        Ok([
            ConditionedProgram {
                initial_condition: self.initial,
                program: reference,
            },
            ConditionedProgram {
                initial_condition: self.initial,
                program: alternate,
            },
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_comparison_schema_has_one_profile_condition_and_grid() {
        let doc = "simumonde-synthetic-conditioned-comparison-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nreference\t0\t0\nreference\t500\t0.1\nalternate\t0\t0\nalternate\t500\t0.2\nsample\t500\nsample\t1000\n";
        let parsed = ComparisonScenario::parse(doc.as_bytes()).unwrap();
        let [reference, alternate] = parsed.requests().unwrap();
        assert_eq!(reference.program.samples().offsets_ms(), &[500, 1000]);
        assert_eq!(alternate.program.changes()[1].normalized_level, 0.2);
        for bad in [
            doc.replace("alternate\t0\t0", "provider\tpulse-4.4.0"),
            doc.replace("alternate\t500\t0.2", "reference\t800\t0"),
            doc.replace("reference\t0\t0", "reference\t40\t0"),
            doc.replace("sample\t1000", "sample\t500"),
        ] {
            assert!(ComparisonScenario::parse(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn observation_payload_preserves_units_order_and_rejects_unknown_signals() {
        let input = "simumonde-synthetic-observations-v1\nprofile\tmale\t35\t1.78\t75\nrequest\texercise\t0.15\t10000\nobserve\ttidal-volume\nobserve\tmean-arterial-pressure\n";
        let doc = ObservationScenario::parse(input.as_bytes()).unwrap();
        assert_eq!(doc.request().duration_ms, 10000);
        assert_eq!(
            doc.selection()
                .selected()
                .iter()
                .map(|s| (s.id(), s.unit()))
                .collect::<Vec<_>>(),
            [("tidal-volume", "mL"), ("mean-arterial-pressure", "mmHg")]
        );
        for bad in [
            input.replace("mean-arterial-pressure", "oxygen-saturation"),
            input.replace("mean-arterial-pressure", "tidal-volume"),
            input.replace("observe\ttidal-volume", "native-path\tignored"),
            input.replace(
                "observe\tmean-arterial-pressure",
                "observe\tmean-arterial-pressure\textra",
            ),
        ] {
            assert!(ObservationScenario::parse(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn warm_open_records_the_declared_condition_but_no_executable_or_patient_metadata() {
        let good = "simumonde-synthetic-conditioned-warm-session-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\n";
        assert_eq!(
            warm_session_open(good.as_bytes())
                .unwrap()
                .condition
                .unwrap()
                .model_parameter,
            0.15
        );
        for bad in [
            good.replace("chronic-anemia", "unspecified"),
            good.replace("0.15", "NaN"),
            format!("{good}provider\t./not-allowed\n"),
        ] {
            assert!(warm_session_open(bad.as_bytes()).is_err());
        }
    }

    const BASIC: &[u8] = b"simumonde-synthetic-scenario-v1\nprofile\tfemale\t53\t1.70\t66\nrequest\texercise\t0.15\t10000\n";

    #[test]
    fn conditioned_timeline_file_preserves_order_and_cannot_override_the_provider() {
        let input = "simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t30\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0\nevent\t400\t0.15\nsample\t200\nsample\t1000\n";
        let r = ConditionedScenario::parse(input.as_bytes()).unwrap();
        let program = r.request().unwrap();
        assert_eq!(program.program.changes()[1].offset_ms, 400);
        assert_eq!(program.program.samples().offsets_ms(), &[200, 1000]);
        assert!(
            ConditionedScenario::parse(input.replace("event\t400", "event\t1000").as_bytes())
                .is_err()
        );
        assert!(
            ConditionedScenario::parse(
                input.replace("sample\t1000", "event\t600\t0.02").as_bytes()
            )
            .is_err()
        );
        assert!(
            ConditionedScenario::parse(format!("{input}provider\t/tmp/override\n").as_bytes())
                .is_err()
        );
        assert!(ConditionScenario::parse(input.as_bytes()).is_err());
    }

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
