//! Bounded, model-neutral fictional input. This describes a request, never
//! support for a medical condition or an interpretation of its parameters.
use std::collections::BTreeMap;

use crate::scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile};

pub const SCHEMA: &str = "simumonde-fictional-experiment-v1";
pub const MAX_NEUTRAL_PARAMETERS: usize = 12;
pub const MIN_NEUTRAL_SAMPLES: usize = 3;
pub const MAX_NEUTRAL_SAMPLES: usize = 16;
pub const CONTRACT_SCHEMA: &str = "simumonde-fictional-experiment-contract-v1";
pub const SHUNT_FACTORIAL_MODEL: &str = "pulmonary-shunt-support-factors-v1";
pub const QUIET_GRID_MODEL: &str = "quiet-respiratory-grid-v1";

pub struct Experiment<'a> {
    pub profile_row: &'a str,
    pub model: &'a str,
    pub parameters: BTreeMap<&'a str, &'a str>,
    pub samples_ms: Vec<&'a str>,
    pub selected_observations: Vec<&'a str>,
    pub posture: Option<&'a str>,
}

fn cardio_model(model: &str) -> bool {
    matches!(
        model,
        "cardio-renal-pulmonary-v1" | "cardio-renal-preset-v1"
    )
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
        let mut selected_observations = Vec::new();
        let mut posture = None;
        let mut last = None;
        for row in lines {
            let fields: Vec<_> = row.split('\t').collect();
            match fields.as_slice() {
                ["parameter", id, value]
                    if samples_ms.is_empty() && selected_observations.is_empty() =>
                {
                    if parameters.len() == MAX_NEUTRAL_PARAMETERS
                        || !identifier(id)
                        || !value.parse::<f64>().is_ok_and(f64::is_finite)
                        || parameters.insert(*id, *value).is_some()
                    {
                        return Err(BadValue);
                    }
                }
                ["posture", value] if model == QUIET_GRID_MODEL && samples_ms.is_empty() => {
                    if posture.is_some() {
                        return Err(BadSchema);
                    }
                    if *value != crate::quiet_respiratory_grid::POSTURE {
                        return Err(ScenarioError::UnsupportedPosture);
                    }
                    posture = Some(*value);
                }
                ["observe", id] if samples_ms.is_empty() => {
                    if !cardio_model(model)
                        || selected_observations.len()
                            == crate::cardio_renal_pulmonary::SIGNALS.len()
                        || !identifier(id)
                        || selected_observations.contains(id)
                    {
                        return Err(BadValue);
                    }
                    selected_observations.push(*id);
                }
                ["sample-ms", time] => {
                    if time.is_empty() || !time.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(BadValue);
                    }
                    let offset: u32 = time.parse().map_err(|_| BadValue)?;
                    if samples_ms.len() == MAX_NEUTRAL_SAMPLES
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
        if samples_ms.len() < MIN_NEUTRAL_SAMPLES {
            return Err(BadValue);
        }
        if model == QUIET_GRID_MODEL && posture.is_none() {
            return Err(BadSchema);
        }
        Ok(Self {
            profile_row,
            model,
            parameters,
            samples_ms,
            selected_observations,
            posture,
        })
    }
}

/// Stable identifiers for the narrow supported routes, not a medical ontology.
pub const MODELS: &[(&str, &str, &[&str])] = &[
    (
        QUIET_GRID_MODEL,
        crate::quiet_respiratory_grid::QUIET_GRID_SCHEMA,
        &[],
    ),
    (
        "cardio-renal-preset-v1",
        crate::cardio_renal_pulmonary::PRESET_SCHEMA,
        &[
            "pulmonary-coefficient",
            "left-renal-coefficient",
            "right-renal-coefficient",
            "onset-ms",
            "withdrawal-ms",
            "exercise-level",
            "virtual-preset-ms",
        ],
    ),
    (
        "cardio-renal-pulmonary-v1",
        crate::cardio_renal_pulmonary::SCHEMA,
        &[
            "pulmonary-coefficient",
            "left-renal-coefficient",
            "right-renal-coefficient",
            "onset-ms",
            "withdrawal-ms",
            "exercise-level",
        ],
    ),
    (
        "shared-exercise-v1",
        crate::exercise_course::MODEL_SCHEMA,
        &["onset-ms", "withdrawal-ms", "exercise-level"],
    ),
    (
        "copd-exacerbation-v1",
        crate::copd_course::SCHEMA,
        &[
            "initial-bronchitis",
            "initial-left",
            "initial-right",
            "at-ms",
            "event-bronchitis",
            "event-left",
            "event-right",
        ],
    ),
    (
        "copd-roundtrip-audit-v1",
        crate::copd_course::ROUNDTRIP_SCHEMA,
        &[
            "initial-bronchitis",
            "initial-left",
            "initial-right",
            "at-ms",
            "event-bronchitis",
            "event-left",
            "event-right",
            "checkpoint-ms",
        ],
    ),
    (
        "copd-vertical-proof-v1",
        crate::copd_course::VERTICAL_SCHEMA,
        &[
            "initial-bronchitis",
            "initial-left",
            "initial-right",
            "at-ms",
            "event-bronchitis",
            "event-left",
            "event-right",
            "checkpoint-ms",
        ],
    ),
    (
        "copd-phased-vertical-proof-v1",
        crate::copd_course::PHASED_SCHEMA,
        &[
            "initial-bronchitis",
            "initial-left",
            "initial-right",
            "at-ms",
            "event-bronchitis",
            "event-left",
            "event-right",
            "checkpoint-ms",
        ],
    ),
    (
        "copd-support-comparison-v1",
        crate::copd_support::SCHEMA,
        &[
            "initial-bronchitis",
            "initial-left",
            "initial-right",
            "at-ms",
            "event-bronchitis",
            "event-left",
            "event-right",
            "support-ms",
        ],
    ),
    (
        "copd-support-window-v1",
        crate::copd_support::WINDOW_SCHEMA,
        &[
            "initial-bronchitis",
            "initial-left",
            "initial-right",
            "at-ms",
            "event-bronchitis",
            "event-left",
            "event-right",
            "support-ms",
            "withdrawal-ms",
        ],
    ),
    (
        "asthma-grid-v1",
        crate::asthma_grid::SCHEMA,
        &["onset-ms", "withdrawal-ms", "model-coefficient"],
    ),
    (
        "ambient-temperature-course-v1",
        crate::ambient_course::SCHEMA,
        &["onset-ms", "return-ms", "ambient-delta-degc"],
    ),
    (
        "fibrosis-support-restore-audit-v1",
        crate::fibrosis_support::RESTORE_SCHEMA,
        &["initial-fibrosis", "support-ms", "checkpoint-ms"],
    ),
    (
        "fibrosis-process-restore-audit-v1",
        crate::fibrosis_support::PROCESS_SCHEMA,
        &["initial-fibrosis", "support-ms", "checkpoint-ms"],
    ),
    (
        "fibrosis-support-study-v1",
        crate::fibrosis_support::SCHEMA,
        &["initial-fibrosis", "support-ms"],
    ),
    (
        "fibrosis-exercise-factors-v1",
        crate::fibrosis_exercise::SCHEMA,
        &[
            "initial-fibrosis",
            "onset-ms",
            "withdrawal-ms",
            "exercise-level",
        ],
    ),
    (
        "fibrosis-workload-support-v1",
        crate::fibrosis_workload_support::SCHEMA,
        &[
            "initial-fibrosis",
            "onset-ms",
            "support-ms",
            "withdrawal-ms",
            "exercise-level",
        ],
    ),
    (
        "fibrosis-exercise-workload-v1",
        crate::fibrosis_exercise::WORKLOAD_SCHEMA,
        &[
            "initial-fibrosis",
            "onset-ms",
            "withdrawal-ms",
            "exercise-level",
        ],
    ),
    (
        "sinus-rhythm-transition-v1",
        crate::rhythm_transition::SCHEMA,
        &["onset-ms", "reset-ms"],
    ),
    (
        SHUNT_FACTORIAL_MODEL,
        crate::fictional_factorial::SHUNT_SCHEMA,
        &[
            "initial-fibrosis",
            "shunt-onset-ms",
            "shunt-model-coefficient",
            "support-ms",
            "shunt-withdrawal-ms",
        ],
    ),
    (
        "pulmonary-shunt-window-v1",
        crate::shunt_course::SCHEMA,
        &["onset-ms", "withdrawal-ms", "model-coefficient"],
    ),
    (
        "inhaled-exposure-study-v1",
        crate::inhaled_exposure::SCHEMA,
        &["fixture-ms"],
    ),
    (
        "fluid-balance-v1",
        crate::fluid_course::SCHEMA,
        &["initial-hydration"],
    ),
    (
        "renal-stenosis-v1",
        crate::fluid_course::STENOSIS_SCHEMA,
        &["left-shape", "right-shape"],
    ),
    (
        "digestive-water-v1",
        crate::intake_course::SCHEMA,
        &["initial-hydration", "at-ms", "water-ml"],
    ),
    (
        "digestive-carbohydrate-v1",
        crate::intake_course::CARBOHYDRATE_SCHEMA,
        &["initial-hydration", "at-ms", "carbohydrate-g"],
    ),
];

/// Static neutral-input declaration for automation or an operator client.
/// This does not inspect a native provider, admit a profile for a model,
/// or guarantee that a declared experiment can run on a given installation.
pub fn neutral_contract() -> String {
    describe_contract(None)
}

/// Resolve only an exact registered name. Returning a static identifier makes
/// the HTTP route independent of external bytes after request parsing.
pub fn declared_model_id(name: &str) -> Option<&'static str> {
    MODELS
        .iter()
        .find(|entry| entry.0 == name)
        .map(|entry| entry.0)
}

pub fn neutral_model_contract(name: &str) -> Option<String> {
    declared_model_id(name).map(|id| describe_contract(Some(id)))
}

fn describe_contract(model: Option<&str>) -> String {
    use std::fmt::Write as _;
    let mut out = format!(
        "{CONTRACT_SCHEMA}\t{SCHEMA}\tdeclaration-only\tinstallation-unchecked\tclinical-use-unsupported\n"
    );
    writeln!(
        out, "envelope\tascii-tsv-lf\t{MAX_SCENARIO_BYTES}\t{MAX_NEUTRAL_PARAMETERS}\t{MIN_NEUTRAL_SAMPLES}\t{MAX_NEUTRAL_SAMPLES}"
    ).unwrap();
    out.push_str("order\tprofile\tmodel\tparameter-rows\tsample-ms-rows\n");
    out.push_str(
        "sample-grid\tunsigned-ms\tstarts-at-zero\tstrictly-increasing\tmodel-specific-limits\n",
    );
    for &(id, lowered, fields) in MODELS {
        if model.is_some_and(|wanted| wanted != id) {
            continue;
        }
        writeln!(out, "model\t{id}\t{lowered}\t{}", fields.len()).unwrap();
        for field in fields {
            writeln!(
                out,
                "required-parameter\t{id}\t{field}\tfinite-text-number\tmodel-specific-bounds"
            )
            .unwrap();
        }
        if id == QUIET_GRID_MODEL {
            writeln!(
                out,
                "required-model-row\t{id}\tposture\tunspecified\tbefore-samples"
            )
            .unwrap();
            if model == Some(id) {
                out.push_str("requires-explicit-provider\tquiet-respiratory-grid-v1\tpulse-4.4.0\tinstalled-driver-unchecked\n");
                out.push_str("requires-explicit-provider\tquiet-respiratory-grid-v1\tbiogears-8.2.0\tinstalled-driver-unchecked\n");
                out.push_str("model-scope\tquiet-respiratory-grid-v1\tquiet-samples-no-posture-model-no-runtime-actions\n");
            }
        }
        if model == Some(id) && id == SHUNT_FACTORIAL_MODEL {
            out.push_str("model-scope\tpulmonary-shunt-support-factors-v1\tauthored-pulmonary-model-perturbation-not-disease-prognosis\n");
            out.push_str("control\tpulmonary-shunt-support-factors-v1\tfixed-virtual-support\tno-dose-or-device-parameters\n");
        }
        if model == Some(id) && cardio_model(id) {
            writeln!(
                out,
                "observation-projection\t{id}\tobserve-rows-after-parameters-before-samples"
            )
            .unwrap();
            for (name, unit) in crate::cardio_renal_pulmonary::SIGNALS {
                writeln!(out, "available-observation\t{id}\t{name}\t{unit}").unwrap();
            }
        }
    }
    out
}

#[derive(Debug)]
pub enum ModelError {
    UnsupportedModel,
    Invalid(ScenarioError),
}

impl Experiment<'_> {
    /// Lower only to a declared model with explicit required fields. Each native
    /// request parser still enforces the model's grid, ranges and causal rules.
    pub fn lower(&self) -> Result<String, ModelError> {
        use crate::fluid_course::{CONDITION, CONTROL, STENOSIS, STENOSIS_SCHEMA};
        use crate::intake_course::{CARBOHYDRATE_SCHEMA, SCHEMA as WATER_SCHEMA};
        use std::fmt::Write as _;
        let (_, schema, fields) = MODELS
            .iter()
            .find(|(id, _, _)| *id == self.model)
            .ok_or(ModelError::UnsupportedModel)?;
        if self.model != QUIET_GRID_MODEL && self.posture.is_some() {
            return Err(ModelError::Invalid(ScenarioError::BadSchema));
        }
        if self.parameters.len() != fields.len()
            || !fields.iter().all(|id| self.parameters.contains_key(id))
        {
            return Err(ModelError::Invalid(ScenarioError::BadSchema));
        }
        let mut out = format!("{schema}\n{}\n", self.profile_row);
        let zero = |raw: &str| {
            raw.parse::<f64>()
                .is_ok_and(|v| v == 0.0 && !v.is_sign_negative())
        };
        if self.model == QUIET_GRID_MODEL {
            match self.posture {
                Some(value) if value == crate::quiet_respiratory_grid::POSTURE => {
                    writeln!(out, "posture\t{value}").unwrap();
                }
                Some(_) => return Err(ModelError::Invalid(ScenarioError::UnsupportedPosture)),
                None => return Err(ModelError::Invalid(ScenarioError::BadSchema)),
            }
        } else if cardio_model(self.model) {
            writeln!(
                out,
                "initial-model\t{}\t{}\t{}",
                self.parameters["pulmonary-coefficient"],
                self.parameters["left-renal-coefficient"],
                self.parameters["right-renal-coefficient"],
            )
            .unwrap();
            writeln!(
                out,
                "exercise-window\t{}\t{}\t{}",
                self.parameters["onset-ms"],
                self.parameters["withdrawal-ms"],
                self.parameters["exercise-level"],
            )
            .unwrap();
            if *schema == crate::cardio_renal_pulmonary::PRESET_SCHEMA {
                writeln!(
                    out,
                    "virtual-preset\t{}",
                    self.parameters["virtual-preset-ms"]
                )
                .unwrap();
            }
        } else if *schema == crate::exercise_course::MODEL_SCHEMA {
            writeln!(
                out,
                "exercise\t{}\t{}\t{}",
                self.parameters["onset-ms"],
                self.parameters["withdrawal-ms"],
                self.parameters["exercise-level"]
            )
            .unwrap();
        } else if *schema == crate::inhaled_exposure::SCHEMA {
            writeln!(out, "fixture\t{}", self.parameters["fixture-ms"]).unwrap();
        } else if *schema == crate::fibrosis_support::RESTORE_SCHEMA
            || *schema == crate::fibrosis_support::PROCESS_SCHEMA
            || *schema == crate::fibrosis_support::SCHEMA
        {
            writeln!(
                out,
                "initial-fibrosis\t{}",
                self.parameters["initial-fibrosis"]
            )
            .unwrap();
            writeln!(out, "support\t{}", self.parameters["support-ms"]).unwrap();
            if *schema != crate::fibrosis_support::SCHEMA {
                writeln!(out, "checkpoint\t{}", self.parameters["checkpoint-ms"]).unwrap();
            }
        } else if *schema == crate::fibrosis_workload_support::SCHEMA {
            writeln!(
                out,
                "workload-support-window\t{}\t{}\t{}\t{}\t{}",
                self.parameters["initial-fibrosis"],
                self.parameters["onset-ms"],
                self.parameters["support-ms"],
                self.parameters["withdrawal-ms"],
                self.parameters["exercise-level"],
            )
            .unwrap();
        } else if matches!(
            *schema,
            crate::fibrosis_exercise::SCHEMA | crate::fibrosis_exercise::WORKLOAD_SCHEMA
        ) {
            writeln!(
                out,
                "initial-fibrosis\t{}",
                self.parameters["initial-fibrosis"]
            )
            .unwrap();
            writeln!(
                out,
                "exercise-window\t{}\t{}\t{}",
                self.parameters["onset-ms"],
                self.parameters["withdrawal-ms"],
                self.parameters["exercise-level"]
            )
            .unwrap();
        } else if *schema == crate::rhythm_transition::SCHEMA {
            writeln!(
                out,
                "rhythm-window\t{}\t{}",
                self.parameters["onset-ms"], self.parameters["reset-ms"],
            )
            .unwrap();
        } else if *schema == crate::fictional_factorial::SHUNT_SCHEMA {
            if self.parameters.values().any(|value| value.len() > 64) {
                return Err(ModelError::Invalid(ScenarioError::BadValue));
            }
            let time = |key| -> Result<u32, ModelError> {
                let t = self.parameters[key];
                if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(ModelError::Invalid(ScenarioError::BadValue));
                }
                t.parse()
                    .map_err(|_| ModelError::Invalid(ScenarioError::BadValue))
            };
            let mut commands = [
                (
                    time("shunt-onset-ms")?,
                    "shunt-model-coefficient",
                    self.parameters["shunt-model-coefficient"],
                ),
                (time("support-ms")?, "fixed-virtual-support", "-"),
                (time("shunt-withdrawal-ms")?, "shunt-model-coefficient", "0"),
            ];
            commands.sort_unstable_by_key(|row| row.0);
            writeln!(
                out,
                "initial-fibrosis\t{}",
                self.parameters["initial-fibrosis"]
            )
            .unwrap();
            for (at, kind, value) in commands {
                writeln!(out, "command\t{at}\t{kind}\t{value}").unwrap();
            }
        } else if *schema == crate::shunt_course::SCHEMA {
            writeln!(
                out,
                "shunt-window\t{}\t{}\t{}",
                self.parameters["onset-ms"],
                self.parameters["withdrawal-ms"],
                self.parameters["model-coefficient"]
            )
            .unwrap();
        } else if *schema == crate::ambient_course::SCHEMA {
            writeln!(
                out,
                "ambient-window\t{}\t{}\t{}",
                self.parameters["onset-ms"],
                self.parameters["return-ms"],
                self.parameters["ambient-delta-degc"]
            )
            .unwrap();
        } else if *schema == crate::asthma_grid::SCHEMA {
            writeln!(
                out,
                "asthma-window\t{}\t{}\t{}",
                self.parameters["onset-ms"],
                self.parameters["withdrawal-ms"],
                self.parameters["model-coefficient"]
            )
            .unwrap();
        } else if matches!(
            *schema,
            crate::copd_course::SCHEMA
                | crate::copd_course::ROUNDTRIP_SCHEMA
                | crate::copd_course::VERTICAL_SCHEMA
                | crate::copd_course::PHASED_SCHEMA
                | crate::copd_support::SCHEMA
                | crate::copd_support::WINDOW_SCHEMA
        ) {
            writeln!(
                out,
                "initial-shape\t{}\t{}\t{}",
                self.parameters["initial-bronchitis"],
                self.parameters["initial-left"],
                self.parameters["initial-right"]
            )
            .unwrap();
            writeln!(
                out,
                "exacerbation\t{}\t{}\t{}\t{}",
                self.parameters["at-ms"],
                self.parameters["event-bronchitis"],
                self.parameters["event-left"],
                self.parameters["event-right"]
            )
            .unwrap();
            if matches!(
                *schema,
                crate::copd_course::ROUNDTRIP_SCHEMA
                    | crate::copd_course::VERTICAL_SCHEMA
                    | crate::copd_course::PHASED_SCHEMA
            ) {
                writeln!(out, "checkpoint\t{}", self.parameters["checkpoint-ms"]).unwrap();
            }
            if *schema == crate::copd_support::SCHEMA {
                writeln!(out, "support\t{}", self.parameters["support-ms"]).unwrap();
            } else if *schema == crate::copd_support::WINDOW_SCHEMA {
                writeln!(
                    out,
                    "support-window\t{}\t{}",
                    self.parameters["support-ms"], self.parameters["withdrawal-ms"]
                )
                .unwrap();
            }
        } else if *schema == STENOSIS_SCHEMA {
            let left = self.parameters["left-shape"];
            let right = self.parameters["right-shape"];
            let initial = if zero(left) && zero(right) {
                CONTROL
            } else {
                STENOSIS
            };
            writeln!(out, "initial-state\t{initial}\t{left}\t{right}").unwrap();
        } else {
            let value = self.parameters["initial-hydration"];
            let initial = if zero(value) { CONTROL } else { CONDITION };
            writeln!(out, "initial-state\t{initial}\t{value}").unwrap();
        }
        if *schema == WATER_SCHEMA || *schema == CARBOHYDRATE_SCHEMA {
            let (action, amount) = if *schema == WATER_SCHEMA {
                ("water-input", self.parameters["water-ml"])
            } else {
                ("carbohydrate-input", self.parameters["carbohydrate-g"])
            };
            writeln!(out, "{action}\t{}\t{amount}", self.parameters["at-ms"]).unwrap();
        }
        for id in &self.selected_observations {
            writeln!(out, "observe\t{id}").unwrap();
        }
        let marker = if cardio_model(self.model)
            || matches!(self.model, SHUNT_FACTORIAL_MODEL | QUIET_GRID_MODEL)
        {
            "sample-ms"
        } else {
            "sample"
        };
        for offset in &self.samples_ms {
            writeln!(out, "{marker}\t{offset}").unwrap();
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = "simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tnew-model-v1\nparameter\tshape\t0.2\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\n";

    #[test]
    fn neutral_virtual_preset_demands_explicit_boundary_and_no_care_settings() {
        let doc = concat!(
            "simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n",
            "model\tcardio-renal-preset-v1\nparameter\tleft-renal-coefficient\t0.2\n",
            "parameter\twithdrawal-ms\t4000\nparameter\tright-renal-coefficient\t0.3\n",
            "parameter\tonset-ms\t1000\nparameter\tpulmonary-coefficient\t0.17\n",
            "parameter\texercise-level\t0.13\nparameter\tvirtual-preset-ms\t2500\n",
            "sample-ms\t0\nsample-ms\t1000\nsample-ms\t2500\nsample-ms\t4000\nsample-ms\t4200\nsample-ms\t5500\n"
        );
        let typed = crate::request::lower_experiment(doc.as_bytes()).unwrap();
        let parsed = crate::request::ScenarioDocument::parse(&typed).unwrap();
        assert_eq!(
            parsed
                .preflight(crate::Pulse440::declared_capabilities())
                .unwrap(),
            "cardio-renal-preset"
        );
        assert!(
            parsed
                .preflight(crate::BioGears820::declared_capabilities())
                .is_err()
        );
        let forbidden = doc.replace("virtual-preset-ms", "custom-device-flow");
        assert!(crate::request::lower_experiment(forbidden.as_bytes()).is_err());
    }

    #[test]
    fn neutral_projection_requires_declared_model_and_valid_signal_before_execution() {
        let raw = concat!(
            "simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n",
            "model\tcardio-renal-pulmonary-v1\nparameter\tleft-renal-coefficient\t0.2\n",
            "parameter\twithdrawal-ms\t4000\nparameter\tright-renal-coefficient\t0.3\n",
            "parameter\tonset-ms\t1000\nparameter\tpulmonary-coefficient\t0.17\n",
            "parameter\texercise-level\t0.13\nobserve\tcardiac-output\n",
            "sample-ms\t0\nsample-ms\t1000\nsample-ms\t2500\nsample-ms\t4000\nsample-ms\t4200\nsample-ms\t5500\n"
        );
        let lowered = crate::request::lower_experiment(raw.as_bytes()).unwrap();
        let parsed = crate::request::ScenarioDocument::parse(&lowered).unwrap();
        assert!(
            matches!(parsed, crate::request::ScenarioDocument::CardioRenal(p) if p.projection() == Some(&[3][..]))
        );
        let missing = raw.replace("observe\tcardiac-output", "observe\tpatient-stage");
        let lowered = crate::request::lower_experiment(missing.as_bytes()).unwrap();
        assert!(crate::request::ScenarioDocument::parse(&lowered).is_err());
        assert!(
            Experiment::parse(
                raw.replace("cardio-renal-pulmonary-v1", "shared-exercise-v1")
                    .as_bytes()
            )
            .is_err()
        );
    }

    #[test]
    fn neutral_multi_condition_routes_only_to_the_declared_engine() {
        use crate::{BioGears820, Pulse440, request::ScenarioDocument};
        let raw = concat!(
            "simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n",
            "model\tcardio-renal-pulmonary-v1\nparameter\tleft-renal-coefficient\t0.2\n",
            "parameter\twithdrawal-ms\t4000\nparameter\tright-renal-coefficient\t0.3\n",
            "parameter\tonset-ms\t1000\nparameter\tpulmonary-coefficient\t0.17\n",
            "parameter\texercise-level\t0.13\nsample-ms\t0\nsample-ms\t1000\n",
            "sample-ms\t2500\nsample-ms\t4000\nsample-ms\t4200\nsample-ms\t5500\n"
        );
        let lowered = crate::request::lower_experiment(raw.as_bytes()).unwrap();
        let parsed = ScenarioDocument::parse(&lowered).unwrap();
        assert_eq!(
            parsed.preflight(Pulse440::declared_capabilities()).unwrap(),
            "cardio-renal-pulmonary"
        );
        assert!(
            parsed
                .preflight(BioGears820::declared_capabilities())
                .is_err()
        );
        let invalid = raw.replace("pulmonary-coefficient", "patient-stage");
        assert!(crate::request::lower_experiment(invalid.as_bytes()).is_err());
    }

    #[test]
    fn neutral_shared_exercise_uses_each_provider_without_assuming_equal_physical_work() {
        use crate::{BioGears820, Pulse440, request::ScenarioDocument};
        let request = concat!(
            "simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\n",
            "model\tshared-exercise-v1\nparameter\twithdrawal-ms\t1800\n",
            "parameter\texercise-level\t0.125\nparameter\tonset-ms\t1000\n",
            "sample-ms\t0\nsample-ms\t1000\nsample-ms\t1800\nsample-ms\t2200\n"
        );
        let lowered = crate::request::lower_experiment(request.as_bytes()).unwrap();
        assert_eq!(
            lowered.as_ref(),
            b"simumonde-synthetic-exercise-model-course-v1\nprofile\tfemale\t43\t1.68\t65\nexercise\t1000\t1800\t0.125\nsample\t0\nsample\t1000\nsample\t1800\nsample\t2200\n"
        );
        for caps in [
            Pulse440::declared_capabilities(),
            BioGears820::declared_capabilities(),
        ] {
            assert!(
                ScenarioDocument::parse(&lowered)
                    .unwrap()
                    .preflight(caps)
                    .is_ok()
            );
        }
        let invalid = request.replace("exercise-level\t0.125", "mechanical-watts\t125");
        assert!(crate::request::lower_experiment(invalid.as_bytes()).is_err());
        let invalid = request.replace("withdrawal-ms\t1800", "withdrawal-ms\t1801");
        let lowered = crate::request::lower_experiment(invalid.as_bytes()).unwrap();
        assert!(ScenarioDocument::parse(&lowered).is_err());
    }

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
            let wire = neutral_model_contract("cardio-renal-pulmonary-v1").unwrap();
            assert!(wire.contains(
                "available-observation\tcardio-renal-pulmonary-v1\tcardiac-output\tL/min"
            ));
            assert!(Experiment::parse(invalid.as_bytes()).is_err());
        }
    }

    #[test]
    fn lowering_binds_dimensioned_fields_and_leaves_existing_model_validation_intact() {
        let template = "simumonde-fictional-experiment-v1\nprofile\tfemale\t43\t1.68\t65\nmodel\tdigestive-carbohydrate-v1\nparameter\tcarbohydrate-g\t9\nparameter\tat-ms\t1000\nparameter\tinitial-hydration\t0.1\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t60000\n";
        let lowered = Experiment::parse(template.as_bytes())
            .unwrap()
            .lower()
            .unwrap();
        assert_eq!(
            lowered,
            "simumonde-synthetic-carbohydrate-course-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-state\tpulse-hydration-initial-state-v1\t0.1\ncarbohydrate-input\t1000\t9\nsample\t0\nsample\t1000\nsample\t60000\n"
        );
        assert!(crate::intake_course::Intake::parse(lowered.as_bytes()).is_ok());
        let wrong_unit = template.replace("carbohydrate-g", "water-ml");
        assert!(matches!(
            Experiment::parse(wrong_unit.as_bytes()).unwrap().lower(),
            Err(ModelError::Invalid(_))
        ));
        let unsampled = template.replace("at-ms\t1000", "at-ms\t2000");
        let out = Experiment::parse(unsampled.as_bytes())
            .unwrap()
            .lower()
            .unwrap();
        assert!(crate::intake_course::Intake::parse(out.as_bytes()).is_err());
        assert!(matches!(
            Experiment::parse(BASE.as_bytes()).unwrap().lower(),
            Err(ModelError::UnsupportedModel)
        ));
    }
}

#[cfg(test)]
mod contract_tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn neutral_contract_declares_required_model_arguments_but_not_availability() {
        let wire = neutral_contract();
        let mut lines = wire.lines();
        assert_eq!(
            lines.next().unwrap(),
            format!(
                "{CONTRACT_SCHEMA}\t{SCHEMA}\tdeclaration-only\tinstallation-unchecked\tclinical-use-unsupported"
            )
        );
        assert_eq!(
            lines.next().unwrap(),
            format!(
                "envelope\tascii-tsv-lf\t{MAX_SCENARIO_BYTES}\t{MAX_NEUTRAL_PARAMETERS}\t{MIN_NEUTRAL_SAMPLES}\t{MAX_NEUTRAL_SAMPLES}"
            )
        );
        assert_eq!(
            lines.next(),
            Some("order\tprofile\tmodel\tparameter-rows\tsample-ms-rows")
        );
        assert_eq!(
            lines.next(),
            Some(
                "sample-grid\tunsigned-ms\tstarts-at-zero\tstrictly-increasing\tmodel-specific-limits"
            )
        );
        let mut known = BTreeSet::new();
        for &(name, schema, fields) in MODELS {
            assert!(known.insert(name));
            assert_eq!(
                lines.next().unwrap(),
                format!("model\t{name}\t{schema}\t{}", fields.len())
            );
            for field in fields {
                assert_eq!(
                    lines.next().unwrap(),
                    format!(
                        "required-parameter\t{name}\t{field}\tfinite-text-number\tmodel-specific-bounds"
                    )
                );
            }
            if name == QUIET_GRID_MODEL {
                assert_eq!(
                    lines.next(),
                    Some(
                        "required-model-row\tquiet-respiratory-grid-v1\tposture\tunspecified\tbefore-samples"
                    )
                );
            }
        }
        assert!(lines.next().is_none());
        assert!(known.contains("fibrosis-workload-support-v1"));
        assert!(!known.contains("clinical-treatment-recommendation"));
        assert!(!wire.contains("native-contract-verified"));
    }
}
