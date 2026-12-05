//! A machine-readable list of declared fictional studies, without native execution.
use std::fmt::Write as _;

use crate::{
    airway_transition::{
        ALTERNATE_SUPPORT, EVENT, LIMIT_MS, MAX_SAMPLES, SHOWCASE_SUPPORT, SUPPORT_SCHEMA,
        SUPPORT_SET_SCHEMA, TICK_MS, VIRTUAL_SUPPORT,
    },
    fluid_course::{self, SCHEMA as FLUID_SCHEMA},
};

pub const STUDY_CATALOG_SCHEMA: &str = "simumonde-p01-study-catalog-v1";

pub fn study_catalog() -> String {
    let mut body = format!(
        "{STUDY_CATALOG_SCHEMA}\tpulse-4.4.0\tdeclared-only\tno-simulation\tclinical-use-unsupported\n"
    );
    for (schema, input) in [
        (FLUID_SCHEMA, "initial-state"),
        (SUPPORT_SCHEMA, "one-preset"),
        (SUPPORT_SET_SCHEMA, "two-or-three-distinct-presets"),
    ] {
        writeln!(
            body,
            "study\t{schema}\t{input}\t{TICK_MS}\t{LIMIT_MS}\t{MAX_SAMPLES}"
        )
        .expect("writing to String is infallible");
    }
    writeln!(body, "event\t{EVENT}\tmodel-normalized").unwrap();
    for state in [fluid_course::CONTROL, fluid_course::CONDITION] {
        writeln!(body, "initial-state\t{state}\tmodel-normalized").unwrap();
    }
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
    body.push_str(
        "scope\tfictional-profiles-only\tno-care-settings\tno-treatment-recommendation\n",
    );
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pulse440, request::ScenarioDocument};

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
