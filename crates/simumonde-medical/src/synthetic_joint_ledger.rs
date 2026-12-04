//! Hydraulic budget for one held artificial RCR step, in mL. No physiological inference.

use crate::{
    arterial_reservoir::ReservoirState,
    synthetic_cardiorespiratory::SyntheticCardiorespiratoryStep, units::StepMs,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointLedger {
    pub entered_ml: f64,
    pub storage_delta_ml: f64,
    pub discharged_ml: f64,
    pub residual_ml: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointLedgerError {
    Clock,
    NumericRange,
    AccountingMismatch,
}

/// Integrate V(t)/tau from initial storage and held effective inflow, without
/// using reported end storage or discharge in that integral. This is a second
/// accounting calculation of the same model, not an independent physical model.
pub fn audit_step(
    initial: ReservoirState,
    duration: StepMs,
    tau_seconds: f64,
    report: &SyntheticCardiorespiratoryStep,
) -> Result<JointLedger, JointLedgerError> {
    let end = initial
        .elapsed
        .checked_advance(duration)
        .ok_or(JointLedgerError::Clock)?;
    let step = report.arterial.reservoir;
    if end != step.end.elapsed || end.as_millis() != report.respiratory.elapsed_ms {
        return Err(JointLedgerError::Clock);
    }
    let seconds = duration.as_millis() as f64 / 1000.0;
    let x = seconds / tau_seconds;
    let entered_ml = seconds * report.coupling.effective.get();
    if !tau_seconds.is_finite() || tau_seconds <= 0.0 || !x.is_finite() || !entered_ml.is_finite() {
        return Err(JointLedgerError::NumericRange);
    }
    let initial_ml = initial.excess_volume.get();
    let final_ml = step.end.excess_volume.get();
    let released = -(-x).exp_m1();
    // Near zero the alternative direct subtraction destroys small outflows.
    let inflow_share = if x < 0.01 {
        x * (0.5
            + x * (-1.0 / 6.0
                + x * (1.0 / 24.0 + x * (-1.0 / 120.0 + x * (1.0 / 720.0 - x / 5040.0)))))
    } else {
        (x - released) / x
    };
    let discharged_ml = entered_ml.mul_add(inflow_share, initial_ml * released);
    let storage_delta_ml = final_ml - initial_ml;
    let residual_ml = (entered_ml - discharged_ml) - storage_delta_ml;
    if ![discharged_ml, storage_delta_ml, residual_ml]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err(JointLedgerError::NumericRange);
    }
    // An absolute scale is needed where the runtime's subtraction loses
    // relative precision on a tiny discharge; never use a fixed mL tolerance.
    let close = |a: f64, b: f64, scale: f64| {
        (a - b).abs() <= 32.0 * f64::EPSILON * scale + 32.0 * f64::from_bits(1)
    };
    let scale = initial_ml.max(final_ml).max(entered_ml).max(discharged_ml);
    if !close(entered_ml, step.entered.get(), entered_ml)
        || !close(
            discharged_ml,
            step.exited.get(),
            entered_ml.max(discharged_ml),
        )
        || !close(residual_ml, 0.0, scale)
    {
        return Err(JointLedgerError::AccountingMismatch);
    }
    Ok(JointLedger {
        entered_ml,
        storage_delta_ml,
        discharged_ml,
        residual_ml,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_rcr::ArterialRcr,
        arterial_reservoir::{
            ArterialReservoir, ComplianceMlPerMmhg, FlowMlPerS, PressureMmhg, ResistanceMmhgSPerMl,
            VolumeMl,
        },
        parallel_respiration::ParallelRespiration,
        respiratory_mechanics::{HeldAirwayPressure, PassiveCompartment, PassiveRc},
        synthetic_air_liquid_coupling::SyntheticCouplingLaw,
        synthetic_cardiorespiratory::SyntheticCardiorespiratory,
    };
    use std::f64::consts::LN_2;

    fn step(
        stored: f64,
        tau: f64,
        flow: f64,
        duration: StepMs,
    ) -> (ReservoirState, SyntheticCardiorespiratoryStep) {
        let branch = PassiveCompartment::new(PassiveRc::new(1.0, 1.0).unwrap(), 0.0).unwrap();
        let storage = ArterialReservoir::new(
            PressureMmhg::new(0.0).unwrap(),
            ComplianceMlPerMmhg::new(1.0).unwrap(),
            ResistanceMmhgSPerMl::new(tau).unwrap(),
            VolumeMl::new(stored).unwrap(),
        )
        .unwrap();
        let initial = storage.state();
        let rcr = ArterialRcr::new(storage, 0.0).unwrap();
        let mut joint =
            SyntheticCardiorespiratory::new(ParallelRespiration::new([branch; 2]), rcr).unwrap();
        let flow = FlowMlPerS::new(flow).unwrap();
        let out = joint
            .advance(
                duration,
                HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
                flow,
                SyntheticCouplingLaw::new(0.0, flow).unwrap(),
            )
            .unwrap();
        (initial, out)
    }

    #[test]
    fn zero_input_half_life_and_steady_state_have_exact_analytic_budgets() {
        let duration = StepMs::from_millis(1000).unwrap();
        let (initial, row) = step(8.0, 1.0 / LN_2, 0.0, duration);
        let audit = audit_step(initial, duration, 1.0 / LN_2, &row).unwrap();
        assert_eq!(
            (
                audit.entered_ml,
                audit.storage_delta_ml,
                audit.discharged_ml,
                audit.residual_ml
            ),
            (0.0, -4.0, 4.0, 0.0)
        );
        let (initial, row) = step(6.0, 3.0, 2.0, duration);
        let audit = audit_step(initial, duration, 3.0, &row).unwrap();
        assert!((audit.discharged_ml - 2.0).abs() <= 1e-14);
        assert!(audit.storage_delta_ml.abs() <= 1e-14);
        assert!(audit.residual_ml.abs() <= 1e-14);
    }

    #[test]
    fn rejects_wrong_clock_changed_report_and_wrong_tau() {
        let duration = StepMs::from_millis(1000).unwrap();
        let (initial, mut row) = step(8.0, 1.0, 0.0, duration);
        assert_eq!(
            audit_step(initial, duration, 2.0, &row),
            Err(JointLedgerError::AccountingMismatch)
        );
        assert_eq!(
            audit_step(initial, duration, f64::NAN, &row),
            Err(JointLedgerError::NumericRange)
        );
        let short = StepMs::from_millis(999).unwrap();
        assert_eq!(
            audit_step(initial, short, 1.0, &row),
            Err(JointLedgerError::Clock)
        );
        row.arterial.reservoir.exited = VolumeMl::new(0.0).unwrap();
        assert_eq!(
            audit_step(initial, duration, 1.0, &row),
            Err(JointLedgerError::AccountingMismatch)
        );
    }

    #[test]
    fn tiny_positive_discharge_is_not_rounded_away() {
        let duration = StepMs::from_millis(1).unwrap();
        let (initial, row) = step(0.0, 1e9, 1.0, duration);
        let audit = audit_step(initial, duration, 1e9, &row).unwrap();
        assert!((audit.discharged_ml / 5e-16 - 1.0).abs() <= 4e-13);
        assert!(audit.residual_ml.abs() <= 1e-18);
    }
}
