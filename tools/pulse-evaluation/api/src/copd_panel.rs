//! One shared authored schedule on two separate fictional profiles.
//! Reuses the bounded native study parser; does not accept a disease label,
//! real patient identifiers, drug names, dosages or treatment decisions.
use crate::{
    Pulse440, SimulationError,
    copd_support::{
        Plan, SCHEMA as SUPPORT_SCHEMA, Study, WINDOW_SCHEMA as SUPPORT_WINDOW_SCHEMA,
        WindowFailure,
    },
    scenario::ScenarioError,
};

pub const SCHEMA: &str = "simumonde-fictional-copd-panel-v1";
pub const WINDOW_SCHEMA: &str = "simumonde-fictional-copd-window-panel-v1";

pub const MAX_DOCUMENT: usize = 2048;

/// Identify either public document family without trusting its contents.
pub fn is_panel_document(bytes: &[u8]) -> bool {
    bytes
        .split(|&v| v == b'\n')
        .next()
        .is_some_and(|schema| schema == SCHEMA.as_bytes() || schema == WINDOW_SCHEMA.as_bytes())
}

pub struct Panel {
    labels: [String; 2],
    plans: [Plan; 2],
    samples: usize,
    window: bool,
}

pub(crate) fn subject(row: &str) -> Option<(&str, &str)> {
    let (label, profile) = row.strip_prefix("subject\t")?.split_once('\t')?;
    if !(1..=24).contains(&label.len())
        || !label.as_bytes().first()?.is_ascii_lowercase()
        || !label.as_bytes().last()?.is_ascii_alphanumeric()
        || !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    Some((label, profile))
}

impl Panel {
    /// Fully preflight both profiles and the shared schedule before any
    /// code calls or even loads a provider. The label is display-only.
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
        let mut lines = source.splitn(4, '\n');
        let schema = match lines.next() {
            Some(SCHEMA) => SUPPORT_SCHEMA,
            Some(WINDOW_SCHEMA) => SUPPORT_WINDOW_SCHEMA,
            _ => return Err(BadSchema),
        };
        let (left, first) = subject(lines.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        let (right, second) = subject(lines.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        if left == right {
            return Err(BadValue);
        }
        let tail = lines.next().ok_or(BadSchema)?;
        let plan =
            |profile| Plan::parse(format!("{schema}\nprofile\t{profile}\n{tail}").as_bytes());
        let plans = [plan(first)?, plan(second)?];
        let [a, b] = plans.each_ref().map(Plan::synthetic_profile);
        if a.sex_model == b.sex_model
            && a.age_years == b.age_years
            && a.height_m == b.height_m
            && a.weight_kg == b.weight_kg
        {
            return Err(BadValue);
        }
        let samples = tail
            .lines()
            .filter(|line| line.starts_with("sample\t"))
            .count();
        Ok(Self {
            labels: [left.to_owned(), right.to_owned()],
            plans,
            samples,
            window: schema == SUPPORT_WINDOW_SCHEMA,
        })
    }

    pub fn tracks(&self) -> impl Iterator<Item = (&str, &Plan)> {
        self.labels.iter().map(String::as_str).zip(&self.plans)
    }

    fn execute(
        &self,
        mut run: impl FnMut(&Plan) -> Result<Study, WindowFailure>,
    ) -> Result<[Study; 2], WindowFailure> {
        let a = run(&self.plans[0])?;
        let b = run(&self.plans[1])?;
        if a.revision != b.revision
            || a.step_ms != b.step_ms
            || a.arms.iter().zip(&b.arms).any(|(x, y)| {
                x.preset != y.preset || x.rows.len() != self.samples || y.rows.len() != self.samples
            })
        {
            return Err(SimulationError::InvalidComparison.into());
        }
        Ok([a, b])
    }

    /// Both participants have exactly the same declared withdrawal time.
    /// Each participant retains a separate native control and initial state.
    pub fn withdrawal_ms(&self) -> Option<u32> {
        self.window.then(|| self.plans[0].withdrawal_ms()).flatten()
    }

    pub const fn sample_count(&self) -> usize {
        self.samples
    }
}

impl Pulse440 {
    /// Each authored profile runs in the provider's separate native workers
    /// with its own untreated reference. Nothing is returned if either study
    /// fails or the provider identity changes between studies.
    pub fn run_fictional_copd_panel(&self, panel: &Panel) -> Result<[Study; 2], WindowFailure> {
        panel.execute(|plan| self.run_copd_support_classified(plan))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const EXAMPLE: &[u8] = b"simumonde-fictional-copd-panel-v1\nsubject\talpha\tfemale\t43\t1.68\t65\nsubject\tbeta\tmale\t39\t1.76\t72\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nsupport\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t10000\n";

    #[test]
    fn fictional_copd_panel_requires_two_valid_profiles_and_one_complete_schedule() {
        let p = Panel::parse(EXAMPLE).unwrap();
        let tracks: Vec<_> = p
            .tracks()
            .map(|(name, plan)| (name, plan.support_ms()))
            .collect();
        assert_eq!(tracks, [("alpha", 2000), ("beta", 2000)]);
        assert_eq!(p.sample_count(), 4);
        let source = std::str::from_utf8(EXAMPLE).unwrap();
        for bad in [
            source.replace("beta", "alpha"),
            source.replace("male\t39\t1.76\t72", "male\tNaN\t1.76\t72"),
            source.replace("male\t39\t1.76\t72", "female\t43.0\t1.680\t65.0"),
            source.replace("support\t2000", "support\t1000"),
            source.replace("sample\t10000", "drug\t30"),
            source.trim_end().to_owned(),
        ] {
            assert!(Panel::parse(bad.as_bytes()).is_err());
        }
    }
    #[test]
    fn fictional_copd_panel_returns_no_partial_result_or_mixed_native_revision() {
        use crate::copd_course::Row;
        use crate::copd_support::{Arm, SupportedRow};
        let p = Panel::parse(EXAMPLE).unwrap();
        let fake = |revision: &str| Study {
            revision: revision.to_owned(),
            step_ms: 20,
            arms: ["control", "a", "b"].map(|preset| Arm {
                preset,
                witness: "fake",
                rows: (0..4)
                    .map(|offset_ms| SupportedRow {
                        physiology: Row {
                            offset_ms,
                            native_clock_s: f64::from(offset_ms),
                            values: [0.0; 4],
                        },
                        oxygen_saturation_fraction: 0.0,
                        modeled_selection: None,
                    })
                    .collect(),
            }),
        };
        let mut call = 0;
        assert!(
            p.execute(|_| {
                call += 1;
                if call == 2 {
                    return Err(SimulationError::ProviderUnavailable.into());
                }
                Ok(fake("same"))
            })
            .is_err()
        );
        assert_eq!(call, 2);
        let mut versions = ["old", "new"].into_iter();
        assert!(matches!(
            p.execute(|_| Ok(fake(versions.next().unwrap()))),
            Err(WindowFailure::Native(SimulationError::InvalidComparison))
        ));
        let result = p.execute(|_| Ok(fake("same"))).unwrap();
        assert_eq!(result[1].arms.len(), 3);
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn fictional_window_panel_preserves_sample_before_withdrawal_and_refuses_mixed_schema() {
        let base = std::str::from_utf8(super::tests::EXAMPLE).unwrap();
        let valid = base
            .replace(SCHEMA, WINDOW_SCHEMA)
            .replace("support\t2000", "support-window\t2000\t6000")
            .replace("sample\t10000", "sample\t6000\nsample\t10000");
        let p = Panel::parse(valid.as_bytes()).unwrap();
        assert_eq!(p.withdrawal_ms(), Some(6000));
        assert_eq!(p.sample_count(), 5);
        assert!(
            p.tracks()
                .all(|(_, plan)| plan.withdrawal_ms() == Some(6000))
        );
        for bad in [
            valid.replace("sample\t6000\n", ""),
            valid.replace("6000", "10000"),
            valid.replace(WINDOW_SCHEMA, SCHEMA),
            valid.replace("support-window\t2000\t6000", "support\t2000"),
            valid.replace("sample\t10000", "support-window\t8000\t9000"),
        ] {
            assert!(Panel::parse(bad.as_bytes()).is_err());
        }
    }
}

/// Measured model output after support withdrawal, relative to the same
/// profile's independent control. This is not a ranking or recommendation.
#[derive(Debug, PartialEq)]
pub struct WithdrawalContrast {
    pub preset: &'static str,
    pub offset_ms: u32,
    pub oxygen_fraction_difference: f64,
}

pub fn withdrawal_contrasts(
    study: &Study,
    withdrawal_ms: u32,
) -> Result<Vec<WithdrawalContrast>, SimulationError> {
    use crate::copd_support::{REFERENCE, WINDOW_PRESETS};
    let [reference, first, second] = &study.arms;
    if [reference.preset, first.preset, second.preset] != WINDOW_PRESETS
        || !reference
            .rows
            .iter()
            .any(|r| r.physiology.offset_ms == withdrawal_ms)
    {
        return Err(SimulationError::InvalidComparison);
    }
    let mut result = Vec::new();
    for arm in [first, second] {
        if reference.rows.len() != arm.rows.len() {
            return Err(SimulationError::InvalidComparison);
        }
        for (base, observed) in reference.rows.iter().zip(&arm.rows) {
            let at = base.physiology.offset_ms;
            if at != observed.physiology.offset_ms {
                return Err(SimulationError::InvalidComparison);
            }
            // The observation exactly at the boundary precedes withdrawal.
            if at <= withdrawal_ms {
                continue;
            }
            if [base, observed].iter().any(|row| {
                row.modeled_selection != Some(REFERENCE)
                    || !(0.0..=1.0).contains(&row.oxygen_saturation_fraction)
            }) {
                return Err(SimulationError::InvalidComparison);
            }
            result.push(WithdrawalContrast {
                preset: arm.preset,
                offset_ms: at,
                oxygen_fraction_difference: observed.oxygen_saturation_fraction
                    - base.oxygen_saturation_fraction,
            });
        }
    }
    if result.is_empty() {
        return Err(SimulationError::InvalidComparison);
    }
    Ok(result)
}

#[test]
fn fictional_withdrawal_contrasts_use_the_matched_profile_control_strictly_after_boundary() {
    use crate::copd_course::Row;
    use crate::copd_support::{Arm, REFERENCE, SupportedRow, WINDOW_PRESETS};
    let mut study = Study {
        revision: "example".into(),
        step_ms: 20,
        arms: WINDOW_PRESETS.map(|preset| Arm {
            preset,
            witness: "fictional",
            rows: [0, 20, 40]
                .map(|offset_ms| SupportedRow {
                    physiology: Row {
                        offset_ms,
                        native_clock_s: f64::from(offset_ms),
                        values: [0.0; 4],
                    },
                    oxygen_saturation_fraction: if preset == REFERENCE { 0.75 } else { 0.875 },
                    modeled_selection: Some(if offset_ms == 20 { preset } else { REFERENCE }),
                })
                .into(),
        }),
    };
    let got = withdrawal_contrasts(&study, 20).unwrap();
    assert_eq!(got.len(), 2);
    for (row, preset) in got.iter().zip(&WINDOW_PRESETS[1..]) {
        assert_eq!(
            (row.offset_ms, row.preset, row.oxygen_fraction_difference),
            (40, *preset, 0.125)
        );
    }
    study.arms[2].rows[2].modeled_selection = Some(WINDOW_PRESETS[2]);
    assert!(withdrawal_contrasts(&study, 20).is_err());
    study.arms[2].rows[2].modeled_selection = Some(REFERENCE);
    study.arms[2].rows[2].physiology.offset_ms = 41;
    assert!(withdrawal_contrasts(&study, 20).is_err());
}
