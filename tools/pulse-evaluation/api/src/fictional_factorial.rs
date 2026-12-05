//! Four independently initialized runs of one native model.
//! Presets are engineering controls, not clinical support recommendations.
use crate::{
    fictional_timeline::{self, Control},
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};
pub const SCHEMA: &str = "simumonde-fictional-native-factorial-v1";
pub const ARMS: [&str; 4] = ["reference", "exercise-only", "virtual-support-only", "both"];

pub struct Plan {
    inner: fictional_timeline::Plan,
}

impl Plan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(raw).map_err(|_| BadEncoding)?;
        let (header, rest) = text.split_once('\n').ok_or(BadSchema)?;
        if header != SCHEMA {
            return Err(BadSchema);
        }
        let inner = fictional_timeline::Plan::parse(
            format!("{}\n{rest}", fictional_timeline::SCHEMA).as_bytes(),
        )?;
        let [first, second] = inner.commands.as_slice() else {
            return Err(BadValue);
        };
        if !matches!(first.control, Control::Exercise(level) if level > 0.0)
            || second.control != Control::FixedVirtualSupport
            || !inner
                .grid
                .iter()
                .any(|t| first.at_ms < *t && *t < second.at_ms)
            || inner.grid.iter().filter(|t| **t > second.at_ms).count() < 2
        {
            return Err(BadValue);
        }
        Ok(Self { inner })
    }

    pub fn condition(&self) -> f64 {
        self.inner.condition
    }

    pub fn exercise(&self) -> (u32, f64) {
        let start = self.inner.commands[0];
        (start.at_ms, start.control.value().unwrap_or_default())
    }

    pub fn support_ms(&self) -> u32 {
        self.inner.commands[1].at_ms
    }

    pub fn grid(&self) -> &[u32] {
        &self.inner.grid
    }

    pub fn arm(&self, index: usize) -> Option<(u8, fictional_timeline::Plan)> {
        let mut plan = self.inner.clone();
        let native_kind = match index {
            0 => 0,
            1 => {
                plan.commands.truncate(1);
                1
            }
            2 => {
                plan.commands.remove(0);
                1
            }
            3 => 1,
            _ => return None,
        };
        Some((native_kind, plan))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const DOC: &str = "simumonde-fictional-native-factorial-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\ncommand\t4000\tfixed-virtual-support\t-\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t6000\n";

    #[test]
    fn native_factorial_builds_four_distinct_arms_without_clinical_inputs() {
        let p = Plan::parse(DOC.as_bytes()).unwrap();
        assert_eq!(p.exercise(), (1000, 0.23));
        assert_eq!(p.support_ms(), 4000);
        let commands = |idx| {
            let (kind, arm) = p.arm(idx).unwrap();
            (
                kind,
                arm.commands()
                    .iter()
                    .map(|r| r.control.id())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            commands(0),
            (0, vec!["exercise-level", "fixed-virtual-support"])
        );
        assert_eq!(commands(1), (1, vec!["exercise-level"]));
        assert_eq!(commands(2), (1, vec!["fixed-virtual-support"]));
        assert_eq!(
            commands(3),
            (1, vec!["exercise-level", "fixed-virtual-support"])
        );
        assert!(p.arm(4).is_none());
        for malformed in [
            DOC.replace("fixed-virtual-support\t-", "fixed-virtual-support\t2"),
            DOC.replace("exercise-level\t0.23", "exercise-level\t0"),
            DOC.replace("sample-ms\t2000\n", ""),
            DOC.replace("sample-ms\t5000\n", ""),
            DOC.replace("initial-fibrosis\t0.3", "diagnosis\tunknown"),
            DOC.replace("fixed-virtual-support\t-", "shunt-model-coefficient\t0.3"),
        ] {
            assert!(Plan::parse(malformed.as_bytes()).is_err());
        }
    }
}

use crate::{
    Pulse440, SimulationError,
    fictional_timeline::{DRIVER, TraceRow, matched},
};

pub const CHANNELS: [(usize, &str, &str); 7] = [
    (0, "oxygen-saturation", "fraction"),
    (1, "arterial-oxygen-partial-pressure", "mmHg"),
    (3, "arterial-carbon-dioxide-partial-pressure", "mmHg"),
    (4, "cardiac-output", "L/min"),
    (5, "pulmonary-ventilation", "L/min"),
    (6, "realized-work-rate", "fraction-of-model-max"),
    (7, "metabolic-power", "W"),
];

#[derive(Debug)]
pub struct Contrast {
    pub at_ms: u32,
    pub signal_index: usize,
    pub values: [f64; 4],
    pub exercise_without_support: f64,
    pub exercise_with_support: f64,
    pub support_without_exercise: f64,
    pub support_with_exercise: f64,
    pub difference_of_differences: f64,
}

pub struct Comparison {
    pub revision: String,
    pub step_ms: u32,
    pub contrasts: Vec<Contrast>,
}

fn reduce(plan: &Plan, arms: &[Vec<TraceRow>; 4]) -> Result<Vec<Contrast>, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let (exercise_at, _) = plan.exercise();
    let support_at = plan.support_ms();
    if arms.iter().any(|arm| {
        arm.len() != plan.grid().len()
            || arm
                .iter()
                .zip(plan.grid())
                .any(|(row, at)| row.native.at_ms != *at)
    }) || !matched(&arms[0], &arms[1], exercise_at)
        || !matched(&arms[0], &arms[2], support_at)
        || !matched(&arms[1], &arms[3], support_at)
    {
        return Err(Invalid);
    }
    let mut contrasts = Vec::new();
    for (sample, &at_ms) in plan.grid().iter().enumerate() {
        for (signal_index, &(signal, _, _)) in CHANNELS.iter().enumerate() {
            let values = std::array::from_fn(|arm| arms[arm][sample].native.signals[signal]);
            let [a, b, c, d] = values;
            let exercise_without_support = b - a;
            let exercise_with_support = d - c;
            let support_without_exercise = c - a;
            let support_with_exercise = d - b;
            let difference_of_differences = support_with_exercise - support_without_exercise;
            if ![
                exercise_without_support,
                exercise_with_support,
                support_without_exercise,
                support_with_exercise,
                difference_of_differences,
            ]
            .into_iter()
            .all(f64::is_finite)
            {
                return Err(Invalid);
            }
            contrasts.push(Contrast {
                at_ms,
                signal_index,
                values,
                exercise_without_support,
                exercise_with_support,
                support_without_exercise,
                support_with_exercise,
                difference_of_differences,
            });
        }
    }
    Ok(contrasts)
}

impl Pulse440 {
    pub fn run_fictional_factorial(&self, plan: &Plan) -> Result<Comparison, SimulationError> {
        use SimulationError::{InvalidProviderOutput as Invalid, UnsupportedAction};
        let native = self.inspect_study_drivers()?;
        if !native.advertises(DRIVER) {
            return Err(UnsupportedAction);
        }
        let mut arms = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let mut step_ms = None;
        for (index, arm) in arms.iter_mut().enumerate() {
            let (kind, input) = plan.arm(index).ok_or(Invalid)?;
            let (step, trace) =
                self.run_timeline_arm(&native.identity, &input, usize::from(kind))?;
            if step != *step_ms.get_or_insert(step) {
                return Err(Invalid);
            }
            *arm = trace;
        }
        Ok(Comparison {
            revision: native.identity.revision,
            step_ms: step_ms.ok_or(Invalid)?,
            contrasts: reduce(plan, &arms)?,
        })
    }
}

#[cfg(test)]
mod contrast_tests {
    use super::*;
    use crate::asthma_grid::Row;

    #[test]
    fn native_factorial_preserves_matched_prefix_and_signed_interaction() {
        let plan = Plan::parse(tests::DOC.as_bytes()).unwrap();
        let mut arm: [Vec<TraceRow>; 4] = std::array::from_fn(|n| {
            plan.grid()
                .iter()
                .map(|&at_ms| {
                    let x = if at_ms <= 1000 {
                        0.0
                    } else if at_ms <= 4000 {
                        if n % 2 == 1 { 2.0 } else { 0.0 }
                    } else {
                        [0.0, 2.0, 3.0, 4.0][n]
                    };
                    let native = Row {
                        at_ms,
                        native_clock_s: f64::from(at_ms) / 1000.0,
                        signals: [10.0 + x; 10],
                    };
                    TraceRow {
                        native,
                        commanded_exercise: 0.0,
                    }
                })
                .collect()
        });
        let result = reduce(&plan, &arm).unwrap();
        let last = result.last().unwrap();
        assert_eq!(last.values, [10.0, 12.0, 13.0, 14.0]);
        assert_eq!(last.support_without_exercise, 3.0);
        assert_eq!(last.support_with_exercise, 2.0);
        assert_eq!(last.difference_of_differences, -1.0);
        arm[3][2].native.signals[4] += 1.0;
        assert!(reduce(&plan, &arm).is_err());
    }
}
