//! An explicitly observable prefix of a synthetic control program. A replay
//! re-executes from the original profile and does not restore a native snapshot.
use crate::{NativeProbeInfo, Observation, SexModel, program::ControlProgram, series::SampleGrid};

pub const MAX_WITNESS_BYTES: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WitnessError {
    BadCount,
    BadTrace,
    WrongProvider,
    WrongRecipe,
    DivergentPrefix,
    BadDocument,
}

#[derive(Clone, Debug)]
pub struct ProgramWitness {
    pub(crate) provider: String,
    pub(crate) version: String,
    pub(crate) revision: String,
    pub(crate) recipe: String,
    pub(crate) rows: Vec<Observation>,
}

fn recipe(program: ControlProgram<'_>) -> String {
    let p = program.profile();
    let sex = match p.sex_model {
        SexModel::Male => "male",
        SexModel::Female => "female",
    };
    let changes = program
        .changes()
        .iter()
        .map(|x| format!("{}:{:016x}", x.offset_ms, x.normalized_level.to_bits()))
        .collect::<Vec<_>>()
        .join(",");
    let samples = program
        .samples()
        .offsets_ms()
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "recipe\t{sex}\t{:016x}\t{:016x}\t{:016x}\t{}\t{changes}\t{samples}",
        p.age_years.to_bits(),
        p.height_m.to_bits(),
        p.weight_kg.to_bits(),
        program.channel(),
    )
}

fn same_observation(x: Observation, y: Observation) -> bool {
    x.simulation_seconds.to_bits() == y.simulation_seconds.to_bits()
        && x.heart_rate_per_min.to_bits() == y.heart_rate_per_min.to_bits()
        && x.breaths_per_min.to_bits() == y.breaths_per_min.to_bits()
}

impl ProgramWitness {
    /// Count includes time zero. Captured observations come from a single
    /// prefix run and must not include the full elapsed request.
    pub fn from_prefix(
        info: &NativeProbeInfo,
        program: ControlProgram<'_>,
        prefix: &[Observation],
    ) -> Result<Self, WitnessError> {
        let grid = program.samples();
        if !(2..=grid.offsets_ms().len()).contains(&prefix.len()) {
            return Err(WitnessError::BadCount);
        }
        let prefix_grid = SampleGrid::new(&grid.offsets_ms()[..prefix.len() - 1])
            .map_err(|_| WitnessError::BadCount)?;
        prefix_grid
            .check_observations(prefix)
            .map_err(|_| WitnessError::BadTrace)?;
        Ok(Self {
            provider: info.provider.into(),
            version: info.version.into(),
            revision: info.revision.clone(),
            recipe: recipe(program),
            rows: prefix.to_vec(),
        })
    }

    pub fn count(&self) -> usize {
        self.rows.len()
    }

    pub fn check_identity(
        &self,
        info: &NativeProbeInfo,
        program: ControlProgram<'_>,
    ) -> Result<(), WitnessError> {
        if self.provider != info.provider
            || self.version != info.version
            || self.revision != info.revision
        {
            return Err(WitnessError::WrongProvider);
        }
        self.check_input(info.provider, program)
    }

    /// Check the full submitted recipe without asserting a native installation.
    pub fn check_input(
        &self,
        provider: &str,
        program: ControlProgram<'_>,
    ) -> Result<(), WitnessError> {
        if self.provider != provider {
            return Err(WitnessError::WrongProvider);
        }
        if self.recipe != recipe(program) {
            return Err(WitnessError::WrongRecipe);
        }
        if !(2..=program.samples().offsets_ms().len()).contains(&self.rows.len()) {
            return Err(WitnessError::BadCount);
        }
        Ok(())
    }

    pub fn suffix_after_checked_prefix<'a>(
        &self,
        info: &NativeProbeInfo,
        program: ControlProgram<'_>,
        complete: &'a [Observation],
    ) -> Result<&'a [Observation], WitnessError> {
        self.check_identity(info, program)?;
        program
            .samples()
            .check_observations(complete)
            .map_err(|_| WitnessError::BadTrace)?;
        if !self
            .rows
            .iter()
            .zip(complete.iter())
            .all(|(&x, &y)| same_observation(x, y))
        {
            return Err(WitnessError::DivergentPrefix);
        }
        Ok(&complete[self.rows.len()..])
    }
}

const FORMAT: &str = "simumonde-program-witness-v1";

fn token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn bits(value: &str) -> Result<f64, WitnessError> {
    if value.len() != 16
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    {
        return Err(WitnessError::BadDocument);
    }
    let raw = u64::from_str_radix(value, 16).map_err(|_| WitnessError::BadDocument)?;
    let v = f64::from_bits(raw);
    if !v.is_finite() {
        return Err(WitnessError::BadDocument);
    }
    Ok(v)
}

fn valid_recipe(line: &str) -> bool {
    if line.len() > 1024 || !line.is_ascii() {
        return false;
    }
    let fields = line.split('\t').collect::<Vec<_>>();
    let [
        "recipe",
        sex,
        age,
        height,
        weight,
        channel,
        changes,
        samples,
    ] = fields.as_slice()
    else {
        return false;
    };
    if !matches!(*sex, "male" | "female")
        || !token(channel)
        || [age, height, weight].into_iter().any(|x| bits(x).is_err())
    {
        return false;
    }
    let change_rows = changes.split(',').collect::<Vec<_>>();
    if !(1..=8).contains(&change_rows.len())
        || !change_rows.iter().all(|row| {
            let Some((t, level)) = row.split_once(':') else {
                return false;
            };
            t.parse::<u32>().is_ok() && bits(level).is_ok()
        })
    {
        return false;
    }
    let sample_rows = samples.split(',').collect::<Vec<_>>();
    (1..=32).contains(&sample_rows.len()) && sample_rows.iter().all(|x| x.parse::<u32>().is_ok())
}

impl ProgramWitness {
    /// This format contains the fictional recipe and a bounded prefix. It is
    /// neither a native state archive nor a cryptographic signature.
    pub fn encode(&self) -> Result<String, WitnessError> {
        if ![&self.provider, &self.version, &self.revision]
            .into_iter()
            .all(|s| token(s))
            || !valid_recipe(&self.recipe)
            || !(2..=32).contains(&self.rows.len())
        {
            return Err(WitnessError::BadDocument);
        }
        let mut out = format!(
            "{FORMAT}\t{}\t{}\t{}\t{}\n{}\n",
            self.provider,
            self.version,
            self.revision,
            self.rows.len(),
            self.recipe
        );
        use std::fmt::Write as _;
        for row in &self.rows {
            writeln!(
                out,
                "sample\t{:016x}\t{:016x}\t{:016x}",
                row.simulation_seconds.to_bits(),
                row.heart_rate_per_min.to_bits(),
                row.breaths_per_min.to_bits()
            )
            .map_err(|_| WitnessError::BadDocument)?;
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WitnessError> {
        if bytes.len() > MAX_WITNESS_BYTES || !bytes.is_ascii() || !bytes.ends_with(b"\n") {
            return Err(WitnessError::BadDocument);
        }
        let raw = std::str::from_utf8(bytes).map_err(|_| WitnessError::BadDocument)?;
        let mut lines = raw.lines();
        let fields = lines
            .next()
            .ok_or(WitnessError::BadDocument)?
            .split('\t')
            .collect::<Vec<_>>();
        let [FORMAT, provider, version, revision, count] = fields.as_slice() else {
            return Err(WitnessError::BadDocument);
        };
        let count = count
            .parse::<usize>()
            .map_err(|_| WitnessError::BadDocument)?;
        if ![provider, version, revision].into_iter().all(|s| token(s))
            || !(2..=32).contains(&count)
        {
            return Err(WitnessError::BadDocument);
        }
        let recipe = lines
            .next()
            .filter(|x| valid_recipe(x))
            .ok_or(WitnessError::BadDocument)?;
        let mut rows: Vec<Observation> = Vec::with_capacity(count);
        for _ in 0..count {
            let row = lines
                .next()
                .ok_or(WitnessError::BadDocument)?
                .split('\t')
                .collect::<Vec<_>>();
            let ["sample", clock, heart, breath] = row.as_slice() else {
                return Err(WitnessError::BadDocument);
            };
            let decoded = Observation {
                simulation_seconds: bits(clock)?,
                heart_rate_per_min: bits(heart)?,
                breaths_per_min: bits(breath)?,
            };
            if decoded.simulation_seconds < 0.0
                || decoded.heart_rate_per_min <= 0.0
                || decoded.breaths_per_min <= 0.0
                || rows
                    .last()
                    .is_some_and(|x| decoded.simulation_seconds <= x.simulation_seconds)
            {
                return Err(WitnessError::BadDocument);
            }
            rows.push(decoded);
        }
        if lines.next().is_some() {
            return Err(WitnessError::BadDocument);
        }
        Ok(Self {
            provider: (*provider).into(),
            version: (*version).into(),
            revision: (*revision).into(),
            recipe: recipe.into(),
            rows,
        })
    }
}

/// A witness for re-execution from the initial profile, additionally bound to
/// the exact native condition identifier and model input bits.
#[derive(Clone, Debug)]
pub struct ConditionedWitness {
    condition: crate::conditions::InitialCondition,
    program: ProgramWitness,
}

impl ConditionedWitness {
    pub fn from_prefix(
        info: &NativeProbeInfo,
        request: crate::conditions::ConditionedProgram<'_>,
        prefix: &[Observation],
    ) -> Result<Self, WitnessError> {
        Ok(Self {
            condition: request.initial_condition,
            program: ProgramWitness::from_prefix(info, request.program, prefix)?,
        })
    }

    pub fn count(&self) -> usize {
        self.program.count()
    }

    pub fn check_identity(
        &self,
        info: &NativeProbeInfo,
        request: crate::conditions::ConditionedProgram<'_>,
    ) -> Result<(), WitnessError> {
        self.check_input(info.provider, request)?;
        self.program.check_identity(info, request.program)
    }

    pub fn check_input(
        &self,
        provider: &str,
        request: crate::conditions::ConditionedProgram<'_>,
    ) -> Result<(), WitnessError> {
        if self.condition.kind != request.initial_condition.kind
            || self.condition.model_parameter.to_bits()
                != request.initial_condition.model_parameter.to_bits()
        {
            return Err(WitnessError::WrongRecipe);
        }
        self.program.check_input(provider, request.program)
    }

    pub fn suffix_after_checked_prefix<'a>(
        &self,
        info: &NativeProbeInfo,
        request: crate::conditions::ConditionedProgram<'_>,
        complete: &'a [Observation],
    ) -> Result<&'a [Observation], WitnessError> {
        self.check_identity(info, request)?;
        self.program
            .suffix_after_checked_prefix(info, request.program, complete)
    }

    pub fn encode(&self) -> Result<String, WitnessError> {
        if !self.condition.model_parameter.is_finite() {
            return Err(WitnessError::BadDocument);
        }
        let plain = self.program.encode()?;
        let tagged = format!(
            "simumonde-conditioned-program-witness-v1\t{}\t{:016x}\n{plain}",
            self.condition.kind.id(),
            self.condition.model_parameter.to_bits()
        );
        if tagged.len() > MAX_WITNESS_BYTES {
            return Err(WitnessError::BadDocument);
        }
        Ok(tagged)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WitnessError> {
        use crate::conditions::{ConditionKind, InitialCondition};
        if bytes.len() > MAX_WITNESS_BYTES || !bytes.is_ascii() {
            return Err(WitnessError::BadDocument);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| WitnessError::BadDocument)?;
        let (heading, rest) = text.split_once('\n').ok_or(WitnessError::BadDocument)?;
        let fields = heading
            .strip_suffix('\r')
            .unwrap_or(heading)
            .split('\t')
            .collect::<Vec<_>>();
        let ["simumonde-conditioned-program-witness-v1", id, parameter] = fields.as_slice() else {
            return Err(WitnessError::BadDocument);
        };
        let kind = ConditionKind::from_id(id).ok_or(WitnessError::BadDocument)?;
        let model_parameter = bits(parameter)?;
        let program = ProgramWitness::decode(rest.as_bytes())?;
        Ok(Self {
            condition: InitialCondition {
                kind,
                model_parameter,
            },
            program,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SyntheticProfile, program::ControlChange};

    #[test]
    fn conditioned_witness_preserves_model_input_bits_and_rejects_plain_substitution() {
        use crate::conditions::{ConditionKind, ConditionedProgram, InitialCondition};
        let info = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &["condition-program"],
            checked_local_layout: "data-layout-checked",
        };
        let profile = SyntheticProfile {
            sex_model: SexModel::Male,
            age_years: 30.0,
            height_m: 1.78,
            weight_kg: 75.0,
        };
        let events = [ControlChange {
            offset_ms: 0,
            normalized_level: 0.0,
        }];
        let grid = SampleGrid::new(&[200, 400]).unwrap();
        let program = ControlProgram::new(profile, "exercise", &events, grid).unwrap();
        let initial_condition = InitialCondition {
            kind: ConditionKind::ChronicAnemia,
            model_parameter: 0.15,
        };
        let r = ConditionedProgram {
            initial_condition,
            program,
        };
        let init = Observation {
            simulation_seconds: 0.0,
            heart_rate_per_min: 66.0,
            breaths_per_min: 14.0,
        };
        let rows = [
            init,
            Observation {
                simulation_seconds: 0.2,
                ..init
            },
            Observation {
                simulation_seconds: 0.4,
                ..init
            },
        ];
        let w = ConditionedWitness::from_prefix(&info, r, &rows[..2]).unwrap();
        let text = w.encode().unwrap();
        let w = ConditionedWitness::decode(text.as_bytes()).unwrap();
        assert_eq!(w.encode().unwrap(), text);
        assert!(ProgramWitness::decode(text.as_bytes()).is_err());
        assert_eq!(
            w.suffix_after_checked_prefix(&info, r, &rows).unwrap(),
            &rows[2..]
        );
        let altered = InitialCondition {
            model_parameter: f64::from_bits(0.15f64.to_bits() + 1),
            ..initial_condition
        };
        assert_eq!(
            w.check_identity(
                &info,
                ConditionedProgram {
                    initial_condition: altered,
                    ..r
                }
            ),
            Err(WitnessError::WrongRecipe)
        );
    }

    #[test]
    fn replay_prefix_uses_bit_equality_and_is_bound_to_the_complete_program() {
        let info = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &["run", "series", "program"],
            checked_local_layout: "data-layout-checked",
        };
        let p = SyntheticProfile {
            sex_model: SexModel::Female,
            age_years: 53.0,
            height_m: 1.70,
            weight_kg: 66.0,
        };
        let grid = SampleGrid::new(&[200, 400, 1000]).unwrap();
        let initial = ControlChange {
            offset_ms: 0,
            normalized_level: 0.0,
        };
        let change = ControlChange {
            offset_ms: 500,
            normalized_level: 0.17,
        };
        let schedule = [initial, change];
        let program = ControlProgram::new(p, "exercise", &schedule, grid).unwrap();
        let row = Observation {
            simulation_seconds: 0.0,
            heart_rate_per_min: 66.0,
            breaths_per_min: 14.0,
        };
        let actual = [
            row,
            Observation {
                simulation_seconds: 0.2,
                ..row
            },
            Observation {
                simulation_seconds: 0.4,
                ..row
            },
            Observation {
                simulation_seconds: 1.0,
                ..row
            },
        ];
        let w = ProgramWitness::from_prefix(&info, program, &actual[..2]).unwrap();
        assert_eq!(
            w.suffix_after_checked_prefix(&info, program, &actual)
                .unwrap(),
            &actual[2..]
        );
        let encoded = w.encode().unwrap();
        let reloaded = ProgramWitness::decode(encoded.as_bytes()).unwrap();
        assert_eq!(reloaded.encode().unwrap(), encoded);
        assert_eq!(
            reloaded
                .suffix_after_checked_prefix(&info, program, &actual)
                .unwrap(),
            &actual[2..]
        );
        assert!(matches!(
            ProgramWitness::decode(format!("{encoded}extra\n").as_bytes()),
            Err(WitnessError::BadDocument)
        ));
        assert!(matches!(
            ProgramWitness::decode(encoded.replace("sample\t", "other\t").as_bytes()),
            Err(WitnessError::BadDocument)
        ));
        let mut wrong = actual;
        wrong[1].heart_rate_per_min = f64::from_bits(row.heart_rate_per_min.to_bits() + 1);
        assert!(matches!(
            w.suffix_after_checked_prefix(&info, program, &wrong),
            Err(WitnessError::DivergentPrefix)
        ));
        let wrong_schedule = [
            initial,
            ControlChange {
                normalized_level: 0.25,
                ..change
            },
        ];
        let alternative = ControlProgram::new(p, "exercise", &wrong_schedule, grid).unwrap();
        assert_eq!(
            w.check_identity(&info, alternative),
            Err(WitnessError::WrongRecipe)
        );
        let shifted = NativeProbeInfo {
            revision: "5e29e5c".into(),
            ..info
        };
        assert_eq!(
            w.check_identity(&shifted, program),
            Err(WitnessError::WrongProvider)
        );
        assert!(matches!(
            ProgramWitness::from_prefix(&shifted, program, &actual),
            Err(WitnessError::BadCount)
        ));
    }
}
