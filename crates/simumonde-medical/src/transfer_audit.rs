//! Analytic reference audit for the discrete, fixed-volume transport law.
//!
//! The reference uses an independent half-life relation. Each integer
//! truncation loses less than one nanomole in the one-direction fixture;
//! errors contract over subsequent held steps, giving a conservative upper
//! bound of one nanomole per step. This budget does not cover the coupled
//! operator-splitting error with time-varying volumes.

use crate::{
    exchange_contract::{ExchangeDirection, ExchangeStores, Nanomoles},
    passive_transfer::PassiveTransferLaw,
    units::StepMs,
};
use std::f64::consts::LN_2;

const INITIAL_AIR_NMOL: u64 = 120_019;
const INITIAL_FLUID_NMOL: u64 = 9_013;
const HORIZON_MS: u64 = 4_000;
pub const AUDIT_PARTITIONS: [u64; 6] = [1, 2, 4, 8, 20, 40];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuditRow {
    pub partitions: u64,
    pub step_ms: u64,
    pub final_air_nmol: u64,
    pub analytical_air_nmol: f64,
    pub error_nmol: f64,
    pub bound_nmol: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditError {
    UnsupportedFixture,
    Invariant,
    ErrorBudgetExceeded,
}

pub fn audit_fixed_transfer() -> Result<[AuditRow; AUDIT_PARTITIONS.len()], AuditError> {
    let law = PassiveTransferLaw::from_conductance(LN_2 / 2.0)
        .map_err(|_| AuditError::UnsupportedFixture)?;
    let initial = ExchangeStores::new(
        Nanomoles::new(INITIAL_AIR_NMOL),
        Nanomoles::new(INITIAL_FLUID_NMOL),
    );
    let total = initial.total_nanomoles();
    let equilibrium = total as f64 / 2.0;
    // Unit volumes: four half lives of one second give 1/16 initial displacement.
    let analytical = equilibrium + (INITIAL_AIR_NMOL as f64 - equilibrium) / 16.0;
    let empty = AuditRow {
        partitions: 0,
        step_ms: 0,
        final_air_nmol: 0,
        analytical_air_nmol: 0.0,
        error_nmol: 0.0,
        bound_nmol: 0.0,
    };
    let mut report = [empty; AUDIT_PARTITIONS.len()];
    for (row, partitions) in report.iter_mut().zip(AUDIT_PARTITIONS) {
        let duration = HORIZON_MS / partitions;
        let step = StepMs::from_millis(duration).ok_or(AuditError::UnsupportedFixture)?;
        let mut current = initial;
        for _ in 0..partitions {
            let proposal = law
                .propose(current, 1.0, 1.0, step)
                .map_err(|_| AuditError::UnsupportedFixture)?;
            if proposal.direction != ExchangeDirection::AirToFluid {
                return Err(AuditError::Invariant);
            }
            let next = current
                .transfer(proposal.direction, proposal.amount)
                .map_err(|_| AuditError::Invariant)?;
            if next.total_nanomoles() != total
                || next.air().get() > current.air().get()
                || (next.air().get() as f64) < equilibrium
            {
                return Err(AuditError::Invariant);
            }
            current = next;
        }
        let error = current.air().get() as f64 - analytical;
        let bound = partitions as f64;
        if !(0.0..bound).contains(&error) {
            return Err(AuditError::ErrorBudgetExceeded);
        }
        *row = AuditRow {
            partitions,
            step_ms: duration,
            final_air_nmol: current.air().get(),
            analytical_air_nmol: analytical,
            error_nmol: error,
            bound_nmol: bound,
        };
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_arithmetic_oracle_and_conservative_rounding_budget_at_six_resolutions() {
        let rows = audit_fixed_transfer().unwrap();
        assert_eq!(rows.map(|row| row.partitions), AUDIT_PARTITIONS);
        for row in rows {
            assert_eq!(row.partitions * row.step_ms, HORIZON_MS);
            assert_eq!(row.analytical_air_nmol, 67_984.937_5);
            assert!(row.error_nmol < row.bound_nmol);
        }
        assert_eq!(rows[0].final_air_nmol, 67_985);
    }
}
