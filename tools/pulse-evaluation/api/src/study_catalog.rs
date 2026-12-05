//! A machine-readable list of declared fictional studies, without native execution.
use std::{
    fmt::Write as _,
    process::{Command, Stdio},
    time::Duration,
};

use crate::{
    Pulse440, SimulationError, SimulationProvider,
    airway_transition::{
        ALTERNATE_SUPPORT, EVENT, LIMIT_MS, MAX_SAMPLES, SHOWCASE_SUPPORT, SUPPORT_SCHEMA,
        SUPPORT_SET_SCHEMA, TICK_MS, VIRTUAL_SUPPORT,
    },
    fluid_course::{self, SCHEMA as FLUID_SCHEMA},
    run_bounded_with_cap,
};

pub const STUDY_CATALOG_SCHEMA: &str = "simumonde-p01-study-catalog-v1";

pub fn study_catalog() -> String {
    let mut body = format!(
        "{STUDY_CATALOG_SCHEMA}\tpulse-4.4.0\tdeclared-only\tno-simulation\tclinical-use-unsupported\n"
    );
    for (schema, input) in [
        (
            crate::intake_course::CARBOHYDRATE_SCHEMA,
            "initial-state-and-carbohydrate-input",
        ),
        (FLUID_SCHEMA, "initial-state"),
        (fluid_course::RENAL_SCHEMA, "initial-state"),
        (
            crate::intake_course::SCHEMA,
            "initial-state-and-water-input",
        ),
        (
            fluid_course::STENOSIS_SCHEMA,
            "initial-state-with-left-and-right",
        ),
        (SUPPORT_SCHEMA, "one-preset"),
        (SUPPORT_SET_SCHEMA, "two-or-three-distinct-presets"),
    ] {
        writeln!(
            body,
            "study\t{schema}\t{input}\t{TICK_MS}\t{LIMIT_MS}\t{MAX_SAMPLES}"
        )
        .expect("writing to String is infallible");
    }
    writeln!(
        body,
        "study\t{}\tinitial-state-and-scheduled-exacerbation\t100\t60000\t16",
        crate::copd_course::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tbounded-native-memory-checkpoint-audit\t100\t60000\t16",
        crate::copd_course::ROUNDTRIP_SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-exacerbation-and-two-distinct-mechanisms\t100\t60000\t16",
        crate::copd_support::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-asthma-onset-and-withdrawal\t100\t60000\t16",
        crate::asthma_grid::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-native-ambient-stimulus-and-return\t100\t60000\t16",
        crate::ambient_course::SCHEMA
    )
    .unwrap();
    writeln!(body, "event\t{EVENT}\tmodel-normalized").unwrap();
    for state in [fluid_course::CONTROL, fluid_course::CONDITION] {
        writeln!(body, "initial-state\t{state}\tmodel-normalized").unwrap();
    }
    writeln!(
        body,
        "renal-initial-state\t{}\tleft-right-model-normalized",
        fluid_course::STENOSIS
    )
    .unwrap();
    for (preset, prerequisite) in [
        (VIRTUAL_SUPPORT, "matching-native-build"),
        (ALTERNATE_SUPPORT, "matching-native-build"),
        (
            SHOWCASE_SUPPORT,
            "native-build-with-pinned-upstream-showcase",
        ),
    ] {
        writeln!(body, "preset\t{preset}\t{prerequisite}").unwrap();
    }
    writeln!(
        body,
        "dependency\t{}\tdigestive-intake-pair",
        crate::intake_course::SET_SCHEMA
    )
    .unwrap();
    for (model, schema, fields) in crate::experiment::MODELS {
        writeln!(
            body,
            "experiment-model\t{}\t{model}\t{schema}\t{}",
            crate::experiment::SCHEMA,
            fields.join(",")
        )
        .unwrap();
    }
    body.push_str(
        "scope\tfictional-profiles-only\tno-care-settings\tno-treatment-recommendation\n",
    );
    body
}

const NATIVE_STUDIES: &str = "fluid-course,airway-support-comparison,airway-support-set";

const NATIVE_STUDIES_RENAL: &str =
    "fluid-course,airway-support-comparison,airway-support-set,renal-course";

const NATIVE_STUDIES_STENOSIS: &str =
    "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis";

const NATIVE_STUDIES_INTAKE: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair";

const NATIVE_STUDIES_NUTRITION: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course";
const NATIVE_STUDIES_COPD: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course";
const NATIVE_STUDIES_RESTART: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip";
const NATIVE_STUDIES_COPD_SUPPORT: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison";
const NATIVE_STUDIES_ASTHMA_GRID: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid";
const NATIVE_STUDIES_AMBIENT: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course";

fn parse_native_study_contract(
    raw: &[u8],
    revision: &str,
) -> Result<(bool, &'static str), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let text = std::str::from_utf8(raw).map_err(|_| Invalid)?;
    let fields = text
        .strip_suffix('\n')
        .ok_or(Invalid)?
        .split('\t')
        .collect::<Vec<_>>();
    let [
        "simumonde-native-study-contract-v1",
        "4.4.0",
        found,
        drivers,
        option,
    ] = fields.as_slice()
    else {
        return Err(Invalid);
    };
    if *found != revision {
        return Err(Invalid);
    }
    let drivers = match *drivers {
        NATIVE_STUDIES => NATIVE_STUDIES,
        NATIVE_STUDIES_RENAL => NATIVE_STUDIES_RENAL,
        NATIVE_STUDIES_STENOSIS => NATIVE_STUDIES_STENOSIS,
        NATIVE_STUDIES_INTAKE => NATIVE_STUDIES_INTAKE,
        NATIVE_STUDIES_NUTRITION => NATIVE_STUDIES_NUTRITION,
        NATIVE_STUDIES_COPD => NATIVE_STUDIES_COPD,
        NATIVE_STUDIES_RESTART => NATIVE_STUDIES_RESTART,
        NATIVE_STUDIES_COPD_SUPPORT => NATIVE_STUDIES_COPD_SUPPORT,
        NATIVE_STUDIES_ASTHMA_GRID => NATIVE_STUDIES_ASTHMA_GRID,
        NATIVE_STUDIES_AMBIENT => NATIVE_STUDIES_AMBIENT,
        _ => return Err(Invalid),
    };
    match *option {
        "showcase-compiled" => Ok((true, drivers)),
        "showcase-not-compiled" => Ok((false, drivers)),
        _ => Err(Invalid),
    }
}

impl Pulse440 {
    /// Verify the actual configured build advertises these study drivers.
    /// No scenario initialization or execution occurs.
    pub fn configured_study_catalog(&self) -> Result<String, SimulationError> {
        let identity = self.inspect_native()?;
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--study-contract")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, Duration::from_secs(5), 512)?;
        let (showcase, drivers) = parse_native_study_contract(&raw, &identity.revision)?;
        if showcase {
            self.check_upstream_showcase(&identity.revision)?;
        }
        let mut body = study_catalog();
        writeln!(
            body,
            "native-contract\t{}\t{}\tno-simulation",
            identity.version, identity.revision
        )
        .unwrap();
        writeln!(body, "native-study-drivers\t{drivers}").unwrap();
        writeln!(
            body,
            "native-optional-preset\t{SHOWCASE_SUPPORT}\t{}",
            if showcase {
                "installed-contract-verified"
            } else {
                "not-installed-in-probe"
            }
        )
        .unwrap();
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::ScenarioDocument;

    #[test]
    fn native_study_identity_does_not_infer_an_optional_driver_from_revision_alone() {
        let base =
            format!("simumonde-native-study-contract-v1\t4.4.0\t5e29e5b\t{NATIVE_STUDIES}\t");
        let parse = |suffix: &str| {
            parse_native_study_contract(format!("{base}{suffix}\n").as_bytes(), "5e29e5b")
        };
        assert_eq!(
            parse("showcase-not-compiled").unwrap(),
            (false, NATIVE_STUDIES)
        );
        assert_eq!(parse("showcase-compiled").unwrap(), (true, NATIVE_STUDIES));
        assert_eq!(
            parse_native_study_contract(
                format!("simumonde-native-study-contract-v1\t4.4.0\t5e29e5b\t{NATIVE_STUDIES_RENAL}\tshowcase-compiled\n").as_bytes(),
                "5e29e5b"
            ).unwrap(), (true, NATIVE_STUDIES_RENAL)
        );
        assert!(parse("future-unknown").is_err());
        assert!(
            parse_native_study_contract(format!("{base}showcase-compiled\n").as_bytes(), "abcdef0")
                .is_err()
        );
        assert!(parse("showcase-compiled\nextra").is_err());
    }

    #[test]
    fn declared_study_catalog_matches_parsed_training_requests_without_a_provider() {
        let catalog = study_catalog();
        assert!(catalog.contains("declared-only\tno-simulation\tclinical-use-unsupported"));
        let doc = format!(
            "{SUPPORT_SET_SCHEMA}\nprofile\tmale\t39\t1.76\t72\nevent\t{EVENT}\t1000\t0.3\nsupport-set\t4000\t{SHOWCASE_SUPPORT}\t{VIRTUAL_SUPPORT}\nsample\t0\nsample\t1000\nsample\t4000\nsample\t30000\n"
        );
        let parsed = ScenarioDocument::parse(doc.as_bytes()).unwrap();
        assert_eq!(
            parsed.preflight(Pulse440::declared_capabilities()).unwrap(),
            "airway-support-set"
        );
        assert!(catalog.contains(SUPPORT_SET_SCHEMA));
        assert!(catalog.contains(&format!(
            "preset\t{SHOWCASE_SUPPORT}\tnative-build-with-pinned-upstream-showcase\n"
        )));
    }
}
