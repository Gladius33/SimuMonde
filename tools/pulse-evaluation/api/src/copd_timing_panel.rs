//! Two independently initialized fictional profiles on identical native
//! schedules. Only symbolic withdrawal timing changes within a profile;
//! nothing in this document authorizes clinical input or recommendations.
use crate::{
    copd_panel::subject,
    copd_timing::{self, TimingPair},
    scenario::ScenarioError,
};

pub const SCHEMA: &str = "simumonde-fictional-copd-timing-panel-v1";
pub const TRAJECTORY_SCHEMA: &str = "simumonde-fictional-copd-timing-panel-trajectory-v2";

pub fn is_panel_document(bytes: &[u8]) -> bool {
    bytes
        .split(|&v| v == b'\n')
        .next()
        .is_some_and(|schema| schema == SCHEMA.as_bytes() || schema == TRAJECTORY_SCHEMA.as_bytes())
}

pub struct TimingPanel {
    labels: [String; 2],
    pairs: [TimingPair; 2],
    trajectory: bool,
}

impl TimingPanel {
    /// Resolve both profiles and both shared timing arms before calling a
    /// provider, and reject equal normalized inputs under distinct labels.
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > copd_timing::MAX_DOCUMENT {
            return Err(TooLarge);
        }
        let source = std::str::from_utf8(bytes)
            .ok()
            .filter(|s| s.is_ascii())
            .ok_or(BadEncoding)?;
        let mut lines = source.splitn(4, '\n');
        let trajectory = match lines.next() {
            Some(SCHEMA) => false,
            Some(TRAJECTORY_SCHEMA) => true,
            _ => return Err(BadSchema),
        };
        let (left, first) = subject(lines.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        let (right, second) = subject(lines.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        if left == right {
            return Err(BadValue);
        }
        let tail = lines.next().ok_or(BadSchema)?;
        let pair = |profile| {
            TimingPair::parse(
                format!("{}\nprofile\t{profile}\n{tail}", copd_timing::SCHEMA).as_bytes(),
            )
        };
        let pairs = [pair(first)?, pair(second)?];
        let [a, b] = pairs.each_ref().map(|p| p.plans()[0].synthetic_profile());
        if a.sex_model == b.sex_model
            && a.age_years == b.age_years
            && a.height_m == b.height_m
            && a.weight_kg == b.weight_kg
        {
            return Err(BadValue);
        }
        Ok(Self {
            labels: [left.to_owned(), right.to_owned()],
            pairs,
            trajectory,
        })
    }

    /// The caller explicitly requested both raw native schedules in the wire response.
    pub const fn exposes_observations(&self) -> bool {
        self.trajectory
    }

    pub const fn sample_count(&self) -> usize {
        self.pairs[0].sample_count()
    }

    pub const fn boundaries_ms(&self) -> [u32; 2] {
        self.pairs[0].boundaries_ms()
    }

    pub fn labels(&self) -> [&str; 2] {
        self.labels.each_ref().map(String::as_str)
    }
}

use crate::{
    Pulse440, SimulationError,
    copd_support::{Plan, Study, WindowFailure},
    copd_timing::{TimedRun, TimingContrast, TimingObservation},
};

pub struct TimingPanelResult {
    pub revision: String,
    pub step_ms: u32,
    pub contrasts: [Vec<TimingContrast>; 2],
    /// Verified raw early/late samples in authored subject order. Native
    /// absolute clocks and observations are never combined across subjects.
    pub observations: [Vec<TimingObservation>; 2],
}

impl TimingPanel {
    fn execute(
        &self,
        mut run: impl FnMut(&Plan) -> Result<Study, WindowFailure>,
    ) -> Result<TimingPanelResult, WindowFailure> {
        let a = self.pairs[0].execute(&mut run)?;
        let b = self.pairs[1].execute(&mut run)?;
        Self::combine(a, b)
    }

    fn combine(a: TimedRun, b: TimedRun) -> Result<TimingPanelResult, WindowFailure> {
        if a.revision != b.revision
            || a.step_ms != b.step_ms
            || a.contrasts.is_empty()
            || a.contrasts.len() != b.contrasts.len()
            || a.observations.is_empty()
            || a.observations.len() != b.observations.len()
            || a.observations.iter().zip(&b.observations).any(|(x, y)| {
                (
                    x.preset,
                    x.early.physiology.offset_ms,
                    x.late.physiology.offset_ms,
                    x.early.modeled_selection,
                    x.late.modeled_selection,
                ) != (
                    y.preset,
                    y.early.physiology.offset_ms,
                    y.late.physiology.offset_ms,
                    y.early.modeled_selection,
                    y.late.modeled_selection,
                )
            })
            || a.contrasts.iter().zip(&b.contrasts).any(|(x, y)| {
                (x.preset, x.offset_ms, x.late_still_selected)
                    != (y.preset, y.offset_ms, y.late_still_selected)
            })
        {
            return Err(SimulationError::InvalidComparison.into());
        }
        Ok(TimingPanelResult {
            revision: a.revision,
            step_ms: a.step_ms,
            contrasts: [a.contrasts, b.contrasts],
            observations: [a.observations, b.observations],
        })
    }
}

impl Pulse440 {
    /// Run four separate native studies. Each retains its own reference
    /// and initial state; contrasts are not returned if any arm fails.
    pub fn run_fictional_withdrawal_timing_panel(
        &self,
        panel: &TimingPanel,
    ) -> Result<TimingPanelResult, WindowFailure> {
        panel.execute(|plan| self.run_copd_support_classified(plan))
    }

    /// Opt-in Linux operator mode. At most three independent native arms
    /// execute together; the four studies still finish in authored order.
    /// No serial fallback, data-root substitution, or partial results.
    pub fn run_fictional_withdrawal_timing_panel_parallel(
        binary: &std::path::Path,
        roots: [&std::path::Path; 3],
        panel: &TimingPanel,
    ) -> Result<TimingPanelResult, WindowFailure> {
        if !cfg!(target_os = "linux") {
            return Err(SimulationError::UnsupportedAction.into());
        }
        let roots = crate::case_parallel_data::exact_copies(roots)
            .map_err(|_| WindowFailure::InvalidParallelRoots)?;
        let paths = roots.each_ref().map(std::path::PathBuf::as_path);
        let result = panel.execute(|plan| Self::run_copd_support_parallel(binary, paths, plan))?;
        crate::case_parallel_data::exact_copies(paths)
            .map_err(|_| WindowFailure::InvalidParallelRoots)?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const PANEL: &str = "simumonde-fictional-copd-timing-panel-v1\nsubject\talpha\tfemale\t43\t1.68\t65\nsubject\tbeta\tmale\t39\t1.76\t72\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nwithdrawal-pair\t2000\t4000\t6000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t4000\nsample\t6000\nsample\t10000\n";

    #[test]
    fn timing_panel_preflights_two_distinct_profiles_and_both_windows() {
        let p = TimingPanel::parse(PANEL.as_bytes()).unwrap();
        assert_eq!(p.labels(), ["alpha", "beta"]);
        assert_eq!(p.boundaries_ms(), [4000, 6000]);
        assert_eq!(p.sample_count(), 6);
        for rejected in [
            PANEL.replace("beta", "alpha"),
            PANEL.replace("male\t39\t1.76\t72", "female\t43.0\t1.680\t65.0"),
            PANEL.replace("1.76", "NaN"),
            PANEL.replace("sample\t6000\n", ""),
            PANEL.replace("4000\t6000", "6000\t4000"),
            PANEL.replace("initial-shape", "diagnosis"),
            PANEL.replace("sample\t10000", "dose\t10"),
            PANEL.replace("beta", "béta"),
            PANEL.trim_end().to_owned(),
        ] {
            assert!(TimingPanel::parse(rejected.as_bytes()).is_err());
        }
    }
    #[test]
    fn timing_trajectory_is_explicit_and_never_relaxes_profile_validation() {
        let v2 = PANEL.replacen(SCHEMA, TRAJECTORY_SCHEMA, 1);
        assert!(is_panel_document(v2.as_bytes()));
        assert!(
            TimingPanel::parse(v2.as_bytes())
                .unwrap()
                .exposes_observations()
        );
        assert!(
            !TimingPanel::parse(PANEL.as_bytes())
                .unwrap()
                .exposes_observations()
        );
        assert!(TimingPanel::parse(v2.replace("beta", "alpha").as_bytes()).is_err());
    }

    fn timing_sample(offset_ms: u32, saturation: f64) -> crate::copd_timing::TimingSample {
        crate::copd_timing::TimingSample {
            physiology: crate::copd_course::Row {
                offset_ms,
                native_clock_s: f64::from(offset_ms) / 1000.0,
                values: [0.0; 4],
            },
            oxygen_saturation_fraction: saturation,
            modeled_selection: "symbolic",
        }
    }

    #[test]
    fn timing_panel_keeps_contrasts_separate_and_rejects_mixed_native_runs() {
        let make = |revision: &str, step_ms, offset_ms, contrast| TimedRun {
            revision: revision.to_owned(),
            step_ms,
            contrasts: vec![TimingContrast {
                preset: "symbolic",
                offset_ms,
                late_still_selected: true,
                oxygen_fraction_late_minus_early: contrast,
            }],
            observations: vec![TimingObservation {
                preset: "symbolic",
                early: timing_sample(offset_ms, 0.5),
                late: timing_sample(offset_ms, 0.5 + contrast),
            }],
        };
        let res =
            TimingPanel::combine(make("r", 20, 6000, 0.125), make("r", 20, 6000, 0.25)).unwrap();
        assert_eq!(
            res.contrasts.map(|r| r[0].oxygen_fraction_late_minus_early),
            [0.125, 0.25]
        );
        assert_eq!(
            res.observations
                .map(|r| r[0].late.oxygen_saturation_fraction),
            [0.625, 0.75]
        );
        let mut wrong_observation = make("r", 20, 6000, 0.25);
        wrong_observation.observations[0].late.physiology.offset_ms = 6020;
        for bad in [
            wrong_observation,
            make("other", 20, 6000, 0.25),
            make("r", 40, 6000, 0.25),
            make("r", 20, 6020, 0.25),
        ] {
            assert!(TimingPanel::combine(make("r", 20, 6000, 0.125), bad).is_err());
        }
    }
}
