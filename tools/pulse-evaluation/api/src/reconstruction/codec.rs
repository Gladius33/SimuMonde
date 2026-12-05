//! Bounded portable evidence, not a native checkpoint or authenticated data.
use super::{WarmBaseline, WarmInitialObservation, WarmObservation, WarmPrefix};
use crate::{
    NativeAdapter, Observation, Pulse440, SexModel, SyntheticProfile,
    conditions::{BaselineRequest, ConditionKind, InitialCondition},
    warm::{MAX_WARM_STEPS, WarmStep, valid_step},
};

const MAGIC: [u8; 8] = *b"SMWRMV01";
const ROW_BYTES: usize = 44;
pub const MAX_PREFIX_RECORD_BYTES: usize = 8 + 4 + 40 + 32 + 24 + MAX_WARM_STEPS * ROW_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidPrefixRecord;

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], InvalidPrefixRecord> {
        let (head, rest) = self.0.split_at_checked(N).ok_or(InvalidPrefixRecord)?;
        self.0 = rest;
        head.try_into().map_err(|_| InvalidPrefixRecord)
    }
    fn u8(&mut self) -> Result<u8, InvalidPrefixRecord> {
        Ok(self.bytes::<1>()?[0])
    }
    fn u32(&mut self) -> Result<u32, InvalidPrefixRecord> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn u64(&mut self) -> Result<u64, InvalidPrefixRecord> {
        Ok(u64::from_le_bytes(self.bytes()?))
    }
    fn finite(&mut self) -> Result<f64, InvalidPrefixRecord> {
        let x = f64::from_bits(self.u64()?);
        x.is_finite().then_some(x).ok_or(InvalidPrefixRecord)
    }
    fn revision(&mut self, len: usize) -> Result<String, InvalidPrefixRecord> {
        if !(7..=40).contains(&len) {
            return Err(InvalidPrefixRecord);
        }
        let (head, rest) = self.0.split_at_checked(len).ok_or(InvalidPrefixRecord)?;
        let value = std::str::from_utf8(head).map_err(|_| InvalidPrefixRecord)?;
        if !NativeAdapter::Pulse.accepts_revision(value) {
            return Err(InvalidPrefixRecord);
        }
        self.0 = rest;
        Ok(value.into())
    }
}

fn f64le(buf: &mut Vec<u8>, value: f64) {
    buf.extend_from_slice(&value.to_bits().to_le_bytes());
}

impl WarmPrefix {
    /// Preserve the explicit fictional request and its previously observed
    /// model values. The format does not authenticate or encrypt the record.
    pub fn to_record(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(MAX_PREFIX_RECORD_BYTES);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&[
            self.baseline.native_revision.len() as u8,
            self.observed.len() as u8,
            match self.profile.sex_model {
                SexModel::Male => 0,
                SexModel::Female => 1,
            },
            u8::from(self.baseline.initial.is_some()),
        ]);
        out.extend_from_slice(self.baseline.native_revision.as_bytes());
        for v in [
            self.profile.age_years,
            self.profile.height_m,
            self.profile.weight_kg,
            self.baseline.clock_seconds,
        ] {
            f64le(&mut out, v);
        }
        if let Some(initial) = self.baseline.initial {
            for v in [
                initial.condition.model_parameter,
                initial.modeled_hemoglobin_mass_g,
                initial.modeled_hematocrit_fraction,
            ] {
                f64le(&mut out, v);
            }
        }
        for row in &self.observed {
            out.extend_from_slice(&row.end_ms.to_le_bytes());
            for v in [
                row.normalized_level,
                row.observation.simulation_seconds,
                row.observation.heart_rate_per_min,
                row.observation.breaths_per_min,
            ] {
                f64le(&mut out, v);
            }
            out.extend_from_slice(&row.apply_and_advance_us.to_le_bytes());
        }
        out
    }

    /// Validate structure and experiment bounds before starting a model.
    /// Decoding alone is not evidence that a step or marker ever occurred.
    pub fn from_record(input: &[u8]) -> Result<Self, InvalidPrefixRecord> {
        if input.len() > MAX_PREFIX_RECORD_BYTES {
            return Err(InvalidPrefixRecord);
        }
        let mut r = Reader(input);
        if r.bytes()? != MAGIC {
            return Err(InvalidPrefixRecord);
        }
        let revision_len = usize::from(r.u8()?);
        let count = usize::from(r.u8()?);
        if count > MAX_WARM_STEPS {
            return Err(InvalidPrefixRecord);
        }
        let sex_model = match r.u8()? {
            0 => SexModel::Male,
            1 => SexModel::Female,
            _ => return Err(InvalidPrefixRecord),
        };
        let has_marker = match r.u8()? {
            0 => false,
            1 => true,
            _ => return Err(InvalidPrefixRecord),
        };
        let revision = r.revision(revision_len)?;
        let profile = SyntheticProfile {
            sex_model,
            age_years: r.finite()?,
            height_m: r.finite()?,
            weight_kg: r.finite()?,
        };
        let origin = r.finite()?;
        if origin < 0.0 {
            return Err(InvalidPrefixRecord);
        }
        let initial = if has_marker {
            let condition = InitialCondition {
                kind: ConditionKind::ChronicAnemia,
                model_parameter: r.finite()?,
            };
            let mass = r.finite()?;
            let fraction = r.finite()?;
            if mass <= 0.0 || !(0.0..=1.0).contains(&fraction) || fraction == 0.0 {
                return Err(InvalidPrefixRecord);
            }
            Some(WarmInitialObservation {
                condition,
                modeled_hemoglobin_mass_g: mass,
                modeled_hematocrit_fraction: fraction,
            })
        } else {
            None
        };
        let condition = initial.map(|i| i.condition);
        BaselineRequest {
            profile,
            condition,
            duration_ms: 1000,
        }
        .validate(Pulse440::declared_capabilities())
        .map_err(|_| InvalidPrefixRecord)?;
        if r.0.len() != ROW_BYTES * count {
            return Err(InvalidPrefixRecord);
        }
        let mut observed = Vec::with_capacity(count);
        let mut prior_end = 0;
        let mut clock = origin;
        for _ in 0..count {
            let end_ms = r.u32()?;
            let normalized_level = r.finite()?;
            let observation = Observation {
                simulation_seconds: r.finite()?,
                heart_rate_per_min: r.finite()?,
                breaths_per_min: r.finite()?,
            };
            let apply_and_advance_us = r.u64()?;
            if !valid_step(
                prior_end,
                WarmStep {
                    end_ms,
                    normalized_level,
                },
            ) || observation.simulation_seconds <= clock
                || ((observation.simulation_seconds - origin) - f64::from(end_ms) / 1000.0).abs()
                    > 1e-8
                || observation.heart_rate_per_min <= 0.0
                || observation.breaths_per_min <= 0.0
                || !(1..=120_000_000).contains(&apply_and_advance_us)
            {
                return Err(InvalidPrefixRecord);
            }
            prior_end = end_ms;
            clock = observation.simulation_seconds;
            observed.push(WarmObservation {
                end_ms,
                normalized_level,
                observation,
                apply_and_advance_us,
            });
        }
        Ok(Self {
            profile,
            condition,
            observed,
            baseline: WarmBaseline {
                native_revision: revision,
                clock_seconds: origin,
                initial,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> WarmPrefix {
        let condition = InitialCondition {
            kind: ConditionKind::ChronicAnemia,
            model_parameter: 0.15,
        };
        WarmPrefix {
            profile: SyntheticProfile {
                sex_model: SexModel::Male,
                age_years: 35.0,
                height_m: 1.78,
                weight_kg: 75.0,
            },
            condition: Some(condition),
            baseline: WarmBaseline {
                native_revision: "5e29e5b".into(),
                clock_seconds: 50.0,
                initial: Some(WarmInitialObservation {
                    condition,
                    modeled_hemoglobin_mass_g: 710.0,
                    modeled_hematocrit_fraction: 0.42,
                }),
            },
            observed: vec![WarmObservation {
                end_ms: 1000,
                normalized_level: -0.0,
                apply_and_advance_us: 320,
                observation: Observation {
                    simulation_seconds: 51.0,
                    heart_rate_per_min: 63.0,
                    breaths_per_min: 15.0,
                },
            }],
        }
    }

    #[test]
    fn exact_record_preserves_bits_and_all_truncated_forms_fail() {
        let prefix = example();
        let data = prefix.to_record();
        let got = WarmPrefix::from_record(&data).unwrap();
        assert_eq!(got.to_record(), data);
        assert!(got.baseline.agrees_exactly(&prefix.baseline));
        assert_eq!(
            got.observed[0].normalized_level.to_bits(),
            (-0.0_f64).to_bits()
        );
        for n in 0..data.len() {
            assert!(WarmPrefix::from_record(&data[..n]).is_err());
        }
        let mut long = data;
        long.push(0);
        assert!(WarmPrefix::from_record(&long).is_err());
    }

    #[test]
    fn unknown_revision_timing_and_profile_fail_before_replay() {
        let bytes = example().to_record();
        for (index, bad) in [(0, b'X'), (8, 41), (9, 17), (10, 2), (11, 2), (12, b'9')] {
            let mut altered = bytes.clone();
            altered[index] = bad;
            assert!(WarmPrefix::from_record(&altered).is_err());
        }
        let mut altered = bytes.clone();
        altered[19..27].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        assert!(WarmPrefix::from_record(&altered).is_err());
        let mut altered = bytes;
        let row = altered.len() - ROW_BYTES;
        altered[row..row + 4].copy_from_slice(&999_u32.to_le_bytes());
        assert!(WarmPrefix::from_record(&altered).is_err());
        assert!(WarmPrefix::from_record(&[0; MAX_PREFIX_RECORD_BYTES + 1]).is_err());
    }
}
