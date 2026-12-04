//! Trusted, statically selected native bridge for a fictional inert trial.
//! This callback is not a plug-in loader and accepts no model commands from disk.

use simumonde_core::extension_checkpoint::{
    ExtensionDraft, ExtensionProcessor, ExtensionSchema, ExtensionSnapshot, ExtensionSpec,
    ExtensionStep,
};
use simumonde_medical::{
    chest_wall_closed_system::HeldChestWallPhase,
    reciprocal_inert_checkpoint::RECIPROCAL_INERT_CHECKPOINT_LEN,
    reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    reciprocal_inert_trial::ReciprocalInertTrial, respiratory_mechanics::HeldAirwayPressure,
    shared_gauge_pressure::GaugePressurePa, units::StepMs,
};

pub const PHASE: u32 = 7;
pub const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "p01-reciprocal-inert",
    version: 1,
};
/// Held (airway cmH2O, imposed return mL/s), with other gauges zero.
pub const PHASE_INPUTS: [(f64, f64); 4] = [(0.0, 1.0), (1.0, 0.0), (0.4, 0.3), (0.0, 0.0)];
pub const SPECS: [ExtensionSpec; 1] = [ExtensionSpec {
    schema: SCHEMA,
    max_payload: RECIPROCAL_INERT_CHECKPOINT_LEN,
    validate: |bytes| decode(bytes).is_ok(),
}];
pub const PROCESSORS: [ExtensionProcessor<&'static str>; 1] = [ExtensionProcessor {
    schema: SCHEMA,
    process,
}];

pub fn initial() -> Result<ReciprocalInertTrial, &'static str> {
    new_reciprocal_inert_fixture_trial().map_err(|_| "initial inert model")
}

fn decode(bytes: &[u8]) -> Result<ReciprocalInertTrial, &'static str> {
    let model = ReciprocalInertTrial::decode_checkpoint(bytes).map_err(|_| "inert checkpoint")?;
    let time = model.elapsed_ms();
    if time > PHASE_INPUTS.len() as u64 * 1000 || !time.is_multiple_of(1000) {
        return Err("unsupported inert frontier");
    }
    Ok(model)
}

fn process(view: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    let step = view.step().ok_or("missing scheduler tick")?;
    let bytes = view.get(SCHEMA).ok_or("missing inert section")?;
    let next = next_model(decode(bytes)?, step)?;
    output
        .extend(&next.encode_checkpoint())
        .map_err(|_| "inert draft")
}

fn next_model(
    mut model: ReciprocalInertTrial,
    step: ExtensionStep,
) -> Result<ReciprocalInertTrial, &'static str> {
    if step.delta_seconds != 1.0 || !(1..=PHASE_INPUTS.len() as u64).contains(&step.tick) {
        return Err("unsupported inert scheduler tick");
    }
    if model.elapsed_ms() != (step.tick - 1) * 1000 {
        return Err("inert scheduler frontier mismatch");
    }
    let (airway, flow) = PHASE_INPUTS[(step.tick - 1) as usize];
    let held = HeldChestWallPhase {
        airway: HeldAirwayPressure::from_cmh2o(airway).map_err(|_| "inert airway")?,
        muscle: HeldAirwayPressure::from_cmh2o(0.0).map_err(|_| "inert muscle gauge")?,
        external_b: GaugePressurePa::from_pa(0.0).map_err(|_| "inert liquid gauge")?,
    };
    let duration = StepMs::from_millis(1000).ok_or("inert duration")?;
    model
        .advance(duration, held, flow)
        .map_err(|_| "inert model step")?;
    if model.elapsed_ms() != step.tick * 1000 {
        return Err("wrong inert step result time");
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_checkpoint_series_matches_direct_p01_steps() {
        let mut previous = initial().unwrap();
        let mut direct = previous;
        for (index, (command, flow)) in [(0.0, 1.0), (1.0, 0.0), (0.4, 0.3), (0.0, 0.0)]
            .into_iter()
            .enumerate()
        {
            direct
                .advance(
                    StepMs::from_millis(1000).unwrap(),
                    HeldChestWallPhase {
                        airway: HeldAirwayPressure::from_cmh2o(command).unwrap(),
                        muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
                        external_b: GaugePressurePa::from_pa(0.0).unwrap(),
                    },
                    flow,
                )
                .unwrap();
            let tick = index as u64 + 1;
            previous = next_model(
                previous,
                ExtensionStep {
                    tick,
                    delta_seconds: 1.0,
                },
            )
            .unwrap();
            assert_eq!(previous.encode_checkpoint(), direct.encode_checkpoint());
        }
        assert!(
            next_model(
                previous,
                ExtensionStep {
                    tick: 5,
                    delta_seconds: 1.0
                }
            )
            .is_err()
        );
    }

    #[test]
    fn wrong_delta_and_misaligned_frontier_are_rejected() {
        let model = initial().unwrap();
        assert!(
            next_model(
                model,
                ExtensionStep {
                    tick: 1,
                    delta_seconds: 0.5
                }
            )
            .is_err()
        );
        assert!(
            next_model(
                model,
                ExtensionStep {
                    tick: 2,
                    delta_seconds: 1.0
                }
            )
            .is_err()
        );
        assert!(
            next_model(
                model,
                ExtensionStep {
                    tick: 0,
                    delta_seconds: 1.0
                }
            )
            .is_err()
        );
    }
}
