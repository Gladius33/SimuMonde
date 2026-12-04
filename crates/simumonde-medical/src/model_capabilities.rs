//! Versioned inventory for the standalone fictional model package.
//!
//! This record is separate from the original capability probe. It declares
//! only implemented synthetic demonstrations and published software limits;
//! no unsupported output is implied by a model name. The dependency-count
//! field concerns Rust crate dependencies, not native system libraries.

use crate::{
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    authored_runner::{MAX_AUTHORED_DURATION_MS, MAX_AUTHORED_STEP_MS, MAX_AUTHORED_STEPS},
    closed_loop_timeline::{MAX_LOOP_STEPS, MAX_LOOP_TIMELINE_DURATION_MS},
    synthetic_sampling::MAX_SAMPLED_ROWS,
};

pub const MODEL_CAPABILITY_SCHEMA: u32 = 1;

const FEATURES: &str = concat!(
    "passive-respiration,arterial-reservoir,calculated-coupling,authored-boundary,",
    "causal-sampling,authored-adjustment,authored-single-trigger,",
    "authored-single-trigger-restart,coupled-feedback,passive-three-store,closed-liquid-loop,named-inert-exchange,named-inert-exchange-restart,arterial-rcr-cycle,parallel-respiration,synthetic-cardiorespiratory-coupling,synthetic-joint-budget,synthetic-joint-budget-restart,shared-pressure-fixture,shared-pressure-run,closed-shared-pressure,closed-shared-pressure-cycle,chest-wall-closed-fixture,chest-wall-resolution-fixture,closed-return-fixture,chest-wall-reciprocal-fixture,reciprocal-wall-run,reciprocal-wall-restart,reciprocal-wall-benchmark,reciprocal-wall-branch,reciprocal-wall-refined-run,steady-inert-circulation,transient-inert-advection,directional-inert-advection,reciprocal-volume-gate-fixture,reciprocal-gated-run,reciprocal-gated-restart,reciprocal-gated-observe,reciprocal-inert-fixture,reciprocal-inert-run,reciprocal-inert-observe,reciprocal-inert-restart,reciprocal-inert-branch,reciprocal-inert-compare,reciprocal-inert-refined-run,reciprocal-inert-reference,reciprocal-inert-refined-restart,reciprocal-inert-retune,reciprocal-inert-retune-restart"
);

/// Stable ASCII key/value lines. A new interpretation of existing fields
/// requires a schema revision, not a change to the original probe.
#[must_use]
pub fn model_capability_record() -> String {
    format!(
        concat!(
            "schema={}\n",
            "product=simumonde-medical\n",
            "intended_use=fictional-simulation\n",
            "clinical_use=unsupported\n",
            "features={}\n",
            "unavailable_outputs=oxygen-saturation\n",
            "unsupported_capabilities=clinical-model,diagnosis,treatment\n",
            "max_authored_program_bytes={}\n",
            "max_authored_steps={}\n",
            "max_authored_step_ms={}\n",
            "max_authored_duration_ms={}\n",
            "max_sampled_rows={}\n",
            "max_triggered_adjustments=1\n",
            "max_closed_loop_steps={}\n",
            "max_closed_loop_duration_ms={}\n",
            "coupling_dependency_direction=mechanical-end-volumes->calculated-inventory-transfer\n",
            "coupling_uses_inventory_feedback=false\n",
            "named_exchange_dependency_direction=liquid-drive-end-volume->inert-tracer-transfer\n",
            "rust_crate_dependencies=0\n"
        ),
        MODEL_CAPABILITY_SCHEMA,
        FEATURES,
        MAX_AUTHORED_PROGRAM_BYTES,
        MAX_AUTHORED_STEPS,
        MAX_AUTHORED_STEP_MS,
        MAX_AUTHORED_DURATION_MS,
        MAX_SAMPLED_ROWS,
        MAX_LOOP_STEPS,
        MAX_LOOP_TIMELINE_DURATION_MS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn exact_header_separates_unsupported_outputs_from_implemented_features() {
        let record = model_capability_record();
        assert_eq!(record, model_capability_record());
        assert!(record.is_ascii() && record.ends_with('\n'));
        let lines: Vec<_> = record.lines().collect();
        assert_eq!(
            &lines[..4],
            [
                "schema=1",
                "product=simumonde-medical",
                "intended_use=fictional-simulation",
                "clinical_use=unsupported",
            ]
        );
        let known: BTreeMap<_, _> = lines
            .iter()
            .map(|line| line.split_once('=').unwrap())
            .collect();
        assert_eq!(known.len(), lines.len(), "record keys must be unique");
        assert_eq!(known["unavailable_outputs"], "oxygen-saturation");
        assert_eq!(
            known["unsupported_capabilities"],
            "clinical-model,diagnosis,treatment"
        );
        let implemented: BTreeSet<_> = known["features"].split(',').collect();
        for feature in [
            "passive-respiration",
            "arterial-reservoir",
            "calculated-coupling",
            "authored-boundary",
            "causal-sampling",
            "authored-adjustment",
            "authored-single-trigger",
            "authored-single-trigger-restart",
            "coupled-feedback",
            "passive-three-store",
            "closed-liquid-loop",
            "named-inert-exchange",
            "named-inert-exchange-restart",
            "arterial-rcr-cycle",
            "parallel-respiration",
            "synthetic-cardiorespiratory-coupling",
            "synthetic-joint-budget",
            "synthetic-joint-budget-restart",
            "shared-pressure-fixture",
            "shared-pressure-run",
            "closed-shared-pressure",
            "closed-shared-pressure-cycle",
            "chest-wall-closed-fixture",
            "chest-wall-resolution-fixture",
            "closed-return-fixture",
            "chest-wall-reciprocal-fixture",
            "reciprocal-wall-run",
            "reciprocal-wall-restart",
            "reciprocal-wall-benchmark",
            "reciprocal-wall-branch",
            "reciprocal-wall-refined-run",
            "steady-inert-circulation",
            "transient-inert-advection",
            "directional-inert-advection",
            "reciprocal-volume-gate-fixture",
            "reciprocal-gated-run",
            "reciprocal-gated-restart",
            "reciprocal-gated-observe",
            "reciprocal-inert-fixture",
            "reciprocal-inert-run",
            "reciprocal-inert-observe",
            "reciprocal-inert-restart",
            "reciprocal-inert-branch",
            "reciprocal-inert-compare",
            "reciprocal-inert-refined-run",
            "reciprocal-inert-reference",
            "reciprocal-inert-refined-restart",
            "reciprocal-inert-retune",
            "reciprocal-inert-retune-restart",
        ] {
            assert!(implemented.contains(feature));
        }
        assert_eq!(implemented.len(), 49);
        for id in known["unavailable_outputs"]
            .split(',')
            .chain(known["unsupported_capabilities"].split(','))
        {
            assert!(!implemented.contains(id));
        }
    }

    #[test]
    fn numerical_limits_and_coupling_direction_match_native_contract() {
        use crate::authored_program::{
            MAX_AUTHORED_PROGRAM_MS, MAX_AUTHORED_PROGRAM_ROWS,
            MAX_AUTHORED_STEP_MS as PARSER_MAX_STEP,
        };
        let record = model_capability_record();
        let fields: BTreeMap<_, _> = record
            .lines()
            .map(|line| line.split_once('=').unwrap())
            .collect();
        let expected = [
            (
                "max_authored_program_bytes",
                MAX_AUTHORED_PROGRAM_BYTES as u64,
            ),
            ("max_authored_steps", MAX_AUTHORED_STEPS as u64),
            ("max_authored_step_ms", MAX_AUTHORED_STEP_MS),
            ("max_authored_duration_ms", MAX_AUTHORED_DURATION_MS),
            ("max_sampled_rows", MAX_SAMPLED_ROWS),
            ("max_triggered_adjustments", 1),
            ("max_closed_loop_steps", MAX_LOOP_STEPS as u64),
            ("max_closed_loop_duration_ms", MAX_LOOP_TIMELINE_DURATION_MS),
            ("rust_crate_dependencies", 0),
        ];
        for (key, value) in expected {
            assert_eq!(fields[key].parse::<u64>(), Ok(value), "{key}");
        }
        assert_eq!(MAX_AUTHORED_STEPS, MAX_AUTHORED_PROGRAM_ROWS);
        assert_eq!(MAX_AUTHORED_STEP_MS, PARSER_MAX_STEP);
        assert_eq!(MAX_AUTHORED_DURATION_MS, MAX_AUTHORED_PROGRAM_MS);
        assert_eq!(
            fields["coupling_dependency_direction"],
            "mechanical-end-volumes->calculated-inventory-transfer"
        );
        assert_eq!(fields["coupling_uses_inventory_feedback"], "false");
    }
}
