//! Isolate one difference in a fictional native experiment: the authored
//! instant at which a symbolic support selection is withdrawn.
use crate::{
    copd_course::time_ms,
    copd_support::{Plan, WINDOW_SCHEMA},
    scenario::ScenarioError,
};

pub const SCHEMA: &str = "simumonde-fictional-copd-timing-pair-v1";
pub const MAX_DOCUMENT: usize = 2048;

pub fn is_timing_document(bytes: &[u8]) -> bool {
    bytes.split(|&v| v == b'\n').next() == Some(SCHEMA.as_bytes())
}

pub struct TimingPair {
    plans: [Plan; 2],
    boundaries_ms: [u32; 2],
    samples: usize,
}

impl TimingPair {
    /// Compile one profile, one perturbation, and one shared time grid.
    /// Both boundaries must be observed and the grid must extend beyond both.
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_DOCUMENT {
            return Err(TooLarge);
        }
        let source = std::str::from_utf8(bytes)
            .ok()
            .filter(|s| {
                s.is_ascii()
                    && !s
                        .bytes()
                        .any(|b| b.is_ascii_control() && !matches!(b, b'\t' | b'\n'))
            })
            .ok_or(BadEncoding)?;
        if !source.ends_with('\n') {
            return Err(BadSchema);
        }
        let mut lines = source.splitn(6, '\n');
        if lines.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let profile = lines.next().ok_or(BadSchema)?;
        let initial = lines.next().ok_or(BadSchema)?;
        let event = lines.next().ok_or(BadSchema)?;
        let interval = lines.next().ok_or(BadSchema)?;
        let tail = lines.next().ok_or(BadSchema)?;
        let fields: Vec<_> = interval.split('\t').collect();
        let ["withdrawal-pair", start, first, second] = fields.as_slice() else {
            return Err(BadSchema);
        };
        let early = time_ms(first).ok_or(BadValue)?;
        let late = time_ms(second).ok_or(BadValue)?;
        if early >= late {
            return Err(BadValue);
        }
        let make = |off| {
            Plan::parse(
                format!(
                    "{WINDOW_SCHEMA}\n{profile}\n{initial}\n{event}\nsupport-window\t{start}\t{off}\n{tail}"
                )
                .as_bytes(),
            )
        };
        let plans = [make(early)?, make(late)?];
        let samples = tail.lines().count();
        Ok(Self {
            plans,
            boundaries_ms: [early, late],
            samples,
        })
    }

    pub const fn plans(&self) -> &[Plan; 2] {
        &self.plans
    }

    pub const fn boundaries_ms(&self) -> [u32; 2] {
        self.boundaries_ms
    }

    pub const fn sample_count(&self) -> usize {
        self.samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const EXAMPLE: &str = "simumonde-fictional-copd-timing-pair-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nwithdrawal-pair\t2000\t4000\t6000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t4000\nsample\t6000\nsample\t10000\n";

    #[test]
    fn fictional_timing_pair_validates_both_boundaries_before_native_selection() {
        let p = TimingPair::parse(EXAMPLE.as_bytes()).unwrap();
        assert_eq!(p.boundaries_ms(), [4000, 6000]);
        assert_eq!(p.sample_count(), 6);
        for (plan, boundary) in p.plans().iter().zip(p.boundaries_ms()) {
            assert_eq!(plan.support_ms(), 2000);
            assert_eq!(plan.withdrawal_ms(), Some(boundary));
        }
        for bad in [
            EXAMPLE.replace("4000\t6000", "6000\t4000"),
            EXAMPLE.replace("4000\t6000", "4000\t4000"),
            EXAMPLE.replace("sample\t6000\n", ""),
            EXAMPLE.replace("sample\t10000\n", ""),
            EXAMPLE.replace("exacerbation", "diagnosis"),
            EXAMPLE.replace("sample\t10000", "dose\t10"),
        ] {
            assert!(TimingPair::parse(bad.as_bytes()).is_err());
        }
    }
}

use crate::{
    Pulse440, SimulationError,
    copd_support::{REFERENCE, Study, SupportedRow, WINDOW_PRESETS, WindowFailure},
};

#[derive(Debug, PartialEq)]
pub struct TimingContrast {
    pub preset: &'static str,
    pub offset_ms: u32,
    pub late_still_selected: bool,
    pub oxygen_fraction_late_minus_early: f64,
}

/// Original verified native samples for both schedules at one offset.
/// No interpolation, normalization or estimation is applied.
#[derive(Clone, Debug)]
pub struct TimingObservation {
    pub preset: &'static str,
    pub early: TimingSample,
    pub late: TimingSample,
}

#[derive(Clone, Debug)]
pub struct TimingSample {
    pub physiology: crate::copd_course::Row,
    pub oxygen_saturation_fraction: f64,
    pub modeled_selection: &'static str,
}

fn aligned(a: &SupportedRow, b: &SupportedRow) -> bool {
    a.physiology.offset_ms == b.physiology.offset_ms
        && a.physiology.native_clock_s.is_finite()
        && a.physiology.native_clock_s.to_bits() == b.physiology.native_clock_s.to_bits()
        && a.physiology
            .values
            .iter()
            .chain(&b.physiology.values)
            .all(|n| n.is_finite())
        && [a, b]
            .iter()
            .all(|r| (0.0..=1.0).contains(&r.oxygen_saturation_fraction))
}

fn same_values(a: &SupportedRow, b: &SupportedRow) -> bool {
    a.physiology.values.map(f64::to_bits) == b.physiology.values.map(f64::to_bits)
        && a.oxygen_saturation_fraction.to_bits() == b.oxygen_saturation_fraction.to_bits()
        && a.modeled_selection == b.modeled_selection
}

impl TimingPair {
    fn compare(&self, early: &Study, late: &Study) -> Result<ComparedTiming, SimulationError> {
        use SimulationError::InvalidComparison as Invalid;
        let [first, second] = self.boundaries_ms;
        if early.revision != late.revision || early.step_ms == 0 || early.step_ms != late.step_ms {
            return Err(Invalid);
        }
        let mut contrasts = Vec::new();
        let mut observations = Vec::with_capacity(WINDOW_PRESETS.len() * self.samples);
        let base = &early.arms[0].rows;
        if base.len() != self.samples
            || base
                .windows(2)
                .any(|p| p[0].physiology.offset_ms >= p[1].physiology.offset_ms)
        {
            return Err(Invalid);
        }
        if ![first, second]
            .into_iter()
            .all(|wanted| base.iter().any(|r| r.physiology.offset_ms == wanted))
            || base.last().is_none_or(|r| r.physiology.offset_ms <= second)
        {
            return Err(Invalid);
        }
        let start = self.plans[0].support_ms();
        for ((control_or_preset, a), b) in
            WINDOW_PRESETS.into_iter().zip(&early.arms).zip(&late.arms)
        {
            if a.preset != control_or_preset
                || b.preset != control_or_preset
                || a.rows.len() != self.samples
                || b.rows.len() != self.samples
            {
                return Err(Invalid);
            }
            for ((x, y), origin) in a.rows.iter().zip(&b.rows).zip(base) {
                let t = x.physiology.offset_ms;
                let active = |end| {
                    if t > start && t <= end {
                        control_or_preset
                    } else {
                        REFERENCE
                    }
                };
                if !aligned(x, y)
                    || !aligned(x, origin)
                    || x.modeled_selection != Some(active(first))
                    || y.modeled_selection != Some(active(second))
                    || ((control_or_preset == REFERENCE || t <= first) && !same_values(x, y))
                {
                    return Err(Invalid);
                }
                observations.push(TimingObservation {
                    preset: control_or_preset,
                    early: TimingSample {
                        physiology: x.physiology.clone(),
                        oxygen_saturation_fraction: x.oxygen_saturation_fraction,
                        modeled_selection: active(first),
                    },
                    late: TimingSample {
                        physiology: y.physiology.clone(),
                        oxygen_saturation_fraction: y.oxygen_saturation_fraction,
                        modeled_selection: active(second),
                    },
                });
                if control_or_preset != REFERENCE && t > first {
                    contrasts.push(TimingContrast {
                        preset: control_or_preset,
                        offset_ms: t,
                        late_still_selected: t <= second,
                        oxygen_fraction_late_minus_early: y.oxygen_saturation_fraction
                            - x.oxygen_saturation_fraction,
                    });
                }
            }
        }
        Ok(ComparedTiming {
            contrasts,
            observations,
        })
    }
}

struct ComparedTiming {
    contrasts: Vec<TimingContrast>,
    observations: Vec<TimingObservation>,
}

pub(crate) struct TimedRun {
    pub(crate) revision: String,
    pub(crate) step_ms: u32,
    pub(crate) contrasts: Vec<TimingContrast>,
    pub(crate) observations: Vec<TimingObservation>,
}

impl TimingPair {
    pub(crate) fn execute(
        &self,
        mut run: impl FnMut(&Plan) -> Result<Study, WindowFailure>,
    ) -> Result<TimedRun, WindowFailure> {
        let [early, late] = self.plans();
        let early = run(early)?;
        let late = run(late)?;
        let ComparedTiming {
            contrasts,
            observations,
        } = self.compare(&early, &late)?;
        Ok(TimedRun {
            revision: early.revision,
            step_ms: early.step_ms,
            contrasts,
            observations,
        })
    }
}

impl Pulse440 {
    /// Each run has separate native roots and an untreated reference.
    /// No contrast is returned unless references and prefixes match exactly.
    pub fn run_fictional_withdrawal_timing_pair(
        &self,
        authored: &TimingPair,
    ) -> Result<Vec<TimingContrast>, WindowFailure> {
        Ok(authored
            .execute(|plan| self.run_copd_support_classified(plan))?
            .contrasts)
    }
}

#[test]
fn fictional_timing_contrast_rejects_reference_and_prefix_drift_and_names_exact_phase() {
    use crate::{copd_course::Row, copd_support::Arm};
    let p = TimingPair::parse(tests::EXAMPLE.as_bytes()).unwrap();
    let synthetic = |off| Study {
        revision: "example".into(),
        step_ms: 20,
        arms: WINDOW_PRESETS.map(|preset| Arm {
            preset,
            witness: "fictional",
            rows: [0, 1000, 2000, 4000, 6000, 10000]
                .map(|offset_ms| SupportedRow {
                    physiology: Row {
                        offset_ms,
                        native_clock_s: f64::from(offset_ms),
                        values: [0.0; 4],
                    },
                    oxygen_saturation_fraction: if preset != REFERENCE
                        && offset_ms > 4000
                        && off == 6000
                    {
                        0.875
                    } else {
                        0.75
                    },
                    modeled_selection: Some(if offset_ms > 2000 && offset_ms <= off {
                        preset
                    } else {
                        REFERENCE
                    }),
                })
                .into(),
        }),
    };
    let early = synthetic(4000);
    let mut late = synthetic(6000);
    let outcome = p.compare(&early, &late).unwrap();
    assert_eq!(outcome.observations.len(), 18);
    for group in outcome.observations.as_chunks::<6>().0 {
        assert_eq!(
            group.each_ref().map(|r| r.early.physiology.offset_ms),
            [0, 1000, 2000, 4000, 6000, 10000]
        );
        assert_eq!(group[0].early.modeled_selection, REFERENCE);
        assert_eq!(
            group[3].early.oxygen_saturation_fraction,
            group[3].late.oxygen_saturation_fraction
        );
        assert_eq!(group[4].late.modeled_selection, group[4].preset);
        assert_eq!(group[5].late.modeled_selection, REFERENCE);
    }
    let v = outcome.contrasts;
    assert_eq!(v.len(), 4);
    for two in v.as_chunks::<2>().0 {
        assert_eq!((two[0].offset_ms, two[0].late_still_selected), (6000, true));
        assert_eq!(
            (two[1].offset_ms, two[1].late_still_selected),
            (10000, false)
        );
        assert!(
            two.iter()
                .all(|r| r.oxygen_fraction_late_minus_early == 0.125)
        );
    }
    late.arms[0].rows[5].oxygen_saturation_fraction = 0.875;
    assert!(p.compare(&early, &late).is_err());
    late.arms[0].rows[5].oxygen_saturation_fraction = 0.75;
    late.arms[2].rows[3].physiology.values[1] = 0.125;
    assert!(p.compare(&early, &late).is_err());
}
