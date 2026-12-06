//! A machine-readable list of declared fictional studies, without native execution.
use std::{
    fmt::Write as _,
    process::{Command, Stdio},
    time::Duration,
};

use crate::{
    BioGears820, NativeProbeInfo, ProbeWorkDir, Pulse440, SimulationError, SimulationProvider,
    airway_transition::{
        ALTERNATE_SUPPORT, EVENT, LIMIT_MS, MAX_SAMPLES, SHOWCASE_SUPPORT, SUPPORT_SCHEMA,
        SUPPORT_SET_SCHEMA, TICK_MS, VIRTUAL_SUPPORT,
    },
    fluid_course::{self, SCHEMA as FLUID_SCHEMA},
    run_bounded_with_cap,
};

const NATIVE_INVENTORY_BYTES: u64 = 1024;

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
    writeln!(
        body,
        "study\t{}\tfictional-native-shunt-window\t100\t60000\t16",
        crate::shunt_course::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tpinned-inhaled-teaching-exposure-observations\t1000\t180000\t16",
        crate::inhaled_exposure::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-native-sinus-rhythm-command-and-readback\t100\t420000\t16",
        crate::rhythm_transition::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tauthored-paired-model-timeline-no-clinical-inference\t100\t120000\t16",
        crate::fictional_timeline::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-quiet-grid-posture-unspecified\t{}\t{}\t{}",
        crate::quiet_respiratory_grid::QUIET_GRID_SCHEMA,
        crate::quiet_respiratory_grid::STEP_MS,
        crate::quiet_respiratory_grid::MAX_OFFSET_MS,
        crate::quiet_respiratory_grid::MAX_SAMPLES,
    )
    .unwrap();
    for (schema, input) in [
        (
            crate::fictional_factorial::SCHEMA,
            "four-matched-arms-exercise-and-virtual-control",
        ),
        (
            crate::fictional_factorial::SHUNT_SCHEMA,
            "four-matched-arms-shunt-model-and-virtual-control",
        ),
    ] {
        writeln!(body, "study\t{schema}\t{input}\t100\t120000\t16").unwrap();
    }
    writeln!(
        body,
        "study\t{}\tfictional-paired-support-during-an-ongoing-workload\t100\t120000\t16",
        crate::fibrosis_workload_support::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-native-four-arm-fibrosis-exercise\t100\t60000\t16",
        crate::fibrosis_exercise::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-native-workload-and-metabolic-power\t100\t60000\t16",
        crate::fibrosis_exercise::WORKLOAD_SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-private-process-handoff-deviation-audit\t100\t60000\t16",
        crate::fibrosis_support::PROCESS_SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-native-fixed-support-arms\t100\t60000\t16",
        crate::fibrosis_support::SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "study\t{}\tfictional-native-restore-deviation-audit\t100\t60000\t16",
        crate::fibrosis_support::RESTORE_SCHEMA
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
const NATIVE_STUDIES_SHUNT: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course";
const NATIVE_STUDIES_EXPOSURE: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure";
const NATIVE_STUDIES_FIBROSIS: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise";
const NATIVE_STUDIES_FIBROSIS_SUPPORT: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support";
const NATIVE_STUDIES_FIBROSIS_RESTORE: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore";
const NATIVE_STUDIES_FIBROSIS_WORKLOAD: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload";
const NATIVE_STUDIES_FIBROSIS_PROCESS_RESTORE: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload,fibrosis-process-restore";
const NATIVE_STUDIES_SINUS_RHYTHM: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload,fibrosis-process-restore,sinus-rhythm-transition";
const NATIVE_STUDIES_WORKLOAD_SUPPORT: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload,fibrosis-process-restore,sinus-rhythm-transition,fibrosis-workload-support";
const NATIVE_STUDIES_FICTIONAL_TIMELINE: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload,fibrosis-process-restore,sinus-rhythm-transition,fibrosis-workload-support,fictional-native-timeline";
const NATIVE_STUDIES_SHARED_EXERCISE: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-support-comparison,asthma-grid,exercise-course,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload,fibrosis-process-restore,sinus-rhythm-transition,fibrosis-workload-support,fictional-native-timeline";
const NATIVE_STUDIES_COPD_PHASED: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-phased-roundtrip,copd-support-comparison,asthma-grid,exercise-course,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload,fibrosis-process-restore,sinus-rhythm-transition,fibrosis-workload-support,fictional-native-timeline";
const NATIVE_STUDIES_COPD_WINDOW: &str = "fluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-phased-roundtrip,copd-support-comparison,copd-support-window,asthma-grid,exercise-course,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload,fibrosis-process-restore,sinus-rhythm-transition,fibrosis-workload-support,fictional-native-timeline";

fn parse_native_study_contract(
    raw: &[u8],
    revision: &str,
) -> Result<(bool, &'static str), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    if raw.len() as u64 > NATIVE_INVENTORY_BYTES {
        return Err(Invalid);
    }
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
        NATIVE_STUDIES_SHUNT => NATIVE_STUDIES_SHUNT,
        NATIVE_STUDIES_EXPOSURE => NATIVE_STUDIES_EXPOSURE,
        NATIVE_STUDIES_FIBROSIS => NATIVE_STUDIES_FIBROSIS,
        NATIVE_STUDIES_FIBROSIS_SUPPORT => NATIVE_STUDIES_FIBROSIS_SUPPORT,
        NATIVE_STUDIES_FIBROSIS_RESTORE => NATIVE_STUDIES_FIBROSIS_RESTORE,
        NATIVE_STUDIES_FIBROSIS_WORKLOAD => NATIVE_STUDIES_FIBROSIS_WORKLOAD,
        NATIVE_STUDIES_FIBROSIS_PROCESS_RESTORE => NATIVE_STUDIES_FIBROSIS_PROCESS_RESTORE,
        NATIVE_STUDIES_SINUS_RHYTHM => NATIVE_STUDIES_SINUS_RHYTHM,
        NATIVE_STUDIES_WORKLOAD_SUPPORT => NATIVE_STUDIES_WORKLOAD_SUPPORT,
        NATIVE_STUDIES_FICTIONAL_TIMELINE => NATIVE_STUDIES_FICTIONAL_TIMELINE,
        NATIVE_STUDIES_SHARED_EXERCISE => NATIVE_STUDIES_SHARED_EXERCISE,
        NATIVE_STUDIES_COPD_PHASED => NATIVE_STUDIES_COPD_PHASED,
        NATIVE_STUDIES_COPD_WINDOW => NATIVE_STUDIES_COPD_WINDOW,
        _ => return Err(Invalid),
    };
    match *option {
        "showcase-compiled" => Ok((true, drivers)),
        "showcase-not-compiled" => Ok((false, drivers)),
        _ => Err(Invalid),
    }
}

const BIOGEARS_STUDIES: &str = "exercise-course,asthma-grid";

fn parse_biogears_study_contract(
    raw: &[u8],
    revision: &str,
) -> Result<&'static str, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(raw)
        .ok()
        .and_then(|x| x.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let fields = input.split('\t').collect::<Vec<_>>();
    let [
        "simumonde-native-study-contract-v1",
        "8.2.0+1",
        rev,
        BIOGEARS_STUDIES,
        "showcase-not-compiled",
    ] = fields.as_slice()
    else {
        return Err(Invalid);
    };
    if *rev != revision {
        return Err(Invalid);
    }
    Ok(BIOGEARS_STUDIES)
}

pub struct NativeStudies {
    pub identity: NativeProbeInfo,
    drivers: &'static str,
    showcase: bool,
}

impl NativeStudies {
    pub fn advertises(&self, driver: &str) -> bool {
        self.drivers.split(',').any(|entry| entry == driver)
    }

    pub const fn showcase_compiled(&self) -> bool {
        self.showcase
    }
}

fn read_inventory(mut command: Command) -> Result<Vec<u8>, SimulationError> {
    command
        .arg("--study-contract")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("LC_ALL", "C");
    run_bounded_with_cap(command, Duration::from_secs(5), NATIVE_INVENTORY_BYTES)
}

impl BioGears820 {
    /// Check the installed native probe, not the declared Rust capabilities.
    pub fn inspect_study_drivers(&self) -> Result<NativeStudies, SimulationError> {
        let identity = self.inspect_native()?;
        let work = ProbeWorkDir::new(&self.work_root)?;
        let mut command = Command::new(&self.executable);
        command.current_dir(&work.0);
        let raw = read_inventory(command)?;
        let drivers = parse_biogears_study_contract(&raw, &identity.revision)?;
        Ok(NativeStudies {
            identity,
            drivers,
            showcase: false,
        })
    }
}

impl Pulse440 {
    /// Query the installed binary without initializing a scenario.
    pub fn inspect_study_drivers(&self) -> Result<NativeStudies, SimulationError> {
        let identity = self.inspect_native()?;
        let mut command = Command::new(&self.executable);
        command.current_dir(&self.data_root);
        let raw = read_inventory(command)?;
        let (showcase, drivers) = parse_native_study_contract(&raw, &identity.revision)?;
        Ok(NativeStudies {
            identity,
            drivers,
            showcase,
        })
    }

    /// The optional action additionally depends on pinned local assets.
    pub fn verify_study_showcase(&self, inventory: &NativeStudies) -> Result<(), SimulationError> {
        if inventory.identity.provider != "pulse-4.4.0" || !inventory.showcase_compiled() {
            return Err(SimulationError::UnsupportedAction);
        }
        self.check_upstream_showcase(&inventory.identity.revision)
    }

    /// Verify the actual configured build advertises these study drivers.
    /// No scenario initialization or execution occurs.
    pub fn configured_study_catalog(&self) -> Result<String, SimulationError> {
        let inventory = self.inspect_study_drivers()?;
        if inventory.showcase {
            self.verify_study_showcase(&inventory)?;
        }
        let NativeStudies {
            identity,
            drivers,
            showcase,
        } = inventory;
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
        let quiet_driver = match self.inspect_quiet_respiratory_grid() {
            Ok(revision) if revision == identity.revision => "installed-contract-verified",
            _ => "not-installed-in-probe",
        };
        writeln!(
            body,
            "native-optional-driver\tquiet-respiratory-grid\t{quiet_driver}"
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
    fn native_study_inventory_rejects_mismatched_vendor_and_does_not_infer_missing_driver() {
        let payload = b"simumonde-native-study-contract-v1\t8.2.0+1\t4195c28b\texercise-course,asthma-grid\tshowcase-not-compiled\n";
        let drivers = parse_biogears_study_contract(payload, "4195c28b").unwrap();
        let info = NativeStudies {
            identity: NativeProbeInfo {
                provider: "biogears-8.2.0",
                version: "8.2.0+1",
                revision: "4195c28b".into(),
                operations: &[],
                checked_local_layout: "test",
            },
            drivers,
            showcase: false,
        };
        assert!(info.advertises("asthma-grid"));
        assert!(!info.advertises("ambient-course"));
        assert!(!info.advertises("asthma"));
        assert!(!info.showcase_compiled());
        for malformed in [
            payload.to_vec().repeat(2),
            String::from_utf8_lossy(payload)
                .replace("showcase-not", "showcase")
                .into_bytes(),
            String::from_utf8_lossy(payload)
                .replace("asthma-grid", "ambient-course")
                .into_bytes(),
        ] {
            assert!(parse_biogears_study_contract(&malformed, "4195c28b").is_err());
        }
        assert!(parse_biogears_study_contract(payload, "5e29e5b").is_err());
        assert!(!parse_native_study_contract(format!("simumonde-native-study-contract-v1\t4.4.0\t5e29e5b\t{NATIVE_STUDIES}\tshowcase-not-compiled\n").as_bytes(),
                    "5e29e5b").unwrap().1.split(',').any(|driver| driver=="asthma-grid"));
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

#[cfg(test)]
mod shared_exercise_tests {
    use super::*;

    #[test]
    fn native_study_inventory_binds_phased_driver_above_the_old_read_limit() {
        let wire = format!(
            "simumonde-native-study-contract-v1\t4.4.0\t5e29e5b\t{NATIVE_STUDIES_COPD_PHASED}\tshowcase-not-compiled\n"
        );
        assert!(wire.len() > 512 && (wire.len() as u64) < NATIVE_INVENTORY_BYTES);
        let (_, drivers) = parse_native_study_contract(wire.as_bytes(), "5e29e5b").unwrap();
        assert!(
            drivers
                .split(',')
                .any(|driver| driver == crate::copd_course::PHASED_DRIVER)
        );
        assert!(parse_native_study_contract(wire.repeat(5).as_bytes(), "5e29e5b").is_err());
    }

    #[test]
    fn native_study_inventory_distinguishes_shared_driver_from_older_adapter() {
        let wire = |drivers| {
            format!(
                "simumonde-native-study-contract-v1\t4.4.0\t5e29e5b\t{drivers}\tshowcase-not-compiled\n"
            )
        };
        let (_, new) =
            parse_native_study_contract(wire(NATIVE_STUDIES_SHARED_EXERCISE).as_bytes(), "5e29e5b")
                .unwrap();
        let (_, old) = parse_native_study_contract(
            wire(NATIVE_STUDIES_FICTIONAL_TIMELINE).as_bytes(),
            "5e29e5b",
        )
        .unwrap();
        assert!(new.split(',').any(|entry| entry == "exercise-course"));
        assert!(!old.split(',').any(|entry| entry == "exercise-course"));
        let unknown = format!("{new},unknown-extension");
        assert!(parse_native_study_contract(wire(&unknown).as_bytes(), "5e29e5b").is_err());
    }
}
