//! Two independently initialized, within-condition exercise controls.
//! No clinical staging, progression, or treatment model is inferred.
use std::process::Command;

use crate::{
    Pulse440, RUN_TIMEOUT, SimulationError, asthma_grid, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};

pub const SCHEMA: &str = "simumonde-synthetic-fibrosis-exercise-v1";
pub const WORKLOAD_SCHEMA: &str = "simumonde-synthetic-fibrosis-workload-v1";
const WORKLOAD_NATIVE: &str = "simumonde-native-fibrosis-workload-v1";
pub const WORKLOAD_DRIVER: &str = "fibrosis-workload";
const NATIVE: &str = "simumonde-native-fibrosis-exercise-v1";

pub struct Plan {
    exercise: asthma_grid::Plan,
    coefficient: f64,
    workload: bool,
}

impl Plan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(raw).map_err(|_| BadSchema)?;
        let mut lines = text.splitn(4, '\n');
        let schema = lines.next().ok_or(BadSchema)?;
        if !matches!(schema, SCHEMA | WORKLOAD_SCHEMA) {
            return Err(BadSchema);
        }
        let profile = lines.next().ok_or(BadSchema)?;
        let coefficient = lines
            .next()
            .and_then(|row| row.strip_prefix("initial-fibrosis\t"))
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|&x| x > 0.0 && x <= 0.35)
            .ok_or(BadValue)?;
        let body = lines.next().ok_or(BadSchema)?;
        let lowered = format!("{schema}\n{profile}\n{body}");
        let exercise =
            asthma_grid::Plan::parse_named(lowered.as_bytes(), schema, "exercise-window")?;
        if exercise.window().2 > 0.3 {
            return Err(BadValue);
        }
        Ok(Self {
            exercise,
            coefficient,
            workload: schema == WORKLOAD_SCHEMA,
        })
    }

    pub fn workload(&self) -> bool {
        self.workload
    }

    pub fn driver(&self) -> &'static str {
        if self.workload {
            WORKLOAD_DRIVER
        } else {
            "fibrosis-exercise"
        }
    }

    pub fn parameters(&self) -> (f64, u32, u32, f64) {
        let (start, stop, level) = self.exercise.window();
        (self.coefficient, start, stop, level)
    }
}

fn checked_initial(bytes: &[u8], coefficient: f64) -> Result<&[u8], SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let (row, rest) = bytes.split_at(bytes.iter().position(|&b| b == b'\n').ok_or(Invalid)?);
    let parsed = std::str::from_utf8(row)
        .map_err(|_| Invalid)?
        .split('\t')
        .collect::<Vec<_>>();
    let [
        "initial-model",
        "pulmonary-fibrosis",
        initial,
        "model-coefficient-not-clinical-stage",
    ] = parsed.as_slice()
    else {
        return Err(Invalid);
    };
    if initial.parse::<f64>().ok().map(f64::to_bits) != Some(coefficient.to_bits()) {
        return Err(Invalid);
    }
    Ok(&rest[1..])
}

pub struct Study<const N: usize = 6> {
    pub plain: asthma_grid::Trace<N>,
    pub fibrosis: asthma_grid::Trace<N>,
}

#[derive(Debug, PartialEq)]
pub struct Workload {
    pub realized_normalized: f64,
    pub metabolic_power_w: f64,
    pub achieved_fraction_of_command: Option<f64>,
}

impl Workload {
    pub fn checked(row: &asthma_grid::Row<10>, active: bool) -> Result<Self, SimulationError> {
        use SimulationError::InvalidProviderOutput as Invalid;
        let [realized, metabolic, presence, achieved] = row.signals[6..] else {
            return Err(Invalid);
        };
        let fraction = |x: f64| (0.0..=1.0).contains(&x) && !x.is_sign_negative();
        if !fraction(realized) || !metabolic.is_finite() || metabolic <= 0.0 {
            return Err(Invalid);
        }
        let achieved_fraction_of_command =
            if active && presence.to_bits() == 1.0_f64.to_bits() && fraction(achieved) {
                Some(achieved)
            } else if !active && presence.to_bits() == 0 && achieved.to_bits() == 0 {
                None
            } else {
                return Err(Invalid);
            };
        Ok(Self {
            realized_normalized: realized,
            metabolic_power_w: metabolic,
            achieved_fraction_of_command,
        })
    }
}

impl Pulse440 {
    pub fn run_fibrosis_exercise(&self, plan: &Plan) -> Result<Study, SimulationError> {
        if plan.workload() {
            return Err(SimulationError::UnsupportedAction);
        }
        self.run_fibrosis(plan, NATIVE)
    }

    pub fn run_fibrosis_workload(&self, plan: &Plan) -> Result<Study<10>, SimulationError> {
        if !plan.workload() {
            return Err(SimulationError::UnsupportedAction);
        }
        let study = self.run_fibrosis(plan, WORKLOAD_NATIVE)?;
        let (_, start, stop, _) = plan.parameters();
        for group in [&study.plain, &study.fibrosis] {
            for row in &group.reference {
                Workload::checked(row, false)?;
            }
            for row in &group.asthma {
                Workload::checked(row, start < row.at_ms && row.at_ms <= stop)?;
            }
        }
        Ok(study)
    }

    fn run_fibrosis<const N: usize>(
        &self,
        plan: &Plan,
        wire: &'static str,
    ) -> Result<Study<N>, SimulationError> {
        let installed = self.inspect_study_drivers()?;
        if !installed.advertises(plan.driver()) {
            return Err(SimulationError::UnsupportedAction);
        }
        let group = |coefficient| {
            asthma_grid::run_named(
                &plan.exercise,
                wire,
                installed.identity.clone(),
                |applies| {
                    let mut probe = Command::new(&self.executable);
                    probe
                        .current_dir(&self.data_root)
                        .arg(format!("--{}", plan.driver()))
                        .arg(&self.data_root);
                    plan.exercise
                        .args_with_initial(&mut probe, applies, Some(coefficient));
                    let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)?;
                    Ok(checked_initial(&raw, coefficient)?.to_vec())
                },
            )
        };
        let plain = group(0.0)?;
        let fibrosis = group(plan.coefficient)?;
        if plain.native_step_ms != fibrosis.native_step_ms
            || plain
                .reference
                .iter()
                .zip(&fibrosis.reference)
                .any(|(a, b)| a.at_ms != b.at_ms)
        {
            return Err(SimulationError::InvalidProviderOutput);
        }
        // Do not require the two different initialized conditions to have the
        // same state or absolute native clock. Each group has its own control.
        Ok(Study { plain, fibrosis })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-fibrosis-exercise-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.3\nexercise-window\t1000\t2000\t0.23\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\n";

    #[test]
    fn native_workload_distinguishes_zero_from_unavailable_and_rejects_bad_power() {
        let new = DOC.replace(SCHEMA, WORKLOAD_SCHEMA);
        assert!(Plan::parse(new.as_bytes()).unwrap().workload());
        let mut row = asthma_grid::Row {
            at_ms: 2000,
            native_clock_s: 2.0,
            signals: [0., 0., 0., 0., 0., 0., 0., 80., 1., 0.],
        };
        assert_eq!(
            Workload::checked(&row, true)
                .unwrap()
                .achieved_fraction_of_command,
            Some(0.)
        );
        assert!(Workload::checked(&row, false).is_err());
        row.signals[8] = 0.0;
        assert_eq!(
            Workload::checked(&row, false)
                .unwrap()
                .achieved_fraction_of_command,
            None
        );
        assert!(Workload::checked(&row, true).is_err());
        row.signals[6] = 1.01;
        assert!(Workload::checked(&row, false).is_err());
        row.signals[6] = 0.0;
        row.signals[7] = f64::INFINITY;
        assert!(Workload::checked(&row, false).is_err());
    }

    #[test]
    fn fibrosis_plan_and_receipt_bind_condition_without_claiming_clinical_stage() {
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        assert_eq!(plan.parameters(), (0.3, 1000, 2000, 0.23));
        for change in [
            DOC.replace("0.3\n", "0.5\n"),
            DOC.replace("0.23", "0.31"),
            DOC.replace("initial-fibrosis", "clinical-stage"),
            DOC.replace("sample\t2000\n", ""),
        ] {
            assert!(Plan::parse(change.as_bytes()).is_err());
        }
        let native =
            b"initial-model\tpulmonary-fibrosis\t0.3\tmodel-coefficient-not-clinical-stage\nbody";
        assert_eq!(checked_initial(native, 0.3).unwrap(), b"body");
        assert!(checked_initial(native, 0.0).is_err());
        assert!(
            checked_initial(
                b"initial-model\tpulmonary-fibrosis\t0.3\tclinical-stage\nbody",
                0.3
            )
            .is_err()
        );
    }
}
