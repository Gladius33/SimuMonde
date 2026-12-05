//! Four independently initialized runs of one native model.
//! Presets are engineering controls, not clinical support recommendations.
use crate::{
    fictional_timeline::{self, Control},
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};
pub const SCHEMA: &str = "simumonde-fictional-native-factorial-v1";
pub const ARMS: [&str; 4] = ["reference", "exercise-only", "virtual-support-only", "both"];
pub const SHUNT_SCHEMA: &str = "simumonde-fictional-native-shunt-factorial-v1";
pub const SHUNT_ARMS: [&str; 4] = ["reference", "shunt-only", "virtual-support-only", "both"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryFactor {
    Exercise,
    PulmonaryShunt,
}

impl PrimaryFactor {
    fn control_value(self, input: Control) -> Option<f64> {
        match (self, input) {
            (Self::Exercise, Control::Exercise(v)) | (Self::PulmonaryShunt, Control::Shunt(v)) => {
                Some(v)
            }
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Exercise => "exercise",
            Self::PulmonaryShunt => "shunt",
        }
    }

    pub fn arms(self) -> &'static [&'static str; 4] {
        match self {
            Self::Exercise => &ARMS,
            Self::PulmonaryShunt => &SHUNT_ARMS,
        }
    }

    pub fn kind(self) -> &'static str {
        match self {
            Self::Exercise => "fictional-exercise-factorial",
            Self::PulmonaryShunt => "fictional-shunt-factorial",
        }
    }

    pub fn result_schema(self) -> &'static str {
        match self {
            Self::Exercise => "simumonde-factorial-result-v1",
            Self::PulmonaryShunt => "simumonde-shunt-factorial-result-v1",
        }
    }

    pub fn preflight_schema(self) -> &'static str {
        match self {
            Self::Exercise => "simumonde-factorial-preflight-v1",
            Self::PulmonaryShunt => "simumonde-shunt-factorial-preflight-v1",
        }
    }
}

pub struct Plan {
    inner: fictional_timeline::Plan,
    primary: (u32, f64),
    factor: PrimaryFactor,
    support_ms: u32,
    withdrawal_ms: Option<u32>,
}

impl Plan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(raw).map_err(|_| BadEncoding)?;
        let (header, rest) = text.split_once('\n').ok_or(BadSchema)?;
        let factor = match header {
            SCHEMA => PrimaryFactor::Exercise,
            SHUNT_SCHEMA => PrimaryFactor::PulmonaryShunt,
            _ => return Err(BadSchema),
        };
        let inner = fictional_timeline::Plan::parse(
            format!("{}\n{rest}", fictional_timeline::SCHEMA).as_bytes(),
        )?;
        let mut primary = None;
        let mut support_ms = None;
        let mut withdrawal_ms = None;
        for change in &inner.commands {
            if change.control == Control::FixedVirtualSupport {
                if support_ms.replace(change.at_ms).is_some() {
                    return Err(BadValue);
                }
            } else {
                match factor.control_value(change.control) {
                    Some(value) if value > 0.0 && primary.is_none() => {
                        primary = Some((change.at_ms, value));
                    }
                    Some(0.0)
                        if primary.is_some() && support_ms.is_some() && withdrawal_ms.is_none() =>
                    {
                        withdrawal_ms = Some(change.at_ms);
                    }
                    _ => return Err(BadValue),
                }
            }
        }
        let primary = primary.ok_or(BadValue)?;
        let support_ms = support_ms.ok_or(BadValue)?;
        let early = primary.0.min(support_ms);
        let late = primary.0.max(support_ms);
        let between = |start, end| inner.grid.iter().any(|t| start < *t && *t < end);
        let final_control = withdrawal_ms.unwrap_or(late);
        if !between(early, late)
            || withdrawal_ms.is_some_and(|stop| !between(late, stop))
            || inner.grid.iter().filter(|t| **t > final_control).count() < 2
        {
            return Err(BadValue);
        }
        Ok(Self {
            inner,
            primary,
            factor,
            support_ms,
            withdrawal_ms,
        })
    }

    pub fn condition(&self) -> f64 {
        self.inner.condition
    }

    pub fn primary(&self) -> (u32, f64) {
        self.primary
    }

    pub fn factor(&self) -> PrimaryFactor {
        self.factor
    }

    pub fn support_ms(&self) -> u32 {
        self.support_ms
    }

    pub fn withdrawal_ms(&self) -> Option<u32> {
        self.withdrawal_ms
    }

    pub fn grid(&self) -> &[u32] {
        &self.inner.grid
    }

    pub fn arm(&self, index: usize) -> Option<(u8, fictional_timeline::Plan)> {
        let mut plan = self.inner.clone();
        let native_kind = match index {
            0 => 0,
            1 => {
                plan.commands
                    .retain(|c| self.factor.control_value(c.control).is_some());
                1
            }
            2 => {
                plan.commands
                    .retain(|c| c.control == Control::FixedVirtualSupport);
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
    fn native_shunt_factorial_is_schema_separated_and_constructs_four_ordered_arms() {
        let doc = DOC
            .replace(SCHEMA, SHUNT_SCHEMA)
            .replace("exercise-level", "shunt-model-coefficient");
        let p = Plan::parse(doc.as_bytes()).unwrap();
        assert!(p.factor() == PrimaryFactor::PulmonaryShunt);
        assert_eq!(p.primary(), (1000, 0.23));
        assert_eq!(*p.factor().arms(), SHUNT_ARMS);
        let mut kinds = Vec::new();
        for index in 0..4 {
            let (kind, arm) = p.arm(index).unwrap();
            kinds.push((
                kind,
                arm.commands()
                    .iter()
                    .map(|r| r.control.id())
                    .collect::<Vec<_>>(),
            ));
        }
        assert_eq!(
            kinds[0],
            (0, vec!["shunt-model-coefficient", "fixed-virtual-support"])
        );
        assert_eq!(kinds[1], (1, vec!["shunt-model-coefficient"]));
        assert_eq!(kinds[2], (1, vec!["fixed-virtual-support"]));
        assert_eq!(
            kinds[3],
            (1, vec!["shunt-model-coefficient", "fixed-virtual-support"])
        );
        for bad in [
            doc.replace(SHUNT_SCHEMA, SCHEMA),
            doc.replace("shunt-model-coefficient", "exercise-level"),
            doc.replace(
                "shunt-model-coefficient\t0.23",
                "shunt-model-coefficient\t0.7",
            ),
            doc.replace("fixed-virtual-support\t-", "fixed-virtual-support\t2"),
            doc.replace("sample-ms\t2000\n", ""),
        ] {
            assert!(Plan::parse(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn native_factorial_builds_four_distinct_arms_without_clinical_inputs() {
        let p = Plan::parse(DOC.as_bytes()).unwrap();
        assert_eq!(p.primary(), (1000, 0.23));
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

    #[test]
    fn native_factorial_preserves_reverse_order_and_explicit_exercise_withdrawal() {
        let doc = DOC.replace(
            "command\t1000\texercise-level\t0.23\ncommand\t4000\tfixed-virtual-support\t-\n",
            "command\t1000\tfixed-virtual-support\t-\ncommand\t4000\texercise-level\t0.23\ncommand\t6000\texercise-level\t0\n",
        ).replace("sample-ms\t6000\n", "sample-ms\t6000\nsample-ms\t7000\nsample-ms\t8000\n");
        let p = Plan::parse(doc.as_bytes()).unwrap();
        assert_eq!(p.primary(), (4000, 0.23));
        assert_eq!(p.support_ms(), 1000);
        assert_eq!(p.withdrawal_ms(), Some(6000));
        assert_eq!(
            p.arm(1).unwrap().1.commands().last().unwrap().control,
            Control::Exercise(0.0)
        );
        assert_eq!(p.arm(2).unwrap().1.commands().len(), 1);
        assert_eq!(
            p.arm(3).unwrap().1.commands()[0].control,
            Control::FixedVirtualSupport
        );
        for bad in [
            doc.replace("sample-ms\t5000\n", ""),
            doc.replace("sample-ms\t7000\n", ""),
            doc.replace(
                "command\t6000\texercise-level\t0",
                "command\t6000\texercise-level\t0.1",
            ),
        ] {
            assert!(Plan::parse(bad.as_bytes()).is_err());
        }
    }
}

use std::time::{Duration, Instant};

use crate::{
    Pulse440, RUN_TIMEOUT, SimulationError,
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
    pub primary_without_support: f64,
    pub primary_with_support: f64,
    pub support_without_primary: f64,
    pub support_with_primary: f64,
    pub difference_of_differences: f64,
}

pub struct Comparison {
    pub primary_factor: PrimaryFactor,
    pub revision: String,
    pub step_ms: u32,
    pub contrasts: Vec<Contrast>,
}

fn reduce(plan: &Plan, arms: &[Vec<TraceRow>; 4]) -> Result<Vec<Contrast>, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let (primary_at, _) = plan.primary();
    let support_at = plan.support_ms();
    if arms.iter().any(|arm| {
        arm.len() != plan.grid().len()
            || arm
                .iter()
                .zip(plan.grid())
                .any(|(row, at)| row.native.at_ms != *at)
    }) || !matched(&arms[0], &arms[1], primary_at)
        || !matched(&arms[0], &arms[2], support_at)
        || !matched(&arms[1], &arms[3], support_at)
        || !matched(&arms[2], &arms[3], primary_at)
    {
        return Err(Invalid);
    }
    let mut contrasts = Vec::new();
    for (sample, &at_ms) in plan.grid().iter().enumerate() {
        for (signal_index, &(signal, _, _)) in CHANNELS.iter().enumerate() {
            let values = std::array::from_fn(|arm| arms[arm][sample].native.signals[signal]);
            let [a, b, c, d] = values;
            let primary_without_support = b - a;
            let primary_with_support = d - c;
            let support_without_primary = c - a;
            let support_with_primary = d - b;
            let difference_of_differences = support_with_primary - support_without_primary;
            if ![
                primary_without_support,
                primary_with_support,
                support_without_primary,
                support_with_primary,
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
                primary_without_support,
                primary_with_support,
                support_without_primary,
                support_with_primary,
                difference_of_differences,
            });
        }
    }
    Ok(contrasts)
}

const FACTORIAL_TIMEOUT: Duration = Duration::from_secs(360);

fn remaining_arm_time(begin: Instant, now: Instant) -> Result<Duration, SimulationError> {
    FACTORIAL_TIMEOUT
        .checked_sub(now.saturating_duration_since(begin))
        .filter(|remaining| !remaining.is_zero())
        .map(|remaining| remaining.min(RUN_TIMEOUT))
        .ok_or(SimulationError::Timeout)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ArmExecution {
    Serial,
    TwoIndependentWorkers,
}

fn for_each_native_arm<T: Send>(
    execution: ArmExecution,
    run_arm: impl Fn(usize) -> Result<T, SimulationError> + Sync,
) -> Result<Vec<T>, SimulationError> {
    let mut completed = Vec::with_capacity(ARMS.len());
    if execution == ArmExecution::Serial {
        for index in 0..ARMS.len() {
            completed.push(run_arm(index)?);
        }
    } else {
        for index in [0, 2] {
            let (left, right) = std::thread::scope(|scope| {
                let invalid = |_| SimulationError::InvalidProviderOutput;
                let unavailable = |_| SimulationError::ProviderUnavailable;
                let left = std::thread::Builder::new()
                    .spawn_scoped(scope, || run_arm(index))
                    .map_err(unavailable)?;
                let right = std::thread::Builder::new().spawn_scoped(scope, || run_arm(index + 1));
                let left = left.join().map_err(invalid);
                let right = right
                    .map_err(unavailable)
                    .and_then(|worker| worker.join().map_err(invalid));
                Ok::<_, SimulationError>((left?, right?))
            })?;
            completed.push(left?);
            completed.push(right?);
        }
    }
    Ok(completed)
}

impl Pulse440 {
    pub fn run_fictional_factorial(&self, plan: &Plan) -> Result<Comparison, SimulationError> {
        self.run_factorial_with_execution(plan, ArmExecution::Serial)
    }

    pub fn run_factorial_with_execution(
        &self,
        plan: &Plan,
        execution: ArmExecution,
    ) -> Result<Comparison, SimulationError> {
        use SimulationError::{InvalidProviderOutput as Invalid, UnsupportedAction};
        let begin = Instant::now();
        let native = self.inspect_study_drivers()?;
        if !native.advertises(DRIVER) {
            return Err(UnsupportedAction);
        }
        let completed = for_each_native_arm(execution, |index| {
            let (kind, input) = plan.arm(index).ok_or(Invalid)?;
            let left = remaining_arm_time(begin, Instant::now())?;
            self.run_timeline_arm(
                &native.identity,
                &input,
                usize::from(kind),
                left,
                execution == ArmExecution::TwoIndependentWorkers,
            )
        })?;
        let mut arms = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let mut step_ms = None;
        for ((step, trace), arm) in completed.into_iter().zip(&mut arms) {
            if step != *step_ms.get_or_insert(step) {
                return Err(Invalid);
            }
            *arm = trace;
        }
        remaining_arm_time(begin, Instant::now())?;
        Ok(Comparison {
            primary_factor: plan.factor(),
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
    fn native_factorial_caps_each_child_by_the_remaining_global_budget() {
        let start = Instant::now();
        assert_eq!(remaining_arm_time(start, start).unwrap(), RUN_TIMEOUT);
        assert_eq!(
            remaining_arm_time(start, start + Duration::from_secs(359)).unwrap(),
            Duration::from_secs(1)
        );
        for elapsed in [360, 361] {
            assert!(matches!(
                remaining_arm_time(start, start + Duration::from_secs(elapsed)),
                Err(SimulationError::Timeout)
            ));
        }
    }

    #[test]
    fn native_factorial_workers_preserve_order_and_stop_before_the_next_failed_pair() {
        use std::sync::atomic::{AtomicU8, Ordering};
        let attempted = AtomicU8::new(0);
        assert!(matches!(
            for_each_native_arm(ArmExecution::TwoIndependentWorkers, |index| {
                attempted.fetch_or(1 << index, Ordering::SeqCst);
                if index == 1 {
                    Err(SimulationError::InvalidProviderOutput)
                } else {
                    Ok(index)
                }
            }),
            Err(SimulationError::InvalidProviderOutput)
        ));
        assert_eq!(attempted.load(Ordering::SeqCst), 0b0011);
        assert_eq!(
            for_each_native_arm(ArmExecution::TwoIndependentWorkers, |i| Ok(3 - i)).unwrap(),
            [3, 2, 1, 0]
        );
        assert!(matches!(
            for_each_native_arm(
                ArmExecution::TwoIndependentWorkers,
                |i| -> Result<u8, SimulationError> {
                    if i < 2 {
                        panic!("fictitious worker panic");
                    }
                    Ok(0)
                }
            ),
            Err(SimulationError::InvalidProviderOutput)
        ));
    }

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
        assert_eq!(last.support_without_primary, 3.0);
        assert_eq!(last.support_with_primary, 2.0);
        assert_eq!(last.difference_of_differences, -1.0);
        arm[3][2].native.signals[4] += 1.0;
        assert!(reduce(&plan, &arm).is_err());
    }

    #[test]
    fn native_factorial_checks_shared_support_prefix_before_later_exercise() {
        let doc = tests::DOC.replace(
            "command\t1000\texercise-level\t0.23\ncommand\t4000\tfixed-virtual-support\t-\n",
            "command\t1000\tfixed-virtual-support\t-\ncommand\t4000\texercise-level\t0.23\n",
        );
        let plan = Plan::parse(doc.as_bytes()).unwrap();
        let mut arm: [Vec<TraceRow>; 4] = std::array::from_fn(|mode| {
            plan.grid()
                .iter()
                .map(|&at_ms| {
                    let signal = 10.
                        + if mode >= 2 && at_ms > 1000 { 2.0 } else { 0.0 }
                        + if mode % 2 == 1 && at_ms > 4000 {
                            1.0
                        } else {
                            0.0
                        };
                    TraceRow {
                        native: Row {
                            at_ms,
                            native_clock_s: f64::from(at_ms) / 1000.0,
                            signals: [signal; 10],
                        },
                        commanded_exercise: 0.,
                    }
                })
                .collect()
        });
        assert!(reduce(&plan, &arm).is_ok());
        // A combined-arm change at 2000 ms cannot come from exercise at 4000 ms.
        arm[3][2].native.signals[4] += 1.0;
        assert!(reduce(&plan, &arm).is_err());
    }
}
